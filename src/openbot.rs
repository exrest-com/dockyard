//! OpenBot na pasku: czy działa, ilu ma agentów i co ruszy jako następne. To osobny program, więc widzimy tylko jego
//! proces i to, co sam mówi swoim poleceniem (`crates/openbot`). Uruchamia go wyłącznie kliknięcie człowieka.
//! Gdy człowiek połączył Dockyard z OpenBotem na serwerze, agenci są stamtąd, a nie z tego komputera.

pub mod chats;
pub mod faces;
pub mod folder;
pub mod notice;
pub mod talks;

use crate::{config::Store, dock::Dock, hide_popup, launch_on, pane::Pane, report, taskbar::Taskbar, Popup, Reply};
use ::openbot::{
    secret,
    server::{self, Link, Wrong},
    Agent, Trouble, FILE, LIMIT,
};
use controls::program;
use serde::Serialize;
use std::{
    collections::BTreeSet,
    path::Path,
    sync::{
        mpsc::{channel, RecvTimeoutError, Sender},
        Mutex,
    },
    thread,
    time::{Duration, Instant, SystemTime},
};
use crate::events::Emitter;
use tauri::{async_runtime::spawn_blocking, AppHandle, Manager};

/// Co tyle sprawdzamy listę procesów. Trwa to około milisekundy.
const LOOK: Duration = Duration::from_secs(15);
/// Co tyle pytamy o agentów, bo każde pytanie uruchamia na chwilę Node.js.
const EVERY: Duration = Duration::from_secs(5 * 60);
/// Co tyle pytamy, co agenci robią teraz. To jedno krótkie polecenie, bo terminy zadań zostają z poprzedniego razu.
const LIVE: Duration = Duration::from_secs(15);
/// Przy otwarciu okienka młodsza lista jest dość świeża.
const FRESH: Duration = Duration::from_secs(60);
/// OpenBot zaraz po starcie nie zawsze odpowiada, więc pierwsze powtórki są szybkie.
const AGAIN: Duration = Duration::from_secs(30);
const QUICK: u32 = 3;
/// Co tyle pytamy serwer. Nie częściej, bo OpenBot zapisuje każde pytanie na liście „Recent activity”, a trzyma ich tylko 200.
const FAR: Duration = Duration::from_secs(60);
/// To samo, gdy okienko jest otwarte.
const NEAR: Duration = Duration::from_secs(15);
/// Odpowiedź idzie przez internet. Na przyjęcie polecenia czekamy dłużej, zobacz `talks`.
const REPLY: Duration = Duration::from_secs(20);

pub struct OpenBot {
    /// `None`: jeszcze nikt nie sprawdzał.
    view: Mutex<Option<View>>,
    /// `true`: właśnie otworzyło się okienko.
    wake: Sender<bool>,
    /// Połączenie z serwerem. To samo leży w Menedżerze poświadczeń Windows.
    link: Mutex<Option<Link>>,
    talks: talks::Talks,
    chats: chats::Chats,
    /// Z kim ma być otwarte okienko. `None`: lista wszystkich.
    about: Mutex<Option<String>>,
}

/// To samo dla paska i okienka.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct View {
    installed: bool,
    version: Option<String>,
    running: bool,
    /// Czy OpenBot pozwala skryptom pytać o agentów. Włącza to tylko człowiek, w OpenBocie.
    scripts: bool,
    /// `None`: nie wiadomo.
    agents: Option<Vec<Agent>>,
    trouble: Option<Trouble>,
    /// Agenci są z serwera, więc `running` i `scripts` nic o nich nie mówią.
    server: bool,
}

#[derive(Default)]
struct Board {
    link: Option<Link>,
    view: View,
    looked: Option<Instant>,
    /// Kiedy zapisano plik programu, z którego znamy wersję.
    written: Option<SystemTime>,
    /// Ostatnie pytanie o agentów razem z terminami, także nieudane.
    tried: Option<Instant>,
    /// Ostatnie pytanie o agentów, także to krótkie.
    asked: Option<Instant>,
    /// Ten OpenBot mówi, co kto robi.
    tells: bool,
    /// Ile razy z rzędu się nie udało.
    failures: u32,
}

impl Board {
    /// Co widać z zewnątrz, bez pytania samego OpenBota.
    fn see(&mut self, exe: Option<&Path>, running: bool, scripts: bool, version: impl FnOnce(&Path) -> Option<String>) {
        self.looked = Some(Instant::now());
        let (installed, running) = (exe.is_some(), exe.is_some() && running);
        // Aktualizacja potrafi zmieścić się między dwoma spojrzeniami, a wtedy zdradza ją tylko data pliku.
        let written = exe.and_then(|exe| exe.metadata().ok()?.modified().ok());
        if (installed, running, written) != (self.view.installed, self.view.running, self.written) {
            (self.view.version, self.written) = (exe.and_then(version), written);
        }
        self.view.server = self.link.is_some();
        let asks = running && scripts;
        if self.link.is_none() && (!asks || !self.view.running) {
            (self.view.agents, self.view.trouble, self.tried, self.asked, self.tells, self.failures) = (None, None, None, None, false, 0);
        }
        // Po przerwie, na przykład po grze na pełnym ekranie, nie wiadomo, kto jeszcze pracuje.
        if self.asked.is_some_and(|at| at.elapsed() > if self.link.is_some() { FAR * 2 } else { LIVE * 3 }) {
            self.forget_doing();
        }
        (self.view.installed, self.view.running, self.view.scripts) = (installed, running, asks);
    }

    fn forget_doing(&mut self) {
        for agent in self.view.agents.iter_mut().flatten() {
            (agent.status, agent.since) = (None, None);
        }
    }

    /// Agenci, których terminy są dość świeże, żeby o nie nie pytać.
    fn known(&self, opened: bool) -> &[Agent] {
        self.view.agents.as_deref().filter(|_| !self.until_times(opened).is_zero()).unwrap_or_default()
    }

    /// `whole`: razem z terminami.
    fn take(&mut self, found: Result<Vec<Agent>, Trouble>, whole: bool) {
        self.asked = Some(Instant::now());
        if whole || found.is_err() {
            self.tried = self.asked;
        }
        match found {
            Ok(agents) => {
                self.tells = agents.iter().any(|agent| agent.status.is_some());
                (self.view.agents, self.view.trouble, self.failures) = (Some(agents), None, 0);
            }
            Err(trouble) => {
                (self.view.trouble, self.failures) = (Some(trouble), self.failures.saturating_add(1));
                // Ciszę może tłumaczyć zajęty komputer albo przerwa w sieci. Po innych kłopotach stara lista może już być nieprawdą.
                if !matches!(trouble, Trouble::Silent | Trouble::Away) {
                    self.view.agents = None;
                }
                self.tells = false;
                self.forget_doing(); // co robili przed chwilą, też już nie wiadomo
                if trouble == Trouble::Closed {
                    self.looked = None; // pewnie właśnie się zamknął
                }
            }
        }
    }

    fn until_look(&self) -> Duration {
        left(self.looked, LOOK)
    }

    fn until_times(&self, opened: bool) -> Duration {
        left(self.tried, if (1..=QUICK).contains(&self.failures) { AGAIN } else if opened { FRESH } else { EVERY })
    }

    /// Ile poczekać z pytaniem o agentów. `None`: nie ma kogo pytać.
    fn until_ask(&self, opened: bool) -> Option<Duration> {
        if self.link.is_some() {
            let gap = match self.failures {
                0..=QUICK if opened => NEAR,
                0 => FAR,
                1..=QUICK => AGAIN,
                _ if opened => AGAIN,
                _ => EVERY,
            };
            return Some(left(self.asked, gap));
        }
        // Starszy OpenBot nie mówi, co kto robi, więc nie ma po co pytać go częściej.
        let now = if self.tells { left(self.asked, LIVE) } else { Duration::MAX };
        self.view.scripts.then(|| self.until_times(opened).min(now))
    }

    fn wait(&self, open: bool) -> Duration {
        self.until_look().min(self.until_ask(open && self.link.is_some()).unwrap_or(LOOK))
    }
}

fn left(since: Option<Instant>, gap: Duration) -> Duration {
    since.map_or(Duration::ZERO, |at| gap.saturating_sub(at.elapsed()))
}

impl OpenBot {
    /// Próby robią go bez wątku, który pyta, i bez klucza.
    pub fn new(wake: Sender<bool>, link: Option<Link>) -> Self {
        Self { view: Mutex::default(), wake, link: Mutex::new(link), talks: talks::Talks::default(), chats: chats::Chats::default(), about: Mutex::default() }
    }
}

pub fn start(app: &AppHandle) {
    let (wake, asked) = channel();
    app.manage(OpenBot::new(wake, secret::read(secret::NAME)));
    talks::resume(app);
    let app = app.clone();
    // Pyta tylko ten wątek, więc nigdy nie działają dwa polecenia naraz.
    thread::spawn(move || {
        let mut board = Board::default();
        let mut opened = false;
        loop {
            if is_wanted(&app) {
                let link = app.state::<OpenBot>().link.lock().unwrap().clone();
                if link != board.link {
                    board = Board { link, ..Board::default() }; // agenci z poprzedniego miejsca nie są stąd
                }
                if opened || board.until_look().is_zero() {
                    let exe = ::openbot::find();
                    let running = exe.is_some() && program::running().iter().any(|name| name.eq_ignore_ascii_case(FILE));
                    board.see(exe.as_deref(), running, running && ::openbot::scripts_allowed(), ::openbot::version);
                    tell(&app, &board.view);
                }
                if board.until_ask(opened || board.link.is_some() && is_close(&app)).is_some_and(|wait| wait.is_zero()) {
                    let (found, whole) = match &board.link {
                        Some(link) => (server::agents(link, REPLY), true),
                        None => {
                            let known = board.known(opened);
                            (::openbot::agents(known, LIMIT), known.is_empty())
                        }
                    };
                    if *app.state::<OpenBot>().link.lock().unwrap() != board.link {
                        continue; // połączenie zmieniło się w trakcie pytania
                    }
                    let before = board.view.agents.clone().unwrap_or_default();
                    board.take(found, whole);
                    tell(&app, &board.view);
                    let now = board.view.agents.as_deref().unwrap_or_default();
                    notice::compare(&app, &before, now);
                    if let Some(link) = &board.link {
                        chats::follow(&app, link, &before, now);
                    }
                } else if let (true, Some(link), Some(now)) = (opened, &board.link, &board.view.agents) {
                    chats::follow(&app, link, now, now); // lista jest świeża, ale ostatnich słów może jeszcze nie być
                }
            }
            // Po odczekaniu sprawdzamy od nowa, bo w tym czasie okienko mogło się zamknąć, a widget zniknąć.
            opened = if is_wanted(&app) {
                match asked.recv_timeout(board.wait(is_close(&app))) {
                    Ok(opened) => opened,
                    Err(RecvTimeoutError::Timeout) => false,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            } else {
                let Ok(opened) = asked.recv() else { return };
                opened
            };
            opened |= asked.try_iter().any(|opened| opened);
        }
    });
}

/// Bez okienka i bez widgetu na widocznym pasku nikt na to nie patrzy i nic nie działa.
fn is_wanted(app: &AppHandle) -> bool {
    is_open(app) || app.state::<Store>().peek(|config| config.replace_taskbar && config.parts.openbot) && !app.state::<Taskbar>().shown.lock().unwrap().is_empty()
}

/// Ktoś patrzy albo przed chwilą coś napisał, więc serwer warto pytać częściej.
fn is_close(app: &AppHandle) -> bool {
    is_open(app) || chats::is_soon(app)
}

fn is_open(app: &AppHandle) -> bool {
    *app.state::<Dock>().popup.lock().unwrap() == Some(Popup::Openbot)
}

/// Widoki dowiadują się tylko o zmianach.
fn tell(app: &AppHandle, view: &View) {
    let state = app.state::<OpenBot>();
    let before = state.view.lock().unwrap().replace(view.clone());
    if before.as_ref() != Some(view) {
        let _ = app.emit("openbot", view);
        // Nowy agent i nowa nazwa dostają obrazek z folderu, jeśli człowiek go wskazał.
        let known = |view: Option<&View>| view.and_then(|view| view.agents.as_ref()).map(|list| list.iter().map(|one| (one.id.clone(), one.name.clone())).collect::<BTreeSet<_>>());
        if known(before.as_ref()) != known(Some(view)) && folder::chosen(app).is_some() {
            faces::changed(app);
        }
    }
}

/// Sekundy od 1970 roku.
fn seconds() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs()
}

fn name_of(app: &AppHandle, agent: &str) -> Option<String> {
    app.state::<OpenBot>().view.lock().unwrap().as_ref()?.agents.as_ref()?.iter().find(|one| one.id == agent)?.name.clone()
}

/// O kim ma być okienko, a po zamknięciu o nikim. `true`: teraz o kimś innym niż przed chwilą. Pasek nie chowa wtedy tej twarzy.
pub fn aim(app: &AppHandle, about: Option<String>) -> bool {
    let before = std::mem::replace(&mut *app.state::<OpenBot>().about.lock().unwrap(), about.clone());
    let other = before != about;
    if other {
        let _ = app.emit("openbot-about", about);
    }
    other
}

/// Widok przeszedł do innego agenta albo wrócił do listy.
pub fn openbot_turn(app: AppHandle, agent: Option<String>) {
    aim(&app, agent);
}

pub fn openbot_about(app: AppHandle) -> Option<String> {
    app.state::<OpenBot>().about.lock().unwrap().clone()
}

fn wake(app: &AppHandle, opened: bool) {
    if let Some(state) = app.try_state::<OpenBot>() {
        let _ = state.wake.send(opened);
    }
}

/// Pasek się pokazał albo schował, widget włączono lub wyłączono.
pub fn look(app: &AppHandle) {
    wake(app, false);
}

pub fn openbot_state(app: AppHandle) -> Option<View> {
    let state = app.state::<OpenBot>();
    let view = state.view.lock().unwrap();
    view.clone()
}

/// Okienko się otworzyło.
pub fn openbot_check(app: AppHandle) {
    wake(&app, true);
}

/// Z którym serwerem jest połączenie: sama nazwa komputera, bez klucza.
pub fn openbot_server(app: AppHandle) -> Option<String> {
    let state = app.state::<OpenBot>();
    let link = state.link.lock().unwrap();
    link.as_ref().map(Link::host)
}

/// Sprawdza wklejony adres i klucz i zapamiętuje je dopiero wtedy, gdy serwer odpowiedział.
pub async fn openbot_connect(app: AppHandle, address: String, key: String) -> Reply<()> {
    let link = Link::new(&address, &key).map_err(wrong)?;
    spawn_blocking(move || {
        server::agents(&link, REPLY).map_err(refusal)?;
        secret::write(secret::NAME, &link).map_err(|e| words::say!("Windows nie zapisał klucza: {}", "Windows did not save the key: {}", e.message()))?;
        change(&app, Some(link));
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Zapomina adres i klucz. W OpenBocie klucz działa dalej, dopóki człowiek go tam nie unieważni.
pub fn openbot_disconnect(app: AppHandle) -> Reply<()> {
    secret::forget(secret::NAME).map_err(|e| words::say!("Windows nie usunął klucza: {}", "Windows did not remove the key: {}", e.message()))?;
    change(&app, None);
    Ok(())
}

fn change(app: &AppHandle, link: Option<Link>) {
    let state = app.state::<OpenBot>();
    let server = link.is_some();
    *state.link.lock().unwrap() = link;
    talks::forget(app);
    // Wątek może jeszcze długo czekać na poprzednią odpowiedź, a tamci agenci mają zniknąć od razu.
    let view = state.view.lock().unwrap().as_mut().map(|view| {
        (view.agents, view.trouble, view.server) = (None, None, server);
        view.clone()
    });
    if let Some(view) = view {
        let _ = app.emit("openbot", view);
    }
    let _ = app.emit("openbot-server", ());
    wake(app, false);
}

fn wrong(what: Wrong) -> String {
    match what {
        Wrong::Address => words::pick("To nie jest adres z OpenBota. Powinien zaczynać się od https://", "This is not an address from OpenBot. It should start with https://"),
        Wrong::Local => words::pick("Ten adres działa tylko na komputerze serwera. Utwórz w OpenBocie nowe połączenie i wybierz „Na innym komputerze lub w chmurze”", "This address works only on the server's own computer. Make a new connection in OpenBot and choose “On another computer or in the cloud”"),
        Wrong::Key => words::pick("To nie jest cały klucz z OpenBota. Skopiuj go jeszcze raz", "This is not the whole key from OpenBot. Copy it again"),
    }
    .into()
}

fn refusal(trouble: Trouble) -> String {
    match trouble {
        Trouble::Refused => words::pick("Serwer nie przyjął klucza. Sprawdź, czy adres i klucz są z tego samego połączenia", "The server did not accept the key. Check that the address and the key are from the same connection"),
        Trouble::NotAllowed => words::pick("Ten klucz nie obejmuje żadnego agenta. Utwórz w OpenBocie nowe połączenie i zaznacz agentów", "This key covers no agents. Make a new connection in OpenBot and select the agents"),
        Trouble::Away => words::pick("Serwer nie odpowiada. Sprawdź internet i czy OpenBot na nim działa", "The server does not answer. Check the internet and whether OpenBot is running there"),
        _ => words::pick("Odpowiedź serwera jest niezrozumiała. Sprawdź, czy połączenie ma w OpenBocie uprawnienie „Tasks” i czy OpenBot na serwerze jest aktualny", "The server's answer makes no sense. Check that the connection has the Tasks permission in OpenBot and that OpenBot on the server is up to date"),
    }
    .into()
}

/// Ikona OpenBota zainstalowanego na tym komputerze. Czyta ją sam Windows, a w projekcie jej nie ma.
pub async fn icon() -> Option<Vec<u8>> {
    spawn_blocking(|| crate::shell::icon_png(&::openbot::find()?.to_string_lossy(), 96).ok()).await.ok().flatten()
}

/// Uruchamia OpenBota. Działający jest tylko jeden, więc drugie uruchomienie wyciąga jego okno na wierzch.
pub async fn openbot_open(pane: Pane) {
    let (app, screen) = (pane.app(), pane.screen());
    hide_popup(app);
    let opened = match ::openbot::find() {
        Some(exe) => launch_on(app, exe.to_string_lossy().into_owned(), screen).await,
        None => Err(words::pick("Nie ma już OpenBota na tym komputerze.", "OpenBot is no longer on this computer.").into()),
    };
    if let Err(message) = opened {
        report(app, message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::openbot::{Routine, Status};

    /// Pasek czyta te same słowa, które mówi program. Nieznane słowo zabrałoby mu całą wiadomość.
    #[test]
    fn the_bar_understands_every_word_about_agents() {
        for status in [Status::NeedsPerson, Status::Working, Status::Queued, Status::Ready] {
            for trouble in [Trouble::NoNode, Trouble::Closed, Trouble::NotAllowed, Trouble::Silent, Trouble::Refused, Trouble::Away, Trouble::Unclear] {
                let agents = agents().into_iter().map(|agent| Agent { status: Some(status), since: Some(5), ..agent }).collect();
                let heard = crate::bars::to::<face::openbot::Bot>(&View { installed: true, server: true, agents: Some(agents), trouble: Some(trouble), ..View::default() }).unwrap();
                assert!(heard.server && heard.agents()[0].routines[0].next == Some(7) && heard.trouble.is_some() && heard.agents()[0].status.is_some());
            }
        }
    }

    const EXE: &str = r"C:\OpenBot\OpenBot.exe";

    fn see(board: &mut Board, running: bool, scripts: bool) {
        board.see(Some(Path::new(EXE)), running, scripts, |_| Some("1.2.3".into()));
    }

    fn agents() -> Vec<Agent> {
        vec![Agent { id: "a".into(), name: Some("Ada".into()), status: None, since: None, routines: vec![Routine { name: None, active: true, next: Some(7) }], unsure: false }]
    }

    #[test]
    fn asks_only_a_running_program_that_allows_it() {
        let mut board = Board::default();
        assert!(board.until_look().is_zero() && board.until_ask(true).is_none());
        for (running, scripts) in [(false, false), (false, true), (true, false)] {
            see(&mut board, running, scripts);
            assert!(board.until_ask(true).is_none() && !board.view.scripts, "{running} {scripts}");
            assert!(board.wait(false) > LOOK / 2);
        }
        see(&mut board, true, true);
        assert_eq!(board.until_ask(false), Some(Duration::ZERO), "od razu po starcie");
        board.take(Ok(agents()), true);
        assert!(board.until_ask(false).unwrap() > EVERY / 2 && board.until_ask(true).unwrap() <= FRESH);
        assert!(board.wait(false) <= LOOK);
    }

    #[test]
    fn what_agents_do_is_asked_often_and_times_seldom() {
        let mut board = Board::default();
        let busy = || vec![Agent { status: Some(Status::Working), since: Some(5), ..agents().remove(0) }];
        see(&mut board, true, true);
        assert!(board.known(false).is_empty());
        board.take(Ok(busy()), true);
        assert!(board.until_ask(false).unwrap() <= LIVE && board.known(false).len() == 1);
        // Minęło pół minuty: czas na krótkie pytanie, a po nim terminy nadal mają swój wiek.
        let ago = Instant::now().checked_sub(LIVE * 2).unwrap();
        (board.tried, board.asked) = (Some(ago), Some(ago));
        assert!(board.until_ask(false).unwrap().is_zero() && !board.known(false).is_empty());
        board.take(Ok(busy()), false);
        assert!(board.tried == Some(ago) && !board.until_ask(false).unwrap().is_zero());
        board.tried = Instant::now().checked_sub(FRESH);
        assert!(board.known(true).is_empty() && !board.known(false).is_empty(), "przy otwarciu okienka terminy mają być świeże");
        // Po długiej przerwie nikt nie uchodzi za pracującego, ale pytamy od razu.
        board.asked = Instant::now().checked_sub(LIVE * 4);
        see(&mut board, true, true);
        assert!(board.view.agents.as_ref().unwrap()[0].status.is_none() && board.until_ask(false).unwrap().is_zero());
        board.take(Ok(busy()), false);
        see(&mut board, true, true);
        assert!(board.view.agents.as_ref().unwrap()[0].status.is_some());
        board.take(Err(Trouble::Silent), false);
        let seen = &board.view.agents.as_ref().unwrap()[0];
        assert!(seen.status.is_none() && seen.since.is_none() && board.until_ask(false).unwrap() > LIVE);
    }

    #[test]
    fn a_server_is_asked_also_without_openbot_here() {
        let link = Link::new("https://example.org/v1/mcp/mcp-a", &"k".repeat(43)).unwrap();
        let mut board = Board { link: Some(link), ..Board::default() };
        board.see(None, false, false, |_| None);
        assert!(board.view.server && !board.view.running && board.until_ask(false) == Some(Duration::ZERO));
        let mut found = agents();
        found[0].status = Some(::openbot::Status::Working);
        board.take(Ok(found), true);
        board.see(None, false, false, |_| None);
        assert!(board.view.agents.is_some(), "samo patrzenie niczego nie zabiera");
        assert!(board.until_ask(false).unwrap() > NEAR && board.until_ask(true).unwrap() <= NEAR && board.wait(true) <= NEAR && board.wait(false) <= LOOK);
        let (now, ago) = (Instant::now(), |gap| Instant::now().checked_sub(gap));
        board.asked = ago(FAR);
        board.see(None, false, false, |_| None);
        let works = |board: &Board| board.view.agents.iter().flatten().any(|agent| agent.status.is_some());
        assert!(works(&board) && board.until_ask(false) == Some(Duration::ZERO), "między pytaniami nadal wiadomo, kto pracuje");
        board.asked = ago(FAR * 3);
        board.see(None, false, false, |_| None);
        assert!(!works(&board));
        board.asked = Some(now);
        board.take(Err(Trouble::Away), true);
        assert!(board.view.agents.is_some() && board.view.trouble == Some(Trouble::Away), "chwilowa przerwa w sieci");
        board.take(Err(Trouble::Refused), true);
        assert!(board.view.agents.is_none());
        for _ in 0..QUICK {
            board.take(Err(Trouble::Refused), true);
        }
        assert!(board.until_ask(false).unwrap() > FRESH && board.until_ask(true).unwrap() <= AGAIN);
    }

    #[test]
    fn a_closed_program_has_no_agents_and_a_new_start_asks_again() {
        let mut board = Board::default();
        see(&mut board, true, true);
        board.take(Ok(agents()), true);
        see(&mut board, true, true);
        assert!(board.view.agents.is_some(), "samo patrzenie niczego nie zabiera");
        see(&mut board, false, true);
        assert!(board.view.agents.is_none() && board.view.version.is_some());
        see(&mut board, true, true);
        assert_eq!(board.until_ask(false), Some(Duration::ZERO));
        board.see(None, true, true, |_| panic!("nie ma czego czytać"));
        assert_eq!(board.view, View::default());
    }

    #[test]
    fn the_version_is_read_only_after_a_change() {
        let mut board = Board::default();
        see(&mut board, true, false);
        board.see(Some(Path::new(EXE)), true, false, |_| panic!("bez zmiany"));
        board.see(Some(Path::new(EXE)), false, false, |_| Some("1.3.0".into()));
        assert_eq!(board.view.version.as_deref(), Some("1.3.0"));
        // Aktualizacja między dwoma spojrzeniami: program cały czas działa, a plik jest nowszy.
        let file = std::env::temp_dir().join(format!("dockyard-openbot-version-{}", std::process::id()));
        std::fs::write(&file, "").unwrap();
        let mut look = |version: &str| {
            board.see(Some(&file), true, false, |_| Some(version.into()));
            board.view.version.clone().unwrap()
        };
        assert_eq!((look("1.3.0"), look("1.4.0")), ("1.3.0".into(), "1.3.0".into()));
        std::fs::File::options().write(true).open(&file).unwrap().set_modified(SystemTime::UNIX_EPOCH).unwrap();
        assert_eq!(look("1.4.0"), "1.4.0");
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn first_failures_are_repeated_soon_and_silence_keeps_the_list() {
        let mut board = Board::default();
        see(&mut board, true, true);
        board.take(Ok(agents()), true);
        board.take(Err(Trouble::Silent), true);
        assert!(board.view.agents.is_some() && board.view.trouble == Some(Trouble::Silent) && board.until_ask(false).unwrap() <= AGAIN);
        board.take(Err(Trouble::Closed), true);
        assert!(board.view.agents.is_none() && board.until_look().is_zero());
        for _ in 0..QUICK {
            board.take(Err(Trouble::Unclear), true);
        }
        assert!(board.until_ask(false).unwrap() > AGAIN);
        board.take(Ok(agents()), true);
        assert_eq!((board.view.trouble, board.failures), (None, 0));
    }

    /// Te słowa czyta `face::openbot`.
    #[test]
    fn the_page_gets_plain_names() {
        let mut board = Board::default();
        see(&mut board, true, true);
        board.take(Ok(agents()), true);
        let view = serde_json::to_value(&board.view).unwrap();
        let routine = serde_json::json!({ "name": null, "active": true, "next": 7 });
        assert_eq!(view, serde_json::json!({ "installed": true, "version": "1.2.3", "running": true, "scripts": true, "agents": [{ "id": "a", "name": "Ada", "status": null, "since": null, "routines": [routine], "unsure": false }], "trouble": null, "server": false }));
        let words = [Trouble::NoNode, Trouble::Closed, Trouble::NotAllowed, Trouble::Silent, Trouble::Refused, Trouble::Away, Trouble::Unclear].map(|one| serde_json::to_value(one).unwrap());
        assert_eq!(words, ["noNode", "closed", "notAllowed", "silent", "refused", "away", "unclear"]);
    }
}
