//! OpenBot na pasku: czy działa, ilu ma agentów i co ruszy jako następne. To osobny program, więc widzimy tylko jego
//! proces i to, co sam mówi swoim poleceniem (`crates/openbot`). Uruchamia go wyłącznie kliknięcie człowieka.

use crate::{config::Store, dock::Dock, hide_popup, launch_on, report, taskbar::Taskbar, win, Popup};
use ::openbot::{Agent, Trouble, FILE, LIMIT};
use controls::program;
use serde::Serialize;
use std::{
    path::Path,
    sync::{
        mpsc::{channel, RecvTimeoutError, Sender},
        Mutex,
    },
    thread,
    time::{Duration, Instant, SystemTime},
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use windows::Win32::Foundation::HWND;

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

pub struct OpenBot {
    /// `None`: jeszcze nikt nie sprawdzał.
    view: Mutex<Option<View>>,
    /// `true`: właśnie otworzyło się okienko.
    wake: Sender<bool>,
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
}

#[derive(Default)]
struct Board {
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
        let asks = running && scripts;
        if !asks || !self.view.running {
            (self.view.agents, self.view.trouble, self.tried, self.asked, self.tells, self.failures) = (None, None, None, None, false, 0);
        }
        // Po przerwie, na przykład po grze na pełnym ekranie, nie wiadomo, kto jeszcze pracuje.
        if self.asked.is_some_and(|at| at.elapsed() > LIVE * 3) {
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
                // Ciszę może tłumaczyć zajęty komputer. Po innych kłopotach stara lista może już być nieprawdą.
                if trouble != Trouble::Silent {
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
        // Starszy OpenBot nie mówi, co kto robi, więc nie ma po co pytać go częściej.
        let now = if self.tells { left(self.asked, LIVE) } else { Duration::MAX };
        self.view.scripts.then(|| self.until_times(opened).min(now))
    }

    fn wait(&self) -> Duration {
        self.until_look().min(self.until_ask(false).unwrap_or(LOOK))
    }
}

fn left(since: Option<Instant>, gap: Duration) -> Duration {
    since.map_or(Duration::ZERO, |at| gap.saturating_sub(at.elapsed()))
}

pub fn start(app: &AppHandle) {
    let (wake, asked) = channel();
    app.manage(OpenBot { view: Mutex::default(), wake });
    let app = app.clone();
    // Pyta tylko ten wątek, więc nigdy nie działają dwa polecenia naraz.
    thread::spawn(move || {
        let mut board = Board::default();
        let mut opened = false;
        loop {
            if is_wanted(&app) {
                if opened || board.until_look().is_zero() {
                    let exe = ::openbot::find();
                    let running = exe.is_some() && program::running().iter().any(|name| name.eq_ignore_ascii_case(FILE));
                    board.see(exe.as_deref(), running, running && ::openbot::scripts_allowed(), ::openbot::version);
                    tell(&app, &board.view);
                }
                if board.until_ask(opened).is_some_and(|wait| wait.is_zero()) {
                    let known = board.known(opened);
                    let whole = known.is_empty();
                    let found = ::openbot::agents(known, LIMIT);
                    board.take(found, whole);
                    tell(&app, &board.view);
                }
            }
            // Po odczekaniu sprawdzamy od nowa, bo w tym czasie okienko mogło się zamknąć, a widget zniknąć.
            opened = if is_wanted(&app) {
                match asked.recv_timeout(board.wait()) {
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
    let open = *app.state::<Dock>().popup.lock().unwrap() == Some(Popup::Openbot);
    open || app.state::<Store>().peek(|config| config.replace_taskbar && config.parts.openbot) && !app.state::<Taskbar>().shown.lock().unwrap().is_empty()
}

/// Strony dowiadują się tylko o zmianach.
fn tell(app: &AppHandle, view: &View) {
    let state = app.state::<OpenBot>();
    let before = state.view.lock().unwrap().replace(view.clone());
    if before.as_ref() != Some(view) {
        let _ = app.emit("openbot", view);
    }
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

#[tauri::command]
pub fn openbot_state(app: AppHandle) -> Option<View> {
    let state = app.state::<OpenBot>();
    let view = state.view.lock().unwrap();
    view.clone()
}

/// Okienko się otworzyło.
#[tauri::command]
pub fn openbot_check(app: AppHandle) {
    wake(&app, true);
}

/// Uruchamia OpenBota. Działający jest tylko jeden, więc drugie uruchomienie wyciąga jego okno na wierzch.
#[tauri::command]
pub async fn openbot_open(window: WebviewWindow) {
    let app = window.app_handle();
    let screen = window.hwnd().ok().and_then(|h| win::screen_of(HWND(h.0)));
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
            assert!(board.wait() > LOOK / 2);
        }
        see(&mut board, true, true);
        assert_eq!(board.until_ask(false), Some(Duration::ZERO), "od razu po starcie");
        board.take(Ok(agents()), true);
        assert!(board.until_ask(false).unwrap() > EVERY / 2 && board.until_ask(true).unwrap() <= FRESH);
        assert!(board.wait() <= LOOK);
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

    /// Te słowa czyta ui/openbot.js.
    #[test]
    fn the_page_gets_plain_names() {
        let mut board = Board::default();
        see(&mut board, true, true);
        board.take(Ok(agents()), true);
        let view = serde_json::to_value(&board.view).unwrap();
        let routine = serde_json::json!({ "name": null, "active": true, "next": 7 });
        assert_eq!(view, serde_json::json!({ "installed": true, "version": "1.2.3", "running": true, "scripts": true, "agents": [{ "id": "a", "name": "Ada", "status": null, "since": null, "routines": [routine], "unsure": false }], "trouble": null }));
        let words = [Trouble::NoNode, Trouble::Closed, Trouble::NotAllowed, Trouble::Silent, Trouble::Unclear].map(|one| serde_json::to_value(one).unwrap());
        assert_eq!(words, ["noNode", "closed", "notAllowed", "silent", "unclear"]);
    }
}
