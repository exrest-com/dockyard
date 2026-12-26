//! Opiekun podmiany: stary plik programu, który po wstawieniu nowego czeka, aż ten naprawdę wstanie. Jeśli nie
//! wstanie, przywraca siebie. Bez niego zepsute wydanie zostawiłoby człowieka bez Dockyarda.

use super::swap::{quiet, Place};
use std::{
    env, io,
    os::windows::io::AsRawHandle,
    path::Path,
    process::{self, Command},
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        OnceLock,
    },
    thread,
    time::Duration,
};
use windows::{
    core::HSTRING,
    Win32::{
        Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0},
        System::Threading::*,
    },
};

/// `--opieka <proces starej wersji> <plik programu> <nowa wersja>`: tak stara wersja uruchamia opiekuna.
pub const NURSE: &str = "--opieka";
/// `--po <proces opiekuna>`: nowa wersja ma dać znak, że działa. Wysyła to poprzednia wersja, więc musi działać już zawsze.
const AFTER: &str = "--po";
/// `--wrocila <wersja>`: nowa nie wstała i człowiek ma się o tym dowiedzieć.
const BACK: &str = "--wrocila";

/// Tyle stara wersja ma na zapisanie swoich rzeczy. Otwarte menu potrafi trzymać ją bez końca.
const FAREWELL: Duration = Duration::from_secs(30);
/// Tyle nowa wersja ma na pokazanie pierwszej strony.
const FIRST_PAGE: Duration = Duration::from_secs(180);
/// Przeglądarka po starej wersji zamyka się chwilę po niej i potrafi przeszkodzić nowej, stąd druga próba.
const BREATH: Duration = Duration::from_secs(4);
const TRIES: usize = 2;

/* ---- strona starej wersji ---- */

pub fn send(old: &Path, exe: &Path, version: &str) -> io::Result<()> {
    quiet(old).arg(NURSE).arg(process::id().to_string()).arg(exe).arg(version).spawn().map(drop)
}

/// Praca opiekuna. Argumenty bez `NURSE`.
pub fn attend(mut args: impl Iterator<Item = String>) -> Option<()> {
    let former = Process::open(args.next()?.parse().ok()?);
    let (exe, version) = (args.next()?, args.next()?);
    let (place, old) = (Place::at(exe.into()), env::current_exe().ok()?);
    let sign = Sign::new(process::id()).ok()?;
    if let Some(former) = former {
        former.end(FAREWELL);
    }
    let start = || {
        let mut command = quiet(place.exe());
        command.args([AFTER, &process::id().to_string()]);
        command
    };
    if !stands_up(start, &sign, FIRST_PAGE, BREATH) {
        // Gdy pliku nie da się przywrócić, działa przynajmniej stąd, gdzie leży.
        let exe = if place.retreat(&old).is_ok() { place.exe() } else { &old };
        let _ = quiet(exe).args([BACK, &version]).spawn();
    }
    Some(())
}

/// Uruchamia program i mówi, czy dał znak. Człowiek może go też zdążyć zwyczajnie zamknąć.
fn stands_up(start: impl Fn() -> Command, sign: &Sign, limit: Duration, breath: Duration) -> bool {
    (0..TRIES).any(|turn| {
        if turn > 0 {
            thread::sleep(breath);
        }
        let Ok(mut child) = start().spawn() else { return false };
        let handles = [sign.0, HANDLE(child.as_raw_handle())];
        let woke = unsafe { WaitForMultipleObjects(&handles, false, limit.as_millis() as u32) };
        if woke == WAIT_OBJECT_0 {
            return true;
        }
        if woke.0 != WAIT_OBJECT_0.0 + 1 {
            let _ = child.kill(); // działa, ale niczego nie pokazał
            let _ = child.wait();
            return false;
        }
        child.wait().is_ok_and(|status| status.success())
    })
}

struct Process(HANDLE);

impl Process {
    /// `None`, gdy procesu już nie ma.
    fn open(pid: u32) -> Option<Self> {
        unsafe { OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, pid) }.ok().map(Self)
    }

    fn end(&self, limit: Duration) {
        unsafe {
            if WaitForSingleObject(self.0, limit.as_millis() as u32) != WAIT_OBJECT_0 {
                let _ = TerminateProcess(self.0, 1);
                WaitForSingleObject(self.0, 5000);
            }
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Znak „działam”, rozpoznawany po numerze opiekuna.
struct Sign(HANDLE);

impl Sign {
    fn name(nurse: u32) -> HSTRING {
        format!("Local\\Dockyard-dziala-{nurse}").into()
    }

    fn new(nurse: u32) -> windows::core::Result<Self> {
        unsafe { CreateEventW(None, true, false, &Self::name(nurse)) }.map(Self)
    }
}

impl Drop for Sign {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/* ---- strona nowej wersji ---- */

static ALIVE: AtomicBool = AtomicBool::new(false);

/// Pierwsza strona jest gotowa, więc ta wersja działa.
pub fn alive() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        ALIVE.store(true, SeqCst);
        if let Some(nurse) = told(env::args().skip(1), AFTER).and_then(|pid| pid.parse().ok()) {
            give_sign(nurse);
        }
    });
}

pub fn is_alive() -> bool {
    ALIVE.load(SeqCst)
}

/// Czy to pierwsze uruchomienie po aktualizacji.
pub fn updated() -> bool {
    told(env::args().skip(1), AFTER).is_some()
}

/// Wersja, która nie wstała i po której ta wróciła.
pub fn fallen() -> Option<String> {
    told(env::args().skip(1), BACK)
}

fn told(mut args: impl Iterator<Item = String>, what: &str) -> Option<String> {
    args.next().filter(|arg| arg == what)?;
    args.next()
}

fn give_sign(nurse: u32) {
    unsafe {
        if let Ok(event) = OpenEventW(EVENT_MODIFY_STATE, false, &Sign::name(nurse)) {
            let _ = SetEvent(event);
            let _ = CloseHandle(event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, process::Stdio, time::Instant};

    /// Program, który działa, dopóki trzyma się jego wejście, albo od razu kończy z podanym kodem.
    fn cmd(how: &'static str) -> impl Fn() -> Command {
        move || {
            let mut command = quiet("cmd.exe".as_ref());
            command.args(["/d", "/q"]).args(how.split(' ')).stdin(Stdio::piped());
            command
        }
    }

    const SHORT: Duration = Duration::from_millis(200);

    #[test]
    fn believes_only_a_sign_or_a_calm_end() {
        let sign = Sign::new(u32::MAX - 1).unwrap();
        let tries = Cell::new(0);
        let counted = |how| {
            let start = cmd(how);
            let tries = &tries;
            move || {
                tries.set(tries.get() + 1);
                start()
            }
        };
        assert!(!stands_up(counted("/c exit 7"), &sign, Duration::from_secs(20), Duration::ZERO));
        assert_eq!(tries.replace(0), TRIES, "awaria: jeszcze jedna próba");
        assert!(stands_up(counted("/c exit 0"), &sign, Duration::from_secs(20), Duration::ZERO), "ktoś go zamknął");
        assert_eq!(tries.get(), 1);
        assert!(!stands_up(cmd("/k"), &sign, SHORT, Duration::ZERO), "działa, ale nic nie pokazuje");
        let nothing = || quiet("nie ma takiego programu.exe".as_ref());
        assert!(!stands_up(nothing, &sign, SHORT, Duration::ZERO));

        give_sign(u32::MAX - 2); // cudzy znak
        give_sign(u32::MAX - 1);
        let since = Instant::now();
        assert!(stands_up(cmd("/k"), &sign, Duration::from_secs(20), Duration::ZERO));
        assert!(since.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn does_not_wait_forever_for_the_old_one() {
        for (how, ended_by_us) in [("/c exit 3", false), ("/k", true)] {
            let mut program = cmd(how)().spawn().unwrap();
            let process = Process::open(program.id()).unwrap();
            process.end(if ended_by_us { SHORT } else { Duration::from_secs(20) });
            assert_eq!(program.wait().unwrap().code(), Some(if ended_by_us { 1 } else { 3 }));
        }
    }

    #[test]
    fn understands_only_its_own_arguments() {
        let ask = |args: &[&str], what| told(args.iter().map(|arg| arg.to_string()), what);
        assert_eq!(ask(&[AFTER, "12"], AFTER).as_deref(), Some("12"));
        assert_eq!(ask(&[BACK, "0.2.0"], BACK).as_deref(), Some("0.2.0"));
        assert_eq!((ask(&[AFTER], AFTER), ask(&["--autostart", AFTER, "12"], AFTER), ask(&[BACK, "1"], AFTER)), (None, None, None));
        assert!(attend(["x", "y"].map(str::to_owned).into_iter()).is_none());
    }
}
