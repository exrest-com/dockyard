//! Półka ze skrótami: przykleja się nad paskiem zadań, chowa do uchwytu,
//! gdy zasłaniałby okno, i znika przy pełnym ekranie.
//!
//! Okno ma stały rozmiar (pasek + miejsce na podpis), a poza samym paskiem przepuszcza
//! kliknięcia. Dzięki temu chowanie to tylko animacja CSS i nic nie miga przy zmianie rozmiaru.

use crate::{
    config::Store,
    win::{self, contains, Cover, Screen},
    Popup,
};
use serde::Serialize;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use windows::Win32::{
    Foundation::{HWND, POINT, RECT},
    UI::{
        Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON},
        WindowsAndMessaging::{GetCursorPos, GetForegroundWindow},
    },
};

// Wymiary w pikselach CSS; te same wartości są w ui/bar.css.
const SIDE: f64 = 90.0; // margines na podpis skrajnej ikony
const HEAD: f64 = 110.0; // miejsce na podpis i na ikonę ściąganą z półki
const GAP: f64 = 8.0; // odstęp od paska zadań
const WIDTH_STEP: f64 = 480.0;
const HANDLE_W: f64 = 180.0; // strefa najechania na uchwyt
const HANDLE_H: f64 = 12.0;

const TICK: Duration = Duration::from_millis(40);
const SCAN_EVERY: u32 = 6;
const OPEN_DELAY: Duration = Duration::from_millis(120);
const CLOSE_DELAY: Duration = Duration::from_millis(400);
const AWAY_DELAY: Duration = Duration::from_millis(150);

#[derive(Default)]
pub struct Dock {
    /// Rozmiar paska zgłoszony przez UI. Dopóki go nie ma, okno pozostaje ukryte.
    pub size: Mutex<Option<(f64, f64)>>,
    pub menu_open: AtomicBool,
    /// Otwarte okienko. Naraz może być tylko jedno.
    pub popup: Mutex<Option<Popup>>,
    /// Niewidoczne okno odbierające przeciągane pliki (HWND), gdy już istnieje.
    pub catcher: Mutex<Option<isize>>,
    /// Nad paskiem są właśnie przeciągane pliki.
    pub files_over: AtomicBool,
    /// Strona półki dopiero wstała, także po awarii, i nie wie, jak ma wyglądać.
    pub unaware: AtomicBool,
    /// Do kiedy półka ma być odsłonięta, żeby było widać, co się na niej zmienia.
    shown_until: Mutex<Option<Instant>>,
}

impl Dock {
    pub fn show_for(&self, time: Duration) {
        *self.shown_until.lock().unwrap() = Some(Instant::now() + time);
    }
}

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Mode {
    Open,
    Handle,
    Hidden,
}

#[derive(Clone, Copy, PartialEq, Serialize)]
struct View {
    mode: Mode,
    /// Kursor jest nad paskiem i pasek przyjmuje kliknięcia.
    over: bool,
}

struct Layout {
    window: RECT,
    bar: RECT,
    /// Strefa, w której kursor trzyma półkę otwartą. Obejmuje też cały uchwyt: gdyby był
    /// szerszy od półki, na jego brzegu półka otwierałaby się i chowała w kółko.
    hot: RECT,
    handle: RECT,
    /// Gdzie łapiemy przeciągane pliki: cały pasek i okolice półki. Pole rośnie, gdy pliki już
    /// nad nim są, żeby drobny ruch ręki ich nie gubił. Nad cudzym oknem jest małe, bo zabierałoby
    /// mu upuszczane rzeczy.
    drop_strip: RECT,
    drop_free: RECT,
    drop_covered: RECT,
    drop_active: RECT,
}

impl Layout {
    fn new(screen: &Screen, (width, height): (f64, f64)) -> Self {
        let px = |v: f64| (v * screen.scale).round() as i32;
        let center = (screen.work.left + screen.work.right) / 2;
        let bottom = screen.work.bottom;
        let centered = |w: i32, top: i32, bottom: i32| RECT {
            left: center - w / 2,
            top,
            right: center - w / 2 + w,
            bottom,
        };
        let bar_top = bottom - px(GAP) - px(height);
        Layout {
            // Szerokość rośnie skokami: zmiana rozmiaru okna przy każdej ikonie szarpałaby animacją.
            window: centered(
                px(((width + 2.0 * SIDE) / WIDTH_STEP).ceil() * WIDTH_STEP),
                bar_top - px(HEAD),
                bottom,
            ),
            bar: centered(px(width), bar_top, bottom - px(GAP)),
            hot: centered(px(width.max(HANDLE_W)), bar_top, bottom),
            handle: centered(px(HANDLE_W), bottom - px(HANDLE_H), bottom),
            drop_free: centered(px((width + 320.0).max(640.0)), bar_top - px(100.0), bottom),
            drop_covered: centered(px((width + 200.0).max(560.0)), bottom - px(64.0), bottom),
            drop_active: centered(px((width + 560.0).max(960.0)), bar_top - px(200.0), bottom),
            drop_strip: RECT { top: bottom - px(GAP), ..screen.monitor },
        }
    }
}

/// Prostokąt paska na ekranie wraz ze skalą, do ustawienia nad nim okna wyboru.
pub fn bar_rect(app: &AppHandle) -> Option<(RECT, Screen)> {
    let size = (*app.state::<Dock>().size.lock().unwrap())?;
    let screen = win::primary_screen()?;
    Some((Layout::new(&screen, size).bar, screen))
}

pub fn start(window: WebviewWindow) -> tauri::Result<isize> {
    // HWND nie jest Send, więc do wątku przechodzi jako liczba.
    let raw = window.hwnd()?.0 as isize;
    win::make_overlay(HWND(raw as _), true);
    win::make_bare(&window)?;
    let app = window.app_handle().clone();
    thread::spawn(move || run(app, HWND(raw as _)));
    Ok(raw)
}

/// Zamyka okienko po kliknięciu gdzie indziej. Patrzymy na okno pierwszoplanowe,
/// a nie na zdarzenia fokusu, bo te przychodzą też przy przejściu fokusu do wnętrza WebView.
#[derive(Default)]
struct PopupWatch {
    seen: bool,
    away: Option<Instant>,
}

impl PopupWatch {
    fn check(&mut self, app: &AppHandle) {
        let front = unsafe { GetForegroundWindow() };
        if win::pid(front) == std::process::id() && !crate::agent::is_window(app, front) && !crate::is_app_window(front) {
            self.seen = true;
            self.away = None;
        } else if self.seen && self.away.get_or_insert_with(Instant::now).elapsed() > AWAY_DELAY.max(crate::tray::grace()) {
            crate::hide_popup(app);
        }
    }
}

fn run(app: AppHandle, hwnd: HWND) {
    let dock = app.state::<Dock>();
    let store = app.state::<Store>();
    let mut view = View { mode: Mode::Hidden, over: false };
    let mut cover = Cover::Free;
    let mut hover_since: Option<Instant> = None;
    let mut last_hot: Option<Instant> = None;
    let mut popup_watch = PopupWatch::default();
    let mut was_pressed = false;
    let mut incoming = false; // przycisk wciśnięto poza programem: możliwe przeciąganie plików
    let mut own_drag = false; // przycisk wciśnięto na półce: przeciąganie jej ikony
    let mut catching = false;

    for tick in 0u32.. {
        thread::sleep(TICK);
        let Some(size) = *dock.size.lock().unwrap() else { continue };
        let Some(screen) = win::primary_screen() else { continue };
        let layout = Layout::new(&screen, size);
        let (on, always_visible) = store.peek(|c| (c.parts.shelf, c.always_visible));
        win::place(hwnd, &layout.window);

        if tick % SCAN_EVERY == 0 {
            cover = win::cover(&layout.bar, &screen.monitor);
        }

        let popup = *dock.popup.lock().unwrap();
        match popup {
            Some(_) => popup_watch.check(&app),
            None => popup_watch = PopupWatch::default(),
        }

        let mut cursor = POINT::default();
        let known = unsafe { GetCursorPos(&mut cursor) }.is_ok();
        let pressed = unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } < 0;
        if pressed != was_pressed {
            incoming = pressed && !win::is_ours_at(cursor);
            own_drag = pressed && view.over;
            was_pressed = pressed;
        }
        if let Some(catcher) = *dock.catcher.lock().unwrap() {
            let catcher = HWND(catcher as _);
            let around = if catching && dock.files_over.load(Relaxed) {
                layout.drop_active
            } else if view.mode == Mode::Open {
                layout.drop_free
            } else {
                layout.drop_covered
            };
            let parts = [around, layout.drop_strip];
            catching = on && incoming && parts.iter().any(|r| contains(r, cursor));
            if catching {
                win::place_parts(catcher, &parts);
                // Za każdym razem na wierzch: inne okno „zawsze na wierzchu” mogło nas przykryć,
                // a wtedy po odsunięciu nie dałoby się wrzucić pliku drugi raz.
                win::raise(catcher);
            } else {
                win::set_visible(catcher, false);
            }
        }
        let area = if view.mode == Mode::Open { &layout.hot } else { &layout.handle };
        let hot = known && contains(area, cursor);
        let now = Instant::now();
        if hot {
            hover_since.get_or_insert(now);
            last_hot = Some(now);
        } else {
            hover_since = None;
        }

        // Przeciąganie: póki przycisk jest wciśnięty, półka nie może „uciec” spod kursora.
        let held = own_drag && pressed;
        if held {
            last_hot = Some(now); // po puszczeniu półka zostaje jeszcze chwilę
        }
        let shown = dock.shown_until.lock().unwrap().is_some_and(|until| now < until);
        let busy = held
            || shown
            || dock.menu_open.load(Relaxed)
            || dock.files_over.load(Relaxed)
            || popup == Some(Popup::Picker);
        let hovered = match view.mode {
            Mode::Open => last_hot.is_some_and(|t| now - t < CLOSE_DELAY),
            Mode::Handle => hover_since.is_some_and(|t| now - t >= OPEN_DELAY),
            Mode::Hidden => false,
        };

        let mode = if !on && !shown && popup != Some(Popup::Picker) {
            Mode::Hidden // wyłączona w centrum; komunikaty o błędach i tak musi pokazać
        } else if busy {
            Mode::Open
        } else if cover == Cover::Fullscreen {
            Mode::Hidden
        } else if matches!(popup, Some(Popup::Start | Popup::Search | Popup::Center)) {
            Mode::Handle // półka zniknęłaby pod tym oknem; w Starcie są te same skróty
        } else if cover == Cover::Free || hovered || always_visible {
            Mode::Open
        } else {
            Mode::Handle
        };
        let over = mode == Mode::Open && (held || (known && contains(&layout.bar, cursor)));

        let next = View { mode, over };
        let changed = next != view;
        if changed {
            win::set_click_through(hwnd, !over);
            win::set_visible(hwnd, mode != Mode::Hidden);
            view = next;
        }
        if changed || dock.unaware.swap(false, Relaxed) {
            let _ = app.emit_to("bar", "dock", view);
        }
    }
}
