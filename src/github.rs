//! GitHub na pasku: ostatnia zmiana w repozytoriach, a po kliknięciu okienko ze wszystkim, co weszło.

pub mod accounts;
pub mod owners;

use crate::{bars, config::Store, dock::Dock, github_window, hide_popup, report, shell, taskbar::Taskbar, Popup, Reply};
use github::{now, Account, Change, Found, Gh, Look, RepoView, Snapshot, Trouble, Watch};
use canvas::stage::Cx;
use face::github::GitHub;
use serde::{de::DeserializeOwned, Serialize};
use std::{
    sync::{
        mpsc::{channel, Sender},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use crate::events::Emitter;
use tauri::{async_runtime::spawn_blocking, AppHandle, Manager};

const LABEL: &str = "github";
const EVERY: Duration = Duration::from_secs(60);
/// Gdy paska nie widać (gra, blokada ekranu), nikt nie czeka na zmiany.
const RARELY: Duration = Duration::from_secs(5 * 60);
/// Przy otwarciu okienka dane młodsze niż tyle są dość świeże.
const FRESH: Duration = Duration::from_secs(20);
/// Tyle nowości naraz pasek pokazuje po kolei; o reszcie mówi licznik.
const TOLD: usize = 3;

pub struct Github {
    board: Mutex<Board>,
    wake: Sender<()>,
    signing: Mutex<accounts::Desk>,
}

#[derive(Default)]
struct Board {
    now: Option<Snapshot>,
    trouble: Option<Trouble>,
    /// Zmiany, których człowiek jeszcze nie widział.
    unread: Vec<String>,
    checked: Option<Instant>,
    /// Które to z kolei konto. Odpowiedź zaczęta na poprzednim nic już nie znaczy.
    turn: u64,
    pins: owners::Shelf,
}

/// Wiadomość dla paska.
#[derive(Clone, Serialize)]
pub struct News {
    on: bool,
    /// Czy już wiadomo, co jest na koncie.
    ready: bool,
    trouble: Option<Trouble>,
    latest: Option<Told>,
    unread: usize,
    /// Co właśnie przyszło, od najstarszej.
    arrived: Vec<Told>,
}

#[derive(Clone, Serialize)]
struct Told {
    #[serde(flatten)]
    change: Change,
    /// Obrazek właściciela repozytorium.
    avatar: String,
}

/// Wszystko dla okienka.
#[derive(Clone, Serialize)]
pub struct View {
    now: Option<Snapshot>,
    trouble: Option<Trouble>,
    unread: Vec<String>,
    /// Organizacje i osoby dodane ręcznie.
    added: Vec<Account>,
    /// Kolejność po lewej i czyje przypięte są zwinięte.
    order: Vec<String>,
    folded: Vec<String>,
    /// Ostatnio znane przypięte; `None`, zanim ktokolwiek o nie zapytał.
    pins: Option<owners::Known>,
}

impl Board {
    fn told(&self, change: &Change) -> Told {
        let owner = change.repo.split('/').next().unwrap_or_default();
        let owners = self.now.iter().flat_map(|now| &now.owners);
        let avatar = owners.into_iter().find(|account| account.login == owner).map(|account| account.avatar.clone());
        Told { change: change.clone(), avatar: avatar.unwrap_or_default() }
    }

    fn news(&self, on: bool, arrived: &[Change]) -> News {
        let latest = self.now.as_ref().and_then(|now| now.changes.first());
        News {
            on,
            ready: self.now.is_some(),
            trouble: self.trouble.clone(),
            latest: latest.map(|change| self.told(change)),
            unread: self.unread.len(),
            arrived: arrived.iter().take(TOLD).rev().map(|change| self.told(change)).collect(),
        }
    }

    fn view(&self, app: &AppHandle) -> View {
        let (added, order, folded) = app.state::<Store>().peek(|config| {
            let more = &config.github_more;
            (more.added.clone(), more.order.clone(), more.folded.clone())
        });
        View { now: self.now.clone(), trouble: self.trouble.clone(), unread: self.unread.clone(), added, order, folded, pins: self.pins.known() }
    }

    /// Inne konto: nic, co wiemy, go nie dotyczy.
    fn forget(&mut self) {
        *self = Self { turn: self.turn + 1, ..Self::default() };
    }

    fn take(&mut self, now: Snapshot, arrived: &[Change]) {
        // To, co zniknęło z listy, nie może zostać w liczniku.
        self.unread.retain(|id| now.changes.iter().any(|change| change.id == *id));
        self.unread.extend(arrived.iter().map(|change| change.id.clone()));
        (self.now, self.trouble) = (Some(now), None);
    }
}

pub fn start(app: &AppHandle) {
    let (wake, woken) = channel();
    app.manage(Github { board: Mutex::default(), wake, signing: Mutex::default() });
    let app = app.clone();
    thread::spawn(move || {
        let mut watch = None;
        loop {
            if on(&app) || is_open(&app) {
                check(&app, &mut watch);
            }
            let watched = is_open(&app) || !app.state::<Taskbar>().shown.lock().unwrap().is_empty();
            let _ = woken.recv_timeout(if watched { EVERY } else { RARELY });
            while woken.try_recv().is_ok() {}
        }
    });
}

fn on(app: &AppHandle) -> bool {
    app.state::<Store>().get().github
}

fn is_open(app: &AppHandle) -> bool {
    github_window::WINDOW.exists() || popup_open(app)
}

fn popup_open(app: &AppHandle) -> bool {
    *app.state::<Dock>().popup.lock().unwrap() == Some(Popup::Github)
}

/// To, co zapamiętano dla tego konta. Po zmianie konta powstaje od nowa.
fn kept_for<T>(kept: &mut Option<(u64, T)>, turn: u64, make: impl FnOnce() -> Option<T>) -> Option<&mut T> {
    if kept.as_ref().is_none_or(|(of, _)| *of != turn) {
        *kept = make().map(|new| (turn, new));
    }
    kept.as_mut().map(|(_, kept)| kept)
}

fn check(app: &AppHandle, watch: &mut Option<(u64, Watch)>) {
    let state = app.state::<Github>();
    let turn = state.board.lock().unwrap().turn;
    let watch = kept_for(watch, turn, || {
        let seen = app.state::<Store>().get().github_seen;
        // Za pierwszym razem cała historia jest nowa, ale to nie nowości.
        let seen = if seen.is_empty() { mark(app) } else { seen };
        Gh::find().ok().map(|gh| Watch::new(Arc::new(gh), seen))
    });
    let found = watch.ok_or(Trouble::Missing).and_then(|watch| watch.pulse(&now()));
    let mut board = state.board.lock().unwrap();
    if board.turn != turn {
        return; // konto zmieniło się w trakcie, a następne pytanie jest już zamówione
    }
    board.checked = Some(Instant::now());
    let arrived = match found {
        Ok((now, arrived)) => {
            board.take(now, &arrived);
            arrived
        }
        Err(trouble) => {
            board.trouble = Some(trouble);
            Vec::new()
        }
    };
    let news = board.news(on(app), &arrived);
    drop(board);
    let _ = app.emit("github-news", news);
    tell_view(app);
}

/// Mówi coś otwartym oknom; `false`, gdy żadnego nie ma. Schowane okienko nie może dostać nowości, bo od razu uznałoby je za obejrzane.
fn tell<T: DeserializeOwned + Clone + Send + 'static>(app: &AppHandle, what: &impl Serialize, put: fn(&mut GitHub, T, &mut Cx)) -> bool {
    let windows = [(LABEL, popup_open(app)), (github_window::WINDOW.label, github_window::WINDOW.exists())];
    let (Some(what), true) = (bars::to::<T>(what), windows.iter().any(|(_, open)| *open)) else { return false };
    for (label, _) in windows.into_iter().filter(|(_, open)| *open) {
        let what = what.clone();
        github_window::put(app, label, move |view, cx| put(view, what, cx));
    }
    true
}

fn tell_view(app: &AppHandle) {
    let view = app.state::<Github>().board.lock().unwrap().view(app);
    tell(app, &view, GitHub::set);
}

/// Konto się zmieniło: zaczynamy od nowa, a jego dotychczasowa historia to nie nowości.
fn forget(app: &AppHandle) {
    mark(app);
    let state = app.state::<Github>();
    state.board.lock().unwrap().forget();
    let _ = app.emit("github-news", github_news(app.clone()));
    tell_view(app);
    let _ = state.wake.send(());
}

/// Zapamiętuje, że człowiek widział wszystko do tej chwili.
fn mark(app: &AppHandle) -> String {
    let now = now();
    if let Err(message) = app.state::<Store>().update(|c| c.github_seen.clone_from(&now)) {
        eprintln!("github: {message}");
    }
    now
}

/// GitHub na pasku właśnie się pojawił albo zniknął.
pub fn switched(app: &AppHandle) {
    let _ = app.state::<Github>().wake.send(());
    let _ = app.emit("github-news", github_news(app.clone()));
}

pub fn github_news(app: AppHandle) -> News {
    app.state::<Github>().board.lock().unwrap().news(on(&app), &[])
}

pub fn github_state(app: AppHandle) -> View {
    let state = app.state::<Github>();
    let board = state.board.lock().unwrap();
    if board.checked.is_none_or(|at| at.elapsed() > FRESH) {
        let _ = state.wake.send(());
    }
    board.view(&app)
}

pub fn github_refresh(app: AppHandle) {
    let _ = app.state::<Github>().wake.send(());
}

/// Człowiek zobaczył nowości w okienku.
pub async fn github_seen(app: AppHandle) {
    let news = {
        let state = app.state::<Github>();
        let mut board = state.board.lock().unwrap();
        if std::mem::take(&mut board.unread).is_empty() {
            return;
        }
        board.news(on(&app), &[])
    };
    mark(&app);
    let _ = app.emit("github-news", news);
}

pub async fn github_repo(name: String) -> Result<RepoView, Trouble> {
    let look = move || github::view(&Gh::find()?, &name);
    spawn_blocking(look).await.map_err(|e| Trouble::Other(e.to_string()))?
}

/// Wnętrze repozytorium: kod, prośby, zgłoszenia, testy. Czytane na żądanie okienka.
pub async fn github_look(look: Look) -> Result<Found, Trouble> {
    let look = move || github::look(&Gh::find()?, &look);
    spawn_blocking(look).await.map_err(|e| Trouble::Other(e.to_string()))?
}

/// Otwiera stronę w przeglądarce. Adres może prowadzić poza GitHuba, bo człowiek klika też odnośniki
/// z opisów.
pub async fn github_open(app: AppHandle, url: String) -> Reply<()> {
    if !page(&url) {
        return Err(words::pick("To nie jest adres strony.", "This is not a page address.").into());
    }
    hide_popup(&app);
    let opened = spawn_blocking(move || shell::launch(&url)).await.map_err(|e| e.to_string())?;
    opened.map_err(|e| e.message()).inspect_err(|message| report(&app, message.clone()))
}

/// Adres trafia do systemu, który umie też uruchamiać programy, więc przechodzi tylko zwykła strona.
/// `@` przed adresem serwera i `\` (dla przeglądarki to samo co `/`) służą do udawania innej strony.
pub fn page(url: &str) -> bool {
    let host = url.strip_prefix("https://").and_then(|rest| rest.split(['/', '?', '#']).next()).unwrap_or_default();
    let named = host.starts_with(|c: char| c.is_alphanumeric()) && !host.contains('@');
    named && !url.contains(|c: char| c.is_whitespace() || c.is_control() || "\"\\".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;
    use github::Kind;

    #[test]
    fn the_bar_understands_every_word_about_changes() {
        for (kind, trouble) in [(Kind::Merged, Trouble::Missing), (Kind::Commit, Trouble::SignedOut), (Kind::Opened, Trouble::Offline), (Kind::Release, Trouble::Other("Nie teraz".into())), (Kind::Broken, Trouble::Offline), (Kind::Fixed, Trouble::Offline)] {
            let told = Told { change: Change { kind, number: Some(4), ..change("a", "2026-12-25T09:00:00Z") }, avatar: "obrazek".into() };
            let heard = crate::bars::to::<face::news::Data>(&News { on: true, ready: true, trouble: Some(trouble), latest: Some(told.clone()), unread: 2, arrived: vec![told] }).unwrap();
            let latest = heard.latest.unwrap();
            assert_eq!((latest.number, latest.avatar.as_str(), heard.arrived.len()), (Some(4), "obrazek", 1));
            assert_eq!(serde_json::to_value(kind).unwrap(), format!("{:?}", latest.kind).to_lowercase());
        }
    }

    fn change(id: &str, when: &str) -> Change {
        let [title, who, url] = [""; 3].map(String::from);
        Change { id: id.into(), kind: Kind::Commit, repo: "firma/panel".into(), title, number: None, count: 1, into: None, who, when: when.into(), url }
    }

    fn snapshot(changes: &[(&str, &str)]) -> Snapshot {
        let owner = Account { login: "firma".into(), name: "Firma".into(), avatar: "obrazek".into() };
        Snapshot { me: owner.clone(), owners: vec![owner], repos: vec![], changes: changes.iter().map(|(id, when)| change(id, when)).collect() }
    }

    #[test]
    fn bar_tells_the_newest_last_and_counts_the_rest() {
        let mut board = Board::default();
        assert!(!board.news(true, &[]).ready);
        let all = [("e", "5"), ("d", "4"), ("c", "3"), ("b", "2"), ("a", "1")];
        let now = snapshot(&all);
        let arrived = now.changes[..4].to_vec();
        board.take(now, &arrived);
        let news = board.news(true, &arrived);
        assert_eq!((news.ready, news.unread, news.latest.unwrap().avatar.as_str()), (true, 4, "obrazek"));
        assert_eq!(news.arrived.iter().map(|told| told.change.id.as_str()).collect::<Vec<_>>(), ["c", "d", "e"]);
        board.take(snapshot(&all[..2]), &[]);
        assert_eq!(board.unread, ["e", "d"]);
    }

    #[test]
    fn another_account_starts_from_nothing() {
        let mut board = Board::default();
        let now = snapshot(&[("a", "1")]);
        let arrived = now.changes.clone();
        board.take(now, &arrived);
        board.forget();
        let news = board.news(true, &[]);
        assert_eq!((news.ready, news.unread, board.turn), (false, 0, 1));
    }

    #[test]
    fn what_was_kept_belongs_to_one_account() {
        let mut kept = None;
        assert_eq!(kept_for(&mut kept, 0, || None::<&str>), None);
        assert_eq!(kept_for(&mut kept, 0, || Some("ada")), Some(&mut "ada"));
        assert_eq!(kept_for(&mut kept, 0, || unreachable!()), Some(&mut "ada"));
        assert_eq!(kept_for(&mut kept, 1, || Some("ewa")), Some(&mut "ewa"));
    }

    #[test]
    fn opens_only_web_pages() {
        for url in ["https://github.com/firma/panel/pull/3", "https://example.com", "https://example.com/@ada?a=b#c"] {
            assert!(page(url), "{url}");
        }
        for url in [
            "http://github.com/", "file:///c:/windows", "calc.exe", "", "https://", "https:///a", "https://?a", "https://:80/",
            "https://github.com@zly.pl/", "https://github.com\\@zly.pl/", "https://github.com/a \"b\"", "https://github.com/a\"", "https://github.com/\n",
        ] {
            assert!(!page(url), "{url}");
        }
    }
}
