//! Konta dodane w Dockyard i logowanie do następnych, dla limitów. Każde konto to osobny katalog, w którym oficjalny program
//! (Claude Code albo Codex) trzyma swoje rzeczy. My go zakładamy, podajemy programowi i usuwamy, a do środka nie zaglądamy.
//! Zwykłych kont tych programów nic tu nie rusza. Antigravity CLI pamięta jedno konto naraz, w magazynie haseł Windows,
//! i nie ma na to opisanego sposobu, więc nie ma go na tej liście.

mod homes;

use crate::{agent, center, github, limits, shell, Reply};
use chat::account as claude;
use codex::Page;
pub use homes::Homes;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{async_runtime::spawn_blocking, AppHandle, Emitter, Manager};

/// Programy, które pozwalają na kilka kont. Te nazwy zna też strona i ustawienia (`claude-2`, `codex-1`).
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Maker {
    Claude,
    Codex,
}

impl Maker {
    pub const ALL: [Self; 2] = [Self::Claude, Self::Codex];

    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }

    pub fn id(self, number: u32) -> String {
        format!("{}-{number}", self.name())
    }

    /// `codex-1` to pierwsze dodane konto Codexa.
    fn read(id: &str) -> Option<(Self, u32)> {
        let (name, number) = id.split_once('-')?;
        Some((Self::ALL.into_iter().find(|maker| maker.name() == name)?, number.parse().ok()?))
    }

    /// Nazwa folderu na dysku, bez tłumaczenia.
    fn folder(self) -> &'static str {
        match self {
            Self::Claude => "konta",
            Self::Codex => "konta-codex",
        }
    }
}

/// Po takim czasie nikt już nie czeka na wiadomość, jak się skończyło logowanie.
const RECENT: Duration = Duration::from_secs(10 * 60);

#[derive(Default)]
pub struct Accounts(Mutex<Desk>);

/// Logowania zaczęte w limitach, najwyżej jedno na program. Trwają też wtedy, gdy nikt na nie nie patrzy, więc strona pyta o nie,
/// gdy się otwiera.
#[derive(Default)]
struct Desk {
    courses: BTreeMap<Maker, Course>,
    turn: u64,
}

#[derive(Default)]
struct Course {
    stop: Arc<AtomicBool>,
    page: Option<Page>,
    /// Kiedy i jak się skończyło; `None`, dopóki trwa.
    end: Option<(Instant, Reply<u32>)>,
}

/// Jak stoi logowanie, dla strony.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
struct Step {
    on: bool,
    /// Ktoś zrezygnował i właśnie po tym sprzątamy.
    leaving: bool,
    link: Option<String>,
    /// Kod do przepisania na stronie logowania; nie każdy program go daje.
    code: Option<String>,
    trouble: Option<String>,
    /// Konto, które właśnie przybyło.
    added: Option<String>,
}

#[derive(Clone, Serialize)]
pub struct View {
    courses: BTreeMap<Maker, Step>,
    /// Które to z kolei wieści. Wychodzą z kilku wątków, więc starsze mogą dojść po nowszych.
    turn: u64,
}

impl Desk {
    /// `None`, gdy takie logowanie już trwa.
    fn begin(&mut self, maker: Maker) -> Option<Arc<AtomicBool>> {
        if self.is_on(maker) {
            return None;
        }
        let course = Course::default();
        let stop = course.stop.clone();
        self.courses.insert(maker, course);
        Some(stop)
    }

    fn is_on(&self, maker: Maker) -> bool {
        self.courses.get(&maker).is_some_and(|course| course.end.is_none())
    }

    fn show(&mut self, maker: Maker, page: Page) {
        if let Some(course) = self.courses.get_mut(&maker) {
            course.page = Some(page);
        }
    }

    fn stop(&mut self, maker: Maker) {
        match self.courses.get(&maker) {
            Some(course) if course.end.is_none() => course.stop.store(true, Relaxed),
            _ => drop(self.courses.remove(&maker)), // „Zamknij” przy tym, co się nie udało
        }
    }

    /// Po rezygnacji nie ma o czym mówić.
    fn end(&mut self, maker: Maker, done: &Reply<Option<u32>>) {
        let end = match done {
            Ok(None) => return drop(self.courses.remove(&maker)),
            Ok(Some(number)) => Ok(*number),
            Err(reason) => Err(reason.clone()),
        };
        if let Some(course) = self.courses.get_mut(&maker) {
            course.end = Some((Instant::now(), end));
        }
    }

    /// Konta już nie ma, więc wiadomość, że właśnie przybyło, też znika.
    fn gone(&mut self, maker: Maker, number: u32) {
        self.courses.retain(|kind, course| *kind != maker || !matches!(course.end, Some((_, Ok(added))) if added == number));
    }

    /// `other`: strona logowania Claude, bo zna ją asystent i tam też można było je zacząć.
    fn view(&mut self, other: Option<Option<String>>) -> View {
        self.turn += 1;
        self.courses.retain(|_, course| course.end.as_ref().is_none_or(|(at, _)| at.elapsed() < RECENT));
        let step = |(maker, course): (&Maker, &Course)| {
            let end = course.end.as_ref().map(|(_, end)| end);
            let page = course.page.clone().filter(|_| end.is_none());
            let step = Step {
                on: end.is_none(),
                leaving: end.is_none() && course.stop.load(Relaxed),
                code: page.as_ref().and_then(|page| page.code.clone()),
                link: page.map(|page| page.link),
                trouble: end.and_then(|end| end.as_ref().err().cloned()),
                added: end.and_then(|end| end.as_ref().ok()).map(|number| maker.id(*number)),
            };
            (*maker, step)
        };
        let mut courses: BTreeMap<_, _> = self.courses.iter().map(step).collect();
        if let Some(link) = other {
            let step = courses.entry(Maker::Claude).or_default();
            *step = Step { on: true, leaving: step.leaving, link, ..Step::default() };
        }
        View { courses, turn: self.turn }
    }
}

/// Zanim ruszą limity, bo pytają o listę kont. Sprząta po logowaniu i usuwaniu, które przerwał koniec Dockyard.
pub fn start(app: &AppHandle) {
    app.manage(Accounts::default());
    // Lista teraz, a nie w wątku, żeby nie trafiło na nią logowanie zaczęte za chwilę.
    let left: Vec<_> = Maker::ALL.into_iter().flat_map(|maker| homes(app, maker).map(|homes| homes.unfinished()).unwrap_or_default().into_iter().map(move |number| (maker, number))).collect();
    if left.is_empty() {
        return;
    }
    let app = app.clone();
    thread::spawn(move || {
        for (maker, number) in left {
            let Ok(homes) = homes(&app, maker) else { return };
            if homes.dir(number).exists() && leave(&app, maker, &homes, number).is_err() {
                continue; // znak zostaje, więc następne uruchomienie spróbuje jeszcze raz
            }
            limits::forget(&app, maker, number);
            let _ = homes.erase(number);
        }
    });
}

fn data(app: &AppHandle) -> Reply<PathBuf> {
    app.path().app_local_data_dir().map_err(|e| e.to_string())
}

pub fn homes(app: &AppHandle, maker: Maker) -> Reply<Homes> {
    Ok(Homes::at(data(app)?.join(maker.folder())))
}

/// Gotowe konta, bez tych, które właśnie powstają albo znikają.
pub fn added(app: &AppHandle) -> Vec<(Maker, u32)> {
    let numbers = |maker| homes(app, maker).map(|homes| homes.numbers()).unwrap_or_default();
    Maker::ALL.into_iter().flat_map(|maker| numbers(maker).into_iter().map(move |number| (maker, number))).collect()
}

/// Oficjalne wylogowanie. Katalog zostaje.
fn leave(app: &AppHandle, maker: Maker, homes: &Homes, number: u32) -> Reply<()> {
    match maker {
        Maker::Claude => claude::sign_out(&homes.dir(number)),
        Maker::Codex => codex::sign_out(None, &homes.dir(number), &room(app)?),
    }
}

/// Pusty folder roboczy, żeby programy nie czytały niczego obok naszego.
fn room(app: &AppHandle) -> Reply<PathBuf> {
    Ok(data(app)?.join("limity"))
}

pub fn unready(reason: std::io::Error) -> String {
    words::say!("Nie udało się przygotować miejsca na konto: {reason}", "Could not prepare a place for the account: {reason}")
}

pub fn unknown() -> String {
    words::pick("Nie ma takiego konta.", "There is no such account.").into()
}

pub fn under_way() -> String {
    words::pick("Logowanie już trwa. Dokończ je w przeglądarce albo anuluj.", "Sign-in is already under way. Finish it in the browser or cancel it.").into()
}

fn view(app: &AppHandle) -> View {
    let state = app.state::<Accounts>();
    let mut desk = state.0.lock().unwrap();
    desk.view(agent::signing(app))
}

/// Mówi stronom, jak stoją logowania.
pub fn tell(app: &AppHandle) {
    let view = view(app);
    for label in center::WINDOWS {
        let _ = app.emit_to(label, "accounts", &view);
    }
}

fn add(app: &AppHandle, maker: Maker, stop: &AtomicBool) -> Reply<Option<u32>> {
    match maker {
        Maker::Claude => agent::add(app, stop),
        Maker::Codex => add_codex(app, stop),
    }
}

fn add_codex(app: &AppHandle, stop: &AtomicBool) -> Reply<Option<u32>> {
    let (homes, room) = (homes(app, Maker::Codex)?, room(app)?);
    let number = homes.begin().map_err(unready)?;
    let mut asked = false;
    let done = codex::sign_in(None, &homes.dir(number), &room, stop, &mut |page| {
        asked = true;
        let link = page.link.clone();
        app.state::<Accounts>().0.lock().unwrap().show(Maker::Codex, page);
        tell(app);
        let _ = open(&link); // gdy się nie uda, zostaje kopiowanie linku
    });
    // Rezygnacja mogła przyjść tuż po zalogowaniu. Bez strony logowania nikt się zalogować nie mógł.
    settle(&homes, number, done, || {
        !asked || leave(app, Maker::Codex, &homes, number).is_ok()
    })
}

/// Udane konto zostaje, a po nieudanym i przerwanym nie zostaje nic. Gdy nie da się wylogować, folder ze znakiem czeka na następne uruchomienie.
fn settle(homes: &Homes, number: u32, done: Reply<bool>, leave: impl FnOnce() -> bool) -> Reply<Option<u32>> {
    let done = done.and_then(|signed| if signed { homes.keep(number).map(|()| true).map_err(unready) } else { Ok(false) });
    if done == Ok(true) {
        return Ok(Some(number));
    }
    if leave() {
        let _ = homes.erase(number);
    }
    done.map(|_| None)
}

fn open(link: &str) -> Reply<()> {
    match github::page(link) {
        true => shell::launch(link).map_err(|e| e.message()),
        false => Err(words::pick("To nie jest adres strony.", "This is not a page address.").into()),
    }
}

/// Po udanym usunięciu konta: limity i wiersz o jego dodaniu przestają o nim mówić.
pub fn gone(app: &AppHandle, maker: Maker, number: u32) {
    limits::forget(app, maker, number);
    app.state::<Accounts>().0.lock().unwrap().gone(maker, number);
    tell(app);
}

fn forget_codex(app: &AppHandle, number: u32) -> Reply<()> {
    let homes = homes(app, Maker::Codex)?;
    if !homes.numbers().contains(&number) {
        return Err(unknown());
    }
    homes.mark(number).map_err(unready)?;
    limits::let_go(app);
    let done = leave(app, Maker::Codex, &homes, number);
    if done.is_ok() {
        gone(app, Maker::Codex, number);
        let _ = homes.erase(number); // czego nie da się teraz, posprząta następne uruchomienie
    } else {
        let _ = homes.keep(number);
    }
    limits::look(app);
    done
}

/* ---- komendy strony ---- */

async fn aside<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Reply<T> {
    spawn_blocking(work).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn accounts_state(app: AppHandle) -> Reply<View> {
    aside(move || view(&app)).await
}

/// Zaczyna logowanie. O stronie, o kodzie i o tym, jak się skończyło, mówi zdarzenie `accounts`, bo Centrum można w tym czasie zamknąć.
#[tauri::command]
pub async fn accounts_add(app: AppHandle, kind: Maker) -> Reply<()> {
    aside(move || {
        if kind == Maker::Claude && agent::signing(&app).is_some() {
            return Err(under_way());
        }
        let stop = app.state::<Accounts>().0.lock().unwrap().begin(kind).ok_or_else(under_way)?;
        tell(&app);
        thread::spawn(move || {
            let done = add(&app, kind, &stop);
            app.state::<Accounts>().0.lock().unwrap().end(kind, &done);
            if let Ok(Some(number)) = done {
                limits::welcome(&app, kind, number);
            }
            tell(&app);
            told_assistant(&app, kind);
        });
        Ok(())
    })
    .await?
}

/// Przerywa logowanie albo chowa wiadomość o tym, jak się skończyło.
#[tauri::command]
pub async fn accounts_cancel(app: AppHandle, kind: Maker) -> Reply<()> {
    aside(move || {
        app.state::<Accounts>().0.lock().unwrap().stop(kind);
        if kind == Maker::Claude {
            agent::stop_signing(&app);
        }
        tell(&app);
    })
    .await
}

/// Jeszcze raz otwiera stronę logowania, gdy ktoś ją zamknął.
#[tauri::command]
pub async fn accounts_open(app: AppHandle, kind: Maker) -> Reply<()> {
    aside(move || view(&app).courses.get(&kind).and_then(|step| step.link.clone()).map_or(Ok(()), |link| open(&link))).await?
}

/// Wylogowuje dodane konto i usuwa jego katalog.
#[tauri::command]
pub async fn accounts_forget(app: AppHandle, id: String) -> Reply<()> {
    aside(move || {
        let (maker, number) = Maker::read(&id).ok_or_else(unknown)?;
        let done = match maker {
            Maker::Claude => agent::forget(&app, number),
            Maker::Codex => forget_codex(&app, number),
        };
        told_assistant(&app, maker);
        done
    })
    .await?
}

/// Konta Claude są też w dziale „Asystent”.
fn told_assistant(app: &AppHandle, maker: Maker) {
    if maker == Maker::Claude {
        center::tell(app, json!({ "kind": "accounts" }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(code: Option<&str>) -> Page {
        Page { link: "https://auth.openai.com/x".into(), code: code.map(str::to_owned) }
    }

    fn step(desk: &mut Desk, maker: Maker) -> Option<Step> {
        desk.view(None).courses.remove(&maker)
    }

    #[test]
    fn names_go_there_and_back() {
        for (maker, number, id) in [(Maker::Claude, 2, "claude-2"), (Maker::Codex, 1, "codex-1")] {
            assert_eq!((maker.id(number).as_str(), Maker::read(id)), (id, Some((maker, number))));
            assert_eq!(serde_json::to_value(maker).unwrap(), maker.name());
        }
        for strange in ["claude", "gemini-1", "codex-", "codex--1", r"codex-1\..", "codex-1/2", "-1", ""] {
            assert_eq!(Maker::read(strange), None, "{strange}");
        }
    }

    #[test]
    fn two_programs_sign_in_side_by_side_but_one_program_only_once() {
        let mut desk = Desk::default();
        let first = desk.begin(Maker::Codex).unwrap();
        assert!(desk.begin(Maker::Codex).is_none() && desk.begin(Maker::Claude).is_some());
        desk.show(Maker::Codex, page(Some("ABCD-1234")));
        let now = step(&mut desk, Maker::Codex).unwrap();
        assert!(now.on && !now.leaving && now.link.is_some() && now.code.as_deref() == Some("ABCD-1234"));
        desk.stop(Maker::Codex);
        assert!(first.load(Relaxed) && step(&mut desk, Maker::Codex).unwrap().leaving);
        assert!(desk.begin(Maker::Codex).is_none(), "najpierw trzeba posprzątać po poprzednim");
        desk.end(Maker::Codex, &Ok(None));
        assert_eq!(step(&mut desk, Maker::Codex), None);
        assert!(step(&mut desk, Maker::Claude).unwrap().on && !desk.begin(Maker::Codex).unwrap().load(Relaxed));
    }

    #[test]
    fn the_end_waits_for_someone_who_was_in_the_browser() {
        let mut desk = Desk::default();
        desk.begin(Maker::Codex).unwrap();
        desk.show(Maker::Codex, page(None));
        desk.end(Maker::Codex, &Err("nie wyszło".into()));
        let end = Step { trouble: Some("nie wyszło".into()), ..Step::default() };
        assert_eq!((step(&mut desk, Maker::Codex), step(&mut desk, Maker::Codex)), (Some(end.clone()), Some(end)));
        desk.begin(Maker::Codex).unwrap();
        assert_eq!(step(&mut desk, Maker::Codex), Some(Step { on: true, ..Step::default() }));
        desk.end(Maker::Codex, &Ok(Some(3)));
        assert_eq!(step(&mut desk, Maker::Codex), Some(Step { added: Some("codex-3".into()), ..Step::default() }));
        desk.gone(Maker::Codex, 2);
        desk.gone(Maker::Claude, 3);
        assert!(step(&mut desk, Maker::Codex).is_some());
        desk.gone(Maker::Codex, 3);
        assert_eq!(step(&mut desk, Maker::Codex), None);
        desk.stop(Maker::Codex);
        assert_eq!(step(&mut desk, Maker::Codex), None);
        let (older, newer) = (desk.view(None).turn, desk.view(None).turn);
        assert!(newer > older);
    }

    #[test]
    fn a_sign_in_started_by_the_assistant_is_seen_here_too() {
        let mut desk = Desk::default();
        let link = Some("https://claude.ai/oauth".to_owned());
        assert_eq!(desk.view(Some(link.clone())).courses[&Maker::Claude], Step { on: true, link: link.clone(), ..Step::default() });
        desk.begin(Maker::Claude).unwrap();
        desk.stop(Maker::Claude);
        assert!(desk.view(Some(link)).courses[&Maker::Claude].leaving);
    }

    /// Te słowa czyta ui/center-accounts.js.
    #[test]
    fn the_page_gets_plain_names() {
        let mut desk = Desk::default();
        desk.begin(Maker::Codex).unwrap();
        let view = serde_json::to_value(desk.view(None)).unwrap();
        assert_eq!(view, json!({ "turn": 1, "courses": { "codex": { "on": true, "leaving": false, "link": null, "code": null, "trouble": null, "added": null } } }));
    }

    #[test]
    fn only_a_finished_sign_in_leaves_a_folder() {
        let root = std::env::temp_dir().join(format!("dockyard-konta-logowanie-{}", std::process::id()));
        let homes = Homes::at(root.clone());
        let attempt = |done: Reply<bool>| {
            let (number, mut left) = (homes.begin().unwrap(), false);
            std::fs::write(homes.dir(number).join("plik"), "").unwrap();
            let end = settle(&homes, number, done, || {
                left = true;
                true
            });
            (end, left, homes.numbers(), homes.unfinished().len(), homes.dir(number).exists())
        };
        assert_eq!(attempt(Ok(false)), (Ok(None), true, vec![], 0, false));
        assert_eq!(attempt(Err("nie".into())), (Err("nie".into()), true, vec![], 0, false));
        assert_eq!(attempt(Ok(true)), (Ok(Some(1)), false, vec![1], 0, true));
        std::fs::remove_dir_all(root).unwrap();
    }
}
