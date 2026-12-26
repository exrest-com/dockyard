//! Półka ze skrótami: przykleja się nad paskiem zadań, chowa do uchwytu,
//! gdy zasłaniałby okno, i znika przy pełnym ekranie.
//!
//! Okno ma stały rozmiar (pasek + miejsce na podpis), a poza samym paskiem przepuszcza
//! kliknięcia. Dzięki temu chowanie to tylko animacja CSS i nic nie miga przy zmianie rozmiaru.
//!
//! Gdy styl stawia pasek u góry, półka jest dokiem: stoi na samym dole każdego monitora, nie chowa się
//! pod oknami i ma na to własne, zarezerwowane miejsce.

use crate::{
    config::Store,
    edge::{self, Strip},
    native, page,
    taskbar::Taskbar,
    win::{self, contains, Cover, Screen},
    Popup,
};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::{
    Foundation::{HWND, POINT, RECT},
    UI::{
        Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON},
        WindowsAndMessaging::{GetAncestor, GetCursorPos, GetForegroundWindow, GA_ROOTOWNER},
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
const VERIFY_EVERY: u32 = 50; // co dwie sekundy
const OPEN_DELAY: Duration = Duration::from_millis(120);
const CLOSE_DELAY: Duration = Duration::from_millis(400);
const AWAY_DELAY: Duration = Duration::from_millis(150);

#[derive(Default)]
pub struct Dock {
    /// Rozmiar półki zgłoszony przez stronę każdego okna. Dopóki go nie ma, okno pozostaje ukryte.
    pub size: Mutex<HashMap<String, (f64, f64)>>,
    pub menu_open: AtomicBool,
    /// Otwarte okienko. Naraz może być tylko jedno.
    pub popup: Mutex<Option<Popup>>,
    /// Niewidoczne okno odbierające przeciągane pliki (HWND), gdy już istnieje.
    pub catcher: Mutex<Option<isize>>,
    /// Okno półki, do której trafią przeciągane pliki: etykieta i HWND.
    pub catching: Mutex<(String, isize)>,
    /// Nad paskiem są właśnie przeciągane pliki.
    pub files_over: AtomicBool,
    /// Strony półek, które dopiero wstały, także po awarii, i nie wiedzą, jak mają wyglądać.
    pub unaware: Mutex<HashSet<String>>,
    /// Miejsce każdej półki na ekranie (po HWND), razem z tym, o ile wystają powiększone ikony.
    bars: Mutex<HashMap<isize, RECT>>,
    /// Do kiedy półka ma być odsłonięta, żeby było widać, co się na niej zmienia.
    shown_until: Mutex<Option<Instant>>,
}

impl Dock {
    pub fn show_for(&self, time: Duration) {
        *self.shown_until.lock().unwrap() = Some(Instant::now() + time);
    }

    /// Prostokąt półki, o ile to jej okno.
    pub fn bar_of(&self, hwnd: isize) -> Option<RECT> {
        self.bars.lock().unwrap().get(&hwnd).copied()
    }
}

/// Półka z głównego monitora; pozostałe mają numery.
pub const FIRST: &str = "bar";

pub fn is_shelf(label: &str) -> bool {
    label == FIRST || label.starts_with("bar-")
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
    /// `raised`: pasek stoi u góry, więc półka schodzi na sam dół ekranu.
    fn new(screen: &Screen, (width, height): (f64, f64), raised: bool) -> Self {
        let px = |v: f64| (v * screen.scale).round() as i32;
        let center = (screen.work.left + screen.work.right) / 2;
        let bottom = if raised { screen.monitor.bottom } else { screen.work.bottom };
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
    let size = *app.state::<Dock>().size.lock().unwrap().get(FIRST)?;
    let screen = win::primary_screen()?;
    Some((Layout::new(&screen, size, app.state::<Taskbar>().raised()).bar, screen))
}

/// Ile pikseli CSS od dołu ekranu zajmuje dok. Zwykła półka tu się nie liczy, bo chowa się przed Launchpadem.
pub fn height(app: &AppHandle) -> f64 {
    let size = app.state::<Dock>().size.lock().unwrap().get(FIRST).copied();
    size.filter(|_| app.state::<Taskbar>().raised()).map_or(0.0, |(_, height)| height + 2.0 * GAP)
}

/// Okno półki na jednym monitorze.
struct Shelf {
    label: String,
    hwnd: HWND,
    view: View,
    cover: Cover,
    hover_since: Option<Instant>,
    last_hot: Option<Instant>,
    /// Miejsce, na które nie wchodzą okna, gdy półka jest dokiem.
    strip: Strip,
}

/// HWND nie jest Send, a okno półki powstaje na innym wątku niż ten, który nią rusza.
unsafe impl Send for Shelf {}

impl Shelf {
    fn create(app: &AppHandle, index: usize) -> tauri::Result<Self> {
        let label = if index == 0 { FIRST.to_owned() } else { format!("{FIRST}-{index}") };
        let window = page::window(app, &label, "bar.html")
            .title(words::pick("Półka", "Shelf"))
            .inner_size(400.0, 108.0)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .resizable(false)
            .focusable(false)
            .focused(false)
            .skip_taskbar(true)
            .always_on_top(true)
            .visible(false)
            .build()?;
        let hwnd = HWND(window.hwnd()?.0);
        win::make_overlay(hwnd, true);
        win::make_bare(&window)?;
        let view = View { mode: Mode::Hidden, over: false };
        Ok(Self { label, hwnd, view, cover: Cover::Free, hover_since: None, last_hot: None, strip: Strip::new(edge::Side::Bottom) })
    }

    fn show(&mut self, app: &AppHandle, next: View) {
        let changed = next != self.view;
        if changed {
            win::set_click_through(self.hwnd, !next.over);
            win::set_visible(self.hwnd, next.mode != Mode::Hidden);
            self.view = next;
        }
        if app.state::<Dock>().unaware.lock().unwrap().remove(&self.label) || changed {
            let _ = app.emit_to(&self.label, "dock", self.view);
        }
    }

    /// Na tym monitorze półki teraz nie ma.
    fn leave(&mut self, app: &AppHandle) {
        self.strip.free();
        app.state::<Dock>().bars.lock().unwrap().remove(&(self.hwnd.0 as isize));
        self.show(app, View { mode: Mode::Hidden, over: false });
    }
}

pub fn start(app: &AppHandle) -> tauri::Result<()> {
    let first = Shelf::create(app, 0)?;
    *app.state::<Dock>().catching.lock().unwrap() = (first.label.clone(), first.hwnd.0 as isize);
    let app = app.clone();
    thread::spawn(move || run(app, first));
    Ok(())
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
        // Lista albo paleta kolorów należy do procesu stron, ale jej właścicielem jest nasze okienko.
        let windows = [front, unsafe { GetAncestor(front, GA_ROOTOWNER) }];
        let ours = windows.iter().any(|hwnd| win::pid(*hwnd) == std::process::id());
        if ours && !windows.iter().any(|hwnd| crate::agent::is_window(app, *hwnd) || crate::is_app_window(*hwnd)) {
            self.seen = true;
            self.away = None;
        } else if self.seen && self.away.get_or_insert_with(Instant::now).elapsed() > AWAY_DELAY.max(crate::tray::grace()) {
            crate::hide_popup(app);
        }
    }
}

fn run(app: AppHandle, first: Shelf) {
    let dock = app.state::<Dock>();
    let store = app.state::<Store>();
    let mut shelves = vec![first];
    let mut natives: Vec<HWND> = Vec::new();
    let mut corners: Vec<POINT> = Vec::new(); // rogi monitorów z paskami systemowymi
    let mut popup_watch = PopupWatch::default();
    let mut was_pressed = false;
    let mut incoming = false; // przycisk wciśnięto poza programem: możliwe przeciąganie plików
    let mut own_drag = None; // przycisk wciśnięto na tej półce: przeciąganie jej ikony
    let mut catching = None;

    for tick in 0u32.. {
        thread::sleep(TICK);
        let raised = app.state::<Taskbar>().raised();
        if raised && (natives.is_empty() || tick % SCAN_EVERY == 0) {
            // Bez Eksploratora nie ma pasków systemowych, a doki zostają na monitorach, na których były.
            let found = native::bars();
            if !found.is_empty() {
                corners = found.iter().filter_map(|bar| win::screen_of(*bar)).map(|s| POINT { x: s.monitor.left, y: s.monitor.top }).collect();
                natives = found;
            }
        }
        // Tak daleko sięgają ikony powiększone pod kursorem.
        let (on, always_visible, growth) = store.peek(|c| {
            let dock = &c.look.style().dock;
            (c.parts.shelf, c.always_visible, dock.icon * (dock.zoom - 1.0))
        });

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
            own_drag = shelves.iter().position(|shelf| pressed && shelf.view.over);
            was_pressed = pressed;
        }
        let files_over = dock.files_over.load(Relaxed);
        let mut caught = None;

        for (i, shelf) in shelves.iter_mut().enumerate() {
            let screen = match i {
                0 => win::primary_screen(),
                _ if raised => corners.get(i).and_then(|corner| win::screen_at(*corner)),
                _ => None,
            };
            let Some(screen) = screen else {
                shelf.leave(&app);
                continue;
            };
            let Some(size) = dock.size.lock().unwrap().get(&shelf.label).copied() else { continue };
            let px = |v: f64| (v * screen.scale).round() as i32;
            let layout = Layout::new(&screen, size, raised);
            win::place(shelf.hwnd, &layout.window);
            // Dok zostaje nad Launchpadem, choć ten po każdym kliknięciu wychodzi na wierzch.
            if raised && popup == Some(Popup::Launchpad) && shelf.view.mode == Mode::Open && win::is_under_own(shelf.hwnd, &screen.monitor) {
                win::raise(shelf.hwnd);
            }
            let grown = if raised { px(growth) } else { 0 };
            let reach = RECT { left: layout.bar.left - grown, top: layout.bar.top - grown, right: layout.bar.right + grown, ..layout.bar };
            dock.bars.lock().unwrap().insert(shelf.hwnd.0 as isize, reach);

            if tick % SCAN_EVERY == 0 {
                shelf.cover = win::cover(&layout.bar, &screen.monitor);
            }
            match natives.first().filter(|_| raised && on) {
                Some(tray) => {
                    if tick % VERIFY_EVERY == 0 {
                        shelf.strip.verify(&screen.work);
                    }
                    shelf.strip.hold(shelf.hwnd, *tray, RECT { top: layout.bar.top - px(GAP), ..screen.monitor });
                }
                None => shelf.strip.free(),
            }

            let around = if catching == Some(i) && files_over {
                layout.drop_active
            } else if shelf.view.mode == Mode::Open && !(raised && shelf.cover != Cover::Free) {
                layout.drop_free
            } else {
                layout.drop_covered
            };
            let parts = [around, layout.drop_strip];
            if on && incoming && parts.iter().any(|r| contains(r, cursor)) {
                caught = Some((i, parts));
            }

            let area = if shelf.view.mode == Mode::Open { &layout.hot } else { &layout.handle };
            let hot = known && contains(area, cursor);
            let now = Instant::now();
            if hot {
                shelf.hover_since.get_or_insert(now);
                shelf.last_hot = Some(now);
            } else {
                shelf.hover_since = None;
            }

            // Przeciąganie: póki przycisk jest wciśnięty, półka nie może „uciec” spod kursora.
            let held = own_drag == Some(i) && pressed;
            if held {
                shelf.last_hot = Some(now); // po puszczeniu półka zostaje jeszcze chwilę
            }
            let shown = dock.shown_until.lock().unwrap().is_some_and(|until| now < until);
            let busy = held
                || shown
                || dock.menu_open.load(Relaxed)
                || files_over
                || popup == Some(Popup::Picker);
            let hovered = match shelf.view.mode {
                Mode::Open => shelf.last_hot.is_some_and(|t| now - t < CLOSE_DELAY),
                Mode::Handle => shelf.hover_since.is_some_and(|t| now - t >= OPEN_DELAY),
                Mode::Hidden => false,
            };

            let mode = if !on && !shown && popup != Some(Popup::Picker) {
                Mode::Hidden // wyłączona w centrum; komunikaty o błędach i tak musi pokazać
            } else if busy {
                Mode::Open
            } else if shelf.cover == Cover::Fullscreen {
                Mode::Hidden
            } else if raised {
                Mode::Open // dok ma własne miejsce, więc niczego nie zasłania
            } else if matches!(popup, Some(Popup::Start | Popup::Search | Popup::Center | Popup::Launchpad)) {
                Mode::Handle // półka zniknęłaby pod tym oknem; w Starcie są te same skróty
            } else if shelf.cover == Cover::Free || hovered || always_visible {
                Mode::Open
            } else {
                Mode::Handle
            };
            // Powiększone ikony wystają ponad dok i też mają przyjmować kliknięcia, ale dopiero gdy już urosły.
            let zone = if shelf.view.over { &reach } else { &layout.bar };
            let over = mode == Mode::Open && (held || (known && contains(zone, cursor)));
            shelf.show(&app, View { mode, over });
        }

        if let Some(catcher) = *dock.catcher.lock().unwrap() {
            let catcher = HWND(catcher as _);
            catching = caught.map(|(i, _)| i);
            if let Some((i, parts)) = caught {
                *dock.catching.lock().unwrap() = (shelves[i].label.clone(), shelves[i].hwnd.0 as isize);
                win::place_parts(catcher, &parts);
                // Za każdym razem na wierzch: inne okno „zawsze na wierzchu” mogło nas przykryć,
                // a wtedy po odsunięciu nie dałoby się wrzucić pliku drugi raz.
                win::raise(catcher);
            } else {
                win::set_visible(catcher, false);
            }
        }

        // Na końcu, bo tworzenie okna trwa, a dok, który już jest, ma najpierw stanąć na swoim miejscu.
        while raised && shelves.len() < natives.len() {
            match Shelf::create(&app, shelves.len()) {
                Ok(shelf) => shelves.push(shelf),
                Err(e) => {
                    eprintln!("dok: {e}");
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> Screen {
        let rect = |bottom| RECT { left: 0, top: 0, right: 2560, bottom };
        Screen { monitor: rect(1440), work: rect(1392), scale: 1.0 }
    }

    /// Bez uprawnienia strona nie usłyszy zdarzeń, a wtedy dok na tym monitorze w ogóle się nie pokaże.
    #[test]
    fn every_shelf_may_listen() {
        let file: serde_json::Value = serde_json::from_str(include_str!("../capabilities/default.json")).unwrap();
        let allowed = |label: &str| file["windows"].as_array().unwrap().iter().any(|name| name == label);
        assert!(allowed(FIRST) && allowed(&format!("{FIRST}-*")));
    }

    #[test]
    fn shelf_stands_over_the_bar_and_the_dock_at_the_very_bottom() {
        let shelf = Layout::new(&screen(), (400.0, 54.0), false);
        assert_eq!((shelf.bar.top, shelf.bar.bottom, shelf.window.bottom), (1330, 1384, 1392));
        let dock = Layout::new(&screen(), (400.0, 60.0), true);
        assert_eq!((dock.bar.top, dock.bar.bottom, dock.window.bottom), (1372, 1432, 1440));
    }

    #[test]
    fn only_shelves_are_shelves() {
        assert!(is_shelf("bar") && is_shelf("bar-1"));
        assert!(!is_shelf("panel-0") && !is_shelf("barek"));
    }
}
