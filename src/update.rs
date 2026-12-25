//! Aktualizacje: nowa wersja czeka w wydaniach na GitHubie, a po kliknięciu program pobiera ją, sprawdza,
//! podmienia własny plik i uruchamia się od nowa. Bez kliknięcia nigdy nic nie instaluje.

mod swap;

use crate::Reply;
use github::{Bounds, Gh, Release, Trouble};
use serde::Serialize;
use std::{
    env, process,
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        mpsc::{channel, Sender},
        Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use swap::{explain, Place};
use tauri::{async_runtime::spawn_blocking, AppHandle, Emitter, Manager};
use windows::Win32::{
    Foundation::CloseHandle,
    System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE},
};

const REPO: &str = "exrest-com/dockyard";
/// Pod taką nazwą wydaje go narzedzia/wydaj.ps1.
const FILE: &str = "Dockyard.exe";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const LABEL: &str = "center";

/// Pytanie do nowego pliku: czy to ta wersja. Odpowiada kodem wyjścia, bez okien.
const ASK: &str = "--wersja";
/// Nowa wersja dostaje numer procesu starej, na której koniec ma poczekać.
const AFTER: &str = "--po";

/// Tuż po starcie komputera i tak nie ma jeszcze sieci.
const SOON: Duration = Duration::from_secs(45);
const EVERY: Duration = Duration::from_secs(12 * 60 * 60);
/// Kiedy próbować znowu, jeśli się nie udało.
const AGAIN: Duration = Duration::from_secs(60 * 60);
/// Przy otwarciu Centrum wynik młodszy niż tyle jest dość świeży.
const FRESH: Duration = Duration::from_secs(10 * 60);

/// Tyle znaków opisu wydania pokazuje Centrum.
const NOTES: usize = 4000;
/// Program ma kilka megabajtów. Dużo większy plik to pomyłka.
const LARGEST: u64 = 200 * 1024 * 1024;
const SILENCE: Duration = Duration::from_secs(60);
const DOWNLOAD: Duration = Duration::from_secs(20 * 60);
/// Pierwsze uruchomienie bywa wolne, bo plik ogląda antywirus.
const TRIAL: Duration = Duration::from_secs(20);
const FAREWELL: Duration = Duration::from_secs(20);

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
            trouble: self.trouble.clone(),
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
        (self.busy, self.trouble) = (Some(Busy { done: 0, total: found.file.size }), None);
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

pub fn start(app: &AppHandle) {
    let (wake, woken) = channel();
    app.manage(Update { board: Mutex::default(), wake, files: Mutex::default(), leaving: AtomicBool::new(false) });
    if cfg!(debug_assertions) {
        return; // kopia do prób nie pyta sama i nie rusza plików
    }
    let app = app.clone();
    thread::spawn(move || {
        let mut pause = SOON;
        loop {
            let _ = woken.recv_timeout(pause);
            // Skoro działamy, stary plik nie jest już potrzebny.
            if let (Ok(_files), Ok(place)) = (app.state::<Update>().files.try_lock(), Place::ours()) {
                place.sweep();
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
    let _ = app.emit_to(LABEL, "update", board.view());
}

fn check(app: &AppHandle, asked: bool) -> bool {
    let found = Gh::find().and_then(|gh| github::latest(&gh, REPO, FILE)).map_err(say).and_then(newer);
    let fine = found.is_ok();
    change(app, |board| board.take(found, asked));
    fine
}

/// Zostawia tylko wydanie nowsze od tej wersji.
fn newer(release: Option<Release>) -> Reply<Option<Found>> {
    let Some(release) = release else { return Ok(None) };
    let Some(version) = numbers(&release.tag).filter(|version| Some(*version) > numbers(VERSION)) else { return Ok(None) };
    let version = version.map(|part| part.to_string()).join(".");
    let notes = release.notes.chars().take(NOTES).collect();
    let Some(file) = release.file else {
        return Err(format!("Wersja {version} nie ma jeszcze pliku programu. Spróbuj później."));
    };
    Ok(Some(Found { news: News { version, notes, when: release.when }, file }))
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
            change(&app, |board| (board.busy, board.trouble) = (None, Some(message)));
        }
    });
    Ok(())
}

fn install(app: &AppHandle, found: &Found) -> Reply<()> {
    let state = app.state::<Update>();
    let _files = state.files.lock().unwrap();
    let place = Place::ours()?;
    let result = prepare(app, &place, found).and_then(|()| {
        let old = place.swap(&digits(&github::now()))?;
        let started = swap::quiet(place.exe()).args([AFTER, &process::id().to_string()]).spawn();
        started.map(drop).or_else(|e| place.restore(&old).and(Err(explain(e))))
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
        drop(state.files.lock());
    }
}

/// Kod wyjścia dla starej wersji, która sprawdza nowy plik przed podmianą. `None` przy zwykłym uruchomieniu.
pub fn introduce() -> Option<i32> {
    answer(env::args().skip(1))
}

fn answer(mut args: impl Iterator<Item = String>) -> Option<i32> {
    (args.next()? == ASK).then(|| i32::from(args.next().as_deref() != Some(VERSION)))
}

/// Dwa Dockyardy naraz nie mogą działać, więc nowy czeka, aż stary zapisze swoje i skończy.
pub fn wait_for_former() {
    if let Some(pid) = former(env::args().skip(1)) {
        ended(pid, FAREWELL);
    }
}

fn former(mut args: impl Iterator<Item = String>) -> Option<u32> {
    args.next().filter(|arg| arg == AFTER)?;
    args.next()?.parse().ok()
}

/// Czeka na koniec procesu. Gdy go już nie ma, nie ma też na co czekać.
fn ended(pid: u32, limit: Duration) {
    unsafe {
        if let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(process, limit.as_millis() as u32);
            let _ = CloseHandle(process);
        }
    }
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
    fn waits_for_the_end_of_the_former_one() {
        let ask = |args: &[&str]| former(args.iter().map(|arg| arg.to_string()));
        assert_eq!((ask(&[AFTER, "12"]), ask(&[AFTER, "x"]), ask(&[AFTER]), ask(&["--guard", "12"])), (Some(12), None, None, None));

        let mut command = swap::quiet("cmd.exe".as_ref());
        let mut program = command.args(["/d", "/q", "/k"]).stdin(process::Stdio::piped()).spawn().unwrap();
        ended(program.id(), Duration::from_millis(200));
        assert!(program.try_wait().unwrap().is_none());
        drop(program.stdin.take());
        ended(program.id(), FAREWELL);
        assert!(program.try_wait().unwrap().is_some());
    }

    #[test]
    fn name_of_the_old_file_carries_the_time() {
        assert_eq!(digits("2026-12-25T07:06:00Z"), "20261225070600");
    }
}
