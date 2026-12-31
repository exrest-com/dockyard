//! Podpowiedzi okien, które rysujemy sami. Dymek jest osobnym oknem, bo pasek i dok są za niskie, żeby go zmieścić:
//! nie zabiera klawiatury i przepuszcza kliknięcia. Kiedy go pokazać, decyduje to okno, nad którym stoi kursor
//! (`crates/canvas/src/stage.rs`).

use crate::{
    dock::Dock,
    edge::Side,
    faces,
    preview::{self, Area, Place},
    win::{self, contains, Screen},
    Popup,
};
use canvas::host::Spec;
use face::tip::{size, Bubble, ROOM};
use std::{
    sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender},
    thread,
    time::Duration,
};
use tauri::{AppHandle, Manager};
use windows::Win32::{
    Foundation::{HWND, POINT, RECT},
    UI::WindowsAndMessaging::GetWindowRect,
};

const LABEL: &str = "tip";
/// Między paskiem a dymkiem i od brzegu ekranu, w pikselach CSS.
const GAP: f64 = 8.0;
const EDGE: f64 = 6.0;
/// To samo w okienku i w oknie: od elementu i od brzegu karty.
const NEAR: f64 = 7.0;
const RIM: f64 = 5.0;
/// Przy szerszym elemencie dymek trzyma się kursora.
const WIDE: f64 = 220.0;
/// Co tyle sprawdzamy, czy kursor nie odszedł. Okno pod nim zwykle powie o tym pierwsze.
const TICK: Duration = Duration::from_millis(200);
/// Dłuższych podpowiedzi nie ma, a tytuł okna może być dowolny.
const LONGEST: usize = 600;

enum Event {
    Show { panel: isize, area: Area, text: String },
    Hide,
}

pub struct Tips(Sender<Event>);

struct Host {
    app: AppHandle,
    /// Okno i jego przycisk, nad którym jest dymek.
    open: Option<(HWND, RECT)>,
}

pub fn start(app: AppHandle) {
    let (sender, events) = channel();
    app.manage(Tips(sender));
    thread::spawn(move || Host { app, open: None }.run(events));
}

fn send(app: &AppHandle, event: Event) {
    if let Some(tips) = app.try_state::<Tips>() {
        let _ = tips.0.send(event);
    }
}

pub fn hide(app: &AppHandle) {
    send(app, Event::Hide);
}

/// Podpowiedź do miejsca w oknie paska albo doku.
pub fn over(app: &AppHandle, panel: HWND, area: impl Into<Area>, text: String) {
    send(app, Event::Show { panel: panel.0 as isize, area: area.into(), text: text.chars().take(LONGEST).collect() });
}

impl Host {
    fn run(mut self, events: Receiver<Event>) {
        loop {
            let event = if self.open.is_some() {
                match events.recv_timeout(TICK) {
                    Err(RecvTimeoutError::Disconnected) => return,
                    event => event.ok(),
                }
            } else {
                match events.recv() {
                    Err(_) => return,
                    event => event.ok(),
                }
            };
            match event {
                Some(Event::Show { panel, area, text }) => self.show(panel, area, text),
                Some(Event::Hide) => self.close(),
                // Pasek chowa się pod filmem albo grą także wtedy, gdy mysz stoi w miejscu.
                None if self.open.as_ref().is_some_and(|(panel, area)| !win::is_visible(*panel) || !preview::cursor().is_some_and(|at| contains(area, at))) => self.close(),
                None => {}
            }
        }
    }

    fn show(&mut self, panel: isize, area: Area, text: String) {
        if let Some(card) = card(&self.app, HWND(panel as _)) {
            let area = area.at((card.window.left, card.window.top), card.screen.scale);
            let at = preview::cursor();
            return self.put(panel, area, text, move |size| inside(size, &area, at, &card));
        }
        // Otwarte okienko albo podgląd okien mówi więcej, a dymek by je zasłaniał.
        let busy = self.app.state::<Dock>().popup.lock().unwrap().is_some() || faces::hwnd(&self.app, preview::LABEL).is_some_and(win::is_visible);
        let Some(Place { area, bar, side, screen }) = preview::locate(&self.app, panel, area).filter(|_| !busy) else { return self.close() };
        self.put(panel, area, text, move |size| place(side, size, &area, &bar, &screen));
    }

    fn put(&mut self, panel: isize, area: RECT, text: String, place: impl FnOnce((f64, f64)) -> RECT + Send + 'static) {
        let spec = Spec { ghost: true, ..Spec::overlay(LABEL, words::pick("Podpowiedź", "Tooltip"), RECT::default()) };
        let Some(hwnd) = faces::open(&self.app, spec, Bubble::default) else { return };
        self.open = Some((HWND(panel as _), area));
        let hwnd = hwnd.0 as isize;
        faces::post(&self.app, move |host| {
            let size = size(&text, &host.gfx.words);
            let place = place((size.w.into(), size.h.into()));
            let now = host.now();
            // Na monitorze o innej skali Windows sam zmienia rozmiar przenoszonego okna, stąd drugi raz.
            win::place(HWND(hwnd as _), &place);
            win::place(HWND(hwnd as _), &place);
            host.with::<Bubble, _>(LABEL, |stage| stage.view.say(&text, now));
            host.show(LABEL, true);
            win::raise(HWND(hwnd as _));
        });
    }

    fn close(&mut self) {
        if self.open.take().is_some() {
            faces::post(&self.app, |host| host.show(LABEL, false));
        }
    }
}

/// Okienko albo okno, w którym jest element z podpowiedzią.
struct Card {
    window: RECT,
    /// To, co z niego widać.
    seen: RECT,
    screen: Screen,
}

/// `None` dla paska, półki i doku: tam dymek staje obok okna, a nie w nim.
fn card(app: &AppHandle, hwnd: HWND) -> Option<Card> {
    let label = faces::label(app, hwnd)?;
    if label.starts_with("panel-") || label == "bar" || label.starts_with("bar-") {
        return None;
    }
    let mut window = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut window) }.ok()?;
    let screen = win::screen_of(hwnd)?;
    let popup = Popup::ALL.iter().any(|popup| popup.shape().0 == label && *popup != Popup::Launchpad);
    let (x, y) = if popup { Popup::ROOM } else { (0.0, 0.0) };
    let px = |v: f64| (v * screen.scale).round() as i32;
    let seen = RECT { left: window.left + px(x), top: window.top + px(y), right: window.right - px(x), bottom: window.bottom - px(y) };
    Some(Card { window, seen, screen })
}

/// Dymek stoi nad elementem, a gdy nie ma tam miejsca, pod nim. `size` to rozmiar okna, razem z miejscem na cień.
fn inside(size: (f64, f64), area: &RECT, cursor: Option<POINT>, Card { seen, screen, .. }: &Card) -> RECT {
    let px = |v: f64| (v * screen.scale).round() as i32;
    let room = px(ROOM.into());
    let (width, height) = (px(size.0) - 2 * room, px(size.1) - 2 * room);
    let (left, right, top, bottom) = (seen.left + px(RIM), seen.right - px(RIM), seen.top + px(RIM), seen.bottom - px(RIM));
    let cursor = cursor.filter(|at| contains(area, *at));
    let middle = cursor.filter(|_| area.right - area.left > px(WIDE)).map_or((area.left + area.right) / 2, |at| at.x);
    let (above, below) = (area.top - px(NEAR) - height, area.bottom + px(NEAR));
    let y = cursor.map_or(area.top, |at| at.y);
    let y = if above >= top {
        above
    } else if below + height <= bottom {
        below
    } else if y + px(20.0) + height <= bottom {
        y + px(20.0)
    } else {
        (y - px(12.0) - height).max(top)
    };
    let x = (middle - width / 2).min(right - width).max(left);
    RECT { left: x - room, top: y - room, right: x + width + room, bottom: y + height + room }
}

/// Dymek stoi przy pasku, na środku przycisku, i nie wychodzi poza monitor. `size` to rozmiar okna, razem z miejscem na cień.
fn place(side: Side, size: (f64, f64), area: &RECT, bar: &RECT, Screen { monitor, scale, .. }: &Screen) -> RECT {
    let px = |v: f64| (v * scale).round() as i32;
    let (width, height, room) = (px(size.0), px(size.1), px(ROOM.into()));
    let near = room - px(GAP); // cień wchodzi na pasek
    let along = |middle: i32, size: i32, from: i32, to: i32| (middle - size / 2).min(to - px(EDGE) + room - size).max(from + px(EDGE) - room);
    let left = match side {
        Side::Left => bar.right - near,
        Side::Right => bar.left + near - width,
        _ => along((area.left + area.right) / 2, width, monitor.left, monitor.right),
    };
    let top = match side {
        Side::Top => bar.bottom - near,
        Side::Bottom => bar.top + near - height,
        _ => along((area.top + area.bottom) / 2, height, monitor.top, monitor.bottom),
    };
    RECT { left, top, right: left + width, bottom: top + height }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stands_over_an_element_of_a_card_and_stays_in_it() {
        let monitor = RECT { left: 0, top: 0, right: 2560, bottom: 1440 };
        let window = RECT { left: 100, top: 100, right: 516, bottom: 720 };
        let seen = RECT { left: 108, top: 110, right: 508, bottom: 710 };
        let card = Card { window, seen, screen: Screen { monitor, work: monitor, scale: 1.0 } };
        let size = (100.0 + 2.0 * f64::from(ROOM), 30.0 + 2.0 * f64::from(ROOM));
        let room = ROOM as i32;
        let bubble = |area: RECT, at: Option<POINT>| {
            let r = inside(size, &area, at, &card);
            (r.left + room, r.top + room, r.right - room, r.bottom - room)
        };
        assert_eq!(bubble(RECT { left: 300, top: 400, right: 340, bottom: 440 }, None), (270, 363, 370, 393), "nad elementem");
        assert_eq!(bubble(RECT { left: 460, top: 120, right: 500, bottom: 160 }, None), (403, 167, 503, 197), "u góry pod nim, ale nie poza kartą");
        let whole = RECT { left: 118, top: 120, right: 498, bottom: 700 };
        assert_eq!(bubble(whole, Some(POINT { x: 200, y: 300 })), (150, 320, 250, 350), "przy dużym trzyma się kursora");
        assert_eq!(bubble(whole, Some(POINT { x: 200, y: 690 })).1, 690 - 12 - 30);
    }

    #[test]
    fn stands_by_the_bar_and_never_leaves_the_monitor() {
        let monitor = RECT { left: 1920, top: 0, right: 1920 + 2560, bottom: 1440 };
        let screen = |scale| Screen { monitor, work: monitor, scale };
        let (top, low) = (RECT { bottom: 48, ..monitor }, RECT { top: 1392, ..monitor });
        let tile = |left: i32, bar: &RECT| RECT { left, right: left + 40, ..*bar };
        // Sam dymek ma tu 100 na 30, a reszta to cień.
        let size = (100.0 + 2.0 * f64::from(ROOM), 30.0 + 2.0 * f64::from(ROOM));
        let bubble = |side, area: &RECT, bar: &RECT, scale: f64| {
            let r = place(side, size, area, bar, &screen(scale));
            let room = (f64::from(ROOM) * scale).round() as i32;
            (r.left + room, r.top + room, r.right - room, r.bottom - room)
        };
        assert_eq!(bubble(Side::Top, &tile(3000, &top), &top, 1.0), (2970, 56, 3070, 86));
        assert_eq!(bubble(Side::Bottom, &tile(1920, &low), &low, 1.5), (1929, 1335, 2079, 1380));
        assert_eq!(bubble(Side::Top, &tile(monitor.right - 40, &top), &top, 1.0).2, monitor.right - 6);
        let dock = RECT { left: 1920, top: 300, right: 1990, bottom: 1100 };
        assert_eq!(bubble(Side::Left, &RECT { top: 310, bottom: 360, ..dock }, &dock, 1.0), (1998, 320, 2098, 350));
        let dock = RECT { left: monitor.right - 70, right: monitor.right, ..dock };
        let r = bubble(Side::Right, &RECT { top: 0, bottom: 40, ..dock }, &dock, 1.0);
        assert_eq!((r.1, r.2), (6, monitor.right - 78));
    }
}
