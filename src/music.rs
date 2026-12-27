//! Muzyka: co gra (widget na pasku i okienko) oraz YouTube Music w programie Aeri, w przeglądarce człowieka
//! albo we własnym oknie. Google nie wpuszcza do kont w oknach wbudowanych w inne programy, więc z kontem
//! działają tylko dwa pierwsze.
//!
//! Okno odtwarzacza pokazuje obcą stronę, więc nie dostaje od nas niczego: żadnych poleceń, zdarzeń
//! ani naszych plików. Sterujemy nim z zewnątrz, przez Windows, tak jak każdym innym odtwarzaczem.

pub mod loudness;
pub mod modes;
mod remote;
mod search;
pub mod wish;

use crate::{
    aeri,
    browsers::{self, Browser, Window},
    config::Store,
    shell, taskbar, win, Reply,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use controls::media::{Action, Can, Media, Repeat, Session};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{
    borrow::Cow,
    sync::{
        atomic::{AtomicIsize, Ordering::SeqCst},
        mpsc::{channel, sync_channel, Receiver, Sender},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use webview2_com::{
    LaunchingExternalUriSchemeEventHandler,
    Microsoft::Web::WebView2::Win32::{ICoreWebView2, ICoreWebView2_18},
};
use webview2_core::Interface;
pub use search::play as play_song;
use tauri::{
    async_runtime::spawn_blocking,
    http::StatusCode,
    ipc::Invoke,
    webview::{Color, NewWindowResponse, PageLoadEvent, PermissionKind, PermissionResponse},
    AppHandle, Emitter, Manager, Runtime, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};
use windows::Win32::Foundation::HWND;

/// Etykieta okna odtwarzacza. Celowo nie ma jej w capabilities/default.json.
pub const PLAYER: &str = "player";
/// Tak odtwarzacz nazywa się na pasku i na półce.
pub const TARGET: &str = "polka:muzyka"; // bez tłumaczenia
const NAME: &str = "YouTube Music";
const HOME: &str = "https://music.youtube.com/";
const HOST: &str = "music.youtube.com";
/// Pod tą nazwą Windows zna każdy program z wbudowaną przeglądarką, także nas.
const WEBVIEW: &str = "msedgewebview2.exe";
/// Aplikacja YouTube Music, którą można mieć osobno.
const YOUTUBE: &str = "com.github.th-ch.youtube-music";
const ICON: &[u8] = include_bytes!("../icons/muzyka.png"); // bez tłumaczenia

/// Tyle czekamy na stronę, a potem między kolejnymi próbami puszczenia.
const LOAD: Duration = Duration::from_secs(25);
const TRIES: [Duration; 3] = [Duration::from_millis(3500), Duration::from_secs(3), Duration::from_secs(4)];
/// Po takim czasie schowane i ciche okno znika, żeby nie zajmowało pamięci.
const IDLE: Duration = Duration::from_secs(30 * 60);
/// Strona nie może zasypać człowieka kartami przeglądarki.
const CALM: Duration = Duration::from_millis(700);
fn not_opened() -> &'static str {
    words::pick("Nie udało się otworzyć YouTube Music. Spróbuj jeszcze raz.", "YouTube Music could not be opened. Try again.")
}

/// Naciska odtwarzanie na pasku strony, o ile właśnie stoi. Mówi, czy jest co odtwarzać.
const PRESS: &str = r#"(() => {
  const video = document.querySelector("video");
  if (video?.currentSrc && video.paused) document.querySelector("ytmusic-player-bar #play-pause-button")?.click();
  return Boolean(video?.currentSrc);
})()"#;
const PLAYING_TITLE: &str = "navigator.mediaSession?.metadata?.title || document.title";

/// Okno odtwarzacza (HWND) albo zero.
static WINDOW: AtomicIsize = AtomicIsize::new(0);

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    /// Pokazuj też muzykę z przeglądarek i innych programów.
    pub others: bool,
    /// Ostatnio grany utwór we własnym odtwarzaczu; od niego zaczyna „Puść muzykę”.
    pub last: Option<String>,
    /// Gdzie otwierać YouTube Music: `aeri`, numer przeglądarki albo `own`. Puste oznacza Aeri, a gdy go nie ma,
    /// przeglądarkę domyślną.
    pub place: Option<String>,
}

const OWN: &str = "own";
/// Tyle przeglądarka ma na pokazanie okna.
const BROWSER: Duration = Duration::from_secs(10);
/// A tyle na jego zamknięcie.
const CLOSING: Duration = Duration::from_secs(2);
/// Tyle Aeri ma na zgłoszenie utworu: po starcie i gdy już działa.
/// Tyle ma odtwarzacz na pokazanie skutku polecenia.
const EFFECT: Duration = Duration::from_millis(1800);
const STARTING: Duration = Duration::from_secs(15);
const RUNNING: Duration = Duration::from_secs(3);
/// Zaraz po starcie potrafi jeszcze nie słuchać, więc naciskamy odtwarzanie kilka razy.
const PRESSES: usize = 3;

/// Gdzie otwierać YouTube Music.
#[derive(Clone, Copy)]
enum Spot {
    Aeri,
    Browser(&'static Browser),
    Own,
}

impl Spot {
    fn id(self) -> &'static str {
        match self {
            Spot::Aeri => aeri::ID,
            Spot::Browser(browser) => browser.id,
            Spot::Own => OWN,
        }
    }

    /// Wybór człowieka, a bez niego (albo gdy wybrany program zniknął) Aeri i dopiero potem przeglądarka.
    fn of(place: Option<&str>, aeri: bool) -> Self {
        let usual = || match aeri {
            true => Spot::Aeri,
            false => browsers::usual().map_or(Spot::Own, Spot::Browser),
        };
        match place {
            Some(OWN) => Spot::Own,
            Some(aeri::ID) | None => usual(),
            Some(id) => browsers::find(id).map_or_else(usual, Spot::Browser),
        }
    }
}

pub struct Music {
    media: Media,
    shared: Arc<Shared>,
}

struct Shared {
    app: AppHandle,
    board: Mutex<Board>,
    /// Kto czeka, aż odtwarzacz zacznie grać.
    waiting: Mutex<Option<Sender<Sign>>>,
    /// Okno odtwarzacza powstaje tylko raz naraz.
    turn: Mutex<()>,
    /// Co i kiedy ostatnio usłyszały strony.
    told: Mutex<Option<(Instant, View)>>,
    loud: Mutex<Option<loudness::Loudness>>,
    told_modes: Mutex<modes::View>,
    remote: Arc<remote::Remote>,
}

#[derive(Default)]
struct Board {
    sessions: Vec<Session>,
    /// Która z sesji to nasz odtwarzacz: własne okno albo okno przeglądarki.
    own: Option<String>,
    /// Utwór, o którym już wiemy, że gra w oknie przeglądarki z YouTube Music.
    sure: Option<String>,
    /// Odtwarzacz, w którym asystent puścił utwór na prośbę człowieka. „Zatrzymaj” dotyczy potem także jego,
    /// choćby pasek pomijał przeglądarki.
    asked: Option<String>,
    starting: bool,
    /// Od kiedy schowany odtwarzacz milczy.
    idle: Option<Instant>,
    /// Czy ktoś już pilnuje tej ciszy; jeden wątek wystarczy.
    watched: bool,
    /// Ile razy jeszcze sprawdzimy, co gra w przeglądarce.
    looks: usize,
}

/// Tytuł okna przeglądarki zmienia się chwilę po utworze, a o tym Windows już nie powie.
/// Tyle czekamy przed kolejnymi próbami; potem to nie nasza muzyka.
const LOOKS: [Duration; 3] = [Duration::from_millis(600), Duration::from_millis(1200), Duration::from_millis(2200)];

/// Gdzie gra nasza muzyka.
#[derive(PartialEq, Debug)]
enum Seat {
    Player,
    Aeri,
    Browser { app: String, song: String },
}

impl Board {
    fn ours(&self) -> Option<&Session> {
        self.sessions.iter().find(|session| Some(&session.id) == self.own.as_ref())
    }

    /// To, czego dotyczą polecenia asystenta.
    fn heard(&self, others: bool) -> Option<&Session> {
        let asked = self.sessions.iter().find(|session| Some(&session.id) == self.asked.as_ref());
        let shown = pick(&self.sessions, self.own.as_deref(), others);
        shown.into_iter().chain(asked).max_by_key(|session| (session.playing, session.changed))
    }

    /// Miejsce tej sesji; puste, gdy to nie nasza muzyka.
    fn seat(&self, session: &Session) -> Option<Seat> {
        match source(session, self.own.as_deref()) {
            Source::Aeri => Some(Seat::Aeri),
            Source::Own if is_view(session) => Some(Seat::Player),
            Source::Own => Some(Seat::Browser { app: session.app.clone(), song: session.title.clone() }),
            _ => None,
        }
    }

    /// Sesja własnego okna.
    fn player(&self) -> Option<&Session> {
        self.ours().filter(|session| is_view(session))
    }

    /// Ustala, czy przeglądarka gra naszą muzykę. Mówi, czy trzeba to sprawdzić jeszcze raz.
    fn settle(&mut self, windows: &[Window], last: bool) -> bool {
        match whose(&self.sessions, windows, self.own.as_deref(), self.sure.as_deref()) {
            Whose::Ours(id, song) => {
                (self.own, self.sure) = (Some(id), Some(song));
                false
            }
            Whose::Maybe if !last => true,
            Whose::Unknown if !last => {
                self.own = None;
                true
            }
            Whose::Maybe | Whose::Unknown => {
                self.own = None;
                false
            }
            Whose::Nobody => {
                (self.own, self.sure) = (None, None);
                false
            }
        }
    }

    /// Kolejna próba. Mówi, czy ostatnia.
    fn look(&mut self, windows: &[Window]) -> bool {
        self.looks = self.looks.saturating_sub(1);
        if self.player().is_some() || !self.settle(windows, self.looks == 0) {
            self.looks = 0;
        }
        self.looks == 0
    }
}

#[derive(PartialEq, Debug)]
enum Whose {
    /// Nasza sesja i utwór, który gra.
    Ours(String, String),
    /// Dotąd była nasza, ale tytuł okna mówi co innego: następny utwór albo film z innej karty.
    Maybe,
    Unknown,
    Nobody,
}

enum Sign {
    Loaded(Url),
    Playing,
    Gone,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
enum Source {
    Own,
    Aeri,
    Youtube,
    Spotify,
    Other,
}

/// To, co rysują paski i okienko.
#[derive(Clone, PartialEq, Serialize)]
pub struct View {
    track: Option<Track>,
    /// Czy własny odtwarzacz jest uruchomiony, choćby schowany.
    player: bool,
    starting: bool,
    others: bool,
    place: &'static str,
    places: Vec<Place>,
}

#[derive(Clone, PartialEq, Serialize)]
struct Place {
    id: &'static str,
    name: &'static str,
}

#[derive(Clone, PartialEq, Serialize)]
struct Track {
    id: String,
    source: Source,
    title: String,
    artist: String,
    album: String,
    cover: Option<String>,
    playing: bool,
    position: u64,
    duration: u64,
    rate: f64,
    can: Can,
}

/// Przeglądarka co chwilę podaje, gdzie jest utwór. Strony same liczą upływ czasu, więc dopóki się zgadza,
/// nie ma o czym mówić.
const DRIFT: u64 = 1200;

impl View {
    fn follows(&self, before: &View, passed: Duration) -> bool {
        let mut expected = before.clone();
        if let (Some(old), Some(new)) = (&mut expected.track, &self.track) {
            let moved = if old.playing { (passed.as_millis() as f64 * old.rate) as u64 } else { 0 };
            if (old.position + moved).abs_diff(new.position) > DRIFT {
                return false;
            }
            old.position = new.position;
        }
        expected == *self
    }
}

impl Track {
    fn of(session: &Session, own: Option<&str>) -> Self {
        Track {
            id: session.id.clone(),
            source: source(session, own),
            title: if session.title.is_empty() { words::pick("Bez tytułu", "Untitled").into() } else { session.title.clone() },
            artist: session.artist.clone(),
            album: session.album.clone(),
            cover: session.cover.as_ref().map(|cover| cover.id.clone()),
            playing: session.playing,
            position: session.position(),
            duration: session.duration,
            rate: session.rate,
            can: session.can,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Press {
    Play,
    Pause,
    Next,
    Previous,
    Seek,
    Shuffle,
    Repeat,
}

pub fn start(app: &AppHandle) {
    let shared = Arc::new(Shared {
        app: app.clone(),
        board: Mutex::default(),
        waiting: Mutex::default(),
        turn: Mutex::default(),
        told: Mutex::default(),
        loud: Mutex::default(),
        told_modes: Mutex::default(),
        remote: Arc::new(remote::Remote::new(remote::PORT, aeri::is_program)),
    });
    modes::start(&shared);
    let media = Media::start({
        let shared = shared.clone();
        move |sessions| shared.changed(sessions)
    });
    app.manage(Music { media, shared });
}

/* ---- co gra ---- */

fn source(session: &Session, own: Option<&str>) -> Source {
    let app = session.app.to_lowercase();
    match app.as_str() {
        _ if own == Some(&session.id) => Source::Own,
        _ if aeri::is_session(&app) => Source::Aeri,
        YOUTUBE => Source::Youtube,
        "spotify.exe" => Source::Spotify,
        _ if app.starts_with("spotifyab.spotifymusic_") => Source::Spotify,
        _ => Source::Other,
    }
}

/// Najpierw to, co gra teraz, potem to, co zmieniło się ostatnio.
fn pick<'a>(sessions: &'a [Session], own: Option<&str>, others: bool) -> Option<&'a Session> {
    let allowed = sessions.iter().filter(|session| others || source(session, own) != Source::Other);
    allowed.max_by_key(|session| (session.playing, session.changed))
}

/// Która sesja wbudowanej przeglądarki jest nasza. Rozstrzyga tytuł, bo pod tą samą nazwą grają też
/// inne programy, a pauza na widgecie nie może zatrzymać cudzego filmu.
fn find_own(sessions: &[Session], before: Option<&str>, title: impl FnOnce() -> Option<String>) -> Option<String> {
    let views: Vec<&Session> = sessions.iter().filter(|session| session.app.eq_ignore_ascii_case(WEBVIEW)).collect();
    if views.is_empty() {
        return None;
    }
    let title = title().unwrap_or_default();
    let same = views.iter().find(|session| !title.is_empty() && session.title == title.trim());
    let same = same.or_else(|| views.iter().find(|session| Some(session.id.as_str()) == before));
    same.map(|session| session.id.clone())
}

fn is_view(session: &Session) -> bool {
    session.app.eq_ignore_ascii_case(WEBVIEW)
}

/// Czyja jest sesja przeglądarki. Ma ona jedną na wszystkie karty, więc rozstrzyga tytuł okna z YouTube
/// Music. `sure` to utwór już raz rozpoznany: na pauzie strona potrafi zdjąć go z tytułu.
fn whose(sessions: &[Session], windows: &[Window], before: Option<&str>, sure: Option<&str>) -> Whose {
    let near = |session: &&Session| windows.iter().any(|window| window.belongs(&session.app));
    let shown = |session: &&Session| windows.iter().any(|window| window.plays(&session.app, &session.title));
    let list: Vec<&Session> = sessions.iter().filter(near).collect();
    let same = list.iter().copied().find(shown);
    match same.or_else(|| list.iter().copied().find(|session| Some(session.title.as_str()) == sure)) {
        Some(session) => Whose::Ours(session.id.clone(), session.title.clone()),
        None if list.iter().any(|session| Some(session.id.as_str()) == before) => Whose::Maybe,
        None if list.is_empty() => Whose::Nobody,
        None => Whose::Unknown,
    }
}

impl Shared {
    fn others(&self) -> bool {
        self.app.state::<Store>().get().music.others
    }

    fn spot(&self) -> Spot {
        Spot::of(self.app.state::<Store>().get().music.place.as_deref(), aeri::path().is_some())
    }

    fn view(&self) -> View {
        let others = self.others();
        let board = self.board.lock().unwrap();
        let own = board.own.as_deref();
        let track = pick(&board.sessions, own, others).map(|session| Track::of(session, own));
        let starting = board.starting;
        drop(board);
        let aeri = aeri::path().map(|_| Place { id: aeri::ID, name: aeri::NAME });
        let known = browsers::installed().iter().map(|browser| Place { id: browser.id, name: browser.name });
        View {
            track,
            player: player_exists() || aeri::window().is_some() || !browsers::windows().is_empty(),
            starting,
            others,
            place: choice(&self.app),
            places: aeri.into_iter().chain(known).chain([Place { id: OWN, name: words::pick("Osobne okno", "Separate window") }]).collect(),
        }
    }

    /// Utwór, którego dotyczą polecenia asystenta, i to, czy sam go puścił.
    fn heard(&self) -> Option<(Track, bool)> {
        let others = self.others();
        let board = self.board.lock().unwrap();
        let session = board.heard(others)?;
        Some((Track::of(session, board.own.as_deref()), Some(&session.id) == board.asked.as_ref()))
    }

    fn tell(self: &Arc<Self>) {
        self.say(self.view());
    }

    fn tell_news(self: &Arc<Self>) {
        let view = self.view();
        let known = self.told.lock().unwrap().as_ref().is_some_and(|(at, before)| view.follows(before, at.elapsed()));
        if !known {
            self.say(view);
        }
        self.tell_loudness(); // głośność mogła się otworzyć później niż sam utwór
        self.tell_modes();
    }

    fn say(self: &Arc<Self>, view: View) {
        *self.told.lock().unwrap() = Some((Instant::now(), view.clone()));
        let _ = self.app.emit("music", view);
        self.tell_loudness();
        self.tell_modes();
    }

    /// Windows zgłosił zmianę. Wołane z wątku odtwarzaczy.
    fn changed(self: &Arc<Self>, sessions: Vec<Session>) {
        let before = self.board.lock().unwrap().own.clone();
        let own = if player_exists() { find_own(&sessions, before.as_deref(), || self.playing_title()) } else { None };
        let windows = browsers::windows();
        let (playing, moved, look, fresh) = {
            let mut board = self.board.lock().unwrap();
            let song = |board: &Board| board.player().map(|session| (session.playing, session.title.clone()));
            let titles = |list: &[Session]| list.iter().map(|s| (s.id.clone(), s.title.clone())).collect::<Vec<_>>();
            let (old, fresh) = (song(&board), titles(&board.sessions) != titles(&sessions));
            board.sessions = sessions;
            if board.asked.as_ref().is_some_and(|asked| !board.sessions.iter().any(|session| session.id == *asked)) {
                board.asked = None;
            }
            let look = match own {
                Some(own) => {
                    board.own = Some(own);
                    false
                }
                None => board.settle(&windows, false),
            };
            let now = song(&board);
            let moved = now != old;
            (now.is_some_and(|(playing, _)| playing), moved, look, fresh)
        };
        if look {
            self.look_again(fresh);
        }
        self.tell_news();
        if playing {
            self.sign(Sign::Playing);
        }
        if moved {
            self.remember();
        }
        self.watch_idle(playing);
    }

    /// Kilka razy sprawdza jeszcze, co gra w przeglądarce. Nowy utwór dostaje komplet prób od nowa.
    fn look_again(self: &Arc<Self>, fresh: bool) {
        {
            let mut board = self.board.lock().unwrap();
            let running = board.looks > 0;
            if fresh || !running {
                board.looks = LOOKS.len();
            }
            if running {
                return;
            }
        }
        let shared = self.clone();
        thread::spawn(move || loop {
            let left = shared.board.lock().unwrap().looks;
            thread::sleep(LOOKS[LOOKS.len() - left.clamp(1, LOOKS.len())]);
            let windows = browsers::windows();
            let (done, changed) = {
                let mut board = shared.board.lock().unwrap();
                let before = board.own.clone();
                (board.look(&windows), board.own != before)
            };
            if changed {
                shared.tell();
            }
            if done {
                return;
            }
        });
    }

    fn sign(&self, sign: Sign) {
        if let Some(waiting) = self.waiting.lock().unwrap().as_ref() {
            let _ = waiting.send(sign);
        }
    }

    fn player(&self) -> Option<WebviewWindow> {
        self.app.get_webview_window(PLAYER)
    }

    /// Tytuł, który nasza strona podaje systemowi.
    fn playing_title(&self) -> Option<String> {
        let window = self.player()?;
        // Zajęta strona potrafi nie odpowiedzieć za pierwszym razem, a kolejna zmiana może przyjść nieprędko.
        ask(&window, PLAYING_TITLE).or_else(|| ask(&window, PLAYING_TITLE))
    }

    /// Zapisuje, od czego zacząć następnym razem.
    fn remember(&self) {
        let Some(url) = self.player().and_then(|window| window.url().ok()) else { return };
        let Some(last) = song(&url) else { return };
        let store = self.app.state::<Store>();
        if store.get().music.last.as_ref() != Some(&last) {
            let _ = store.update(|config| config.music.last = Some(last)).inspect_err(|e| eprintln!("muzyka: {e}"));
        }
    }

    /// Schowane okno, które długo nic nie gra, zwalniamy.
    fn watch_idle(self: &Arc<Self>, playing: bool) {
        let quiet = player_exists() && !playing && !is_shown();
        let mut board = self.board.lock().unwrap();
        if !quiet {
            board.idle = None;
        } else if board.idle.is_none() {
            board.idle = Some(Instant::now());
            if !std::mem::replace(&mut board.watched, true) {
                let shared = self.clone();
                thread::spawn(move || shared.quit_when_idle());
            }
        }
    }

    fn quit_when_idle(&self) {
        loop {
            let left = {
                let mut board = self.board.lock().unwrap();
                let left = board.idle.map(|since| IDLE.saturating_sub(since.elapsed()));
                board.watched = left.is_some_and(|left| !left.is_zero());
                left
            };
            match left {
                Some(Duration::ZERO) if !is_shown() => return self.quit(),
                None | Some(Duration::ZERO) => return,
                Some(left) => thread::sleep(left),
            }
        }
    }

    fn quit(&self) {
        if let Some(window) = self.player() {
            let _ = window.destroy();
        }
    }
}

/* ---- własny odtwarzacz ---- */

fn player_exists() -> bool {
    WINDOW.load(SeqCst) != 0
}

fn is_shown() -> bool {
    player_exists() && win::is_visible(HWND(WINDOW.load(SeqCst) as _))
}

/// Czy to okno odtwarzacza. Na pasku zachowuje się jak okno zwykłego programu.
pub fn is_player(hwnd: HWND) -> bool {
    !hwnd.is_invalid() && hwnd.0 as isize == WINDOW.load(SeqCst)
}

/// Jak odtwarzacz przedstawia się na pasku.
pub fn item() -> crate::config::Item {
    crate::config::Item { name: NAME.into(), target: TARGET.into() }
}

pub fn icon() -> Vec<u8> {
    ICON.to_vec()
}

/// Dokąd wolno przejść w oknie odtwarzacza.
#[derive(PartialEq, Debug)]
enum Door {
    Inside,
    /// W zwykłej przeglądarce.
    Outside,
    Shut,
}

fn door(url: &Url) -> Door {
    let host = url.host_str().unwrap_or_default();
    match url.scheme() {
        "https" if url.port().is_none() && (is_youtube(host) || is_sign_in(host)) => Door::Inside,
        "https" | "http" => Door::Outside,
        _ => Door::Shut,
    }
}

fn is_youtube(host: &str) -> bool {
    host == "youtube.com" || host.ends_with(".youtube.com")
}

/// Logowanie i zgody Google. Po drodze zagląda też na adres krajowy, np. accounts.google.pl.
fn is_sign_in(host: &str) -> bool {
    let country = |code: &str| code.len() == 2 && code.bytes().all(|b| b.is_ascii_lowercase());
    let google = |end: &str| {
        end == "com" || country(end) || end.strip_prefix("com.").or(end.strip_prefix("co.")).is_some_and(country)
    };
    let signs = ["accounts.google.", "consent.google."];
    signs.iter().any(|sign| host.strip_prefix(sign).is_some_and(google))
        || ["myaccount.google.com", "gds.google.com"].contains(&host)
}

/// Adres utworu bez żadnych dodatków; reszta strony nie jest warta zapamiętania.
fn song(url: &Url) -> Option<String> {
    if url.scheme() != "https" || url.host_str() != Some(HOST) || url.path() != "/watch" {
        return None;
    }
    let part = |name: &str| {
        let value = url.query_pairs().find(|(key, _)| key == name)?.1.into_owned();
        let plain = value.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        (plain && !value.is_empty()).then_some(value)
    };
    let list = part("list").map(|list| format!("&list={list}")).unwrap_or_default();
    Some(format!("{HOME}watch?v={}{list}", part("v")?))
}

/// Otwiera adres w przeglądarce systemowej, ale tylko gdy człowiek jest właśnie w oknie odtwarzacza.
/// Schowana strona albo reklama nie może wyskakiwać z kartami w trakcie pisania czy gry.
fn send_outside(url: &Url) {
    if !is_player(win::front()) {
        return;
    }
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap();
    if last.is_some_and(|last| last.elapsed() < CALM) {
        return;
    }
    *last = Some(Instant::now());
    let url = url.to_string();
    thread::spawn(move || {
        if let Err(e) = shell::launch(&url) {
            eprintln!("odnośnik z YouTube Music: {e:?}");
        }
    });
}

/// Adresy innych programów (`ms-settings:`, `spotify:`) także z ramek, których `door` nie widzi.
fn shut_programs_out(view: &ICoreWebView2) -> webview2_core::Result<()> {
    let shut = LaunchingExternalUriSchemeEventHandler::create(Box::new(|_, args| match args {
        Some(args) => unsafe { args.SetCancel(true) },
        None => Ok(()),
    }));
    unsafe { view.cast::<ICoreWebView2_18>()?.add_LaunchingExternalUriScheme(&shut, &mut 0) }
}

impl Shared {
    /// Okno z YouTube Music; drugie nie powstaje.
    fn build(self: &Arc<Self>, url: &str, visible: bool) -> tauri::Result<WebviewWindow> {
        let _turn = self.turn.lock().unwrap();
        if let Some(window) = self.player() {
            return Ok(window);
        }
        let app = &self.app;
        let data = app.path().app_local_data_dir()?.join("muzyka"); // bez tłumaczenia
        let address = WebviewUrl::External(url.parse().map_err(|_| tauri::Error::WindowNotFound)?);
        let mut builder = WebviewWindowBuilder::new(app, PLAYER, address)
            .title(NAME)
            .inner_size(1180.0, 760.0)
            .min_inner_size(420.0, 420.0)
            .center()
            .visible(visible)
            .focused(visible)
            .background_color(Color(3, 3, 3, 255))
            // Osobne dane to też osobna przeglądarka: logowanie zostaje, a nasze strony nic o nim nie wiedzą.
            .data_directory(data)
            .disable_drag_drop_handler()
            .on_navigation(|url| match door(url) {
                Door::Inside => true,
                Door::Outside => {
                    send_outside(url);
                    false
                }
                Door::Shut => false,
            })
            .on_new_window({
                let shared = self.clone();
                move |url, _| {
                    // Logowanie musi zostać tutaj, bo w innej przeglądarce niczego by nie dało.
                    if door(&url) == Door::Inside && url.host_str().is_some_and(is_sign_in) {
                        let _ = shared.player().map(|window| window.navigate(url));
                    } else if door(&url) != Door::Shut {
                        send_outside(&url);
                    }
                    NewWindowResponse::Deny
                }
            })
            .on_permission_request(|_, kind| match kind {
                PermissionKind::Autoplay => PermissionResponse::Allow,
                _ => PermissionResponse::Deny,
            })
            .on_download(|_, _| false)
            // Nasze strony i pliki nie są dla niej, nawet osadzone w ramce.
            .on_web_resource_request(|_, response| {
                *response.status_mut() = StatusCode::FORBIDDEN;
                *response.body_mut() = Cow::Borrowed(&[]);
            })
            .on_document_title_changed(|window, title| {
                let _ = window.set_title(if title.trim().is_empty() { NAME } else { title.trim() });
            })
            .on_page_load({
                let shared = self.clone();
                move |_, page| {
                    if page.event() == PageLoadEvent::Finished {
                        shared.sign(Sign::Loaded(page.url().clone()));
                    }
                }
            });
        if let Some(icon) = shell::window_icon(ICON) {
            builder = builder.icon(icon)?;
        }
        let window = builder.build()?;
        window.with_webview(|webview| {
            if let Err(e) = unsafe { webview.controller().CoreWebView2() }.and_then(|view| shut_programs_out(&view)) {
                eprintln!("YouTube Music: {e:?}");
            }
        })?;
        WINDOW.store(window.hwnd()?.0 as isize, SeqCst);
        let shared = self.clone();
        window.on_window_event(move |event| {
            if let WindowEvent::Destroyed = event {
                WINDOW.store(0, SeqCst);
                let shared = shared.clone();
                // Poza wątkiem głównym, bo reszta może właśnie na niego czekać.
                thread::spawn(move || {
                    let mut board = shared.board.lock().unwrap();
                    // Muzyka z przeglądarki gra dalej.
                    if board.player().is_some() {
                        board.own = None;
                    }
                    drop(board);
                    shared.sign(Sign::Gone);
                    shared.tell();
                });
            }
        });
        self.tell();
        Ok(window)
    }

    fn show(self: &Arc<Self>) -> Reply<()> {
        match self.spot() {
            Spot::Aeri => aeri::open(&|| false).map(|_| self.tell()),
            Spot::Browser(browser) => self.show_in(browser),
            Spot::Own => self.show_own(),
        }
    }

    fn show_in(self: &Arc<Self>, browser: &Browser) -> Reply<()> {
        if let Some(window) = browser.window() {
            win::activate(window);
            return Ok(());
        }
        if !browser.open(HOME) {
            return Err(not_opened().into());
        }
        let since = Instant::now();
        while since.elapsed() < BROWSER {
            thread::sleep(Duration::from_millis(150));
            if let Some(window) = browser.window() {
                win::activate(window);
                self.tell();
                break;
            }
        }
        Ok(())
    }

    /// Okno, w którym teraz gra; może być gdzie indziej, niż wybrano na następny raz.
    fn show_playing(self: &Arc<Self>, seat: Seat) -> Reply<()> {
        match seat {
            Seat::Player => self.show_own(),
            Seat::Aeri => aeri::open(&|| false).map(drop),
            Seat::Browser { app, song } => match browsers::holding(&browsers::windows(), &app, &song).first() {
                Some(window) => {
                    win::activate(window.hwnd);
                    Ok(())
                }
                None => self.show(),
            },
        }
    }

    /// Otwiera Aeri i naciska odtwarzanie. Gdy nie ma czego grać, zostaje samo okno.
    fn play_in_aeri(&self, media: &Media, stopped: &dyn Fn() -> bool) -> Reply<()> {
        let patience = if aeri::open(stopped)? { RUNNING } else { STARTING };
        let since = Instant::now();
        let mut presses = 0;
        while presses < PRESSES && since.elapsed() < patience && !stopped() {
            let found = {
                let board = self.board.lock().unwrap();
                let session = board.sessions.iter().find(|session| aeri::is_session(&session.app));
                session.map(|session| (session.id.clone(), session.playing, session.can.play))
            };
            match found {
                Some((_, true, _)) => break,
                Some((id, _, true)) => {
                    presses += 1;
                    let _ = media.order(&id, Action::Play);
                    thread::sleep(Duration::from_millis(1200));
                }
                _ => thread::sleep(Duration::from_millis(150)),
            }
        }
        Ok(())
    }

    /// Zamyka okno Aeri. Program może zostać w zasobniku i grać dalej, więc wtedy wstrzymujemy muzykę.
    fn end_aeri(&self, media: &Media) -> Reply<()> {
        aeri::close();
        let playing = {
            let board = self.board.lock().unwrap();
            let playing = board.sessions.iter().find(|session| aeri::is_session(&session.app) && session.playing);
            playing.map(|session| session.id.clone())
        };
        let Some(id) = playing else { return Ok(()) };
        // Kto właśnie kończy pracę, polecenia już nie przyjmie i to nie kłopot.
        media.order(&id, Action::Pause).or_else(|e| if aeri::is_running() { Err(e) } else { Ok(()) })
    }

    /// Zamyka to, co gra, a gdy nic nie gra, wszystkie okna z YouTube Music.
    fn end(self: &Arc<Self>, media: &Media) -> Reply<()> {
        let others = self.others();
        let seat = {
            let board = self.board.lock().unwrap();
            pick(&board.sessions, board.own.as_deref(), others).and_then(|session| board.seat(session))
        };
        let windows = browsers::windows();
        let playing = seat == Some(Seat::Aeri);
        let (player, aeri, closing) = ending(seat, &windows);
        let player = player && player_exists();
        // Z zasobnika też może grać.
        let aeri = aeri && (playing || aeri::window().is_some());
        if !player && !aeri && closing.is_empty() {
            return Err(words::pick("Nic już nie gra.", "Nothing is playing any more.").into());
        }
        if player {
            self.quit();
        }
        closing.iter().for_each(|window| taskbar::close(window.hwnd));
        // O zamknięciu cichego okna przeglądarki Windows nie powie, więc czekamy na nie sami.
        let since = Instant::now();
        let open = |window: &&Window| browsers::windows().iter().any(|other| other.hwnd == window.hwnd);
        while closing.iter().any(open) && since.elapsed() < CLOSING {
            thread::sleep(Duration::from_millis(100));
        }
        let done = if aeri { self.end_aeri(media) } else { Ok(()) };
        self.tell();
        done
    }

    fn show_own(self: &Arc<Self>) -> Reply<()> {
        let open = || -> tauri::Result<()> {
            let window = match self.player() {
                Some(window) => window,
                None => self.build(HOME, true)?,
            };
            wake(&window, true);
            window.show()?;
            win::activate(HWND(window.hwnd()?.0));
            window.set_focus()
        };
        self.board.lock().unwrap().idle = None;
        open().map_err(|e| {
            eprintln!("YouTube Music: {e}");
            not_opened().into()
        })
    }

    /// Puszcza muzykę bez pokazywania okna. Pokazuje je tylko wtedy, gdy strona czegoś chce od człowieka.
    fn play(self: &Arc<Self>, media: &Media, stopped: &dyn Fn() -> bool) -> Reply<()> {
        if std::mem::replace(&mut self.board.lock().unwrap().starting, true) {
            return Ok(());
        }
        self.tell();
        let (sender, signs) = channel();
        *self.waiting.lock().unwrap() = Some(sender);
        let done = self.start_player(&signs, media, stopped);
        *self.waiting.lock().unwrap() = None;
        self.board.lock().unwrap().starting = false;
        self.tell();
        done
    }

    fn start_player(self: &Arc<Self>, signs: &Receiver<Sign>, media: &Media, stopped: &dyn Fn() -> bool) -> Reply<()> {
        match self.spot() {
            Spot::Aeri => return self.play_in_aeri(media, stopped),
            Spot::Browser(browser) => return self.show_in(browser),
            Spot::Own => {}
        }
        let existed = self.player();
        let window = match &existed {
            Some(window) => window.clone(),
            None => {
                let last = self.app.state::<Store>().get().music.last;
                // Plik ustawień można zmienić ręcznie, więc adres sprawdzamy jeszcze raz.
                let last = last.and_then(|last| song(&last.parse().ok()?));
                // Za pierwszym razem nie ma czego puścić, więc od razu pokazujemy okno.
                let Some(last) = last else { return self.show() };
                self.build(&last, false).map_err(|e| {
                    eprintln!("YouTube Music: {e}");
                    not_opened().to_string()
                })?
            }
        };
        // Strona w tle nie zaczyna sama grać, więc na chwilę mówimy jej, że ją widać.
        wake(&window, true);
        match wait_for_sound(signs, existed.is_some(), || !stopped() && ask(&window, PRESS).unwrap_or(true)) {
            Started::Yes => {
                if !is_shown() {
                    wake(&window, false);
                }
                Ok(())
            }
            Started::No if stopped() => Ok(()),
            Started::No => self.show(),
            Started::Closed => Ok(()),
        }
    }

    /// Krzyżyk w oknie odtwarzacza. Wołane z wątku głównego.
    fn closed(&self) {
        let playing = self.board.lock().unwrap().player().is_some_and(|session| session.playing);
        let Some(window) = self.player() else { return };
        if playing {
            let _ = window.hide();
            wake(&window, false);
        } else {
            let _ = window.destroy();
        }
    }
}

/// Co zamyka „Zakończ”: czy własne okno, czy Aeri i które okna przeglądarek.
fn ending(seat: Option<Seat>, windows: &[Window]) -> (bool, bool, Vec<&Window>) {
    match seat {
        Some(Seat::Player) => (true, false, Vec::new()),
        Some(Seat::Aeri) => (false, true, Vec::new()),
        Some(Seat::Browser { app, song }) => (false, false, browsers::holding(windows, &app, &song)),
        None => (true, true, windows.iter().collect()),
    }
}

#[derive(PartialEq, Debug)]
enum Started {
    Yes,
    /// Nie ma czego puścić albo strona czeka na człowieka, np. na zgodę lub logowanie.
    No,
    Closed,
}

fn wait_for_sound(signs: &Receiver<Sign>, mut loaded: bool, press: impl Fn() -> bool) -> Started {
    if loaded && !press() {
        return Started::No;
    }
    let mut tries = TRIES.iter();
    let mut wait = if loaded { TRIES[0] } else { LOAD };
    loop {
        let quiet = match signs.recv_timeout(wait) {
            Ok(Sign::Playing) => return Started::Yes,
            Ok(Sign::Gone) => return Started::Closed,
            Ok(Sign::Loaded(url)) if url.host_str() != Some(HOST) => return Started::No,
            Ok(Sign::Loaded(_)) => {
                loaded = true;
                false
            }
            Err(_) if !loaded => return Started::No,
            Err(_) => true,
        };
        // Po ostatnim naciśnięciu też czekamy na skutek, zanim pokażemy okno.
        let Some(next) = tries.next() else { return Started::No };
        if quiet {
            press();
        }
        wait = *next;
    }
}

/// Pyta stronę odtwarzacza; puste, gdy nie odpowiada.
fn ask<T: DeserializeOwned>(window: &WebviewWindow, script: &str) -> Option<T> {
    let (answer, reply) = sync_channel(1);
    window.eval_with_callback(script, move |json| drop(answer.try_send(json))).ok()?;
    serde_json::from_str(&reply.recv_timeout(Duration::from_millis(800)).ok()?).ok()
}

/// Schowanej stronie mówimy, że jej nie widać: przestaje rysować, a dźwięk gra dalej.
fn wake(window: &WebviewWindow, on: bool) {
    let _ = window.with_webview(move |webview| {
        if let Err(e) = unsafe { webview.controller().SetIsVisible(on) } {
            eprintln!("YouTube Music: {e:?}");
        }
    });
}

/// Krzyżyk w oknie odtwarzacza: gdy gra, okno tylko się chowa.
pub fn close(app: &AppHandle) {
    app.state::<Music>().shared.closed();
}

/// Klik w odtwarzacz na półce albo „Pokaż okno” na pasku.
pub fn open_chosen(app: &AppHandle) -> Reply<()> {
    app.state::<Music>().shared.show()
}

/// Polecenie asystenta dla tego, co pokazuje widget; bez utworu „graj” włącza YouTube Music. Czeka na skutek
/// i mówi, co gra, bo bez tego model naciskałby drugi raz i przeskakiwał dwa utwory.
pub fn order(app: &AppHandle, press: Press, stopped: &dyn Fn() -> bool) -> Reply<String> {
    let (shared, media) = (app.state::<Music>().shared.clone(), app.state::<Music>().media.clone());
    let (before, asked) = shared.heard().unzip();
    // Wstrzymany film z przeglądarki to nie muzyka, o którą ktoś prosi, chyba że sami go puściliśmy.
    let known = |track: &Track| track.playing || track.source != Source::Other || asked == Some(true);
    let ours = before.as_ref().filter(|track| !matches!(press, Press::Play) || known(track));
    let action = match (press, ours) {
        (Press::Play, None) => return shared.play(&media, stopped).map(|_| now(app)),
        (_, None) => return Err("Nothing is playing.".into()),
        (Press::Play, _) => Action::Play,
        (Press::Pause, _) => Action::Pause,
        (Press::Next, _) => Action::Next,
        (Press::Previous, _) => Action::Previous,
        (Press::Seek, _) => return Err("Seeking is not supported here.".into()),
        (Press::Shuffle | Press::Repeat, _) => return Err("Shuffle and repeat are not supported here.".into()),
    };
    let done = |track: &Track| match action {
        Action::Play => track.playing,
        Action::Pause => !track.playing,
        _ => before.as_ref().is_none_or(|old| (&old.title, &old.artist) != (&track.title, &track.artist)),
    };
    media.order(&before.as_ref().map(|track| track.id.clone()).unwrap_or_default(), action)?;
    let since = Instant::now();
    while since.elapsed() < EFFECT && !stopped() {
        if shared.heard().is_none_or(|(track, _)| done(&track)) {
            return Ok(now(app));
        }
        thread::sleep(Duration::from_millis(60));
    }
    Ok("The player accepted it but has not shown the change yet. Do not press it again.".into())
}

/// Co gra, dla asystenta.
pub fn now(app: &AppHandle) -> String {
    match app.state::<Music>().shared.heard() {
        Some((track, _)) => format!("{}: \"{}\" by {}", if track.playing { "Playing" } else { "Paused" }, track.title, track.artist),
        None => "Nothing is playing.".into(),
    }
}

/// Gdzie teraz otwiera się YouTube Music: `aeri`, `chrome`, `brave`, `edge` albo `own`.
pub fn choice(app: &AppHandle) -> &'static str {
    app.state::<Music>().shared.spot().id()
}

/// Odcina okno odtwarzacza od wszystkich naszych poleceń. Tauri i tak odrzuca obce strony;
/// to druga kłódka, która nie zależy od adresu.
pub fn fenced<R: Runtime>(
    commands: impl Fn(Invoke<R>) -> bool + Send + Sync + 'static,
) -> impl Fn(Invoke<R>) -> bool + Send + Sync + 'static {
    move |invoke| {
        if invoke.message.webview_ref().label() == PLAYER {
            invoke.resolver.reject(words::pick("To okno nie może wydawać poleceń.", "This window may not give orders."));
            return true;
        }
        commands(invoke)
    }
}

/* ---- komendy stron ---- */

async fn off_thread<T: Send + 'static>(work: impl FnOnce() -> Reply<T> + Send + 'static) -> Reply<T> {
    spawn_blocking(work).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn music_state(app: AppHandle) -> View {
    app.state::<Music>().shared.view()
}

/// Okładka o tym numerze jako data URI; puste, gdy gra już co innego.
#[tauri::command]
pub async fn music_cover(app: AppHandle, id: String) -> Option<String> {
    let jpeg = {
        let music = app.state::<Music>();
        let board = music.shared.board.lock().unwrap();
        let covers = board.sessions.iter().filter_map(|session| session.cover.as_ref());
        covers.into_iter().find(|cover| cover.id == id)?.jpeg.clone()
    };
    Some(format!("data:image/jpeg;base64,{}", STANDARD.encode(jpeg)))
}

/// `at` dotyczy przewijania, `on` losowej kolejności, a `mode` powtarzania. Bez dwóch ostatnich przycisk
/// przechodzi do następnej wartości. Odpowiedź `false` znaczy, że odtwarzacz nie pokazał jeszcze zmiany.
#[tauri::command]
pub async fn music_press(app: AppHandle, id: String, press: Press, at: Option<u64>, on: Option<bool>, mode: Option<Repeat>) -> Reply<bool> {
    let media = app.state::<Music>().media.clone();
    let shared = app.state::<Music>().shared.clone();
    let action = match press {
        Press::Shuffle => return off_thread(move || shared.change(&media, &id, modes::Change::Shuffle(on))).await,
        Press::Repeat => return off_thread(move || shared.change(&media, &id, modes::Change::Repeat(mode))).await,
        Press::Play => Action::Play,
        Press::Pause => Action::Pause,
        Press::Next => Action::Next,
        Press::Previous => Action::Previous,
        Press::Seek => Action::Seek(at.unwrap_or(0)),
    };
    off_thread(move || media.order(&id, action).map(|()| true)).await
}

/// „Puść muzykę”.
#[tauri::command]
pub async fn music_play(app: AppHandle) -> Reply<()> {
    let shared = app.state::<Music>().shared.clone();
    let media = app.state::<Music>().media.clone();
    off_thread(move || shared.play(&media, &|| false)).await
}

/// Pokazuje program, w którym gra ten utwór, a bez utworu własny odtwarzacz.
#[tauri::command]
pub async fn music_open(app: AppHandle, id: Option<String>) -> Reply<()> {
    let shared = app.state::<Music>().shared.clone();
    let from = {
        let board = shared.board.lock().unwrap();
        let found = board.sessions.iter().find(|session| Some(&session.id) == id.as_ref());
        found.map(|session| (source(session, board.own.as_deref()), board.seat(session)))
    };
    let (from, seat) = from.unzip();
    if let Some(seat) = seat.flatten() {
        crate::hide_popup(&app);
        return off_thread(move || shared.show_playing(seat)).await;
    }
    crate::hide_popup(&app);
    let other = match from {
        Some(Source::Youtube) => format!("{}\\{YOUTUBE}", shell::APPS_FOLDER),
        Some(Source::Spotify) => "spotify:".into(),
        _ => return off_thread(move || shared.show()).await,
    };
    off_thread(move || shell::launch(&other).map_err(|e| e.message())).await
}

/// „Zakończ” zamyka to, co gra, naprawdę.
#[tauri::command]
pub async fn music_quit(app: AppHandle) -> Reply<()> {
    let shared = app.state::<Music>().shared.clone();
    let media = app.state::<Music>().media.clone();
    off_thread(move || shared.end(&media)).await
}

/// Gdzie otwierać YouTube Music.
#[tauri::command]
pub async fn music_place(app: AppHandle, place: String) -> Reply<()> {
    let known = place == OWN || browsers::find(&place).is_some() || (place == aeri::ID && aeri::path().is_some());
    if !known {
        return Err(words::pick("Nie ma tu takiego programu.", "There is no such program here.").into());
    }
    let own = place == OWN;
    app.state::<Store>().update(|config| config.music.place = Some(place))?;
    let shared = app.state::<Music>().shared.clone();
    off_thread(move || {
        if !own {
            // Własne okno już się nie przyda, także gdy gra. Mogło właśnie powstawać, więc czekamy na swoją kolej.
            let _turn = shared.turn.lock().unwrap();
            shared.quit();
        }
        shared.tell();
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn music_others(app: AppHandle, on: bool) -> Reply<()> {
    app.state::<Store>().update(|config| config.music.others = on)?;
    app.state::<Music>().shared.tell();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri::{
        ipc::{CallbackFn, InvokeBody},
        test::{get_ipc_response, mock_builder, mock_context, noop_assets, INVOKE_KEY},
        webview::InvokeRequest,
    };

    pub(super) fn session(id: &str, title: &str, playing: bool, changed: u64) -> Session {
        Session {
            id: id.into(),
            app: id.split('\n').next().unwrap().into(),
            title: title.into(),
            artist: String::new(),
            album: String::new(),
            cover: None,
            playing,
            duration: 0,
            rate: 1.0,
            can: Can::default(),
            modes: Default::default(),
            changed,
            position: 0,
            read: Instant::now(),
        }
    }

    #[test]
    fn passing_time_alone_is_not_news() {
        let view = |playing, position| {
            let mut track = Track::of(&session("a", "Utwór", playing, 1), None);
            (track.position, track.duration) = (position, 200_000);
            View { track: Some(track), player: true, starting: false, others: true, place: "", places: Vec::new() }
        };
        let after = Duration::from_secs(5);
        assert!(view(true, 15_300).follows(&view(true, 10_000), after));
        assert!(!view(true, 60_000).follows(&view(true, 10_000), after)); // przewinięty
        assert!(!view(true, 10_000).follows(&view(true, 10_000), after)); // zaciął się
        assert!(!view(false, 15_000).follows(&view(true, 10_000), after)); // pauza
        assert!(view(false, 10_000).follows(&view(false, 10_000), after));
    }

    fn url(text: &str) -> Url {
        text.parse().unwrap()
    }

    #[test]
    fn the_playing_one_wins_then_the_latest() {
        let chosen = |list: &[Session], others| pick(list, None, others).map(|s| s.title.clone());
        let list = [session(YOUTUBE, "a", true, 1), session("Spotify.exe", "b", false, 5)];
        assert_eq!(chosen(&list, false).as_deref(), Some("a"));
        let list = [session(YOUTUBE, "a", false, 1), session("Spotify.exe", "b", false, 5)];
        assert_eq!(chosen(&list, false).as_deref(), Some("b"));
        let list = [session(YOUTUBE, "a", true, 7), session("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", "b", true, 5)];
        assert_eq!(chosen(&list, false).as_deref(), Some("a"));
        assert_eq!(chosen(&[], true), None);
    }

    #[test]
    fn browsers_only_when_asked() {
        let list = [session("Brave.HHP3I3UA7ZRLD35D3DJUZQRU54", "film", true, 9), session(YOUTUBE, "utwór", false, 1)];
        assert_eq!(pick(&list, None, false).unwrap().title, "utwór");
        assert_eq!(pick(&list, None, true).unwrap().title, "film");
        assert!(pick(&list[..1], None, false).is_none());
        // Cudza wbudowana przeglądarka to też „inny program”.
        let other = [session(WEBVIEW, "coś", true, 1)];
        assert!(pick(&other, None, false).is_none());
        assert!(pick(&other, Some(WEBVIEW), false).is_some());
    }

    #[test]
    fn the_assistant_controls_what_it_has_put_on() {
        let sessions = vec![session("Chrome", "film", true, 9), session("Spotify.exe", "utwór", false, 1)];
        let mut board = Board { sessions, ..Board::default() };
        let heard = |board: &Board| board.heard(false).map(|session| session.title.clone());
        assert_eq!(heard(&board).as_deref(), Some("utwór"), "cudzy film to nie muzyka");
        board.asked = Some("Chrome".into());
        assert_eq!(heard(&board).as_deref(), Some("film"));
        board.sessions[0].playing = false;
        assert_eq!(heard(&board).as_deref(), Some("film"), "wstrzymany przed chwilą");
        board.sessions[1].playing = true;
        assert_eq!(heard(&board).as_deref(), Some("utwór"), "gra już co innego");
    }

    #[test]
    fn aeri_is_always_ours() {
        let list = [session("Chrome", "film", true, 9), session("ytm-rs.exe", "utwór", false, 1)];
        let chosen = pick(&list, None, false).unwrap();
        assert_eq!((chosen.title.as_str(), source(chosen, None)), ("utwór", Source::Aeri));
        assert_eq!(serde_json::to_string(&Source::Aeri).unwrap(), "\"aeri\"");
        // Okna przeglądarki z YouTube Music nic tu nie zmieniają.
        let windows = [window(MUSIC, "utwór - YouTube Music")];
        assert_eq!(whose(&list[1..], &windows, None, None), Whose::Nobody);
    }

    #[test]
    fn aeri_goes_first_unless_chosen_otherwise() {
        assert_eq!(Spot::of(None, true).id(), "aeri");
        assert_eq!(Spot::of(Some("aeri"), true).id(), "aeri");
        assert_eq!(Spot::of(Some("edge"), true).id(), "edge", "jawny wybór zostaje");
        assert_eq!(Spot::of(Some("own"), true).id(), "own");
        assert_eq!(Spot::of(Some("nieznana"), true).id(), "aeri");
        let usual = browsers::usual().map_or("own", |browser| browser.id);
        assert_eq!(Spot::of(None, false).id(), usual);
        assert_eq!(Spot::of(Some("aeri"), false).id(), usual, "odinstalowany");
    }

    #[test]
    fn own_player_is_told_apart_by_title() {
        let second = format!("{WEBVIEW}\n2");
        let two = [session(WEBVIEW, "Cudze", true, 1), session(&second, "Nasze", true, 2)];
        let ask = |title: &str| { let title = title.to_owned(); move || Some(title) };
        assert_eq!(find_own(&two[1..], None, ask("Nasze")), Some(second.clone()));
        assert_eq!(find_own(&two[..1], None, ask("Nasze")), None, "jedyna, ale cudza");
        assert_eq!(find_own(&two[..1], None, || None), None, "nie wiadomo, czyja");
        assert_eq!(find_own(&two, None, ask("Nasze")), Some(second.clone()));
        assert_eq!(find_own(&two, Some(&second), || None), Some(second.clone()), "strona nie odpowiada");
        assert_eq!(find_own(&two, None, ask("Jeszcze inne")), None);
        assert_eq!(find_own(&[session(YOUTUBE, "a", true, 1)], None, || None), None);
    }

    fn window(app: &str, title: &str) -> Window {
        Window { hwnd: HWND::default(), app: app.into(), title: title.into() }
    }

    const MUSIC: &str = "Chrome.music.youtube.com_/";

    fn board(title: &str, own: bool, sure: &str) -> Board {
        Board {
            sessions: vec![session("Chrome", title, true, 1)],
            own: own.then(|| "Chrome".into()),
            sure: Some(sure.into()).filter(|sure: &String| !sure.is_empty()),
            looks: LOOKS.len(),
            ..Board::default()
        }
    }

    #[test]
    fn the_widget_stays_when_the_song_changes() {
        let mut board = board("Drugi", true, "Pierwszy");
        let late = [window(MUSIC, "Pierwszy - YouTube Music")];
        assert!(board.settle(&late, false), "trzeba sprawdzić jeszcze raz");
        assert_eq!(board.own.as_deref(), Some("Chrome"), "nie znika, zanim zmieni się tytuł okna");
        assert!(!board.look(&late));
        assert_eq!(board.own.as_deref(), Some("Chrome"));
        assert!(board.look(&[window(MUSIC, "Drugi - YouTube Music")]), "już wiadomo");
        assert_eq!((board.own.as_deref(), board.sure.as_deref()), (Some("Chrome"), Some("Drugi")));
    }

    #[test]
    fn a_film_from_another_tab_is_dropped_after_all_tries() {
        let mut board = board("Śmieszne koty", true, "Pierwszy");
        let windows = [window(MUSIC, "Pierwszy - YouTube Music")];
        assert!(board.settle(&windows, false));
        for _ in 1..LOOKS.len() {
            assert!(!board.look(&windows));
            assert!(board.own.is_some());
        }
        assert!(board.look(&windows), "to była ostatnia próba");
        assert_eq!(board.own, None);
        assert!(board.settle(&windows, false) && board.own.is_none(), "kolejna zmiana filmu nic nie daje");
        // Powrót do tej samej muzyki.
        board.sessions[0].title = "Pierwszy".into();
        assert!(!board.settle(&windows, false));
        assert_eq!(board.own.as_deref(), Some("Chrome"));
    }

    #[test]
    fn a_known_song_stays_ours_when_its_title_goes_away() {
        let mut board = board("Pierwszy", true, "Pierwszy");
        assert!(!board.settle(&[window(MUSIC, "YouTube Music")], false));
        assert_eq!(board.own.as_deref(), Some("Chrome"));
        assert!(!board.settle(&[], false), "okno z muzyką zamknięte");
        assert_eq!((&board.own, &board.sure), (&None, &None));
        board.own = Some("Chrome".into());
        assert!(!board.settle(&[window("MSEdge.music.youtube.com_/", "YouTube Music")], false), "okno innej przeglądarki");
        assert_eq!(board.own, None);
    }

    #[test]
    fn looking_into_browsers_leaves_the_own_player_alone() {
        let mut board = board("Pierwszy", false, "");
        board.sessions.push(session(WEBVIEW, "Nasze", true, 2));
        board.own = Some(WEBVIEW.into());
        assert!(board.look(&[window(MUSIC, "Pierwszy - YouTube Music")]));
        assert_eq!(board.own.as_deref(), Some(WEBVIEW));
        assert_eq!(board.player().map(|session| session.title.as_str()), Some("Nasze"));
    }

    #[test]
    fn the_end_closes_what_is_playing() {
        let windows = [window(MUSIC, "Pierwszy - YouTube Music"), window("MSEdge.music.youtube.com_/", "YouTube Music")];
        let closed = |seat| {
            let (player, aeri, list) = ending(seat, &windows);
            (player, aeri, list.iter().map(|window| window.app.as_str()).collect::<Vec<_>>())
        };
        let mut board = board("Pierwszy", true, "");
        let seat = |board: &Board| pick(&board.sessions, board.own.as_deref(), false).and_then(|session| board.seat(session));
        assert_eq!(closed(seat(&board)), (false, false, vec![MUSIC]), "gra Chrome, więc własne okno zostaje");
        assert!(board.player().is_none());
        board.sessions.push(session(WEBVIEW, "Nasze", true, 2));
        board.own = Some(WEBVIEW.into());
        assert_eq!(closed(seat(&board)), (true, false, vec![]), "gra własne okno, więc przeglądarka zostaje");
        board.sessions.push(session("ytm-rs.exe", "Utwór", true, 3));
        assert_eq!(closed(seat(&board)), (false, true, vec![]), "gra Aeri, więc reszta zostaje");
        board.sessions.pop();
        board.own = None;
        assert_eq!(closed(seat(&board)), (true, true, vec![MUSIC, "MSEdge.music.youtube.com_/"]), "nic nie gra");
    }

    #[test]
    fn only_youtube_and_google_sign_in_open_inside() {
        for inside in [
            HOME,
            "https://music.youtube.com/watch?v=abc",
            "https://consent.youtube.com/m?continue=x",
            "https://accounts.youtube.com/accounts/SetSID",
            "https://accounts.google.com/v3/signin",
            "https://accounts.google.pl/accounts/SetSID",
            "https://accounts.google.co.uk/x",
            "https://accounts.google.com.br/x",
            "https://myaccount.google.com/x",
        ] {
            assert_eq!(door(&url(inside)), Door::Inside, "{inside}");
        }
        for outside in [
            "http://music.youtube.com/",
            "https://music.youtube.com:8443/",
            "https://youtube.com.example.com/",
            "https://notyoutube.com/",
            "https://music.youtube.com@example.com/",
            "https://accounts.google.com.evil.example/",
            "https://accounts.google.evil/",
            "https://accounts.google/",
            "https://www.google.com/search",
            "https://drive.google.com/",
            "http://tauri.localhost/start.html",
            "https://tauri.localhost/",
        ] {
            assert_eq!(door(&url(outside)), Door::Outside, "{outside}");
        }
        for shut in ["file:///C:/Windows/win.ini", "javascript:alert(1)", "data:text/html,x", "ms-settings:sound", "tauri://localhost/"] {
            assert_eq!(door(&url(shut)), Door::Shut, "{shut}");
        }
    }

    #[test]
    fn remembers_only_the_song() {
        let saved = |text: &str| song(&url(text));
        assert_eq!(
            saved("https://music.youtube.com/watch?v=a-B_9&list=RDAMVM1&si=sledzenie#x").as_deref(),
            Some("https://music.youtube.com/watch?v=a-B_9&list=RDAMVM1")
        );
        assert_eq!(saved("https://music.youtube.com/watch?v=abc").as_deref(), Some("https://music.youtube.com/watch?v=abc"));
        for bad in [
            HOME,
            "https://music.youtube.com/watch?list=PL1",
            "https://music.youtube.com/watch?v=%22%3E",
            "https://www.youtube.com/watch?v=abc",
            "http://music.youtube.com/watch?v=abc",
        ] {
            assert_eq!(saved(bad), None, "{bad}");
        }
    }

    #[test]
    fn window_opens_only_when_the_page_needs_a_human() {
        let after = |list: Vec<Sign>, loaded| {
            let (sender, signs) = channel();
            list.into_iter().for_each(|sign| sender.send(sign).unwrap());
            drop(sender);
            wait_for_sound(&signs, loaded, || true)
        };
        assert_eq!(after(vec![Sign::Loaded(url(HOME)), Sign::Playing], false), Started::Yes);
        assert_eq!(after(vec![Sign::Loaded(url("https://consent.youtube.com/m")), Sign::Playing], false), Started::No);
        assert_eq!(after(vec![Sign::Playing], true), Started::Yes);
        assert_eq!(after(vec![Sign::Gone], true), Started::Closed);
        assert_eq!(after(vec![], false), Started::No, "strona się nie wczytała");
        assert_eq!(after(vec![Sign::Loaded(url(HOME))], false), Started::No, "cisza mimo prób");
        assert_eq!(wait_for_sound(&channel().1, true, || false), Started::No, "nie ma czego puścić");
    }

    #[test]
    fn icon_is_readable() {
        assert!(shell::window_icon(ICON).is_some_and(|icon| icon.width() == 256));
    }

    #[tauri::command]
    fn secret() -> &'static str {
        "tajne"
    }

    /// To samo pytanie ze strony naszej i obcej.
    fn call(fence: bool, label: &str, page: &str, command: &str) -> Result<String, String> {
        let builder = mock_builder();
        let builder = match fence {
            true => builder.invoke_handler(fenced(tauri::generate_handler![secret])),
            false => builder.invoke_handler(tauri::generate_handler![secret]),
        };
        let app = builder.build(mock_context(noop_assets())).unwrap();
        let window = WebviewWindowBuilder::new(&app, label, WebviewUrl::default()).build().unwrap();
        let request = InvokeRequest {
            cmd: command.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: url(page),
            body: InvokeBody::default(),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.into(),
        };
        let reply = get_ipc_response(&window, request);
        reply.map(|body| body.deserialize::<String>().unwrap()).map_err(|e| e.to_string())
    }

    #[test]
    fn player_page_has_no_access_to_us() {
        let ours = "http://tauri.localhost/";
        assert_eq!(call(true, "panel-0", ours, "secret").as_deref(), Ok("tajne"), "nasze strony działają");
        // Pierwsza kłódka: samo Tauri odrzuca obcy adres, choćby okno było nasze.
        assert!(call(false, "panel-0", HOME, "secret").is_err());
        assert!(call(false, PLAYER, HOME, "secret").is_err());
        assert!(call(false, PLAYER, HOME, "plugin:event|listen").is_err());
        assert!(call(false, PLAYER, HOME, "plugin:event|emit").is_err());
        // Druga: okno odtwarzacza nie dostaje niczego, nawet pod naszym adresem.
        assert_eq!(call(false, PLAYER, ours, "secret").as_deref(), Ok("tajne"));
        assert!(call(true, PLAYER, ours, "secret").is_err());
    }

    #[test]
    fn player_has_no_permissions() {
        let file: serde_json::Value = serde_json::from_str(include_str!("../capabilities/default.json")).unwrap();
        let windows: Vec<&str> = file["windows"].as_array().unwrap().iter().filter_map(|name| name.as_str()).collect();
        assert!(windows.contains(&"music") && windows.contains(&"panel-*"));
        // Jedyna gwiazdka to paski; żaden wzór nie może objąć odtwarzacza.
        let covers = |name: &&str| name.strip_suffix('*').map_or(**name == *PLAYER, |start| PLAYER.starts_with(start));
        assert!(!windows.iter().any(covers));
        assert!(file.get("remote").is_none() && file.get("webviews").is_none());
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("capabilities");
        assert_eq!(std::fs::read_dir(folder).unwrap().count(), 1, "nowe uprawnienia trzeba tu sprawdzić");
    }
}
