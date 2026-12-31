//! Limity na pasku: ile poszło z okna pięciu godzin i z tygodnia na każdym koncie Claude, w Codexie i w Gemini.
//! Liczby podają programy, na których ktoś jest zalogowany (`chat::usage`, `codex::limits`, `chat::gemini`), a że każde
//! uruchomienie kosztuje chwilę pracy procesora, pytamy rzadko, po kolei i tylko o to, co ktoś chce widzieć.

use crate::{
    accounts::{self, Maker},
    config::Store,
    dock::Dock,
    look,
    taskbar::Taskbar,
    Popup, Reply,
};
use chat::{
    gemini,
    usage::{self, Answer, Scoped, Trouble, Usage, Window},
};
use codex::limits::Lack;
use serde::{Deserialize, Deserializer, Serialize};
use std::{
    collections::BTreeMap,
    path::Path,
    sync::{
        mpsc::{channel, Sender},
        Mutex,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use crate::events::Emitter;
use tauri::{async_runtime::spawn_blocking, AppHandle, Manager};
use windows::Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation};

const EVERY: Duration = Duration::from_secs(5 * 60);
/// Gdy paska nie widać (gra, blokada ekranu), nikt na te liczby nie patrzy.
const RARELY: Duration = Duration::from_secs(30 * 60);
/// Przy otwarciu okienka liczby młodsze niż tyle są dość świeże.
const FRESH: Duration = Duration::from_secs(60);
/// Tyle po odnowieniu limitu nowa liczba powinna już być.
const AFTER_RESET: Duration = Duration::from_secs(10);
/// Pierwsza powtórka po kłopocie; każda następna czeka dwa razy dłużej, aż do `LONGEST`.
const AGAIN: Duration = Duration::from_secs(60);
const LONGEST: Duration = Duration::from_secs(60 * 60);
/// Po udanej odpowiedzi „Odśwież” dopiero po takiej chwili uruchamia program jeszcze raz.
const GAP: Duration = Duration::from_secs(10);

pub struct Limits {
    boards: Mutex<Vec<(Source, Board)>>,
    /// Zajęte, gdy działa program na dodanym koncie i jego katalogu nie wolno usunąć.
    working: Mutex<()>,
    wake: Sender<Ask>,
    /// O kim jest otwarte okienko. `None`: o wszystkich.
    about: Mutex<Option<String>>,
}

/// Skąd są liczby. Każde źródło to jedno konto.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Source {
    /// Konto, na którym jest zalogowany Claude Code.
    Claude,
    /// Konto dodane w Dockyard (`accounts.rs`).
    Added(Maker, u32),
    Codex,
    Gemini,
}

impl Source {
    /// Nazwa dla widoku i dla ustawień.
    fn id(self) -> String {
        match self {
            Source::Claude => "claude".into(),
            Source::Added(maker, number) => maker.id(number),
            Source::Codex => "codex".into(),
            Source::Gemini => "gemini".into(),
        }
    }

    fn kind(self) -> &'static str {
        match self {
            Source::Claude => "claude",
            Source::Added(maker, _) => maker.name(),
            Source::Codex => "codex",
            Source::Gemini => "gemini",
        }
    }

    /// Kto nic nie wybrał, ma na pasku po jednym koncie z każdego programu. Dodane konta włącza się samemu.
    fn usual(self) -> bool {
        !matches!(self, Source::Added(..))
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    /// Same pierścienie z logo.
    Rings,
    /// Do tego liczby, bez podpisów.
    Numbers,
    /// Liczby i nazwy okien.
    #[default]
    Full,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Windows {
    #[default]
    Both,
    Session,
    Week,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Size {
    Small,
    #[default]
    Normal,
    Large,
}

/// Co widać na pasku.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Options {
    /// Wybory człowieka: źródło i czy ma być na pasku.
    show: BTreeMap<String, bool>,
    /// Ile widać przy pierścieniach.
    detail: Shape,
    /// Które okno pokazują pierścienie i liczby.
    windows: Windows,
    size: Size,
    reset: bool,
    name: bool,
    /// Kolor z logo zamiast koloru ze stylu.
    brand: bool,
    /// Każde konto we własnym polu, z własnym dymkiem i okienkiem.
    apart: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self { show: BTreeMap::new(), detail: Shape::Full, windows: Windows::Both, size: Size::Normal, reset: false, name: false, brand: false, apart: true }
    }
}

/// Jedna zmiana z Centrum: nazwa i nowa wartość.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase", tag = "option", content = "value")]
pub enum Detail {
    Detail(Shape),
    Windows(Windows),
    Size(Size),
    Reset(bool),
    Name(bool),
    Brand(bool),
    Apart(bool),
}

impl Detail {
    /// Od tego zależy, ile miejsca zajmie widget.
    fn widens(self) -> bool {
        !matches!(self, Self::Brand(_) | Self::Apart(_))
    }
}

impl Options {
    fn has(&self, source: Source) -> bool {
        self.show.get(&source.id()).copied().unwrap_or(source.usual())
    }

    fn set(&mut self, detail: Detail) {
        match detail {
            Detail::Detail(shape) => self.detail = shape,
            Detail::Windows(windows) => self.windows = windows,
            Detail::Size(size) => self.size = size,
            Detail::Reset(on) => self.reset = on,
            Detail::Name(on) => self.name = on,
            Detail::Brand(on) => self.brand = on,
            Detail::Apart(on) => self.apart = on,
        }
    }
}

/// Zepsuty wpis wraca do domyślnego i nie zabiera ze sobą innych ustawień.
pub fn options_from_file<'de, D: Deserializer<'de>>(from: D) -> Result<Options, D::Error> {
    let saved = serde_json::Value::deserialize(from)?;
    fn read<T: for<'a> Deserialize<'a>>(saved: &serde_json::Value, name: &str) -> Option<T> {
        saved.get(name).and_then(|value| T::deserialize(value).ok())
    }
    let usual = Options::default();
    // Do wersji 0.3.0-beta był tylko przełącznik procentów.
    let before = if read(&saved, "percent") == Some(false) { Shape::Rings } else { usual.detail };
    Ok(Options {
        show: read(&saved, "show").unwrap_or_default(),
        detail: read(&saved, "detail").unwrap_or(before),
        windows: read(&saved, "windows").unwrap_or_default(),
        size: read(&saved, "size").unwrap_or_default(),
        reset: read(&saved, "reset").unwrap_or(usual.reset),
        name: read(&saved, "name").unwrap_or(usual.name),
        brand: read(&saved, "brand").unwrap_or(usual.brand),
        apart: read(&saved, "apart").unwrap_or(usual.apart),
    })
}

enum Ask {
    /// Coś się zmieniło, więc trzeba na nowo policzyć, kiedy pytać.
    Look,
    /// O jedno konto albo o wszystkie, nie tylko te z paska. `true`: ktoś kliknął.
    Now(bool, Option<String>),
}

#[derive(Default)]
struct Board {
    usage: Option<Usage>,
    /// Czyje to konto.
    who: Option<String>,
    trouble: Option<Trouble>,
    /// Kiedy przyszły liczby, w sekundach od 1970 roku.
    seen: Option<u64>,
    /// Ostatnie pytanie, także nieudane.
    tried: Option<(Instant, u64)>,
    /// Ile razy z rzędu się nie udało.
    failures: u32,
    busy: bool,
}

/// To samo dla paska, okienka i Centrum.
#[derive(Clone, Serialize)]
pub struct View {
    sources: Vec<Seen>,
    options: Options,
    /// Jedyne konto w okienku.
    about: Option<String>,
}

#[derive(Clone, Serialize)]
struct Seen {
    id: String,
    kind: &'static str,
    /// Czy ma być na pasku i czy tak wybrał człowiek.
    on: bool,
    chosen: bool,
    who: Option<String>,
    usage: Option<Usage>,
    trouble: Option<Trouble>,
    seen: Option<u64>,
    busy: bool,
}

impl Board {
    fn view(&self, source: Source, options: &Options) -> Seen {
        let id = source.id();
        Seen {
            kind: source.kind(),
            on: options.has(source),
            chosen: options.show.contains_key(&id),
            id,
            who: self.who.clone(),
            usage: self.usage.clone(),
            trouble: self.trouble,
            seen: self.seen,
            busy: self.busy,
        }
    }

    fn take(&mut self, Answer { usage, who }: Answer, now: u64) {
        self.busy = false;
        // Nowe liczby bez adresu mogą być już z innego konta, więc stary adres przy nich nie zostaje.
        if who.is_some() || usage.is_ok() {
            self.who = who;
        }
        match usage {
            Ok(usage) => (self.usage, self.trouble, self.seen, self.failures) = (Some(usage), None, Some(now), 0),
            Err(trouble) => {
                self.trouble = Some(trouble);
                self.failures = self.failures.saturating_add(1);
                // Bez konta stare liczby są już nieprawdą. Przy innych kłopotach to ostatnie, co wiadomo.
                if matches!(trouble, Trouble::Missing | Trouble::SignedOut | Trouble::NoLimits) {
                    (self.usage, self.seen) = (None, None);
                }
                if matches!(trouble, Trouble::Missing | Trouble::SignedOut) {
                    self.who = None;
                }
            }
        }
    }

    /// Czy zapytać od razu, gdy otworzyło się okienko albo (`clicked`) ktoś kliknął.
    fn is_due(&self, clicked: bool) -> bool {
        let wait = if !clicked { FRESH } else if self.trouble.is_none() { GAP } else { Duration::ZERO };
        self.tried.is_none_or(|(at, _)| at.elapsed() >= wait)
    }

    /// Ile jeszcze poczekać z następnym pytaniem.
    fn wait(&self, watched: bool) -> Duration {
        let Some((at, clock)) = self.tried else { return Duration::ZERO };
        let reset = self.usage.as_ref().and_then(|usage| usage.next_reset(clock)).map(|reset| Duration::from_secs(reset - clock));
        let pause = pause(watched, self.failures, reset);
        // Internet wraca sam, więc na niego nie czekamy dłużej niż zwykle.
        let pause = if self.trouble == Some(Trouble::Offline) { pause.min(if watched { EVERY } else { RARELY }) } else { pause };
        pause.saturating_sub(at.elapsed())
    }
}

/// Odstęp między pytaniami. `reset` to czas od ostatniego do najbliższego odnowienia limitu.
fn pause(watched: bool, failures: u32, reset: Option<Duration>) -> Duration {
    let usual = if watched { EVERY } else { RARELY };
    match failures {
        0 => reset.map_or(usual, |reset| usual.min(reset + AFTER_RESET)),
        _ => (AGAIN * 2u32.pow((failures - 1).min(6))).min(LONGEST).max(if watched { AGAIN } else { RARELY }),
    }
}

/// Uzgadnia listę źródeł z tym, co jest na komputerze, i mówi, czy się zmieniła. Kto został, zachowuje swoje liczby.
fn gather(boards: &mut Vec<(Source, Board)>, added: &[(Maker, u32)]) -> bool {
    let before: Vec<_> = boards.iter().map(|(source, _)| *source).collect();
    let mut old = std::mem::take(boards);
    let of = |wanted| added.iter().filter(move |(maker, _)| *maker == wanted).map(|(maker, number)| Source::Added(*maker, *number));
    let sources = [Source::Claude].into_iter().chain(of(Maker::Claude)).chain([Source::Codex]).chain(of(Maker::Codex)).chain([Source::Gemini]);
    boards.extend(sources.map(|source| {
        let known = old.iter().position(|(one, _)| *one == source).map(|at| old.swap_remove(at).1);
        (source, known.unwrap_or_default())
    }));
    !boards.iter().map(|(source, _)| *source).eq(before)
}

pub fn start(app: &AppHandle) {
    let (wake, asked) = channel();
    let mut boards = Vec::new();
    gather(&mut boards, &accounts::added(app));
    app.manage(Limits { boards: Mutex::new(boards), working: Mutex::new(()), wake, about: Mutex::default() });
    let app = app.clone();
    // Pyta tylko ten wątek, więc nigdy nie działają dwa programy naraz.
    thread::spawn(move || loop {
        let ask = match next(&app) {
            Some(wait) if wait.is_zero() => Ask::Look,
            // Po odczekaniu liczymy od nowa, bo w tym czasie okienko mogło się zamknąć, a widget zniknąć.
            Some(wait) => asked.recv_timeout(wait).unwrap_or(Ask::Look),
            None => {
                let Ok(ask) = asked.recv() else { return };
                ask
            }
        };
        match ask {
            Ask::Look => check(&app, |source, board| is_wanted(&app, source) && board.wait(is_watched(&app)).is_zero()),
            // Kto pytał w czasie sprawdzania, mógł pytać o inne konto. Świeżych liczb `is_due` i tak nie bierze drugi raz.
            Ask::Now(clicked, about) => check(&app, |source, board| is_about(&about, source) && board.is_due(clicked)),
        }
    });
}

/// Ile poczekać z najbliższym pytaniem. `None`: nikt nie chce tych liczb i program nie pyta wcale.
fn next(app: &AppHandle) -> Option<Duration> {
    let (watched, sources) = (is_watched(app), refresh(app));
    let wanted: Vec<_> = sources.into_iter().filter(|source| is_wanted(app, *source)).collect();
    let state = app.state::<Limits>();
    let boards = state.boards.lock().unwrap();
    boards.iter().filter(|(source, _)| wanted.contains(source)).map(|(_, board)| board.wait(watched)).min()
}

fn refresh(app: &AppHandle) -> Vec<Source> {
    let added = accounts::added(app);
    let state = app.state::<Limits>();
    let mut boards = state.boards.lock().unwrap();
    let changed = gather(&mut boards, &added);
    let sources = boards.iter().map(|(source, _)| *source).collect();
    drop(boards);
    if changed {
        tell(app);
    }
    sources
}

fn is_about(about: &Option<String>, source: Source) -> bool {
    about.as_ref().is_none_or(|id| *id == source.id())
}

/// Otwarte okienko pokazuje jedno konto albo wszystkie, pasek tylko wybrane.
fn is_wanted(app: &AppHandle, source: Source) -> bool {
    (popup_open(app) && is_about(&app.state::<Limits>().about.lock().unwrap(), source)) || app.state::<Store>().peek(|config| config.replace_taskbar && config.parts.limits && config.limits.has(source))
}

fn is_watched(app: &AppHandle) -> bool {
    popup_open(app) || !app.state::<Taskbar>().shown.lock().unwrap().is_empty()
}

fn popup_open(app: &AppHandle) -> bool {
    *app.state::<Dock>().popup.lock().unwrap() == Some(Popup::Limits)
}

fn clock() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

/// Pyta po kolei źródła, które wskaże `due`.
fn check(app: &AppHandle, due: impl Fn(Source, &Board) -> bool) {
    let sources = refresh(app);
    let state = app.state::<Limits>();
    let find = |source: Source| state.boards.lock().unwrap().iter().any(|(one, board)| *one == source && due(source, board));
    let list: Vec<_> = sources.into_iter().filter(|source| find(*source)).collect();
    if list.is_empty() {
        return;
    }
    for (source, board) in state.boards.lock().unwrap().iter_mut() {
        board.busy = list.contains(source);
    }
    tell(app);
    let offline = is_offline();
    for source in list {
        // Bez sieci programy odpowiedziałyby starymi liczbami i nie powiedziałyby, że są stare.
        let found = if offline { Trouble::Offline.into() } else { read(app, source) };
        if let Some((_, board)) = state.boards.lock().unwrap().iter_mut().find(|(one, _)| *one == source) {
            let now = clock();
            board.take(found, now);
            board.tried = Some((Instant::now(), now));
        }
        tell(app);
    }
}

fn read(app: &AppHandle, source: Source) -> Answer {
    // Pusty folder, żeby programy nie czytały niczego obok naszego.
    let Ok(dir) = app.path().app_local_data_dir().map(|data| data.join("limity")) else { return Trouble::Silent.into() };
    match source {
        Source::Claude => usage::read(None, None, &dir, usage::LIMIT),
        Source::Added(maker, number) => {
            let limits = app.state::<Limits>();
            let _working = limits.working.lock().unwrap();
            // Konto mogło zniknąć, gdy pytaliśmy o poprzednie.
            let home = accounts::homes(app, maker).ok().filter(|homes| homes.numbers().contains(&number)).map(|homes| homes.dir(number));
            match (home, maker) {
                (Some(home), Maker::Claude) => usage::read(None, Some(&home), &dir, usage::LIMIT),
                (Some(home), Maker::Codex) => from_codex(Some(&home), &dir),
                (None, _) => Trouble::SignedOut.into(),
            }
        }
        Source::Codex => from_codex(None, &dir),
        Source::Gemini => gemini::read(None, &dir, usage::LIMIT),
    }
}

fn from_codex(home: Option<&Path>, dir: &Path) -> Answer {
    let (found, who) = codex::limits::limits(None, home, dir, usage::LIMIT);
    let usage = found.map(sorted).map_err(|lack| match lack {
        Lack::Missing => Trouble::Missing,
        Lack::SignedOut => Trouble::SignedOut,
        Lack::Key => Trouble::NoLimits,
        Lack::Offline => Trouble::Offline,
        Lack::Silent => Trouble::Silent,
        Lack::Unclear => Trouble::Unclear,
    });
    Answer { usage, who }
}

/// Codex podaje okna z czasem trwania zamiast nazwy. Do doby to okno krótkie, a dłuższe to tydzień albo miesiąc.
fn sorted(from: codex::limits::Limits) -> Usage {
    const DAY: u64 = 24 * 60;
    let window = |one: codex::limits::Window| Window { used: Some(one.used), resets: one.resets };
    let mut usage = Usage { plan: from.plan, session: None, week: None, models: Vec::new(), hours: 5, days: 7, warning: 75.0, critical: 90.0 };
    for one in from.windows {
        match one.minutes {
            Some(minutes) if minutes > DAY => (usage.days, usage.week) = (minutes.div_ceil(DAY), Some(window(one))),
            Some(minutes) => (usage.hours, usage.session) = (minutes.div_ceil(60).max(1), Some(window(one))),
            None if usage.session.is_none() => usage.session = Some(window(one)),
            None => usage.week = Some(window(one)),
        }
    }
    usage.models = from.others.into_iter().map(|(name, one)| Scoped { name, window: window(one) }).collect();
    usage
}

/// Tylko gdy Windows mówi to wprost. Przy każdej wątpliwości lepiej zapytać.
fn is_offline() -> bool {
    match NetworkInformation::GetInternetConnectionProfile() {
        Ok(profile) => profile.GetNetworkConnectivityLevel().is_ok_and(|level| level == NetworkConnectivityLevel::None),
        Err(reason) => reason.code().is_ok(), // pusta odpowiedź: żadnego połączenia
    }
}

fn view(app: &AppHandle) -> View {
    let options = app.state::<Store>().peek(|config| config.limits.clone());
    let sources = app.state::<Limits>().boards.lock().unwrap().iter().map(|(source, board)| board.view(*source, &options)).collect();
    let about = app.state::<Limits>().about.lock().unwrap().clone();
    View { sources, options, about }
}

pub fn tell(app: &AppHandle) {
    let _ = app.emit("limits", view(app));
}

fn wake(app: &AppHandle, ask: Ask) {
    if let Some(limits) = app.try_state::<Limits>() {
        let _ = limits.wake.send(ask);
    }
}

/// O kim ma być okienko. `true`: teraz o kimś innym niż przed chwilą.
pub fn aim(app: &AppHandle, about: Option<String>) -> bool {
    let state = app.state::<Limits>();
    let mut now = state.about.lock().unwrap();
    let changed = *now != about;
    *now = about;
    changed
}

/// Pasek się pokazał albo schował, widget włączono lub wyłączono, ubyło konta.
pub fn look(app: &AppHandle) {
    wake(app, Ask::Look);
}

/// Czeka, aż żaden program nie działa na dodanym koncie. Wołać dopiero wtedy, gdy `accounts::added` już tego konta nie podaje.
pub fn let_go(app: &AppHandle) {
    if let Some(limits) = app.try_state::<Limits>() {
        drop(limits.working.lock().unwrap());
    }
}

/// Konto dodane w limitach od razu jest na pasku. Pytamy o nie także przy wyłączonym widgecie, bo ktoś czeka, aż zobaczy jego nazwę.
pub fn welcome(app: &AppHandle, maker: Maker, number: u32) {
    let id = maker.id(number);
    refresh(app);
    let _ = change(app, |options| {
        options.show.insert(id.clone(), true);
    });
    wake(app, Ask::Now(false, Some(id)));
}

/// Zapomina konto, którego `accounts::added` już nie podaje, razem z jego wyborem, bo ten numer dostanie następne.
pub fn forget(app: &AppHandle, maker: Maker, number: u32) {
    let id = maker.id(number);
    let store = app.state::<Store>();
    if store.peek(|config| config.limits.show.contains_key(&id)) {
        let _ = store.update(|config| {
            config.limits.show.remove(&id);
        });
    }
    // Sprzątanie przy starcie bywa szybsze niż limity.
    if app.try_state::<Limits>().is_some() {
        refresh(app);
    }
}

/// Ktoś się właśnie zalogował, więc wcześniejsze kłopoty nic już nie znaczą.
pub fn recheck(app: &AppHandle) {
    if let Some(limits) = app.try_state::<Limits>() {
        for (_, board) in limits.boards.lock().unwrap().iter_mut().filter(|(_, board)| board.trouble.is_some()) {
            (board.tried, board.failures) = (None, 0);
        }
    }
    look(app);
}

pub fn limits_state(app: AppHandle) -> View {
    refresh(&app);
    view(&app)
}

/// Okienko się otworzyło albo (`now`) ktoś kliknął „Odśwież”.
pub fn limits_check(app: AppHandle, now: bool) {
    let about = app.state::<Limits>().about.lock().unwrap().clone();
    wake(&app, Ask::Now(now, about));
}

/// Pokazuje albo chowa jedno konto na pasku.
pub fn limits_show(app: AppHandle, id: String, on: bool) -> Reply<()> {
    if !refresh(&app).iter().any(|source| source.id() == id) {
        return Err(words::pick("Nie ma takiego konta.", "There is no such account.").into());
    }
    change(&app, |options| {
        options.show.insert(id, on);
    })
}

/// Co widać na pasku. Kto wybiera wygląd, chce go zobaczyć, więc szerokość ustawiona wcześniej w stylu już go nie przycina.
pub async fn limits_option(app: AppHandle, change: Detail) -> Reply<()> {
    let work = move || {
        self::change(&app, |options| options.set(change))?;
        if change.widens() { look::free_limits(&app) } else { Ok(()) }
    };
    spawn_blocking(work).await.map_err(|e| e.to_string())?
}

fn change(app: &AppHandle, change: impl FnOnce(&mut Options)) -> Reply<()> {
    app.state::<Store>().update(|config| change(&mut config.limits))?;
    tell(app);
    look(app);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_understands_every_word_about_limits() {
        for (kind, trouble) in [("claude", Trouble::Missing), ("codex", Trouble::SignedOut), ("gemini", Trouble::NoLimits), ("claude", Trouble::Offline), ("claude", Trouble::Silent), ("codex", Trouble::Unclear)] {
            for (detail, windows, size) in [(Shape::Rings, Windows::Both, Size::Small), (Shape::Numbers, Windows::Session, Size::Normal), (Shape::Full, Windows::Week, Size::Large)] {
                let seen = Seen { id: "a".into(), kind, on: true, chosen: true, who: None, usage: Some(usage(9)), trouble: Some(trouble), seen: Some(3), busy: false };
                let heard = crate::bars::to::<face::limits::Data>(&View { sources: vec![seen], options: Options { detail, windows, size, ..Options::default() }, about: Some("a".into()) }).unwrap();
                let one = &heard.sources[0];
                assert!(one.usage.as_ref().unwrap().session.unwrap().resets == Some(9) && one.trouble.is_some() && heard.about.as_deref() == Some("a"));
                assert_eq!(serde_json::to_value(detail).unwrap(), format!("{:?}", heard.options.detail).to_lowercase());
            }
        }
    }

    const MINUTE: Duration = Duration::from_secs(60);

    fn answer(resets: u64) -> Answer {
        Answer { usage: Ok(usage(resets)), who: Some("ania@example.com".into()) }
    }

    fn usage(resets: u64) -> Usage {
        Usage { plan: Some("Pro".into()), hours: 5, days: 7, session: Some(Window { used: Some(4.0), resets: Some(resets) }), week: None, models: vec![], warning: 75.0, critical: 90.0 }
    }

    #[test]
    fn asks_rarely_when_nobody_looks_and_right_after_a_reset() {
        assert_eq!((pause(true, 0, None), pause(false, 0, None)), (EVERY, RARELY));
        assert_eq!(pause(true, 0, Some(MINUTE)), MINUTE + AFTER_RESET);
        assert_eq!(pause(false, 0, Some(20 * MINUTE)), 20 * MINUTE + AFTER_RESET);
        assert_eq!(pause(true, 0, Some(100 * MINUTE)), EVERY);
    }

    #[test]
    fn after_a_failure_waits_longer_each_time() {
        let waits: Vec<_> = (1..=8).map(|failures| pause(true, failures, Some(MINUTE)).as_secs() / 60).collect();
        assert_eq!(waits, [1, 2, 4, 8, 16, 32, 60, 60]);
        assert_eq!((pause(false, 1, None), pause(false, 9, None), pause(false, u32::MAX, None)), (RARELY, LONGEST, LONGEST));
    }

    #[test]
    fn the_first_question_goes_at_once_and_an_old_reset_does_not_repeat_it() {
        let mut board = Board::default();
        assert_eq!(board.wait(true), Duration::ZERO);
        board.take(answer(1000), 940);
        board.tried = Some((Instant::now(), 940));
        assert!(board.wait(true) <= MINUTE + AFTER_RESET && board.wait(true) > MINUTE);
        // Limit już się odnowił, a odpowiedź nadal podaje stary termin.
        board.tried = Some((Instant::now(), 1010));
        assert!(board.wait(true) > 4 * MINUTE);
    }

    #[test]
    fn old_numbers_stay_only_while_they_can_be_true() {
        let mut board = Board::default();
        board.take(answer(1000), 900);
        board.take(Trouble::Offline.into(), 950);
        assert!(board.usage.is_some() && board.who.is_some() && board.seen == Some(900) && board.trouble == Some(Trouble::Offline) && board.failures == 1);
        board.take(Trouble::SignedOut.into(), 960);
        assert!(board.usage.is_none() && board.who.is_none() && board.seen.is_none() && board.failures == 2);
        board.take(answer(2000), 970);
        assert!(board.trouble.is_none() && board.failures == 0 && board.seen == Some(970));
        board.who = Some("ania@example.com".into());
        board.take(Answer { who: None, ..answer(2000) }, 980);
        assert_eq!(board.who, None, "liczby bez adresu mogą być z innego konta");
    }

    #[test]
    fn a_click_does_not_start_it_twice_in_a_row_and_the_internet_is_not_awaited_for_an_hour() {
        let mut board = Board::default();
        assert!(board.is_due(true) && board.is_due(false));
        board.take(answer(9000), 900);
        board.tried = Some((Instant::now(), 900));
        assert!(!board.is_due(true) && !board.is_due(false));
        board.take(Trouble::Offline.into(), 950);
        assert!(board.is_due(true) && !board.is_due(false));
        board.failures = 9;
        assert!(board.wait(true) <= EVERY && board.wait(false) <= RARELY);
        board.trouble = Some(Trouble::Missing);
        assert!(board.wait(true) > EVERY);
    }

    /// Te słowa czyta `face::limits`.
    #[test]
    fn the_page_gets_plain_names() {
        let board = Board { usage: Some(usage(1000)), trouble: Some(Trouble::SignedOut), ..Board::default() };
        let view = serde_json::to_value(board.view(Source::Added(Maker::Claude, 2), &Options::default())).unwrap();
        assert_eq!((&view["id"], &view["kind"], &view["on"], &view["chosen"]), (&"claude-2".into(), &"claude".into(), &false.into(), &false.into()));
        assert_eq!(view["trouble"], "signedOut");
        assert_eq!(view["usage"]["session"], serde_json::json!({ "used": 4.0, "resets": 1000 }));
    }

    #[test]
    fn an_account_that_stays_keeps_its_numbers() {
        let ids = |boards: &[(Source, Board)]| boards.iter().map(|(source, _)| source.id()).collect::<Vec<_>>().join(" ");
        let mut boards = Vec::new();
        assert!(gather(&mut boards, &[(Maker::Claude, 1), (Maker::Claude, 3), (Maker::Codex, 1), (Maker::Codex, 2)]));
        assert_eq!(ids(&boards), "claude claude-1 claude-3 codex codex-1 codex-2 gemini");
        for at in [2, 3, 5] {
            boards[at].1.take(answer(1000), 900);
        }
        let left = [(Maker::Claude, 3), (Maker::Codex, 2)];
        assert!(gather(&mut boards, &left));
        assert!(!gather(&mut boards, &left));
        assert_eq!(ids(&boards), "claude claude-3 codex codex-2 gemini");
        assert_eq!(boards.iter().map(|(_, board)| board.usage.is_some()).collect::<Vec<_>>(), [false, true, true, true, false]);
    }

    #[test]
    fn a_person_decides_what_is_on_the_bar_and_a_broken_setting_is_forgotten() {
        let mut options = Options::default();
        let (claude, codex) = (|number| Source::Added(Maker::Claude, number), |number| Source::Added(Maker::Codex, number));
        assert_eq!([Source::Claude, claude(1), Source::Codex, codex(1), Source::Gemini].map(|source| options.has(source)), [true, false, true, false, true]);
        options.show.extend([("claude".into(), false), ("claude-1".into(), true)]);
        assert!(!options.has(Source::Claude) && options.has(claude(1)) && !options.has(claude(2)) && !options.has(codex(1)));
        assert!(options.apart);
        for change in [Detail::Brand(true), Detail::Apart(false), Detail::Detail(Shape::Rings), Detail::Windows(Windows::Week), Detail::Size(Size::Large)] {
            options.set(change);
        }
        assert!(options.brand && !options.apart && options.detail == Shape::Rings && options.windows == Windows::Week && options.size == Size::Large);
        let back = |text: &str| options_from_file(&mut serde_json::Deserializer::from_str(text)).unwrap();
        assert_eq!(back(&serde_json::to_string(&options).unwrap()), options);
        assert_eq!((back("7"), back("{}"), back(r#"{ "show": 5 }"#)), (Options::default(), Options::default(), Options::default()));
        let one = back(r#"{ "detail": "hologram", "size": "large", "reset": "tak", "name": true }"#);
        assert!(one.detail == Shape::Full && one.size == Size::Large && !one.reset && one.name, "zepsute pole nie zabiera sąsiadów");
        assert!(back(r#"{ "percent": false }"#).detail == Shape::Rings && back(r#"{ "percent": false, "detail": "numbers" }"#).detail == Shape::Numbers, "wybór ze starszej wersji zostaje");
    }

    /// Tak wysyła to Centrum.
    #[test]
    fn a_change_comes_as_a_name_and_a_value() {
        let read = |text: &str| serde_json::from_str::<Detail>(text);
        assert!(matches!(read(r#"{ "option": "detail", "value": "rings" }"#), Ok(Detail::Detail(Shape::Rings))));
        assert!(matches!(read(r#"{ "option": "reset", "value": true }"#), Ok(Detail::Reset(true))));
        assert!(read(r#"{ "option": "detail", "value": true }"#).is_err() && read(r#"{ "option": "percent", "value": true }"#).is_err());
    }

    #[test]
    fn windows_of_codex_are_told_apart_by_how_long_they_last() {
        let window = |used, minutes| codex::limits::Window { used, minutes, resets: Some(1000) };
        let from = |windows| sorted(codex::limits::Limits { plan: Some("Plus".into()), windows, others: vec![("Mini".into(), window(3.0, None))] });
        let used = |usage: &Usage| (usage.session.as_ref().and_then(|w| w.used), usage.week.as_ref().and_then(|w| w.used), usage.hours, usage.days);
        assert_eq!(used(&from(vec![window(2.0, Some(10_080)), window(1.0, Some(300))])), (Some(1.0), Some(2.0), 5, 7));
        assert_eq!(used(&from(vec![window(1.0, None), window(2.0, None)])), (Some(1.0), Some(2.0), 5, 7));
        let monthly = from(vec![window(9.0, Some(43_200))]);
        assert_eq!((used(&monthly), monthly.models.len()), ((None, Some(9.0), 5, 30), 1));
    }
}
