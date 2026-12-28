//! Miejsce przy krawędzi ekranu, na które nie wchodzą zmaksymalizowane okna. Rezerwuje je sam Windows, tak samo
//! jak dla swojego paska, i sam zwalnia, gdy program zniknie, także po awarii.

use crate::{style, win};
use serde::Serialize;
use std::{ffi::c_void, mem::size_of};
use windows::Win32::{
    Foundation::{HWND, LPARAM, RECT, WPARAM},
    System::DataExchange::COPYDATASTRUCT,
    UI::{
        Shell::{SHAllocShared, SHFreeShared, SHLockShared, SHUnlockShared, ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETSTATE, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, ABM_SETSTATE, ABS_ALWAYSONTOP, ABS_AUTOHIDE},
        WindowsAndMessaging::{SendMessageTimeoutW, SMTO_ABORTIFHUNG, WM_COPYDATA},
    },
};

/// Tą wiadomością Windows mówi o zmianach. Nie słuchamy jej, bo położenie i tak sprawdzamy na bieżąco.
const NOTICE: u32 = 0x8000 + 0x2D1;
/// Tyle razy upominamy się o miejsce, którego Windows nie oddał. Potem dajemy spokój.
const TRIES: u32 = 5;

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Top,
    #[default]
    Bottom,
    Left,
    Right,
}

impl From<style::Side> for Side {
    fn from(side: style::Side) -> Self {
        match side {
            style::Side::Bottom => Side::Bottom,
            style::Side::Left => Side::Left,
            style::Side::Right => Side::Right,
        }
    }
}

struct Held {
    hwnd: isize,
    /// Pasek systemowy, któremu to zgłosiliśmy. Po awarii Eksploratora jest nowy i nic o nas nie wie.
    tray: isize,
    want: RECT,
    got: RECT,
}

pub struct Strip {
    side: Side,
    held: Option<Held>,
    /// Ile sprawdzeń z rzędu miejsca nie było. Jedno nic nie znaczy, bo Windows zmienia obszar z opóźnieniem.
    misses: u32,
    tries: u32,
    /// Windows zgubił rezerwację, więc następne `hold` zgłosi wszystko od nowa.
    lost: bool,
}

impl Strip {
    pub fn new(side: Side) -> Self {
        Self { side, held: None, misses: 0, tries: 0, lost: false }
    }

    /// Pas przechodzi na inną krawędź. Poprzednią oddaje od razu, a nową zajmie dopiero `hold`.
    pub fn turn(&mut self, side: Side) {
        if self.side != side {
            self.free();
            *self = Self::new(side);
        }
    }

    /// Rezerwuje pas i zwraca ten, który naprawdę dostaliśmy. Bez zmian niczego nie wysyła.
    pub fn hold(&mut self, hwnd: HWND, tray: HWND, want: RECT) -> RECT {
        let owners = (hwnd.0 as isize, tray.0 as isize);
        let known = !std::mem::take(&mut self.lost) && self.held.as_ref().is_some_and(|held| (held.hwnd, held.tray) == owners);
        if let Some(held) = self.held.as_ref().filter(|held| known && held.want == want) {
            return held.got;
        }
        if !known {
            self.free();
            if !send(ABM_NEW, tray, hwnd, self.side, RECT::default()).0 {
                send(ABM_REMOVE, tray, hwnd, self.side, RECT::default());
                send(ABM_NEW, tray, hwnd, self.side, RECT::default());
            }
        }
        let offered = send(ABM_QUERYPOS, tray, hwnd, self.side, want).1;
        let got = settle(self.side, want, offered);
        send(ABM_SETPOS, tray, hwnd, self.side, got);
        self.held = Some(Held { hwnd: owners.0, tray: owners.1, want, got });
        got
    }

    /// Porównuje rezerwację z obszarem, który Windows oddaje oknom. Inny program mógł ją skasować.
    pub fn verify(&mut self, work: &RECT) {
        let Some(held) = &self.held else { return };
        let kept = match self.side {
            Side::Top => work.top >= held.got.bottom,
            Side::Bottom => work.bottom <= held.got.top,
            Side::Left => work.left >= held.got.right,
            Side::Right => work.right <= held.got.left,
        };
        self.misses = if kept { 0 } else { self.misses + 1 };
        if kept {
            self.tries = 0;
        } else if self.misses > 1 && self.tries < TRIES {
            (self.misses, self.tries, self.lost) = (0, self.tries + 1, true);
        }
    }

    pub fn free(&mut self) {
        if let Some(held) = self.held.take() {
            send(ABM_REMOVE, HWND(held.tray as _), HWND(held.hwnd as _), self.side, RECT::default());
        }
    }
}

/// Windows odsuwa pas od innych pasków przy tej krawędzi. Na górze grubość ma zostać taka, o jaką prosimy,
/// a przy pozostałych krawędziach, gdzie stoi dok, wystarcza to, czego nie zajął już ukryty pasek Windows.
fn settle(side: Side, want: RECT, offered: RECT) -> RECT {
    match side {
        Side::Top => RECT { bottom: offered.top + want.bottom - want.top, ..offered },
        Side::Bottom => RECT { top: want.top.min(offered.bottom), ..offered },
        Side::Left => RECT { right: want.right.max(offered.left), ..offered },
        Side::Right => RECT { left: want.left.min(offered.right), ..offered },
    }
}

/// `APPBARDATA` w postaci, w jakiej wysyła je Windows: taka sama dla programów 32- i 64-bitowych.
#[repr(C)]
#[derive(Clone, Copy)]
struct Bar {
    size: u32,
    hwnd: u32,
    callback: u32,
    edge: u32,
    rc: RECT,
    param: i64,
}

#[repr(C)]
struct Request {
    bar: Bar,
    message: u32,
    /// Wspólna pamięć z położeniem, którą odbiorca czyta i poprawia, oraz proces, dla którego ją otwarto.
    shared: u64,
    owner: u32,
}

/// To samo, co `SHAppBarMessage`, ale prosto do paska systemowego. Tamta funkcja pisze do pierwszego okna klasy
/// `Shell_TrayWnd`, a to jest nasze (zob. `tray`). Położenie podaje mu wtedy jako adres w naszej pamięci, więc
/// Eksplorator po przekazaniu odpowiada „tak”, ale miejsca nie rezerwuje.
fn send(message: u32, tray: HWND, hwnd: HWND, side: Side, rc: RECT) -> (bool, RECT) {
    let edge = match side {
        Side::Top => ABE_TOP,
        Side::Bottom => ABE_BOTTOM,
        Side::Left => ABE_LEFT,
        Side::Right => ABE_RIGHT,
    };
    let (answer, rc) = deliver(message, tray, Bar { size: size_of::<Bar>() as u32, hwnd: hwnd.0 as u32, callback: NOTICE, edge, rc, param: 0 });
    (answer.is_some_and(|answer| answer != 0), rc)
}

/// Czy pasek Windows sam się chowa. Nic, gdy Eksplorator nie odpowiada, bo jego zero znaczy „nie”.
pub fn autohide(tray: HWND) -> Option<bool> {
    deliver(ABM_GETSTATE, tray, state(tray, 0)).0.map(|now| now & ABS_AUTOHIDE as usize != 0)
}

/// Zmienia ustawienie człowieka, więc tylko przez `crate::autohide`, który pamięta, czyje ono było.
pub fn set_autohide(tray: HWND, hide: bool) {
    deliver(ABM_SETSTATE, tray, state(tray, ABS_ALWAYSONTOP | if hide { ABS_AUTOHIDE } else { 0 }));
}

fn state(tray: HWND, state: u32) -> Bar {
    Bar { size: size_of::<Bar>() as u32, hwnd: tray.0 as u32, callback: 0, edge: 0, rc: RECT::default(), param: state.into() }
}

/// Odpowiedź Eksploratora albo nic, gdy go nie ma lub milczy, i położenie po jego poprawkach.
fn deliver(message: u32, tray: HWND, mut bar: Bar) -> (Option<usize>, RECT) {
    let owner = win::pid(tray);
    if owner == 0 {
        return (None, bar.rc); // Eksplorator właśnie zniknął
    }
    unsafe {
        let placed = matches!(message, ABM_QUERYPOS | ABM_SETPOS);
        let shared = placed.then(|| SHAllocShared(Some(&bar as *const Bar as *const c_void), bar.size, owner));
        let request = Request { bar, message, shared: shared.map_or(0, |s| s.0 as u64), owner };
        let copy = COPYDATASTRUCT { dwData: 0, cbData: size_of::<Request>() as u32, lpData: &request as *const Request as *mut c_void };
        let mut answer = 0;
        let sent = SendMessageTimeoutW(tray, WM_COPYDATA, WPARAM(bar.hwnd as usize), LPARAM(&copy as *const _ as isize), SMTO_ABORTIFHUNG, 2000, Some(&mut answer)).0 != 0;
        if let Some(shared) = shared.filter(|s| !s.0.is_null()) {
            let seen = SHLockShared(shared, owner) as *const Bar;
            if !seen.is_null() {
                bar = seen.read_unaligned();
                let _ = SHUnlockShared(seen as *const c_void);
            }
            let _ = SHFreeShared(shared, owner);
        }
        (sent.then_some(answer), bar.rc)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(top: i32, bottom: i32) -> RECT {
        RECT { left: 0, top, right: 2560, bottom }
    }

    /// Te rozmiary i odstępy zna Eksplorator.
    #[test]
    fn request_has_the_shape_windows_expects() {
        assert_eq!((size_of::<Bar>(), size_of::<Request>()), (40, 64));
        assert_eq!((std::mem::offset_of!(Request, message), std::mem::offset_of!(Request, shared), std::mem::offset_of!(Request, owner)), (40, 48, 56));
    }

    /// Liczby z komputera, na którym powstawał program: ukryty pasek Windows trzyma dolne 48 pikseli.
    #[test]
    fn strip_moves_away_from_other_bars() {
        assert_eq!(settle(Side::Top, rect(0, 32), rect(0, 32)), rect(0, 32));
        assert_eq!(settle(Side::Top, rect(0, 32), rect(40, 32)), rect(40, 72));
        assert_eq!(settle(Side::Bottom, rect(1364, 1440), rect(1364, 1392)), rect(1364, 1392));
        // Dok niższy niż tamten pasek niczego więcej nie potrzebuje.
        assert_eq!(settle(Side::Bottom, rect(1400, 1440), rect(1400, 1392)), rect(1392, 1392));
    }

    /// Z boku Windows skraca pas pod naszym paskiem u góry, a grubość zostaje.
    #[test]
    fn strip_at_the_side_ends_under_the_bar() {
        let wall = |left, right, top| RECT { left, top, right, bottom: 1440 };
        assert_eq!(settle(Side::Left, wall(0, 74, 0), wall(0, 74, 32)), wall(0, 74, 32));
        assert_eq!(settle(Side::Right, wall(2486, 2560, 0), wall(2486, 2560, 32)), wall(2486, 2560, 32));
        // Pasek Windows bywa w starszych wydaniach także z boku.
        assert_eq!(settle(Side::Left, wall(0, 74, 0), wall(62, 74, 0)), wall(62, 74, 0));
        assert_eq!(settle(Side::Left, wall(0, 50, 0), wall(62, 50, 0)), wall(62, 62, 0));
        assert_eq!(settle(Side::Right, wall(2510, 2560, 0), wall(2510, 2498, 0)), wall(2498, 2498, 0));
    }

    /// Rezerwacji nie ma dopiero wtedy, gdy okna mogą wejść na nasz pas, licząc od właściwej krawędzi.
    #[test]
    fn a_missing_strip_is_noticed_at_every_edge() {
        let work = RECT { left: 74, top: 32, right: 2486, bottom: 1392 };
        let whole = RECT { left: 0, top: 0, right: 2560, bottom: 1440 };
        for (side, got) in [
            (Side::Top, RECT { bottom: 32, ..whole }),
            (Side::Bottom, RECT { top: 1392, ..whole }),
            (Side::Left, RECT { right: 74, ..whole }),
            (Side::Right, RECT { left: 2486, ..whole }),
        ] {
            let mut strip = Strip::new(side);
            strip.held = Some(Held { hwnd: 0, tray: 0, want: got, got });
            strip.verify(&work);
            assert_eq!(strip.misses, 0, "{side:?}");
            strip.verify(&whole);
            strip.verify(&whole);
            assert!(strip.lost, "{side:?}");
        }
    }

    /// Pasek systemowy, a nie okno, które udaje go w działającym właśnie Dockyardzie.
    fn system_bar() -> HWND {
        use windows::{core::w, Win32::UI::WindowsAndMessaging::{FindWindowExW, GetShellWindow}};
        let (shell, mut last) = (crate::win::pid(unsafe { GetShellWindow() }), None);
        loop {
            let bar = unsafe { FindWindowExW(None, last, w!("Shell_TrayWnd"), None) }.expect("nie ma paska systemowego");
            if crate::win::pid(bar) == shell {
                return bar;
            }
            last = Some(bar);
        }
    }

    /// Okno klasy `Shell_TrayWnd` w tym samym procesie, takie jak w `tray`. Znika razem z wątkiem.
    fn pretend_tray(done: std::sync::mpsc::Receiver<()>) -> (std::thread::JoinHandle<()>, HWND) {
        use windows::{
            core::w,
            Win32::{Foundation::{LPARAM, LRESULT, WPARAM}, UI::WindowsAndMessaging::*},
        };
        unsafe extern "system" fn pass(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            if msg == WM_APP {
                let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 1, 1, SWP_NOACTIVATE);
                return LRESULT(0);
            }
            if !matches!(msg, WM_COPYDATA | WM_COMMAND | WM_USER..0x8000) {
                return DefWindowProcW(hwnd, msg, w, l);
            }
            let mut answer = 0;
            SendMessageTimeoutW(system_bar(), msg, w, l, SMTO_ABORTIFHUNG, 2000, Some(&mut answer));
            LRESULT(answer as isize)
        }
        let (tell, ready) = std::sync::mpsc::channel();
        let thread = std::thread::spawn(move || unsafe {
            let class = w!("Shell_TrayWnd");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(pass), lpszClassName: class, ..Default::default() });
            let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST, class, None, WS_POPUP, 0, 0, 0, 0, None, None, None, None).unwrap();
            tell.send(hwnd.0 as isize).unwrap();
            let mut message = MSG::default();
            while done.try_recv() == Err(std::sync::mpsc::TryRecvError::Empty) {
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&message);
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            let _ = DestroyWindow(hwnd);
        });
        let hwnd = HWND(ready.recv().unwrap() as _);
        (thread, hwnd)
    }

    /// Na chwilę zabiera oknom jeden piksel na prawdziwym ekranie, więc tylko na żądanie. Tak jak w programie,
    /// pierwszym oknem klasy `Shell_TrayWnd` jest nasze: `SHAppBarMessage` gubi wtedy położenie paska.
    #[test]
    #[ignore]
    fn windows_gives_the_strip_and_takes_it_back() {
        use crate::{native, win};
        use windows::{core::w, Win32::UI::WindowsAndMessaging::*};
        let (stop, done) = std::sync::mpsc::channel();
        let (tray, pretender) = pretend_tray(done);
        // Działający Dockyard widzi nowy pasek systemowy i zgłasza mu swoje pasy od nowa.
        std::thread::sleep(std::time::Duration::from_millis(700));
        // Działający Dockyard co chwilę wraca ze swoim oknem na wierzch, więc my też.
        let lead = || unsafe {
            SendMessageW(pretender, WM_APP, None, None);
            let first = FindWindowW(w!("Shell_TrayWnd"), None).is_ok_and(|first| first == pretender);
            assert!(first, "nasze okno nie jest pierwsze");
        };
        let screen = *native::bars().last().unwrap(); // najlepiej dodatkowy monitor
        let work = || {
            std::thread::sleep(std::time::Duration::from_millis(250));
            win::screen_of(screen).unwrap().work
        };
        let (monitor, before) = (win::screen_of(screen).unwrap().monitor, work());
        let mut seen = Vec::new();
        for side in [Side::Top, Side::Bottom, Side::Left, Side::Right] {
            let hwnd = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!(""), WS_POPUP, 0, 0, 1, 1, None, None, None, None) }.unwrap();
            let want = match side {
                Side::Top => RECT { bottom: before.top + 1, top: before.top, ..monitor },
                Side::Bottom => RECT { top: before.bottom - 1, ..monitor },
                Side::Left => RECT { right: before.left + 1, ..monitor },
                Side::Right => RECT { left: before.right - 1, ..monitor },
            };
            let mut strip = Strip::new(side);
            lead();
            let got = strip.hold(hwnd, system_bar(), want);
            let (held, again) = (work(), strip.hold(hwnd, system_bar(), want));
            strip.verify(&held);
            let misses = strip.misses;
            // Zmiana wysokości w Wyglądzie: ten sam pasek prosi o inne miejsce.
            let more = match side {
                Side::Top => RECT { bottom: want.bottom + 1, ..want },
                Side::Bottom => RECT { top: want.top - 1, ..want },
                Side::Left => RECT { right: want.right + 1, ..want },
                Side::Right => RECT { left: want.left - 1, ..want },
            };
            lead();
            strip.hold(hwnd, system_bar(), more);
            let grown = work();
            strip.free();
            let after = work();
            let _ = unsafe { DestroyWindow(hwnd) };
            let less = |by: i32| match side {
                Side::Top => RECT { top: before.top + by, ..before },
                Side::Bottom => RECT { bottom: before.bottom - by, ..before },
                Side::Left => RECT { left: before.left + by, ..before },
                Side::Right => RECT { right: before.right - by, ..before },
            };
            seen.push(((held, again, misses, grown, after), (less(1), got, 0, less(2), before)));
        }
        stop.send(()).unwrap();
        tray.join().unwrap();
        for (seen, expected) in seen {
            assert_eq!(seen, expected);
        }
    }
}
