//! Półka ze skrótami: przykleja się nad paskiem zadań, chowa do uchwytu,
//! gdy zasłaniałby okno, i znika przy pełnym ekranie.
//!
//! Okno ma stały rozmiar (pasek + miejsce na podpis), a poza samym paskiem przepuszcza
//! kliknięcia. Dzięki temu chowanie to tylko animacja CSS i nic nie miga przy zmianie rozmiaru.
//!
//! Gdy styl stawia pasek u góry, półka jest dokiem: stoi na samym dole każdego monitora albo pionowo z jego boku,
//! nie chowa się pod oknami i ma na to własne, zarezerwowane miejsce.

use crate::{
    config::Store,
    edge::{Side, Strip},
    look, native, page,
    taskbar::Taskbar,
    win::{self, contains, Cover, Screen},
    Line, Popup,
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
const ENDS: f64 = 90.0; // margines na podpis skrajnej ikony; w ui/bar.js to SIDE
const HEAD: f64 = 110.0; // miejsce na podpis i na ikonę ściąganą z półki
const BESIDE: f64 = 340.0; // to samo z boku ekranu, gdzie podpis stoi obok ikony i ma do 300 px
const GAP: f64 = 8.0; // odstęp od paska zadań albo od krawędzi ekranu
const STEP: f64 = 480.0;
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
    /// Krawędź, przy której dok teraz stoi. Styl zmienia ją od razu, a dok rusza dopiero, gdy jego strona zjedzie z ekranu.
    side: Mutex<Side>,
}

impl Dock {
    pub fn show_for(&self, time: Duration) {
        *self.shown_until.lock().unwrap() = Some(Instant::now() + time);
    }

    pub fn side(&self) -> Side {
        *self.side.lock().unwrap()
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
    /// Pas od krawędzi monitora, na który nie wejdą okna, gdy półka jest dokiem.
    kept: RECT,
}

/// Krawędź, przy której coś stoi. Prostokąty liczymy od niej w głąb ekranu, więc dół i oba boki mają jeden rachunek.
struct Rim {
    side: Side,
    /// Od tej linii liczy się głębokość.
    line: i32,
    /// Środek wzdłuż krawędzi.
    center: i32,
    /// Z boku nic nie wychodzi poza te granice: wyżej jest pasek, a niżej może być inny monitor.
    free: (i32, i32),
}

impl Rim {
    /// Prostokąt o długości `long` na środku krawędzi, od głębokości `near` do `far`.
    fn at(&self, long: i32, near: i32, far: i32) -> RECT {
        let start = self.center - long / 2;
        if matches!(self.side, Side::Left | Side::Right) {
            let (top, bottom) = self.free;
            return self.across(near, far, start.max(top), (start + long).min(bottom));
        }
        self.across(near, far, start, start + long)
    }

    fn across(&self, near: i32, far: i32, start: i32, end: i32) -> RECT {
        let line = self.line;
        match self.side {
            Side::Left => RECT { left: line + near, top: start, right: line + far, bottom: end },
            Side::Right => RECT { left: line - far, top: start, right: line - near, bottom: end },
            Side::Top => RECT { left: start, top: line + near, right: end, bottom: line + far },
            Side::Bottom => RECT { left: start, top: line - far, right: end, bottom: line - near },
        }
    }
}

impl Layout {
    /// `stand`: krawędź ekranu, przy której stoi dok, albo nic, gdy to zwykła półka nad paskiem.
    /// Z boku górą obszaru roboczego jest dolny brzeg paska. Wzdłuż własnej krawędzi dok liczy od monitora, a nie od
    /// obszaru roboczego, bo ten zmniejsza on sam i odsuwałby się bez końca.
    fn new(screen: &Screen, (width, height): (f64, f64), stand: Option<Side>) -> Self {
        let px = |v: f64| (v * screen.scale).round() as i32;
        let (monitor, work) = (&screen.monitor, &screen.work);
        // Dok jest zawsze dłuższy niż grubszy. Rozmiar bywa jeszcze sprzed przejścia z dołu na bok, a na chwilę
        // zarezerwowałby wtedy pół ekranu.
        let (long, thick) = if stand.is_some() { (width.max(height), width.min(height)) } else { (width, height) };
        let side = stand.unwrap_or_default();
        let upright = matches!(side, Side::Left | Side::Right);
        let rim = Rim {
            side,
            line: match side {
                Side::Left => monitor.left,
                Side::Right => monitor.right,
                _ if stand.is_some() => monitor.bottom,
                _ => work.bottom,
            },
            center: if upright { (work.top + work.bottom) / 2 } else { (work.left + work.right) / 2 },
            free: (work.top, monitor.bottom),
        };
        // Długość rośnie skokami: zmiana rozmiaru okna przy każdej ikonie szarpałaby animacją.
        let mut window = px(((long + 2.0 * ENDS) / STEP).ceil() * STEP);
        if upright {
            window = window.min(work.bottom - work.top); // środek zostaje środkiem, bo strona ustawia dok na środku okna
        }
        let (gap, inner) = (px(GAP), px(GAP) + px(thick));
        let mut layout = Layout {
            window: rim.at(window, 0, inner + px(if upright { BESIDE } else { HEAD })),
            bar: rim.at(px(long), gap, inner),
            hot: rim.at(px(long.max(HANDLE_W)), 0, inner),
            handle: rim.at(px(HANDLE_W), 0, px(HANDLE_H)),
            drop_free: rim.at(px((long + 320.0).max(640.0)), 0, inner + px(100.0)),
            drop_covered: rim.at(px((long + 200.0).max(560.0)), 0, px(64.0)),
            drop_active: rim.at(px((long + 560.0).max(960.0)), 0, inner + px(200.0)),
            drop_strip: RECT { top: rim.line - gap, ..*monitor },
            kept: RECT { top: rim.line - inner - gap, ..*monitor },
        };
        if upright {
            layout.drop_strip = rim.across(0, gap, work.top, monitor.bottom);
            layout.kept = rim.across(0, inner + gap, monitor.top, monitor.bottom);
        }
        layout
    }

    /// Dok razem z tym, o ile wystają z niego powiększone ikony: w głąb ekranu i na oba końce.
    fn reach(&self, stand: Option<Side>, grown: i32) -> RECT {
        let bar = self.bar;
        match stand {
            Some(Side::Left) => RECT { top: bar.top - grown, right: bar.right + grown, bottom: bar.bottom + grown, ..bar },
            Some(Side::Right) => RECT { left: bar.left - grown, top: bar.top - grown, bottom: bar.bottom + grown, ..bar },
            _ => RECT { left: bar.left - grown, top: bar.top - grown, right: bar.right + grown, ..bar },
        }
    }
}

/// Krawędź, przy której stoi dok, albo nic, gdy to zwykła półka.
fn stand(app: &AppHandle) -> Option<Side> {
    standing(app.state::<Taskbar>().raised(), app.state::<Dock>().side())
}

/// Póki naszego paska nie ma na ekranie, dok na dole jest zwykłą półką nad paskiem Windows. Z boku nic mu nie zawadza,
/// a strona rysuje go pionowo od samego początku, więc stoi tam od razu.
fn standing(raised: bool, side: Side) -> Option<Side> {
    (raised || matches!(side, Side::Left | Side::Right)).then_some(side)
}

fn lay(app: &AppHandle, screen: &Screen, size: (f64, f64), stand: Option<Side>) -> Layout {
    let mut work = screen.work;
    if let Line::Below(top) = crate::bar_line(app, screen) {
        work.top = top; // Windows mógł nie oddać miejsca na pasek, a dok i tak nie może na niego wejść
    }
    Layout::new(&Screen { work, monitor: screen.monitor, scale: screen.scale }, size, stand)
}

/// Gdzie otworzyć okno wyboru, żeby stało przy półce: nad nią albo, gdy stoi z boku, obok niej.
pub fn picker_place(app: &AppHandle, (_, height): (f64, f64)) -> Option<(Screen, crate::Side, Line)> {
    let size = *app.state::<Dock>().size.lock().unwrap().get(FIRST)?;
    let mut screen = win::primary_screen()?;
    let stand = stand(app);
    let layout = lay(app, &screen, size, stand);
    let beside = match stand {
        Some(Side::Left) => {
            screen.work.left = screen.work.left.max(layout.kept.right);
            crate::Side::Left
        }
        Some(Side::Right) => {
            screen.work.right = screen.work.right.min(layout.kept.left);
            crate::Side::Right
        }
        _ => return Some((screen, crate::Side::Center, Line::Above(layout.bar.top))),
    };
    let half = ((height / 2.0 + Popup::ROOM.1) * screen.scale).round() as i32;
    let top = (layout.bar.top + layout.bar.bottom) / 2 - half;
    let top = top.max(layout.window.top.max(screen.work.top));
    Some((screen, beside, Line::Below(top)))
}

/// Ile pikseli CSS przy każdej krawędzi ekranu zajmuje dok. Zwykła półka tu się nie liczy, bo chowa się przed Launchpadem.
#[derive(Default, Serialize)]
pub struct Insets {
    pub left: f64,
    pub right: f64,
    pub bottom: f64,
}

pub fn insets(app: &AppHandle) -> Insets {
    let size = app.state::<Dock>().size.lock().unwrap().get(FIRST).copied();
    size.map_or_else(Insets::default, |size| Insets::of(size, stand(app)))
}

impl Insets {
    fn of((width, height): (f64, f64), stand: Option<Side>) -> Self {
        let deep = width.min(height) + 2.0 * GAP;
        match stand {
            Some(Side::Left) => Self { left: deep, ..Self::default() },
            Some(Side::Right) => Self { right: deep, ..Self::default() },
            Some(_) => Self { bottom: deep, ..Self::default() },
            None => Self::default(),
        }
    }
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
        Ok(Self { label, hwnd, view, cover: Cover::Free, hover_since: None, last_hot: None, strip: Strip::new(Side::Bottom) })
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
        let (on, always_visible, growth, side) = store.peek(|c| {
            let dock = &c.look.style().dock;
            (c.parts.shelf, c.always_visible, dock.icon * (dock.zoom - 1.0), look::side(c))
        });
        // Najpierw styl, potem to pytanie: zmiana jest ogłaszana, zanim styl się zapisze, więc żadna się nie prześliźnie.
        if !app.state::<Taskbar>().waits() {
            *dock.side.lock().unwrap() = side.into();
        }
        let stand = standing(raised, dock.side());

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
            let layout = lay(&app, &screen, size, stand);
            win::place(shelf.hwnd, &layout.window);
            // Dok zostaje nad Launchpadem, choć ten po każdym kliknięciu wychodzi na wierzch.
            if raised && popup == Some(Popup::Launchpad) && shelf.view.mode == Mode::Open && win::is_under_own(shelf.hwnd, &screen.monitor) {
                win::raise(shelf.hwnd);
            }
            let reach = layout.reach(stand, if raised { px(growth) } else { 0 });
            dock.bars.lock().unwrap().insert(shelf.hwnd.0 as isize, reach);

            if tick % SCAN_EVERY == 0 {
                shelf.cover = win::cover(&layout.bar, &screen.monitor);
            }
            match natives.first().filter(|_| raised && on) {
                Some(tray) => {
                    if tick % VERIFY_EVERY == 0 {
                        shelf.strip.verify(&screen.work);
                    }
                    shelf.strip.turn(stand.unwrap_or_default());
                    shelf.strip.hold(shelf.hwnd, *tray, layout.kept);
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
        let shelf = Layout::new(&screen(), (400.0, 54.0), None);
        assert_eq!((shelf.bar.top, shelf.bar.bottom, shelf.window.bottom), (1330, 1384, 1392));
        let dock = Layout::new(&screen(), (400.0, 60.0), Some(Side::Bottom));
        assert_eq!((dock.bar.top, dock.bar.bottom, dock.window.bottom), (1372, 1432, 1440));
    }

    fn box_of(r: RECT) -> [i32; 4] {
        [r.left, r.top, r.right, r.bottom]
    }

    /// Prostokąty sprzed boków ekranu, piksel w piksel.
    #[test]
    fn a_dock_at_the_bottom_stands_where_it_always_did() {
        let dock = Layout::new(&screen(), (400.0, 60.0), Some(Side::Bottom));
        assert_eq!(box_of(dock.window), [800, 1262, 1760, 1440]);
        assert_eq!(box_of(dock.bar), [1080, 1372, 1480, 1432]);
        assert_eq!(box_of(dock.hot), [1080, 1372, 1480, 1440]);
        assert_eq!(box_of(dock.handle), [1190, 1428, 1370, 1440]);
        assert_eq!(box_of(dock.drop_free), [920, 1272, 1640, 1440]);
        assert_eq!(box_of(dock.drop_covered), [980, 1376, 1580, 1440]);
        assert_eq!(box_of(dock.drop_active), [800, 1172, 1760, 1440]);
        assert_eq!(box_of(dock.drop_strip), [0, 1432, 2560, 1440]);
        assert_eq!(box_of(dock.kept), [0, 1364, 2560, 1440]);
        assert_eq!(box_of(dock.reach(Some(Side::Bottom), 22)), [1058, 1350, 1502, 1432]);
        let shelf = Layout::new(&screen(), (400.0, 54.0), None);
        assert_eq!((box_of(shelf.drop_strip), box_of(shelf.reach(None, 0))), ([0, 1384, 2560, 1440], box_of(shelf.bar)));
    }

    /// Ekran z paskiem u góry (32 px) i ukrytym paskiem Windows na dole (48 px).
    fn under_the_bar(scale: f64) -> Screen {
        let px = |v: f64| (v * scale) as i32;
        let monitor = RECT { left: 0, top: 0, right: px(2560.0), bottom: px(1440.0) };
        Screen { monitor, work: RECT { top: px(32.0), bottom: px(1392.0), ..monitor }, scale }
    }

    /// Strona rysuje dok pionowo według samych ustawień, więc okno nie może wtedy stać na dole.
    #[test]
    fn a_side_dock_stands_at_its_side_before_the_bar_is_up() {
        assert_eq!(standing(false, Side::Bottom), None);
        assert_eq!(standing(true, Side::Bottom), Some(Side::Bottom));
        for side in [Side::Left, Side::Right] {
            assert_eq!((standing(false, side), standing(true, side)), (Some(side), Some(side)));
        }
    }

    #[test]
    fn a_dock_stands_upright_at_either_side() {
        let left = Layout::new(&under_the_bar(1.0), (68.0, 600.0), Some(Side::Left));
        assert_eq!(box_of(left.bar), [8, 412, 76, 1012]); // środek między paskiem a ukrytym paskiem Windows
        assert_eq!(box_of(left.window), [0, 232, 416, 1192]);
        assert_eq!(box_of(left.hot), [0, 412, 76, 1012]);
        assert_eq!(box_of(left.handle), [0, 622, 12, 802]);
        assert_eq!(box_of(left.drop_free), [0, 252, 176, 1172]);
        assert_eq!(box_of(left.drop_active), [0, 132, 276, 1292]);
        assert_eq!(box_of(left.drop_strip), [0, 32, 8, 1440]);
        assert_eq!(box_of(left.kept), [0, 0, 84, 1440]);
        assert_eq!(box_of(left.reach(Some(Side::Left), 22)), [8, 390, 98, 1034]);

        // Z prawej to samo w lustrze.
        let right = Layout::new(&under_the_bar(1.0), (68.0, 600.0), Some(Side::Right));
        let mirror = |r: RECT| [2560 - r.right, r.top, 2560 - r.left, r.bottom];
        for (seen, wanted) in [
            (right.bar, left.bar),
            (right.window, left.window),
            (right.hot, left.hot),
            (right.drop_active, left.drop_active),
            (right.drop_covered, left.drop_covered),
            (right.drop_strip, left.drop_strip),
            (right.kept, left.kept),
            (right.reach(Some(Side::Right), 22), left.reach(Some(Side::Left), 22)),
        ] {
            assert_eq!(mirror(seen), box_of(wanted));
        }
    }

    #[test]
    fn a_side_dock_follows_the_scale_and_its_own_monitor() {
        let big = Layout::new(&under_the_bar(1.5), (68.0, 600.0), Some(Side::Left));
        assert_eq!(box_of(big.bar), [12, 618, 114, 1518]);
        assert_eq!(box_of(big.kept), [0, 0, 126, 2160]);
        assert_eq!((big.window.right, big.window.bottom - big.window.top), (624, 1440));
        // Drugi monitor na lewo od głównego i niżej.
        let monitor = RECT { left: -1920, top: 200, right: 0, bottom: 1280 };
        let other = Screen { monitor, work: RECT { top: 232, bottom: 1232, ..monitor }, scale: 1.0 };
        assert_eq!(box_of(Layout::new(&other, (68.0, 600.0), Some(Side::Left)).bar), [-1912, 432, -1844, 1032]);
        assert_eq!(box_of(Layout::new(&other, (68.0, 600.0), Some(Side::Right)).kept), [-84, 200, 0, 1280]);
    }

    #[test]
    fn a_side_dock_never_reaches_over_the_bar() {
        let screen = under_the_bar(1.0);
        for long in [100.0, 900.0, 1180.0] {
            for side in [Side::Left, Side::Right] {
                let dock = Layout::new(&screen, (68.0, long), Some(side));
                for part in [dock.window, dock.bar, dock.hot, dock.drop_strip, dock.drop_free, dock.drop_covered, dock.drop_active] {
                    assert!(part.top >= 32 && part.bottom <= 1440, "{long}");
                }
                // Strona stawia dok na środku okna, więc oba środki muszą być w tym samym miejscu.
                assert_eq!(dock.window.top + dock.window.bottom, dock.bar.top + dock.bar.bottom, "{long}");
            }
        }
    }

    /// Miejsce zabrane przez sam dok nie rusza go z miejsca, a rozmiar sprzed zmiany krawędzi nie zabiera pół ekranu.
    #[test]
    fn a_dock_is_not_moved_by_its_own_space_or_an_old_size() {
        let free = under_the_bar(1.0);
        for side in [Side::Left, Side::Right] {
            let before = Layout::new(&free, (68.0, 600.0), Some(side));
            let work = if side == Side::Left { RECT { left: before.kept.right, ..free.work } } else { RECT { right: before.kept.left, ..free.work } };
            let after = Layout::new(&Screen { work, ..under_the_bar(1.0) }, (68.0, 600.0), Some(side));
            assert_eq!((box_of(after.bar), box_of(after.kept)), (box_of(before.bar), box_of(before.kept)));
            assert_eq!(box_of(Layout::new(&free, (600.0, 68.0), Some(side)).kept), box_of(before.kept));
        }
        assert_eq!(box_of(Layout::new(&free, (68.0, 600.0), Some(Side::Bottom)).kept), [0, 1356, 2560, 1440]);
    }

    #[test]
    fn launchpad_leaves_space_where_the_dock_is() {
        let sides = |insets: Insets| [insets.left, insets.right, insets.bottom];
        assert_eq!(sides(Insets::of((500.0, 60.0), Some(Side::Bottom))), [0.0, 0.0, 76.0]);
        assert_eq!(sides(Insets::of((60.0, 500.0), Some(Side::Left))), [76.0, 0.0, 0.0]);
        assert_eq!(sides(Insets::of((60.0, 500.0), Some(Side::Right))), [0.0, 76.0, 0.0]);
        assert_eq!(sides(Insets::of((500.0, 60.0), None)), [0.0; 3]);
    }

    #[test]
    fn only_shelves_are_shelves() {
        assert!(is_shelf("bar") && is_shelf("bar-1"));
        assert!(!is_shelf("panel-0") && !is_shelf("barek"));
    }
}
