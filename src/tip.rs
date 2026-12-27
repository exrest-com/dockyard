//! Podpowiedzi przy pasku, półce i doku. Te okna są za niskie, żeby zmieścić dymek, więc rysuje go osobne okno:
//! nie zabiera klawiatury, przepuszcza kliknięcia, powstaje przy pierwszej podpowiedzi i znika, gdy długo żadnej nie ma.
//! W pozostałych oknach dymek rysuje sama strona (ui/tips.js), która decyduje też, kiedy go pokazać.

use crate::{
    dock::Dock,
    edge::Side,
    overlay,
    preview::{self, Area, Place},
    spare,
    win::{self, contains, Screen},
    PopupTurn,
};
use serde::Serialize;
use std::{
    sync::{
        mpsc::{channel, Receiver, RecvTimeoutError, Sender},
        Mutex,
    },
    thread,
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use windows::Win32::Foundation::{HWND, RECT};

/// Tak nazywa się też strona: ui/tip.html.
pub const LABEL: &str = "tip";
/// Miejsce na dymek, w pikselach CSS. Okno przycinamy potem do samego dymku.
const SIZE: (f64, f64) = (340.0, 260.0);
/// Tyle dookoła dymku zajmuje jego cień.
const SHADOW: i32 = 14;
/// Co tyle sprawdzamy, czy kursor nie odszedł. Strona zwykle powie o tym pierwsza.
const TICK: Duration = Duration::from_millis(200);
/// Dłuższych podpowiedzi nie ma, a tytuł okna może być dowolny.
const LONGEST: usize = 600;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct View {
    number: u32,
    text: String,
    side: Side,
    /// Środek przycisku, liczony od rogu okna podpowiedzi, i rozmiar tego okna; w pikselach CSS.
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

enum Event {
    Show { panel: isize, area: Area, text: String },
    Drawn { number: u32, frame: Area },
    Hide,
}

pub struct Tips {
    events: Sender<Event>,
    /// Dla strony, która dopiero się wczytała.
    view: Mutex<Option<View>>,
}

struct Open {
    number: u32,
    panel: HWND,
    area: RECT,
    scale: f64,
}

struct Host {
    app: AppHandle,
    number: u32,
    open: Option<Open>,
}

pub fn start(app: AppHandle) {
    let (sender, events) = channel();
    app.manage(Tips { events: sender, view: Mutex::default() });
    thread::spawn(move || Host { app, number: 0, open: None }.run(events));
}

fn send(app: &AppHandle, event: Event) {
    if let Some(tips) = app.try_state::<Tips>() {
        let _ = tips.events.send(event);
    }
}

pub fn hide(app: &AppHandle) {
    send(app, Event::Hide);
}

#[tauri::command]
pub fn tip_show(window: WebviewWindow, text: String, area: Area) {
    if let Ok(panel) = window.hwnd() {
        send(window.app_handle(), Event::Show { panel: panel.0 as isize, area, text: text.chars().take(LONGEST).collect() });
    }
}

#[tauri::command]
pub fn tip_hide(app: AppHandle) {
    hide(&app);
}

#[tauri::command]
pub fn tip_state(tips: State<Tips>) -> Option<View> {
    tips.view.lock().unwrap().clone()
}

/// Strona narysowała dymek w tym miejscu okna.
#[tauri::command]
pub fn tip_drawn(app: AppHandle, number: u32, frame: Area) {
    send(&app, Event::Drawn { number, frame });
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
                Some(Event::Drawn { number, frame }) => self.reveal(number, frame),
                Some(Event::Hide) => self.close(),
                // Pasek chowa się pod filmem albo grą także wtedy, gdy mysz stoi w miejscu.
                None if self.open.as_ref().is_some_and(|open| !win::is_visible(open.panel) || !preview::cursor().is_some_and(|at| contains(&open.area, at))) => self.close(),
                None => {}
            }
        }
    }

    fn window(&self) -> Option<HWND> {
        self.app.get_webview_window(LABEL)?.hwnd().ok().map(|hwnd| HWND(hwnd.0))
    }

    fn show(&mut self, panel: isize, area: Area, text: String) {
        // Otwarte okienko albo podgląd okien mówi więcej, a dymek by je zasłaniał.
        let busy = self.app.state::<Dock>().popup.lock().unwrap().is_some() || self.app.get_webview_window(preview::LABEL).and_then(|window| window.hwnd().ok()).is_some_and(|hwnd| win::is_visible(HWND(hwnd.0)));
        let Some(Place { area, bar, side, screen }) = preview::locate(&self.app, panel, area).filter(|_| !busy) else { return self.close() };
        let made = {
            let turn = self.app.state::<PopupTurn>();
            let _turn = turn.0.lock().unwrap();
            spare::unused(&self.app, LABEL);
            match self.app.get_webview_window(LABEL) {
                Some(_) => Ok(()),
                None => overlay(&self.app, LABEL, words::pick("Podpowiedź", "Tooltip"), SIZE, true).map(drop),
            }
        };
        if let Err(e) = made {
            return eprintln!("podpowiedź: {e}");
        }
        let Some(hwnd) = self.window() else { return };
        self.number = self.number.wrapping_add(1);
        let place = place(side, &area, &bar, &screen);
        if self.open.is_none() {
            win::set_visible(hwnd, false);
        }
        // Na monitorze o innej skali Windows sam zmienia rozmiar przenoszonego okna, stąd drugi raz.
        win::place(hwnd, &place);
        win::place(hwnd, &place);
        let css = |px: i32| px as f64 / screen.scale;
        let view = View {
            number: self.number,
            text,
            side,
            x: css((area.left + area.right) / 2 - place.left),
            y: css((area.top + area.bottom) / 2 - place.top),
            width: css(place.right - place.left),
            height: css(place.bottom - place.top),
        };
        self.open = Some(Open { number: self.number, panel: HWND(panel as _), area, scale: screen.scale });
        *self.app.state::<Tips>().view.lock().unwrap() = Some(view.clone());
        let _ = self.app.emit_to(LABEL, "tip", view);
    }

    fn reveal(&mut self, number: u32, frame: Area) {
        let (Some(open), Some(hwnd)) = (self.open.as_ref().filter(|open| open.number == number), self.window()) else { return };
        let (r, room) = (frame.at((0, 0), open.scale), (SHADOW as f64 * open.scale).round() as i32);
        win::clip(hwnd, &RECT { left: r.left - room, top: r.top - room, right: r.right + room, bottom: r.bottom + room });
        if !win::is_visible(hwnd) {
            win::raise(hwnd);
        }
    }

    fn close(&mut self) {
        self.app.state::<Tips>().view.lock().unwrap().take();
        if self.open.take().is_none() {
            return;
        }
        if let Some(hwnd) = self.window() {
            win::set_visible(hwnd, false);
        }
        spare::unused(&self.app, LABEL);
    }
}

/// Okno stoi przy pasku i nie wychodzi poza monitor. Dymek na środek przycisku ustawia w nim strona.
fn place(side: Side, area: &RECT, bar: &RECT, Screen { monitor, scale, .. }: &Screen) -> RECT {
    let px = |v: f64| (v * scale).round() as i32;
    let (width, height) = (px(SIZE.0), px(SIZE.1));
    let along = |middle: i32, size: i32, from: i32, to: i32| (middle - size / 2).min(to - size).max(from);
    let left = match side {
        Side::Left => bar.right,
        Side::Right => bar.left - width,
        _ => along((area.left + area.right) / 2, width, monitor.left, monitor.right),
    };
    let top = match side {
        Side::Top => bar.bottom,
        Side::Bottom => bar.top - height,
        _ => along((area.top + area.bottom) / 2, height, monitor.top, monitor.bottom),
    };
    RECT { left, top, right: left + width, bottom: top + height }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stands_by_the_bar_and_never_leaves_the_monitor() {
        let monitor = RECT { left: 1920, top: 0, right: 1920 + 2560, bottom: 1440 };
        let screen = |scale| Screen { monitor, work: monitor, scale };
        let (top, low) = (RECT { bottom: 48, ..monitor }, RECT { top: 1392, ..monitor });
        let tile = |left: i32, bar: &RECT| RECT { left, right: left + 40, ..*bar };
        let r = place(Side::Top, &tile(3000, &top), &top, &screen(1.0));
        assert_eq!((r.left, r.top, r.right - r.left, r.bottom - r.top), (3020 - 170, 48, 340, 260));
        let r = place(Side::Bottom, &tile(1920, &low), &low, &screen(1.5));
        assert_eq!((r.left, r.bottom, r.right - r.left), (1920, 1392, 510));
        assert_eq!(place(Side::Top, &tile(monitor.right - 40, &top), &top, &screen(1.0)).right, monitor.right);
        let dock = RECT { left: 1920, top: 300, right: 1990, bottom: 1100 };
        let r = place(Side::Left, &RECT { top: 310, bottom: 360, ..dock }, &dock, &screen(1.0));
        assert_eq!((r.left, r.top), (1990, 335 - 130));
        let dock = RECT { left: monitor.right - 70, right: monitor.right, ..dock };
        assert_eq!(place(Side::Right, &RECT { top: 0, bottom: 40, ..dock }, &dock, &screen(1.0)).right, monitor.right - 70);
    }
}
