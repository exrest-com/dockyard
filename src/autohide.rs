//! Pas, który ukryty pasek Windows trzyma na dole ekranu. Windows oddaje go tylko wtedy, gdy jego pasek sam się chowa,
//! a to jest ustawienie człowieka. Dlatego zmieniamy je najwyżej na czas, gdy na dole nie stoi nic naszego, najpierw
//! zapisujemy na dysku, że to my, i oddajemy je przy każdej okazji: po zmianie układu, przy końcu programu, po awarii
//! (strażnik) i przy następnym uruchomieniu. Komuś, kto miał je włączone sam, nigdy go nie wyłączymy.

use crate::{edge, native, win};
use std::{
    env, fs,
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
    process,
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::w,
    Win32::{
        Foundation::{CloseHandle, HANDLE, HWND, RECT, WAIT_ABANDONED, WAIT_OBJECT_0},
        System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject},
        UI::WindowsAndMessaging::GetShellWindow,
    },
};

/// Wyłączone, dopóki ktoś nie zobaczy na prawdziwym ekranie, że schowany pasek Windows nie błyska, gdy kursor dotknie
/// dolnej krawędzi. Dokumentacja o tym milczy. Oddawanie ustawienia działa zawsze, także przy `false`.
const ON: bool = false;
/// Tyle razy prosimy Windows, zanim damy spokój.
const TRIES: u32 = 5;

/// To, czego potrzebują decyzje. W testach zastępuje to zmyślony pasek.
trait World {
    /// Czy pasek Windows sam się chowa. Nic, gdy Eksplorator nie odpowiada.
    fn hides(&self) -> Option<bool>;
    fn ask(&mut self, hide: bool);
    /// Numer programu, który zmienił ustawienie. Nic, gdy nikt od nas.
    fn note(&self) -> io::Result<Option<u32>>;
    fn keep(&mut self, note: Option<u32>) -> io::Result<()>;
}

struct Keeper {
    /// Pasek, przy którym widzieliśmy już ustawienie włączone. Po awarii Eksploratora jest nowy.
    seen: Option<isize>,
    tray: isize,
    tries: u32,
    /// Człowiek wyłączył je w ustawieniach Windows, więc do końca programu już go nie włączamy.
    refused: bool,
    closed: bool,
}

static KEEPER: Mutex<Keeper> = Mutex::new(Keeper::new());

impl Keeper {
    const fn new() -> Self {
        Self { seen: None, tray: 0, tries: 0, refused: false, closed: false }
    }

    /// Zwraca `false`, gdy trzeba spróbować jeszcze raz, choć nic się nie zmieni.
    fn step(&mut self, world: &mut impl World, me: u32, tray: isize, want: bool) -> bool {
        if self.closed {
            return true;
        }
        if self.tray != tray {
            (self.tray, self.seen, self.tries) = (tray, None, 0);
        }
        if !want {
            (self.seen, self.tries) = (None, 0);
            return give_back(world);
        }
        match world.hides() {
            None => false,
            Some(true) if self.seen == Some(tray) => true,
            Some(true) => match world.note() {
                Err(_) => false,
                Ok(note) => {
                    // Po poprzednim programie przejmujemy je na siebie, żeby jego strażnik nie wyłączył go nam.
                    if note.is_some_and(|by| by != me) && world.keep(Some(me)).is_err() {
                        return false;
                    }
                    self.seen = Some(tray);
                    true
                }
            },
            Some(false) if self.seen == Some(tray) => {
                self.refused = true;
                self.seen = None;
                world.keep(None).is_ok()
            }
            Some(false) if self.refused => world.keep(None).is_ok(),
            Some(false) if self.tries >= TRIES => true, // zapis zostaje: gdyby Windows jednak posłuchał, oddamy je
            Some(false) => {
                self.tries += 1;
                if world.keep(Some(me)).is_err() {
                    return false; // bez zapisu nie ruszamy niczego
                }
                world.ask(true);
                if world.hides() == Some(true) {
                    self.seen = Some(tray);
                }
                self.seen.is_some()
            }
        }
    }
}

/// Wyłącza ustawienie, jeśli to my je włączyliśmy. Zapis znika dopiero wtedy, gdy Windows to potwierdzi.
fn give_back(world: &mut impl World) -> bool {
    match world.note() {
        Err(_) => return false,
        Ok(None) => return true,
        Ok(Some(_)) => {}
    }
    if world.hides() == Some(true) {
        world.ask(false);
    }
    world.hides() == Some(false) && world.keep(None).is_ok()
}

/// Przy końcu programu `owner`. Zostawia to, co przejął już następny program.
fn leave(world: &mut impl World, owner: u32) -> bool {
    match world.note() {
        Err(_) => false,
        Ok(Some(by)) if by != owner => true,
        Ok(_) => give_back(world),
    }
}

/// Czy każdy pasek Windows może się schować pod dolną krawędzią. Gdy leży pod nią drugi monitor, pasek wszedłby na niego,
/// i Windows, i my wzięlibyśmy go za pasek tamtego monitora.
fn fits(bars: &[RECT], monitors: &[RECT]) -> bool {
    let beside = |a: &RECT, b: &RECT| a.left < b.right && b.left < a.right;
    let stacked = monitors.iter().any(|a| monitors.iter().any(|b| b.top >= a.bottom && beside(a, b)));
    let low = |bar: &RECT| {
        let on = |m: &&RECT| beside(bar, m) && bar.top <= m.bottom && bar.top > (m.top + m.bottom) / 2;
        bar.right - bar.left > bar.bottom - bar.top && monitors.iter().any(|m| on(&m))
    };
    !stacked && bars.iter().all(low)
}

/// Pilnuje, żeby pasek Windows oddawał dół ekranu dokładnie wtedy, gdy `want`. Zwraca `false`, gdy trzeba tu jeszcze wrócić.
pub fn tend(bars: &[HWND], want: bool) -> bool {
    let Some(tray) = system(bars) else { return false };
    let Some(_turn) = Turn::take() else { return false };
    let want = ON && want && fits(&bars.iter().filter_map(|bar| win::rect(*bar)).collect::<Vec<_>>(), &win::monitors());
    KEEPER.lock().unwrap().step(&mut Real { tray }, process::id(), tray.0 as isize, want)
}

/// Oddaje ustawienie na stałe, gdy kończy się program o numerze `owner`. Po awarii Eksploratora paska chwilę nie ma.
pub fn release(owner: u32, patience: Duration) {
    KEEPER.lock().unwrap().closed = true;
    let until = Instant::now() + patience;
    while !once(owner) && Instant::now() < until {
        thread::sleep(Duration::from_millis(100));
    }
}

fn once(owner: u32) -> bool {
    let Some(_turn) = Turn::take() else { return false };
    // Bez zapisu nie ma czego oddawać, więc brak paska niczego nie wstrzymuje.
    leave(&mut Real { tray: system(&native::bars()).unwrap_or_default() }, owner)
}

/// Pasek Eksploratora, a nie okno tej samej klasy z drugiego Dockyarda, który właśnie startuje.
fn system(bars: &[HWND]) -> Option<HWND> {
    let shell = win::pid(unsafe { GetShellWindow() });
    bars.iter().copied().find(|bar| shell != 0 && win::pid(*bar) == shell)
}

struct Real {
    tray: HWND,
}

impl World for Real {
    fn hides(&self) -> Option<bool> {
        edge::autohide(self.tray)
    }

    fn ask(&mut self, hide: bool) {
        edge::set_autohide(self.tray, hide);
    }

    fn note(&self) -> io::Result<Option<u32>> {
        read(&file()?)
    }

    fn keep(&mut self, note: Option<u32>) -> io::Result<()> {
        write(&file()?, note)
    }
}

/// Obok ustawień programu. Strażnik działa bez Tauri, więc obaj liczą to miejsce tak samo tutaj.
fn file() -> io::Result<PathBuf> {
    let data = env::var_os("APPDATA").ok_or(ErrorKind::NotFound)?;
    Ok(Path::new(&data).join("app.polka.launcher").join("taskbar-autohide.txt"))
}

fn read(path: &Path) -> io::Result<Option<u32>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text.trim().parse().unwrap_or(0))), // sam plik znaczy, że to my
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Na dysk trafia całość albo nic, i to zanim cokolwiek zmienimy.
fn write(path: &Path, note: Option<u32>) -> io::Result<()> {
    let Some(note) = note else {
        return match fs::remove_file(path) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    };
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let fresh = path.with_extension("tmp");
    let mut file = fs::File::create(&fresh)?;
    file.write_all(note.to_string().as_bytes())?;
    file.sync_all()?;
    drop(file);
    fs::rename(fresh, path)
}

/// Program i strażnik poprzedniego nigdy nie decydują naraz.
struct Turn(HANDLE);

impl Turn {
    fn take() -> Option<Self> {
        unsafe {
            let mutex = CreateMutexW(None, false, w!("Local\\Dockyard-taskbar-autohide")).ok()?;
            let answer = WaitForSingleObject(mutex, 3000);
            if answer == WAIT_OBJECT_0 || answer == WAIT_ABANDONED {
                return Some(Self(mutex));
            }
            let _ = CloseHandle(mutex);
            None
        }
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: u32 = 7;
    const TRAY: isize = 1;

    /// Zmyślony pasek Windows i zmyślony zapis.
    #[derive(Default)]
    struct Fake {
        hides: bool,
        note: Option<u32>,
        silent: bool,
        deaf: bool,
        full: bool,
        asked: Vec<bool>,
    }

    impl World for Fake {
        fn hides(&self) -> Option<bool> {
            (!self.silent).then_some(self.hides)
        }
        fn ask(&mut self, hide: bool) {
            assert!(self.note.is_some(), "najpierw zapis, potem zmiana");
            self.asked.push(hide);
            if !self.deaf && !self.silent {
                self.hides = hide;
            }
        }
        fn note(&self) -> io::Result<Option<u32>> {
            Ok(self.note)
        }
        fn keep(&mut self, note: Option<u32>) -> io::Result<()> {
            if self.full && note.is_some() {
                return Err(ErrorKind::StorageFull.into());
            }
            self.note = note;
            Ok(())
        }
    }

    fn on(keeper: &mut Keeper, fake: &mut Fake) -> bool {
        keeper.step(fake, ME, TRAY, true)
    }

    #[test]
    fn takes_the_strip_and_gives_it_back() {
        let (mut keeper, mut fake) = (Keeper::new(), Fake::default());
        assert!(on(&mut keeper, &mut fake) && on(&mut keeper, &mut fake));
        assert_eq!((fake.hides, fake.note, fake.asked.clone()), (true, Some(ME), vec![true]));
        assert!(keeper.step(&mut fake, ME, TRAY, false));
        assert_eq!((fake.hides, fake.note, fake.asked), (false, None, vec![true, false]));
    }

    #[test]
    fn never_touches_what_the_person_turned_on() {
        let (mut keeper, mut fake) = (Keeper::new(), Fake { hides: true, ..Default::default() });
        assert!(on(&mut keeper, &mut fake) && keeper.step(&mut fake, ME, TRAY, false) && leave(&mut fake, ME));
        assert_eq!((fake.hides, fake.note, fake.asked), (true, None, vec![]));
    }

    /// Wyłączone ręcznie w ustawieniach zostaje wyłączone, także po następnej zmianie układu.
    #[test]
    fn gives_way_to_the_person() {
        for note in [None, Some(ME)] {
            let (mut keeper, mut fake) = (Keeper::new(), Fake { hides: true, note, ..Default::default() });
            on(&mut keeper, &mut fake);
            fake.hides = false;
            assert!(on(&mut keeper, &mut fake) && on(&mut keeper, &mut fake));
            assert!(keeper.step(&mut fake, ME, TRAY, false) && on(&mut keeper, &mut fake));
            assert_eq!((fake.hides, fake.note, fake.asked), (false, None, vec![]));
        }
    }

    #[test]
    fn changes_nothing_without_a_note() {
        let (mut keeper, mut fake) = (Keeper::new(), Fake { full: true, ..Default::default() });
        assert!(!on(&mut keeper, &mut fake));
        assert_eq!((fake.hides, fake.asked), (false, vec![]));
    }

    /// Program zginął razem ze strażnikiem: przed prośbą, po niej albo tuż przed skasowaniem zapisu.
    #[test]
    fn the_next_start_cleans_up() {
        for hides in [true, false] {
            let mut fake = Fake { hides, note: Some(3), ..Default::default() };
            assert!(Keeper::new().step(&mut fake, ME, TRAY, false));
            assert_eq!((fake.hides, fake.note), (false, None));
        }
    }

    /// Nowy program przejmuje ustawienie, więc strażnik starego już go nie rusza. W drugiej kolejności też wychodzi dobrze.
    #[test]
    fn the_guard_of_the_old_program_does_not_get_in_the_way() {
        let old = || Fake { hides: true, note: Some(3), ..Default::default() };
        let (mut keeper, mut fake) = (Keeper::new(), old());
        assert!(on(&mut keeper, &mut fake) && leave(&mut fake, 3) && on(&mut keeper, &mut fake));
        assert_eq!((fake.hides, fake.note, fake.asked), (true, Some(ME), vec![]));

        let (mut keeper, mut fake) = (Keeper::new(), old());
        assert!(leave(&mut fake, 3) && on(&mut keeper, &mut fake));
        assert_eq!((fake.hides, fake.note, fake.asked), (true, Some(ME), vec![false, true]));
    }

    /// Nowy pasek po awarii Eksploratora mógł zapomnieć ustawienie. To nie jest życzenie człowieka.
    #[test]
    fn survives_a_restart_of_explorer() {
        let (mut keeper, mut fake) = (Keeper::new(), Fake::default());
        on(&mut keeper, &mut fake);
        fake.hides = false;
        assert!(keeper.step(&mut fake, ME, TRAY + 1, true));
        assert_eq!((fake.hides, fake.note, keeper.refused), (true, Some(ME), false));
        // Bez Eksploratora zapis czeka, aż będzie komu oddać.
        fake.silent = true;
        assert!(!leave(&mut fake, ME) && fake.note == Some(ME));
        fake.silent = false;
        assert!(leave(&mut fake, ME) && !fake.hides && fake.note.is_none());
    }

    #[test]
    fn stops_asking_when_windows_does_not_listen() {
        let (mut keeper, mut fake) = (Keeper::new(), Fake { deaf: true, ..Default::default() });
        for _ in 0..20 {
            on(&mut keeper, &mut fake);
        }
        assert_eq!((fake.asked.len() as u32, fake.note), (TRIES, Some(ME)));
        fake.hides = true; // posłuchał, ale po czasie
        fake.deaf = false;
        assert!(leave(&mut fake, ME) && !fake.hides);
    }

    #[test]
    fn a_closing_program_takes_nothing() {
        let (mut keeper, mut fake) = (Keeper { closed: true, ..Keeper::new() }, Fake::default());
        assert!(on(&mut keeper, &mut fake) && fake.asked.is_empty() && fake.note.is_none());
    }

    #[test]
    fn a_bar_hides_only_where_nothing_lies_below() {
        let rect = |left, top, right, bottom| RECT { left, top, right, bottom };
        let (main, right, below) = (rect(0, 0, 2560, 1440), rect(2560, 200, 4480, 1280), rect(300, 1440, 2220, 2520));
        let bar = |m: &RECT, top| rect(m.left, top, m.right, top + 48);
        // Widoczny i schowany pasek na dwóch monitorach obok siebie.
        assert!(fits(&[bar(&main, 1392), bar(&right, 1232)], &[main, right]));
        assert!(fits(&[bar(&main, 1438), bar(&right, 1278)], &[main, right]));
        // Drugi monitor pod spodem, także taki bez własnego paska.
        assert!(!fits(&[bar(&main, 1392)], &[main, below]));
        // Pasek Windows przeniesiony na bok albo na górę.
        assert!(!fits(&[rect(0, 0, 62, 1440)], &[main]));
        assert!(!fits(&[bar(&main, 0)], &[main]));
    }

    #[test]
    fn the_note_outlives_the_program() {
        let folder = env::temp_dir().join(format!("dockyard-autohide-{}", process::id()));
        let path = folder.join("deeper").join("note.txt");
        assert_eq!(read(&path).unwrap(), None);
        write(&path, Some(42)).unwrap();
        assert_eq!(read(&path).unwrap(), Some(42));
        fs::write(&path, "??").unwrap();
        assert_eq!(read(&path).unwrap(), Some(0));
        write(&path, None).unwrap();
        write(&path, None).unwrap();
        assert_eq!(read(&path).unwrap(), None);
        fs::remove_dir_all(folder).unwrap();
    }
}
