//! Klawisz Win otwiera nasze menu (Start albo Launchpad), a Win+E nasze okno Pliki.
//!
//! Windows nie oddaje tych klawiszy zwykłym skrótom, więc trzeba posłuchać klawiatury (`WH_KEYBOARD_LL`). Słuchamy tylko
//! wtedy, gdy któryś z przełączników jest włączony, patrzymy wyłącznie na Win i to, co wciśnięto razem z nim, i niczego
//! nie zapisujemy. Skróty takie jak Win+D idą dalej bez zmian. W grze na pełnym ekranie nie robimy nic.
//!
//! Klawisza możemy nie usłyszeć: Windows nie czeka na zajęty program, a nad oknem administratora w ogóle nas nie pyta.
//! Otwiera wtedy swoje menu, więc patrzymy też, czy nie wyszło na wierzch, i stawiamy w jego miejscu nasze.

use crate::{center::{self, Part}, dock::Dock, files, launchpad, native, report, show_popup, taskbar, win, Popup};
use std::{
    cell::Cell,
    sync::{
        atomic::{AtomicIsize, AtomicU64, AtomicU8, Ordering::Relaxed},
        mpsc::{channel, Sender},
        Mutex, OnceLock,
    },
    thread,
};
use tauri::{AppHandle, Manager};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::{
        LibraryLoader::GetModuleHandleW,
        SystemInformation::GetTickCount64,
        Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL},
    },
    UI::{
        Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK},
        Input::KeyboardAndMouse::{GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_CONTROL, VK_ESCAPE, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT},
        WindowsAndMessaging::{
            CallNextHookEx, GetMessageW, PostThreadMessageW, SetTimer, SetWindowsHookExW, UnhookWindowsHookEx, KBDLLHOOKSTRUCT, LLKHF_INJECTED, LLKHF_UP, MSG, EVENT_SYSTEM_FOREGROUND, WH_KEYBOARD_LL, WINEVENT_OUTOFCONTEXT, WM_QUIT, WM_TIMER,
        },
    },
};

/// Co przejmujemy: suma tych dwóch.
const MENU: u8 = 1;
const FILES: u8 = 2;
const AGAIN: u32 = 60_000; // ms
/// Tyle po klawiszu Win wysłanym przez program albo po Ctrl+Esc menu Windows jest zamierzone.
const MEANT: u64 = 3_000; // ms
/// Kiedy ostatnio ktoś otworzył menu Windows celowo.
static SENT: AtomicU64 = AtomicU64::new(0);
/// Okno człowieka, które było na wierzchu przed menu.
static BEFORE: AtomicIsize = AtomicIsize::new(0);
static WANTED: AtomicU8 = AtomicU8::new(0);
/// Wątek, który słucha klawiatury.
static LISTENER: Mutex<Option<u32>> = Mutex::new(None);
static HEARD: OnceLock<Sender<Order>> = OnceLock::new();

#[derive(Clone, Copy, PartialEq, Debug)]
enum Order {
    Menu,
    /// Klawisza nie usłyszeliśmy i na wierzchu stoi menu Windows.
    Instead,
    Files,
}

/// Co zrobić z klawiszem.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Verdict {
    Pass,
    /// Zatrzymać. Windows ma usłyszeć, że Win nie był sam, bo inaczej otworzy swoje menu.
    Take(Option<Order>),
    /// To samo przy puszczaniu Win, więc trzeba go puścić za człowieka.
    Release(VIRTUAL_KEY),
}

/// Win trzymany w tej chwili.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Held {
    down: bool,
    /// Razem z nim wciśnięto coś jeszcze, więc to skrót, a nie samo Win.
    used: bool,
    /// Zatrzymaliśmy wciśnięcie E, więc jego puszczenia też nikt nie powinien zobaczyć.
    eaten: bool,
}

impl Held {
    /// `really`: czy Win jest naprawdę wciśnięty. Puszczenia nad oknem administratora nie widzimy, a po nim samo E nie może otwierać okna.
    fn hear(&mut self, key: VIRTUAL_KEY, up: bool, really: bool, bare: bool, wanted: u8) -> Verdict {
        const E: VIRTUAL_KEY = VIRTUAL_KEY(b'E' as u16);
        if key == VK_LWIN || key == VK_RWIN {
            if !up {
                if !really {
                    *self = Self::default();
                }
                self.down = true;
                self.used |= !bare; // Ctrl+Win to skrót innego programu, na przykład do dyktowania
                return Verdict::Pass;
            }
            let alone = self.down && !self.used;
            *self = Self { eaten: self.eaten, ..Self::default() };
            return if alone && wanted & MENU != 0 { Verdict::Release(key) } else { Verdict::Pass };
        }
        if up {
            return if key == E && std::mem::take(&mut self.eaten) { Verdict::Take(None) } else { Verdict::Pass };
        }
        if !self.down || !really {
            return Verdict::Pass;
        }
        let first = !std::mem::replace(&mut self.used, true);
        if key == E && bare && wanted & FILES != 0 {
            let again = std::mem::replace(&mut self.eaten, true); // przytrzymane E powtarza się samo
            return Verdict::Take((!again || first).then_some(Order::Files));
        }
        Verdict::Pass
    }
}

/// Po zmianie przełącznika albo stylu: zaczyna słuchać, przestaje albo zmienia to, co przejmuje.
pub fn settle(app: &AppHandle) {
    let mut listener = LISTENER.lock().unwrap();
    // Nasze menu zastępuje windowsowe tylko razem z paskiem; inaczej człowiek ma zwykły pulpit Windows.
    let menu = center::is_on(app, Part::Winkey) && center::is_on(app, Part::Bar) && (launchpad::is_on(app) || center::is_on(app, Part::Start));
    let files = center::is_on(app, Part::Fileskey) && files::is_on(app);
    let wanted = if menu { MENU } else { 0 } | if files { FILES } else { 0 };
    WANTED.store(wanted, Relaxed);
    match (*listener, wanted != 0) {
        (None, true) => *listener = listen(app),
        (Some(thread), false) => {
            let _ = stop(thread);
            *listener = None;
        }
        _ => {}
    }
}

fn stop(thread: u32) -> windows::core::Result<()> {
    unsafe { PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0)) }
}

fn listen(app: &AppHandle) -> Option<u32> {
    HEARD.get_or_init(|| {
        let (heard, orders) = channel();
        let app = app.clone();
        // Osobny wątek, bo Windows czeka na odpowiedź o klawiszu, a gdy długo jej nie ma, przestaje nas pytać.
        thread::spawn(move || {
            for order in orders {
                let menu = if launchpad::is_on(&app) { Popup::Launchpad } else { Popup::Start };
                let opened = match order {
                    // Tam, gdzie człowiek teraz pracuje.
                    Order::Menu => show_popup(&app, menu, win::screen_of(win::front()), None).map_err(|e| e.to_string()),
                    // Pasek Windows widać, gdy nasz akurat nie działa. Wtedy jego Start otwiera się jak zwykle, bo człowiek mógł go kliknąć.
                    Order::Instead if native::bars().into_iter().any(win::is_visible) => Ok(()),
                    Order::Instead => {
                        let closing = *app.state::<Dock>().popup.lock().unwrap() == Some(menu);
                        let done = show_popup(&app, menu, win::screen_of(win::front()), None).map_err(|e| e.to_string());
                        if closing {
                            win::activate_visible(HWND(BEFORE.load(Relaxed) as _)); // menu Windows znika, gdy na wierzch wychodzi co innego
                        }
                        done
                    }
                    Order::Files => files::open(&app, None, None),
                };
                if let Err(message) = opened {
                    report(&app, message);
                }
            }
        });
        heard
    });
    hook()
}

/// Zaczyna słuchać klawiatury i oddaje numer wątku, który to robi. Kończy go `WM_QUIT`.
fn hook() -> Option<u32> {
    let (ready, started) = channel();
    thread::spawn(move || unsafe {
        let start = || SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), GetModuleHandleW(None).ok().map(Into::into), 0);
        let hook = start();
        let _ = ready.send(hook.as_ref().ok().map(|_| GetCurrentThreadId()));
        let Ok(mut hook) = hook.inspect_err(|e| eprintln!("klawisz Win: {e}")) else { return };
        // Wątek prawie zawsze śpi, a odpowiedzieć ma w ułamku sekundy także wtedy, gdy procesor jest cały zajęty.
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        BEFORE.store(win::front().0 as isize, Relaxed); // gra mogła stać na pełnym ekranie, zanim zaczęliśmy słuchać
        let fronts = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_front), 0, 0, WINEVENT_OUTOFCONTEXT);
        let mut message = MSG::default();
        SetTimer(None, 0, AGAIN, None);
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            // Gdy komputer się zatnie, Windows przestaje nas pytać i nic o tym nie mówi, więc co minutę zgłaszamy się od nowa.
            if message.message == WM_TIMER {
                if let Ok(fresh) = start() {
                    let _ = UnhookWindowsHookEx(std::mem::replace(&mut hook, fresh));
                }
            }
        }
        let _ = UnhookWinEvent(fronts);
        let _ = UnhookWindowsHookEx(hook);
    });
    started.recv().ok().flatten()
}

thread_local!(static HELD: Cell<Held> = const { Cell::new(Held { down: false, used: false, eaten: false }) });

unsafe extern "system" fn on_key(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let event = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
    // Klawisze wysłane przez programy, także przez nas, gdy ktoś chce menu Windows, idą dalej.
    if code < 0 || event.flags.contains(LLKHF_INJECTED) {
        if !event.flags.contains(LLKHF_UP) && [VK_LWIN, VK_RWIN].contains(&VIRTUAL_KEY(event.vkCode as u16)) {
            SENT.store(GetTickCount64(), Relaxed);
        }
        return CallNextHookEx(None, code, wparam, lparam);
    }
    let pressed = |key: VIRTUAL_KEY| GetAsyncKeyState(key.0.into()) < 0;
    let bare = !pressed(VK_CONTROL) && !pressed(VK_SHIFT) && !pressed(VK_MENU);
    if VIRTUAL_KEY(event.vkCode as u16) == VK_ESCAPE && pressed(VK_CONTROL) {
        SENT.store(GetTickCount64(), Relaxed);
    }
    let mut held = HELD.get();
    let verdict = held.hear(VIRTUAL_KEY(event.vkCode as u16), event.flags.contains(LLKHF_UP), pressed(VK_LWIN) || pressed(VK_RWIN), bare, WANTED.load(Relaxed));
    // W grze na pełnym ekranie Win zostaje taki, jaki był.
    let left = matches!(verdict, Verdict::Release(_) | Verdict::Take(Some(_))) && win::is_full(win::front());
    held.eaten &= !left;
    HELD.set(held);
    if verdict == Verdict::Pass || left {
        return CallNextHookEx(None, code, wparam, lparam);
    }
    match verdict {
        Verdict::Release(key) => {
            send(&[(NOBODY, false), (NOBODY, true), (key, true)]);
            tell(Order::Menu);
        }
        Verdict::Take(Some(order)) => {
            send(&[(NOBODY, false), (NOBODY, true)]);
            tell(order);
        }
        _ => {}
    }
    LRESULT(1)
}

/// Inne okno wyszło na wierzch.
unsafe extern "system" fn on_front(_: HWINEVENTHOOK, _: u32, hwnd: HWND, _: i32, _: i32, _: u32, _: u32) {
    let owner = win::pid(hwnd);
    if owner == std::process::id() && !crate::is_app_window(hwnd) {
        return; // nasze menu albo okienko; człowiek wróci do tego, co było przed nim
    }
    if win::class_name(hwnd) == "ForegroundStaging" {
        return; // niewidoczne okno, przez które Windows przekazuje pierwszeństwo między grą a swoim menu
    }
    let program = taskbar::process_path(owner).unwrap_or_default();
    if !is_windows_menu(&program) {
        BEFORE.store(hwnd.0 as isize, Relaxed);
        return;
    }
    let before = HWND(BEFORE.load(Relaxed) as _);
    if missed(WANTED.load(Relaxed), GetTickCount64().saturating_sub(SENT.load(Relaxed)), win::is_full(before)) {
        tell(Order::Instead);
    }
}

fn is_windows_menu(program: &str) -> bool {
    program.rsplit('\\').next().is_some_and(|name| name.eq_ignore_ascii_case("StartMenuExperienceHost.exe"))
}

/// Czy menu Windows otworzyło się dlatego, że nie usłyszeliśmy klawisza. `sent`: ile milisekund temu otworzono je celowo.
fn missed(wanted: u8, sent: u64, game: bool) -> bool {
    wanted & MENU != 0 && sent > MEANT && !game
}

fn tell(order: Order) {
    if let Some(heard) = HEARD.get() {
        let _ = heard.send(order);
    }
}

/// Klawisz, którego nie ma na żadnej klawiaturze i którego nic nie słucha.
const NOBODY: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

fn send(keys: &[(VIRTUAL_KEY, bool)]) {
    let event = |&(key, up): &(VIRTUAL_KEY, bool)| {
        let mut flags = Default::default();
        if up {
            flags |= KEYEVENTF_KEYUP;
        }
        if key != NOBODY {
            flags |= KEYEVENTF_EXTENDEDKEY; // oba klawisze Win są „rozszerzone”
        }
        INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, dwFlags: flags, ..Default::default() } } }
    };
    let events: Vec<INPUT> = keys.iter().map(event).collect();
    unsafe { SendInput(&events, size_of::<INPUT>() as i32) };
}

#[cfg(test)]
mod tests {
    use super::*;

    const D: VIRTUAL_KEY = VIRTUAL_KEY(b'D' as u16);
    const E: VIRTUAL_KEY = VIRTUAL_KEY(b'E' as u16);

    /// `+E` to wciśnięcie, `-E` puszczenie; `W` to Win.
    fn play(wanted: u8, keys: &str) -> Vec<Verdict> {
        let (mut held, mut win) = (Held::default(), false);
        keys.split(' ').map(|step| {
            let (up, key) = (step.starts_with('-'), match &step[1..] { "W" => VK_LWIN, "E" => E, _ => D });
            let verdict = held.hear(key, up, win, true, wanted);
            if key == VK_LWIN {
                win = !up;
            }
            verdict
        }).collect()
    }

    #[test]
    fn win_alone_opens_our_menu() {
        use Verdict::*;
        assert_eq!(play(MENU, "+W -W"), [Pass, Release(VK_LWIN)]);
        assert_eq!(play(MENU, "+W +W +W -W"), [Pass, Pass, Pass, Release(VK_LWIN)]); // przytrzymany powtarza się sam
        assert_eq!(play(FILES, "+W -W"), [Pass, Pass]);
        assert_eq!(play(MENU, "+W -W +W -W"), [Pass, Release(VK_LWIN), Pass, Release(VK_LWIN)]);
    }

    #[test]
    fn the_windows_menu_gives_way_only_when_nobody_asked_for_it() {
        assert!(missed(MENU, MEANT + 1, false) && missed(MENU | FILES, u64::MAX, false));
        assert!(!missed(FILES, u64::MAX, false)); // nasze menu jest wyłączone
        assert!(!missed(MENU, 100, false)); // Win nacisnął program, na przykład asystent
        assert!(!missed(MENU, u64::MAX, true)); // gra na pełnym ekranie
        assert!(is_windows_menu(r"C:\Windows\SystemApps\Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy\StartMenuExperienceHost.exe"));
        assert!(!is_windows_menu(r"C:\Windows\explorer.exe") && !is_windows_menu(""));
    }

    #[test]
    fn shortcuts_with_win_stay_as_they_were() {
        use Verdict::*;
        assert_eq!(play(MENU | FILES, "+W +D -D -W"), [Pass; 4]);
        assert_eq!(play(MENU, "+W +E -E -W"), [Pass; 4]);
        assert_eq!(play(MENU | FILES, "+E -E +D -D"), [Pass; 4]);
        let mut held = Held::default();
        held.hear(VK_LWIN, false, false, true, FILES);
        assert_eq!(held.hear(E, false, true, false, FILES), Pass); // z Ctrl albo Shift to inny skrót
    }

    #[test]
    fn a_key_held_before_win_makes_it_a_shortcut() {
        let mut held = Held::default();
        assert_eq!(held.hear(VK_LWIN, false, false, false, MENU), Verdict::Pass);
        assert_eq!(held.hear(VK_LWIN, true, true, true, MENU), Verdict::Pass); // Ctrl puszczony wcześniej niż Win
        held.hear(VK_LWIN, false, false, true, MENU);
        assert_eq!(held.hear(VK_LWIN, true, true, true, MENU), Verdict::Release(VK_LWIN));
    }

    #[test]
    fn win_e_opens_files_once_and_windows_hears_nothing() {
        use Verdict::*;
        let opened = Take(Some(Order::Files));
        assert_eq!(play(MENU | FILES, "+W +E +E -E -W"), [Pass, opened, Take(None), Take(None), Pass]);
        assert_eq!(play(FILES, "+W +E -W -E"), [Pass, opened, Pass, Take(None)]);
        assert_eq!(play(FILES, "+W +E -E +E -E -W"), [Pass, opened, Take(None), opened, Take(None), Pass]);
    }

    /// Przez chwilę słucha prawdziwej klawiatury, więc tylko na żądanie. `WANTED` jest puste, czyli wszystko idzie dalej.
    #[test]
    #[ignore]
    fn windows_lets_us_listen_and_stop() {
        let thread = hook().expect("Windows pozwala słuchać klawiatury");
        assert!(stop(thread).is_ok());
        for _ in 0..50 {
            if stop(thread).is_err() {
                return; // wątku już nie ma
            }
            thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("wątek dalej słucha");
    }

    /// Nad oknem administratora nie widać puszczenia Win. Potem zwykłe E ma pisać literę.
    #[test]
    fn a_release_nobody_saw_does_not_stick() {
        let mut held = Held::default();
        held.hear(VK_LWIN, false, false, true, MENU | FILES);
        assert_eq!(held.hear(E, false, false, true, MENU | FILES), Verdict::Pass);
        held.hear(VK_LWIN, false, false, true, MENU | FILES);
        assert_eq!(held.hear(VK_LWIN, true, true, true, MENU | FILES), Verdict::Release(VK_LWIN));
    }
}
