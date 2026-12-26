//! Limity Claude na pasku: ile poszło z okna pięciu godzin i z tygodnia. Liczby podaje Claude Code (`chat::usage`),
//! a że każde jego uruchomienie kosztuje chwilę pracy procesora, pytamy rzadko i tylko wtedy, gdy ktoś chce je widzieć.

use crate::{config::Store, dock::Dock, taskbar::Taskbar, Popup};
use chat::usage::{self, Trouble, Usage};
use serde::Serialize;
use std::{
    sync::{
        mpsc::{channel, Sender},
        Mutex,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter, Manager};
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
/// Po udanej odpowiedzi „Sprawdź teraz” dopiero po takiej chwili uruchamia Claude Code jeszcze raz.
const GAP: Duration = Duration::from_secs(10);

pub struct Limits {
    board: Mutex<Board>,
    wake: Sender<Ask>,
}

enum Ask {
    /// Coś się zmieniło, więc trzeba na nowo policzyć, kiedy pytać.
    Look,
    Now,
}

#[derive(Default)]
struct Board {
    usage: Option<Usage>,
    trouble: Option<Trouble>,
    /// Kiedy przyszły liczby, w sekundach od 1970 roku.
    seen: Option<u64>,
    /// Ostatnie pytanie, także nieudane.
    tried: Option<(Instant, u64)>,
    /// Ile razy z rzędu się nie udało.
    failures: u32,
    busy: bool,
}

/// To samo dla paska i okienka.
#[derive(Clone, Serialize)]
pub struct View {
    usage: Option<Usage>,
    trouble: Option<Trouble>,
    seen: Option<u64>,
    busy: bool,
}

impl Board {
    fn view(&self) -> View {
        View { usage: self.usage.clone(), trouble: self.trouble, seen: self.seen, busy: self.busy }
    }

    fn take(&mut self, found: Result<Usage, Trouble>, now: u64) {
        self.busy = false;
        match found {
            Ok(usage) => (self.usage, self.trouble, self.seen, self.failures) = (Some(usage), None, Some(now), 0),
            Err(trouble) => {
                self.trouble = Some(trouble);
                self.failures = self.failures.saturating_add(1);
                // Bez konta stare liczby są już nieprawdą. Przy innych kłopotach to ostatnie, co wiadomo.
                if matches!(trouble, Trouble::Missing | Trouble::SignedOut | Trouble::NoLimits) {
                    (self.usage, self.seen) = (None, None);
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

pub fn start(app: &AppHandle) {
    let (wake, asked) = channel();
    app.manage(Limits { board: Mutex::default(), wake });
    let app = app.clone();
    // Pyta tylko ten wątek, więc nigdy nie działają dwa programy naraz.
    thread::spawn(move || loop {
        let ask = if wanted(&app) {
            let watched = is_watched(&app);
            let wait = app.state::<Limits>().board.lock().unwrap().wait(watched);
            if wait.is_zero() {
                Ask::Now
            } else {
                // Po odczekaniu liczymy od nowa, bo w tym czasie okienko mogło się zamknąć, a widget zniknąć.
                asked.recv_timeout(wait).unwrap_or(Ask::Look)
            }
        } else {
            let Ok(ask) = asked.recv() else { return };
            ask
        };
        if let Ask::Now = ask {
            check(&app);
            while asked.try_recv().is_ok() {} // kto pytał w tym czasie, ma już odpowiedź
        }
    });
}

/// Czy ktokolwiek chce widzieć te liczby. Bez tego program nie pyta wcale.
fn wanted(app: &AppHandle) -> bool {
    popup_open(app) || app.state::<Store>().peek(|config| config.replace_taskbar && config.parts.limits)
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

fn check(app: &AppHandle) {
    let state = app.state::<Limits>();
    let change = |change: &dyn Fn(&mut Board)| {
        let view = {
            let mut board = state.board.lock().unwrap();
            change(&mut board);
            board.view()
        };
        let _ = app.emit("limits", view);
    };
    change(&|board| board.busy = true);
    // Pusty folder, żeby Claude Code nie czytał niczego obok naszego programu.
    let found = match app.path().app_local_data_dir() {
        // Claude Code odpowiedziałby wtedy starymi liczbami i nie powiedziałby, że są stare.
        _ if is_offline() => Err(Trouble::Offline),
        Ok(data) => usage::read(None, &data.join("limity"), usage::LIMIT),
        Err(_) => Err(Trouble::Silent),
    };
    change(&|board| {
        let now = clock();
        board.take(found.clone(), now);
        board.tried = Some((Instant::now(), now));
    });
}

/// Tylko gdy Windows mówi to wprost. Przy każdej wątpliwości lepiej zapytać.
fn is_offline() -> bool {
    match NetworkInformation::GetInternetConnectionProfile() {
        Ok(profile) => profile.GetNetworkConnectivityLevel().is_ok_and(|level| level == NetworkConnectivityLevel::None),
        Err(reason) => reason.code().is_ok(), // pusta odpowiedź: żadnego połączenia
    }
}

/// Pasek się pokazał albo schował, a widget włączono lub wyłączono.
pub fn look(app: &AppHandle) {
    if let Some(limits) = app.try_state::<Limits>() {
        let _ = limits.wake.send(Ask::Look);
    }
}

#[tauri::command]
pub fn limits_state(app: AppHandle) -> View {
    app.state::<Limits>().board.lock().unwrap().view()
}

/// Okienko się otworzyło albo (`now`) ktoś kliknął „Sprawdź teraz”.
#[tauri::command]
pub fn limits_check(app: AppHandle, now: bool) {
    let limits = app.state::<Limits>();
    let due = limits.board.lock().unwrap().is_due(now);
    let _ = limits.wake.send(if due { Ask::Now } else { Ask::Look });
}

#[cfg(test)]
mod tests {
    use super::*;
    use chat::usage::Window;

    const MINUTE: Duration = Duration::from_secs(60);

    fn usage(resets: u64) -> Usage {
        Usage { plan: Some("Pro"), session: Some(Window { used: Some(4.0), resets: Some(resets) }), week: None, models: vec![], warning: 75.0, critical: 90.0 }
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
        board.take(Ok(usage(1000)), 940);
        board.tried = Some((Instant::now(), 940));
        assert!(board.wait(true) <= MINUTE + AFTER_RESET && board.wait(true) > MINUTE);
        // Limit już się odnowił, a odpowiedź nadal podaje stary termin.
        board.tried = Some((Instant::now(), 1010));
        assert!(board.wait(true) > 4 * MINUTE);
    }

    #[test]
    fn old_numbers_stay_only_while_they_can_be_true() {
        let mut board = Board::default();
        board.take(Ok(usage(1000)), 900);
        board.take(Err(Trouble::Offline), 950);
        assert!(board.usage.is_some() && board.seen == Some(900) && board.trouble == Some(Trouble::Offline) && board.failures == 1);
        board.take(Err(Trouble::SignedOut), 960);
        assert!(board.usage.is_none() && board.seen.is_none() && board.failures == 2);
        board.take(Ok(usage(2000)), 970);
        assert!(board.trouble.is_none() && board.failures == 0 && board.seen == Some(970));
    }

    #[test]
    fn a_click_does_not_start_it_twice_in_a_row_and_the_internet_is_not_awaited_for_an_hour() {
        let mut board = Board::default();
        assert!(board.is_due(true) && board.is_due(false));
        board.take(Ok(usage(9000)), 900);
        board.tried = Some((Instant::now(), 900));
        assert!(!board.is_due(true) && !board.is_due(false));
        board.take(Err(Trouble::Offline), 950);
        assert!(board.is_due(true) && !board.is_due(false));
        board.failures = 9;
        assert!(board.wait(true) <= EVERY && board.wait(false) <= RARELY);
        board.trouble = Some(Trouble::Missing);
        assert!(board.wait(true) > EVERY);
    }

    /// Te słowa czyta ui/limits-words.js.
    #[test]
    fn the_page_gets_plain_names() {
        let board = Board { usage: Some(usage(1000)), trouble: Some(Trouble::SignedOut), ..Board::default() };
        let view = serde_json::to_value(board.view()).unwrap();
        assert_eq!(view["trouble"], "signedOut");
        assert_eq!(view["usage"]["session"], serde_json::json!({ "used": 4.0, "resets": 1000 }));
    }
}
