//! Aktualizacje: nowa wersja czeka w wydaniach na GitHubie, a po kliknięciu program pobiera ją, sprawdza,
//! podmienia własny plik i uruchamia się od nowa. Bez kliknięcia nigdy nic nie instaluje.

mod notes;
mod nurse;
mod swap;

use crate::{center_window, dock::Dock, open_soon, spare, win::{self, Cover}, Popup, Reply};
use github::{Bounds, Gh, Release, Trouble};
use serde::Serialize;
use std::{
    env,
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        mpsc::{channel, Sender},
        Mutex, TryLockError,
    },
    thread,
    time::{Duration, Instant},
};
use notes::Note;
pub use nurse::alive;
use swap::{explain, Place};
use tauri::{async_runtime::spawn_blocking, AppHandle, Emitter, Manager};

const REPO: &str = "exrest-com/dockyard";
/// Pod taką nazwą wydaje go tools/release.ps1.
const FILE: &str = "Dockyard.exe";
const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Okienko i duże okno Centrum.
const LABELS: [&str; 2] = ["center", center_window::LABEL];

/// Pytanie do nowego pliku: czy to ta wersja. Odpowiada kodem wyjścia, bez okien.
const ASK: &str = "--wersja";

/// Tuż po starcie komputera i tak nie ma jeszcze sieci.
const SOON: Duration = Duration::from_secs(45);
const EVERY: Duration = Duration::from_secs(12 * 60 * 60);
/// Kiedy próbować znowu, jeśli się nie udało.
const AGAIN: Duration = Duration::from_secs(60 * 60);
/// Przy otwarciu Centrum wynik młodszy niż tyle jest dość świeży.
const FRESH: Duration = Duration::from_secs(10 * 60);

/// Tyle znaków opisu wydania pokazuje Centrum.
const NOTES: usize = 4000;
/// Nagłówek polskiej części w `docs/releases`; pilnuje go też `tools/release.ps1`.
const POLISH: &str = "## Po polsku";
/// Program ma kilka megabajtów. Dużo większy plik to pomyłka.
const LARGEST: u64 = 200 * 1024 * 1024;
const SILENCE: Duration = Duration::from_secs(60);
const DOWNLOAD: Duration = Duration::from_secs(20 * 60);
/// Pierwsze uruchomienie bywa wolne, bo plik ogląda antywirus.
const TRIAL: Duration = Duration::from_secs(20);
/// Tyle zamykany program czeka na dokończenie podmiany.
const FAREWELL: Duration = Duration::from_secs(15);

const LEAVING: &str = "Dockyard właśnie się zamyka.";

pub struct Update {
    board: Mutex<Board>,
    wake: Sender<()>,
    /// Zajęte, dopóki coś się dzieje z plikami programu.
    files: Mutex<()>,
    leaving: AtomicBool,
}

#[derive(Default)]
struct Board {
    found: Option<Found>,
    /// Ostatnia próba, także nieudana.
    tried: Option<Instant>,
    checked: bool,
    busy: Option<Busy>,
    trouble: Option<String>,
    /// Wersja, która nie wstała.
    fallen: Option<String>,
}

/// Wersja nowsza od naszej.
#[derive(Clone, Debug, PartialEq)]
struct Found {
    news: News,
    file: github::File,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct News {
    version: String,
    notes: String,
    when: String,
    /// Wydania pominięte po drodze, od najnowszego.
    older: Vec<Note>,
}

/// Bajty. Gdy `done` dojdzie do `total`, zostaje sprawdzenie pliku i podmiana.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
struct Busy {
    done: u64,
    total: u64,
}

/// Stan dla Centrum.
#[derive(Clone, Debug, Serialize)]
pub struct View {
    version: &'static str,
    available: Option<News>,
    /// Czy od uruchomienia udało się choć raz sprawdzić.
    checked: bool,
    busy: Option<Busy>,
    trouble: Option<String>,
}

impl Board {
    fn view(&self) -> View {
        View {
            version: VERSION,
            available: self.found.as_ref().map(|found| found.news.clone()),
            checked: self.checked,
            busy: self.busy,
            trouble: self.trouble.clone().or_else(|| {
                self.fallen.as_ref().map(|version| format!("Wersja {version} nie uruchomiła się na tym komputerze, więc wróciła poprzednia."))
            }),
        }
    }

    /// `asked` znaczy, że człowiek czeka na odpowiedź. O kłopotach w tle nikt nie musi wiedzieć.
    fn take(&mut self, result: Reply<Option<Found>>, asked: bool) {
        self.tried = Some(Instant::now());
        if self.busy.is_some() {
            return; // właśnie trwa podmiana i to ona ma głos
        }
        match result {
            Ok(found) => (self.found, self.checked, self.trouble) = (found, true, None),
            Err(message) if asked => self.trouble = Some(message),
            Err(_) => {}
        }
    }

    /// Drugie kliknięcie nie zaczyna drugiej podmiany.
    fn begin(&mut self) -> Option<Found> {
        let found = self.found.clone().filter(|_| self.busy.is_none())?;
        (self.busy, self.trouble, self.fallen) = (Some(Busy { done: 0, total: found.file.size }), None, None);
        Some(found)
    }

    /// `true`, gdy zmieniło się coś, co widać: pełny procent.
    fn progress(&mut self, now: u64) -> bool {
        let Some(Busy { done, total }) = &mut self.busy else { return false };
        let percent = |done: u64| done * 100 / (*total).max(1);
        let moved = percent(now) != percent(*done) || now == *total && *done != now;
        *done = now;
        moved
    }
}

/// Po aktualizacji samo otwiera się Centrum z listą zmian. W trakcie gry na pełnym ekranie niczego nie zasłania:
/// lista czeka wtedy na następne otwarcie. Liczy się ekran, na którym Centrum by stanęło, a nie to, czy pasek widać gdziekolwiek.
fn welcome(app: &AppHandle) {
    /// Pierwsza strona pokazuje się zwykle po sekundzie.
    const PATIENCE: Duration = Duration::from_secs(20);
    spare::note(app, LABELS[0], serde_json::json!({ "news": true }));
    let app = app.clone();
    thread::spawn(move || {
        let since = Instant::now();
        while since.elapsed() < PATIENCE {
            thread::sleep(Duration::from_millis(500));
            let free = || win::primary_screen().is_some_and(|screen| win::cover(&screen.work, &screen.monitor) != Cover::Fullscreen);
            if nurse::is_alive() && free() {
                // Otwartego już okienka nie zamykamy.
                if app.state::<Dock>().popup.lock().unwrap().is_none() {
                    open_soon(&app, Popup::Center);
                }
                return;
            }
        }
    });
}

pub fn start(app: &AppHandle) {
    if nurse::updated() {
        welcome(app);
    }
    let (wake, woken) = channel();
    let board = Board { fallen: nurse::fallen(), ..Board::default() };
    app.manage(Update { board: Mutex::new(board), wake, files: Mutex::default(), leaving: AtomicBool::new(false) });
    if cfg!(debug_assertions) {
        return; // kopia do prób nie pyta sama i nie rusza plików
    }
    let app = app.clone();
    thread::spawn(move || {
        let mut pause = SOON;
        loop {
            let _ = woken.recv_timeout(pause);
            // Skoro działamy, stary plik nie jest już potrzebny.
            if nurse::is_alive() {
                if let (Ok(_files), Ok(place)) = (app.state::<Update>().files.try_lock(), Place::ours()) {
                    place.sweep();
                }
            }
            pause = if check(&app, false) { EVERY } else { AGAIN };
            while woken.try_recv().is_ok() {}
        }
    });
}

fn change<T>(app: &AppHandle, how: impl FnOnce(&mut Board) -> T) -> T {
    let state = app.state::<Update>();
    let mut board = state.board.lock().unwrap();
    let result = how(&mut board);
    tell(app, &board);
    result
}

/// Dostaje stan spod blokady, więc wiadomości idą w kolejności zmian.
fn tell(app: &AppHandle, board: &Board) {
    for label in LABELS {
        let _ = app.emit_to(label, "update", board.view());
    }
}

fn look() -> Reply<Option<Found>> {
    let gh = Gh::find().map_err(say)?;
    let mut found = github::latest(&gh, REPO, FILE).map_err(say).and_then(newer)?;
    if let Some(Found { news, .. }) = &mut found {
        // Bez opisów pominiętych wersji też da się zaktualizować.
        news.older = github::releases(&gh, REPO).map(|all| notes::between(&all, VERSION, &news.version)).unwrap_or_default();
    }
    Ok(found)
}

fn check(app: &AppHandle, asked: bool) -> bool {
    let found = look();
    let fine = found.is_ok();
    change(app, |board| board.take(found, asked));
    fine
}

/// Zostawia tylko wydanie nowsze od tej wersji.
fn newer(release: Option<Release>) -> Reply<Option<Found>> {
    let Some(release) = release else { return Ok(None) };
    let Some(version) = numbers(&release.tag).filter(|version| Some(*version) > numbers(VERSION)) else { return Ok(None) };
    let version = version.map(|part| part.to_string()).join(".");
    let notes = polish(&release.notes).chars().take(NOTES).collect();
    let Some(file) = release.file else {
        return Err(format!("Wersja {version} nie ma jeszcze pliku programu. Spróbuj później."));
    };
    Ok(Some(Found { news: News { version, notes, when: release.when, older: Vec::new() }, file }))
}

/// Polska część opisu wydania. Na GitHubie stoi pod angielską, a gdy jej nie ma, zostaje cały opis.
fn polish(notes: &str) -> &str {
    let mut end = 0;
    let start = notes.split_inclusive('\n').find_map(|line| {
        end += line.len();
        (line.trim() == POLISH).then_some(end)
    });
    notes[start.unwrap_or(0)..].trim()
}

/// `v0.10.0` → `[0, 10, 0]`; `None` dla wszystkiego, co nie jest zwykłą wersją.
fn numbers(tag: &str) -> Option<[u64; 3]> {
    let parts: Option<Vec<u64>> = tag.strip_prefix('v').unwrap_or(tag).split('.').map(|part| part.parse().ok()).collect();
    parts?.try_into().ok()
}

fn say(trouble: Trouble) -> String {
    match trouble {
        Trouble::Missing => "Do aktualizacji potrzebny jest bezpłatny program GitHub CLI.".into(),
        Trouble::SignedOut => "GitHub CLI nie jest zalogowany. Zaloguj się w okienku GitHub.".into(),
        Trouble::Offline => "Brak połączenia z GitHubem. Spróbuj za chwilę.".into(),
        Trouble::Other(message) => message,
    }
}

#[tauri::command]
pub async fn update_state(app: AppHandle) -> View {
    let state = app.state::<Update>();
    let board = state.board.lock().unwrap();
    if board.tried.is_none_or(|at| at.elapsed() > FRESH) {
        let _ = state.wake.send(());
    }
    board.view()
}

/// Co jest w tej wersji i we wcześniejszych. Bez sieci.
#[tauri::command]
pub async fn update_history() -> Vec<Note> {
    notes::kept(VERSION)
}

#[tauri::command]
pub async fn update_check(app: AppHandle) -> Reply<()> {
    spawn_blocking(move || check(&app, true)).await.map(drop).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn update_install(app: AppHandle) -> Reply<()> {
    if cfg!(debug_assertions) {
        return Err("Wersja do prób się nie aktualizuje.".into());
    }
    let Some(found) = change(&app, Board::begin) else { return Ok(()) };
    thread::spawn(move || {
        if let Err(message) = install(&app, &found) {
            // Mogło się nie udać dlatego, że wydanie w międzyczasie się zmieniło.
            let leaving = app.state::<Update>().leaving.load(SeqCst);
            let fresh = if leaving { Err(message.clone()) } else { look() };
            change(&app, |board| {
                if let Ok(found) = fresh {
                    board.found = found;
                }
                (board.busy, board.trouble) = (None, Some(message));
            });
        }
    });
    Ok(())
}

fn install(app: &AppHandle, found: &Found) -> Reply<()> {
    let state = app.state::<Update>();
    let _files = state.files.lock().unwrap();
    crate::files::finished()?;
    let place = Place::ours()?;
    let result = prepare(app, &place, found).and_then(|()| {
        crate::files::finished()?; // pobieranie trwa, a człowiek w tym czasie pracuje
        let old = place.swap(&digits(&github::now()))?;
        // Nową wersję uruchamia stary plik, gdy my już skończymy.
        let sent = match state.leaving.load(SeqCst) {
            true => Err(LEAVING.into()),
            false => nurse::send(&old, place.exe(), &found.news.version).map_err(explain),
        };
        sent.or_else(|message| place.restore(&old).and(Err(message)))
    });
    result.inspect_err(|_| place.discard())?;
    app.exit(0); // odtąd jak po „Zamknij Dockyard”
    Ok(())
}

/// Pobiera nowy plik i upewnia się, że to właściwy program i że się uruchamia.
fn prepare(app: &AppHandle, place: &Place, found: &Found) -> Reply<()> {
    let state = app.state::<Update>();
    let leaving = || state.leaving.load(SeqCst);
    let github::File { path, size, digest } = &found.file;
    let sum = digest.as_deref().and_then(|digest| digest.strip_prefix("sha256:"));
    let sum = sum.ok_or("Nie da się sprawdzić, czy plik tego wydania jest prawdziwy, więc nic się nie zmieniło.")?;
    if *size > LARGEST {
        return Err("Plik tego wydania jest podejrzanie duży, więc nic się nie zmieniło.".into());
    }
    let mut seen = |done| {
        let mut board = state.board.lock().unwrap();
        if board.progress(done) {
            tell(app, &board);
        }
        !leaving()
    };
    let gh = Gh::find().map_err(say)?;
    let bounds = Bounds { size: *size, silence: SILENCE, whole: DOWNLOAD };
    let got = gh.save(path, place.create()?, bounds, &mut seen).map_err(say)?;
    seen(got);
    place.verify(*size, sum)?;
    match swap::passes(&place.fresh(), &[ASK, &found.news.version], TRIAL, leaving) {
        _ if leaving() => Err(LEAVING.into()),
        Ok(true) => Ok(()),
        Ok(false) => Err("Nowa wersja nie działa na tym komputerze, więc zostaje obecna.".into()),
        Err(_) => Err("Windows nie pozwolił uruchomić nowej wersji, więc zostaje obecna.".into()),
    }
}

fn digits(time: &str) -> String {
    time.chars().filter(char::is_ascii_digit).collect()
}

/// Program się kończy: pobieranie ma się przerwać, a zaczęta podmiana dojść do końca.
pub fn leave(app: &AppHandle) {
    if let Some(state) = app.try_state::<Update>() {
        state.leaving.store(true, SeqCst);
        let since = Instant::now();
        while matches!(state.files.try_lock(), Err(TryLockError::WouldBlock)) && since.elapsed() < FAREWELL {
            thread::sleep(Duration::from_millis(50));
        }
    }
}

/// Role bez okien: odpowiedź dla starej wersji, która sprawdza nowy plik, i opiekun podmiany.
/// Zwraca kod wyjścia, a przy zwykłym uruchomieniu `None`.
pub fn introduce() -> Option<i32> {
    if env::args().nth(1).as_deref() == Some(nurse::NURSE) {
        return Some(nurse::attend(env::args().skip(2)).map_or(1, |()| 0));
    }
    answer(env::args().skip(1))
}

fn answer(mut args: impl Iterator<Item = String>) -> Option<i32> {
    (args.next()? == ASK).then(|| i32::from(args.next().as_deref() != Some(VERSION)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str) -> Release {
        let file = github::File { path: "a".into(), size: 1000, digest: None };
        Release { tag: tag.into(), notes: "- nowe".into(), when: "2026-12-25T10:00:00Z".into(), file: Some(file) }
    }

    fn found(tag: &str) -> Option<Found> {
        newer(Some(release(tag))).unwrap()
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        assert_eq!(numbers("v0.10.0"), Some([0, 10, 0]));
        assert!(numbers("v0.10.0") > numbers("0.9.12") && numbers("1.0.0") > numbers("0.99.99"));
        for odd in ["", "v", "1.2", "1.2.3.4", "1.2.3-beta", "najnowsza", "v1.2.x"] {
            assert_eq!(numbers(odd), None, "{odd}");
        }
        assert!(numbers(VERSION).is_some());
    }

    #[test]
    fn only_a_newer_release_waits() {
        for tag in [VERSION, "v0.0.9", "proba"] {
            assert_eq!(found(tag), None, "{tag}");
        }
        assert_eq!(newer(None), Ok(None));
        assert_eq!(found("v999.0.10").unwrap().news.version, "999.0.10");
        let unfinished = Release { file: None, ..release("v999.0.0") };
        assert!(newer(Some(unfinished)).unwrap_err().contains("999.0.0"));
        let old = Release { file: None, ..release("v0.0.1") };
        assert_eq!(newer(Some(old)), Ok(None));
    }

    #[test]
    fn center_shows_only_the_polish_notes() {
        for end in ["\n", "\r\n"] {
            let notes = ["- New menu, ## Po polsku", "", "## Po polsku", "", "- Nowe menu", "- Żółw"].join(end);
            assert_eq!(polish(&notes), format!("- Nowe menu{end}- Żółw"));
        }
        assert_eq!(polish("- stary opis\n"), "- stary opis");
        assert_eq!(polish("- New\n## Po polsku"), "");
        let long = Release { notes: format!("{}\n## Po polsku\n- krótko", "x".repeat(NOTES * 2)), ..release("v999.0.0") };
        assert_eq!(newer(Some(long)).unwrap().unwrap().news.notes, "- krótko");
        // Opisy leżące w projekcie mają obie części.
        for file in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/docs/releases")).unwrap() {
            let text = std::fs::read_to_string(file.unwrap().path()).unwrap();
            assert!(!polish(&text).is_empty() && polish(&text).len() < text.trim().len());
        }
    }

    #[test]
    fn only_a_person_who_asked_hears_about_trouble() {
        let mut board = Board::default();
        board.take(Err("brak sieci".into()), false);
        assert!(board.tried.is_some() && !board.checked && board.trouble.is_none());
        board.take(Ok(found("v999.0.0")), false);
        board.take(Err("brak sieci".into()), true);
        let view = board.view();
        assert_eq!((view.trouble.as_deref(), view.checked, view.available.unwrap().version.as_str()), (Some("brak sieci"), true, "999.0.0"));
        board.take(Ok(None), false);
        assert!(board.trouble.is_none() && board.found.is_none());
    }

    #[test]
    fn second_click_does_not_start_again() {
        let mut board = Board::default();
        assert_eq!(board.begin(), None);
        board.take(Ok(found("v999.0.0")), true);
        assert!(board.begin().is_some() && board.begin().is_none());
        // Sprawdzanie, które skończyło się w trakcie, niczego nie zmienia.
        board.take(Ok(None), true);
        assert!(board.found.is_some() && board.busy.is_some());
    }

    #[test]
    fn progress_is_told_once_per_percent() {
        let mut board = Board::default();
        assert!(!board.progress(5));
        board.take(Ok(found("v999.0.0")), true);
        board.begin();
        let told: Vec<u64> = (0..=1000).filter(|done| board.progress(*done)).collect();
        assert_eq!((told.len(), told[0], told[99]), (100, 10, 1000));
        assert!(!board.progress(1000));
    }

    #[test]
    fn answers_only_to_its_own_version() {
        let ask = |args: &[&str]| answer(args.iter().map(|arg| arg.to_string()));
        assert_eq!(ask(&[ASK, VERSION]), Some(0));
        assert_eq!(ask(&[ASK, "999.0.0"]), Some(1));
        assert_eq!(ask(&[ASK]), Some(1));
        assert_eq!(ask(&[]), None);
        assert_eq!(ask(&["--autostart", ASK, VERSION]), None);
    }

    #[test]
    fn a_fallen_version_is_told_until_the_next_try() {
        let mut board = Board { fallen: Some("0.2.0".into()), ..Board::default() };
        board.take(Ok(found("v999.0.0")), false);
        assert!(board.view().trouble.unwrap().contains("0.2.0"));
        board.begin();
        assert_eq!(board.view().trouble, None);
    }

    #[test]
    fn name_of_the_old_file_carries_the_time() {
        assert_eq!(digits("2026-12-25T07:06:00Z"), "20261225070600");
    }
}
