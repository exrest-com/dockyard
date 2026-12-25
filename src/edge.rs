//! Miejsce przy krawędzi ekranu, na które nie wchodzą zmaksymalizowane okna. Rezerwuje je sam Windows, tak samo
//! jak dla swojego paska, i sam zwalnia, gdy program zniknie, także po awarii.

use std::mem::size_of;
use windows::Win32::{
    Foundation::{HWND, RECT},
    UI::Shell::{SHAppBarMessage, ABE_BOTTOM, ABE_TOP, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, APPBARDATA},
};

/// Tą wiadomością Windows mówi o zmianach. Nie słuchamy jej, bo położenie i tak sprawdzamy na bieżąco.
const NOTICE: u32 = 0x8000 + 0x2D1;
/// Tyle razy upominamy się o miejsce, którego Windows nie oddał. Potem dajemy spokój.
const TRIES: u32 = 5;

#[derive(Clone, Copy, PartialEq)]
pub enum Side {
    Top,
    Bottom,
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
}

impl Strip {
    pub fn new(side: Side) -> Self {
        Self { side, held: None, misses: 0, tries: 0 }
    }

    /// Rezerwuje pas i zwraca ten, który naprawdę dostaliśmy. Bez zmian niczego nie wysyła.
    pub fn hold(&mut self, hwnd: HWND, tray: HWND, want: RECT) -> RECT {
        let (own, tray) = (hwnd.0 as isize, tray.0 as isize);
        let known = self.held.as_ref().is_some_and(|held| (held.hwnd, held.tray) == (own, tray));
        if let Some(held) = self.held.as_ref().filter(|held| known && held.want == want) {
            return held.got;
        }
        if !known {
            self.free();
            if !send(ABM_NEW, hwnd, self.side, RECT::default()).0 {
                send(ABM_REMOVE, hwnd, self.side, RECT::default());
                send(ABM_NEW, hwnd, self.side, RECT::default());
            }
        }
        let offered = send(ABM_QUERYPOS, hwnd, self.side, want).1;
        let got = settle(self.side, want, offered);
        send(ABM_SETPOS, hwnd, self.side, got);
        self.held = Some(Held { hwnd: own, tray, want, got });
        got
    }

    /// Porównuje rezerwację z obszarem, który Windows oddaje oknom. Inny program mógł ją skasować.
    pub fn verify(&mut self, work: &RECT) {
        let Some(held) = &mut self.held else { return };
        let kept = match self.side {
            Side::Top => work.top >= held.got.bottom,
            Side::Bottom => work.bottom <= held.got.top,
        };
        self.misses = if kept { 0 } else { self.misses + 1 };
        if kept {
            self.tries = 0;
        } else if self.misses > 1 && self.tries < TRIES {
            (self.misses, self.tries) = (0, self.tries + 1);
            held.tray = 0; // następne `hold` zgłosi wszystko od nowa
        }
    }

    pub fn free(&mut self) {
        if let Some(held) = self.held.take() {
            send(ABM_REMOVE, HWND(held.hwnd as _), self.side, RECT::default());
        }
    }
}

/// Windows odsuwa pas od innych pasków przy tej krawędzi. Na górze grubość ma zostać taka, o jaką prosimy,
/// a na dole wystarcza to, czego nie zajął już ukryty pasek Windows.
fn settle(side: Side, want: RECT, offered: RECT) -> RECT {
    match side {
        Side::Top => RECT { bottom: offered.top + want.bottom - want.top, ..offered },
        Side::Bottom => RECT { top: want.top.min(offered.bottom), ..offered },
    }
}

fn send(message: u32, hwnd: HWND, side: Side, rc: RECT) -> (bool, RECT) {
    let edge = if side == Side::Top { ABE_TOP } else { ABE_BOTTOM };
    let mut data = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: hwnd, uCallbackMessage: NOTICE, uEdge: edge, rc, ..Default::default() };
    let answer = unsafe { SHAppBarMessage(message, &mut data) };
    (answer != 0, data.rc)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(top: i32, bottom: i32) -> RECT {
        RECT { left: 0, top, right: 2560, bottom }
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

    /// Na chwilę zabiera oknom jeden piksel na prawdziwym ekranie, więc tylko na żądanie.
    #[test]
    #[ignore]
    fn windows_gives_the_strip_and_takes_it_back() {
        use crate::{native, win};
        use windows::{core::w, Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP}};
        let bar = *native::bars().last().unwrap(); // najlepiej dodatkowy monitor
        let work = || {
            std::thread::sleep(std::time::Duration::from_millis(250));
            win::screen_of(bar).unwrap().work
        };
        let (monitor, before) = (win::screen_of(bar).unwrap().monitor, work());
        for side in [Side::Top, Side::Bottom] {
            let hwnd = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!(""), WS_POPUP, 0, 0, 1, 1, None, None, None, None) }.unwrap();
            let want = match side {
                Side::Top => RECT { bottom: monitor.top + 1, ..monitor },
                Side::Bottom => RECT { top: before.bottom - 1, ..monitor },
            };
            let mut strip = Strip::new(side);
            let got = strip.hold(hwnd, bar, want);
            let (held, again) = (work(), strip.hold(hwnd, bar, want));
            strip.verify(&held);
            let tries = strip.tries;
            strip.free();
            let after = work();
            let _ = unsafe { DestroyWindow(hwnd) };
            let expected = match side {
                Side::Top => RECT { top: before.top + 1, ..before },
                Side::Bottom => RECT { bottom: before.bottom - 1, ..before },
            };
            assert_eq!((held, again, tries, after), (expected, got, 0, before));
        }
    }
}
