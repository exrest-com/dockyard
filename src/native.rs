//! Systemowy pasek zadań: ukrywanie i — co ważniejsze — pewne przywracanie.

use crate::{autohide, win};
use std::{
    env,
    os::windows::process::CommandExt,
    process::{self, Command},
    sync::atomic::{AtomicBool, Ordering::SeqCst},
    time::Duration,
};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::{CloseHandle, HWND},
        System::Threading::{
            CreateMutexW, OpenMutexW, OpenProcess, WaitForSingleObject, CREATE_NO_WINDOW,
            INFINITE, PROCESS_SYNCHRONIZE, SYNCHRONIZATION_SYNCHRONIZE,
        },
        UI::WindowsAndMessaging::FindWindowExW,
    },
};

const GUARD: &str = "--guard";
const GUARD_LAUNCHER: &str = "--guard-launcher";

/// Po ustawieniu nikt już nie chowa paska systemowego.
static RELEASED: AtomicBool = AtomicBool::new(false);

/// Systemowe paski: główny (zawsze pierwszy) i po jednym na każdym dodatkowym monitorze.
/// Pomija nasze własne okno tej samej klasy z modułu `tray`.
/// Dodatkowe idą według położenia monitorów: kolejność okien w systemie zmienia się i zamieniałaby nasze paski miejscami.
pub fn bars() -> Vec<HWND> {
    let mut found = Vec::new();
    for class in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
        let mut last = None;
        while let Ok(hwnd) = unsafe { FindWindowExW(None, last, class, PCWSTR::null()) } {
            if win::pid(hwnd) != process::id() {
                found.push(hwnd);
            }
            last = Some(hwnd);
        }
    }
    if let Some((_, others)) = found.split_first_mut() {
        others.sort_by_cached_key(|bar| win::screen_of(*bar).map(|screen| (screen.monitor.left, screen.monitor.top)));
    }
    found
}

/// Chowa pasek systemowy tam, gdzie stoi nasz (`ours`), a na pozostałych monitorach go zostawia.
pub fn set_hidden(bars: &[HWND], ours: &[bool]) {
    for (i, bar) in bars.iter().enumerate() {
        let ours = ours.get(i) == Some(&true) && !RELEASED.load(SeqCst);
        win::set_visible(*bar, !ours);
    }
}

/// Przywraca pasek na stałe, przed zakończeniem programu.
pub fn release() {
    RELEASED.store(true, SeqCst);
    set_hidden(&bars(), &[]);
    autohide::release(process::id(), Duration::from_secs(1));
}

/// Strażnik to drugi, malutki proces, który czeka na nasz koniec i oddaje pasek systemowy —
/// także po awarii albo ubiciu programu w Menedżerze zadań.
///
/// Startuje przez pośrednika, który od razu się kończy. Dzięki temu nie jest naszym procesem
/// potomnym i „Zakończ drzewo procesów” nie ubija go razem z nami.
pub fn spawn_guard() -> std::io::Result<()> {
    spawn(GUARD_LAUNCHER, process::id())
}

fn spawn(role: &str, pid: u32) -> std::io::Result<()> {
    Command::new(env::current_exe()?)
        .args([role, &pid.to_string()])
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()
        .map(|_| ())
}

fn guard_mark(pid: u32) -> HSTRING {
    HSTRING::from(format!("Local\\Dockyard-guard-{pid}"))
}

pub fn guard_alive() -> bool {
    unsafe {
        match OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &guard_mark(process::id())) {
            Ok(mark) => CloseHandle(mark).is_ok(),
            Err(_) => false,
        }
    }
}

/// Zwraca `true`, jeśli ten proces był strażnikiem lub pośrednikiem i skończył pracę.
pub fn run_as_guard() -> bool {
    let mut args = env::args().skip(1);
    let role = args.next();
    let pid = args.next().and_then(|p| p.parse().ok());
    match (role.as_deref(), pid) {
        (Some(GUARD_LAUNCHER), Some(pid)) => {
            let _ = spawn(GUARD, pid);
            true
        }
        (Some(GUARD), Some(pid)) => {
            unsafe {
                // Gdy procesu już nie ma, OpenProcess zawodzi i od razu przywracamy pasek.
                if let Ok(program) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
                    // Znak życia; Windows usunie go sam, gdy strażnik zginie.
                    let _mark = CreateMutexW(None, false, &guard_mark(pid));
                    WaitForSingleObject(program, INFINITE);
                    let _ = CloseHandle(program);
                }
            }
            release();
            autohide::release(pid, Duration::from_secs(60)); // po awarii Eksploratora jego paska chwilę nie ma
            true
        }
        _ => false,
    }
}
