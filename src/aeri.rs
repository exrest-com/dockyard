//! Aeri (dawniej ytm-rs): osobny program do YouTube Music. Znamy tylko jego plik, okno i to, co sam zgłasza
//! Windowsowi; do jego danych ani konta nie zaglądamy.

use crate::{browsers, shell, taskbar, win, Reply};
use std::{
    collections::HashMap,
    env,
    path::{Path, PathBuf},
    process::Command,
    sync::OnceLock,
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::{w, BOOL},
    Win32::{
        Foundation::{HWND, LPARAM, TRUE},
        System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE},
        UI::WindowsAndMessaging::{EnumWindows, GetWindow, GW_OWNER},
    },
};

pub const ID: &str = "aeri";
pub const NAME: &str = "Aeri";
/// Nazwy folderu, pliku i wpisu w Starcie: nowa i sprzed zmiany nazwy.
const NAMES: [&str; 2] = ["aeri", "ytm-rs"];
/// Wpis instalatora; zna folder także wtedy, gdy człowiek wybrał własny.
const SETUP: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{6E0B7C4A-2D1F-4C8E-9B3A-7F5D1E2A9C40}_is1";
fn not_opened() -> &'static str {
    words::pick("Nie udało się otworzyć Aeri. Spróbuj jeszcze raz.", "Aeri could not be opened. Try again.")
}
/// Tyle ma na pokazanie okna i tyle na schowanie go po krzyżyku.
const SHOWING: Duration = Duration::from_secs(10);
const CLOSING: Duration = Duration::from_secs(3);
const STEP: Duration = Duration::from_millis(100);

/// Plik programu, jeśli jest na tym komputerze.
pub fn path() -> Option<PathBuf> {
    let programs = env::var_os("LOCALAPPDATA").map(|local| Path::new(&local).join("Programs"));
    let usual = programs.and_then(|programs| NAMES.iter().find_map(|name| program_in(&programs.join(name))));
    let set_up = || [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter().find_map(|root| browsers::read(root, SETUP, w!("InstallLocation")));
    usual.or_else(|| program_in(Path::new(&set_up()?))).or_else(in_start)
}

fn program_in(folder: &Path) -> Option<PathBuf> {
    NAMES.iter().map(|name| folder.join(format!("{name}.exe"))).find(|path| path.is_file())
}

/// Czytanie całego Startu trwa, więc tylko raz; świeżo zainstalowany program znajdą wpisy instalatora.
fn in_start() -> Option<PathBuf> {
    static FOUND: OnceLock<Option<PathBuf>> = OnceLock::new();
    let find = || shell::list_apps().ok()?.iter().find_map(|item| start_file(&item.target)).filter(|path| path.is_file());
    FOUND.get_or_init(find).clone()
}

fn start_file(target: &str) -> Option<PathBuf> {
    let file = target.strip_prefix(shell::APPS_FOLDER).map_or(target, |rest| rest.trim_start_matches('\\'));
    is_file(file).then(|| PathBuf::from(file))
}

/// Czy to ścieżka do jego pliku exe.
fn is_file(path: &str) -> bool {
    let file = path.rsplit(['\\', '/']).next().unwrap_or_default().to_lowercase();
    file.strip_suffix(".exe").is_some_and(|name| NAMES.contains(&name))
}

/// Czy ten plik to naprawdę on, a nie inny program o tej samej nazwie. Gdy wiadomo, gdzie jest zainstalowany,
/// liczy się tylko ten folder.
pub fn is_program(exe: &str) -> bool {
    is_file(exe) && path().is_none_or(|known| same_folder(&known, Path::new(exe)))
}

fn same_folder(one: &Path, other: &Path) -> bool {
    let folder = |path: &Path| path.parent()?.canonicalize().ok();
    folder(one).is_some_and(|one| Some(one) == folder(other))
}

/// Czy ten odtwarzacz to on. Dziś Windows zna go po nazwie pliku, bo własnego identyfikatora nie podaje;
/// gdyby zaczął, w którymś członie będzie jego nazwa.
pub fn is_session(app: &str) -> bool {
    app.to_lowercase().split(['.', '\\', '/', '!', '_']).any(|part| NAMES.contains(&part))
}

/// Jego okno, o ile jest na ekranie, zminimalizowane albo na innym pulpicie. Schowanego w zasobniku nie podaje.
pub fn window() -> Option<HWND> {
    let owned = |hwnd| unsafe { GetWindow(hwnd, GW_OWNER) }.is_ok_and(|owner| !owner.is_invalid());
    ours(|hwnd| win::is_visible(hwnd) && !owned(hwnd) && !taskbar::title(hwnd).is_empty())
}

pub fn is_running() -> bool {
    ours(|_| true).is_some()
}

/// Pierwsze od wierzchu okno tego programu, które spełnia warunek.
fn ours(fits: impl Fn(HWND) -> bool) -> Option<HWND> {
    unsafe extern "system" fn collect(hwnd: HWND, param: LPARAM) -> BOOL {
        (*(param.0 as *mut Vec<HWND>)).push(hwnd);
        TRUE
    }
    let mut handles: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&mut handles as *mut Vec<HWND> as isize)) };
    let mut known: HashMap<u32, bool> = HashMap::new();
    handles.into_iter().filter(|hwnd| fits(*hwnd)).find(|hwnd| {
        let pid = win::pid(*hwnd);
        *known.entry(pid).or_insert_with(|| taskbar::process_path(pid).is_some_and(|path| is_file(&path)))
    })
}

/// Pokazuje okno, a w razie potrzeby uruchamia program. Mówi, czy działał już wcześniej.
/// `stopped` kończy czekanie na okno.
pub fn open(stopped: &dyn Fn() -> bool) -> Reply<bool> {
    if let Some(window) = window() {
        win::activate(window);
        return Ok(true);
    }
    let running = is_running();
    let path = path().ok_or(not_opened())?;
    win::claim_foreground();
    // Z zasobnika wyciąga je ponowne uruchomienie: druga kopia tylko prosi pierwszą o pokazanie okna i znika.
    let mut command = Command::new(&path);
    command.current_dir(path.parent().unwrap_or(&path)).spawn().map_err(|e| {
        eprintln!("Aeri: {e}");
        not_opened()
    })?;
    let since = Instant::now();
    while since.elapsed() < SHOWING && !stopped() {
        thread::sleep(STEP);
        if let Some(window) = window() {
            win::activate(window);
            break;
        }
    }
    Ok(running)
}

/// Zamyka okno tak jak krzyżyk. Zależnie od swoich ustawień program kończy pracę albo chowa się do zasobnika.
pub fn close() {
    let Some(window) = window() else { return };
    taskbar::close(window);
    let since = Instant::now();
    while self::window().is_some() && since.elapsed() < CLOSING {
        thread::sleep(STEP);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_session_is_known_by_the_file() {
        for app in ["ytm-rs.exe", "YTM-RS.EXE", "Aeri.exe", "aeri", "app.aerimusic.Aeri", r"C:\Programy\ytm-rs\ytm-rs.exe"] {
            assert!(is_session(app), "{app}");
        }
        for app in ["Chrome", "Spotify.exe", "com.github.th-ch.youtube-music", "aerials.exe", "msedgewebview2.exe", ""] {
            assert!(!is_session(app), "{app}");
        }
    }

    #[test]
    fn only_its_own_file_counts() {
        assert!(is_file(r"C:\Users\Ktoś\AppData\Local\Programs\ytm-rs\ytm-rs.exe") && is_file(r"D:\Aeri\Aeri.exe"));
        // Odinstalowanie leży w tym samym folderze i w tym samym miejscu Startu.
        assert!(!is_file(r"C:\Users\Ktoś\AppData\Local\Programs\ytm-rs\unins000.exe"));
        assert!(!is_file(r"C:\Aeri\inny.exe") && !is_file("aeri") && !is_file(""));
        let start = |id: &str| start_file(&format!("{}\\{id}", shell::APPS_FOLDER));
        assert_eq!(start(r"C:\Gdzieś\ytm-rs.exe"), Some(PathBuf::from(r"C:\Gdzieś\ytm-rs.exe")));
        assert_eq!(start("com.github.th-ch.youtube-music"), None);
    }

    #[test]
    fn found_in_a_folder_under_both_names() {
        let folder = env::temp_dir().join(format!("dockyard-aeri-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        assert_eq!(program_in(&folder), None);
        for name in ["ytm-rs.exe", "aeri.exe"] {
            std::fs::write(folder.join(name), "").unwrap();
            assert_eq!(program_in(&folder), Some(folder.join(name)), "nowa nazwa wygrywa");
        }
        let shouted = PathBuf::from(folder.to_string_lossy().to_uppercase()).join("ytm-rs.exe");
        assert!(same_folder(&folder.join("aeri.exe"), &shouted), "wielkość liter nic nie znaczy");
        assert!(!same_folder(&folder.join("aeri.exe"), &env::temp_dir().join("aeri.exe")), "ta sama nazwa gdzie indziej");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
