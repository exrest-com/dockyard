//! Podgląd okien aplikacji nad jej kafelkiem, a z boku ekranu obok niego: karty rysuje `face::preview`, a żywe miniatury na nich DWM.
//!
//! Okno jest przezroczystym pasem na całą szerokość monitora (przy doku z boku na całą wysokość), przyciętym do samego panelu.
//! Dzięki temu przejście na inny kafelek nie zmienia rozmiaru okna i nic przy tym nie miga.

use crate::{
    config::Store,
    dock::Dock,
    edge::Side,
    bars::to,
    faces,
    pane::Pane,
    pill::Pills,
    taskbar::{self, Taskbar},
    tip,
    win::{self, contains, Screen},
};
use canvas::{host::Spec, stage::Stage};
use face::preview::{Act, Placement, Preview as Panel};
use serde::{Deserialize, Serialize};
use std::{
    rc::Rc,
    sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender},
    thread,
    time::{Duration, Instant},
};
use tauri::{
    AppHandle, Listener, Manager,
};
use windows::{
    core::Result,
    Win32::{
        Foundation::{HWND, POINT, RECT, SIZE},
        Graphics::{
            Dwm::{
                DwmFlush, DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmUnregisterThumbnail,
                DwmUpdateThumbnailProperties, DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY,
                DWM_TNP_RECTDESTINATION, DWM_TNP_VISIBLE,
            },
        },
        UI::{
            Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON},
            WindowsAndMessaging::{
                GetCursorPos, GetWindowRect, IsWindowVisible,
            },
        },
    },
};

pub const LABEL: &str = "preview";
const HEIGHT: f64 = 440.0; // wysokość pasa w pikselach widoku; panel musi się w nim zmieścić
const WIDTH: f64 = 372.0; // szerokość pasa obok doku z boku; najszersza jest lista tytułów
const DWELL: Duration = Duration::from_millis(250);
const AWAY: Duration = Duration::from_millis(200);
const TICK: Duration = Duration::from_millis(25);
const MOTION: Duration = Duration::from_millis(120); // tyle samo co w `face::preview`

/// Prostokąt w pikselach CSS, liczony od rogu okna, z którego pochodzi.
#[derive(Clone, Copy, Deserialize)]
pub struct Area {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl From<canvas::geom::Rect> for Area {
    fn from(r: canvas::geom::Rect) -> Self {
        Area { x: r.x.into(), y: r.y.into(), width: r.w.into(), height: r.h.into() }
    }
}

impl Area {
    pub fn at(&self, (left, top): (i32, i32), scale: f64) -> RECT {
        let px = |v: f64| (v * scale).round() as i32;
        RECT {
            left: left + px(self.x),
            top: top + px(self.y),
            right: left + px(self.x + self.width),
            bottom: top + px(self.y + self.height),
        }
    }
}

/// Kafelek aplikacji na jednym z pasków.
struct Tile {
    target: String,
    area: Area,
    panel: isize,
}

enum Event {
    Hover(Tile),
    /// Mysz jest nad kaflem bez podglądu. Otwarty zostaje, bo mogła tylko tędy przejeżdżać.
    Pass,
    Show(Tile),
    Placed(Placement),
    Refresh,
    Hide,
}

pub struct Preview(Sender<Event>);

#[derive(Clone, Serialize)]
struct View {
    seq: u32,
    /// Panelu nie ma jeszcze na ekranie, więc nie ma skąd przejechać.
    fresh: bool,
    target: String,
    name: String,
    windows: Vec<Card>,
    /// Środek kafelka i miejsce, w którym zaczyna się pas, w pikselach widoku od rogu monitora.
    center: f64,
    left: f64,
    top: f64,
    width: f64,
    height: f64,
    /// Panel wisi pod paskiem, zamiast stać nad nim.
    below: bool,
    /// Krawędź, przy której stoi pasek albo dok. Przy doku z boku `middle` to środek kafelka w pionie, liczony od góry pasa.
    side: Side,
    middle: f64,
}

#[derive(Clone, Serialize)]
struct Card {
    id: isize,
    title: String,
    active: bool,
    /// Rozmiar obrazu okna; zero, gdy system nie ma czego pokazać.
    width: i32,
    height: i32,
}

/// Żywy obraz jednego okna rysowany na naszym.
struct Thumb {
    id: isize,
    handle: isize,
    spot: Option<RECT>,
}

impl Thumb {
    fn new(host: HWND, id: isize) -> Option<Self> {
        let handle = unsafe { DwmRegisterThumbnail(host, HWND(id as _)) }.ok()?;
        Some(Thumb { id, handle, spot: None })
    }

    fn size(&self) -> SIZE {
        unsafe { DwmQueryThumbnailSourceSize(self.handle) }.unwrap_or_default()
    }

    fn draw(&self, (x, y): (i32, i32), opacity: f64) {
        let Some(r) = self.spot else { return };
        let shown = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
            rcDestination: moved(r, (x, y)),
            opacity: (opacity * 255.0).round() as u8,
            fVisible: true.into(),
            ..Default::default()
        };
        let _ = unsafe { DwmUpdateThumbnailProperties(self.handle, &shown) };
    }
}

impl Drop for Thumb {
    fn drop(&mut self) {
        let _ = unsafe { DwmUnregisterThumbnail(self.handle) };
    }
}

/// Przesunięcie i krycie miniatur, zmieniane w tym samym tempie, w jakim rusza się panel.
#[derive(Clone, Copy, Default)]
struct Pose {
    x: f64,
    y: f64,
    opacity: f64,
}

impl Pose {
    fn offset(&self) -> (i32, i32) {
        (self.x.round() as i32, self.y.round() as i32)
    }
}

struct Motion {
    since: Instant,
    from: Pose,
    to: Pose,
}

impl Motion {
    fn pose(&self, progress: f64) -> Pose {
        let p = 1.0 - (1.0 - progress).powi(3);
        let mix = |a: f64, b: f64| a + (b - a) * p;
        Pose {
            x: mix(self.from.x, self.to.x),
            y: mix(self.from.y, self.to.y),
            opacity: mix(self.from.opacity, self.to.opacity),
        }
    }
}

/// Podgląd, który jest na ekranie albo zaraz się pojawi.
struct Open {
    tile: Tile,
    /// Kafelek i panel na ekranie. Panelu nie ma, dopóki się nie ułoży.
    area: RECT,
    frame: Option<RECT>,
    strip: RECT,
    side: Side,
    monitor: RECT,
    scale: f64,
    away: Option<Instant>,
    closing: bool,
}

struct Host {
    app: AppHandle,
    hwnd: HWND,
    seq: u32,
    pending: Option<(Tile, Instant)>,
    open: Option<Open>,
    thumbs: Vec<Thumb>,
    pose: Pose,
    motion: Option<Motion>,
}

/// Podgląd, który niczego nie pokazuje.
#[cfg(test)]
pub fn deaf() -> Preview {
    Preview(channel().0)
}

pub fn start(app: AppHandle) {
    let (sender, events) = channel();
    let changed = sender.clone();
    app.listen_any("groups", move |_| {
        let _ = changed.send(Event::Refresh);
    });
    app.manage(Preview(sender));
    thread::spawn(move || {
        Host::new(app, HWND::default()).run(events);
    });
}

fn send(app: &AppHandle, event: Event) {
    if let Some(preview) = app.try_state::<Preview>() {
        let _ = preview.0.send(event);
    }
}

/// Chowa podgląd razem z podpowiedzią, bo jedno i drugie znika z tych samych powodów.
pub fn hide(app: &AppHandle) {
    send(app, Event::Hide);
    tip::hide(app);
}

/// Miejsce kafelka albo przycisku z paska, półki lub doku.
pub fn locate(app: &AppHandle, panel: isize, area: Area) -> Option<Place> {
    Tile { target: String::new(), area, panel }.locate(app)
}

/// Pokazuje podgląd od razu, bez czekania, aż mysz się zatrzyma.
pub fn show(pane: &Pane, target: String, area: Area) {
    crate::hide_popup(pane.app());
    send(pane.app(), Event::Show(Tile { target, area, panel: pane.hwnd().0 as isize }));
}

/// Wskaźnik wszedł na otwarty program.
pub fn hover_app(pane: Pane, target: String, area: Area) {
    let app = pane.app();
    if !app.state::<Store>().peek(|c| c.parts.preview) {
        return;
    }
    // Jedno okno i tak otwiera kliknięcie, więc podgląd tylko by przeszkadzał.
    let bar = app.state::<Taskbar>();
    if bar.group(&target).is_none_or(|group| group.windows.len() < 2) {
        return send(app, Event::Pass);
    }
    send(app, Event::Hover(Tile { target, area, panel: pane.hwnd().0 as isize }));
}

fn take(app: &AppHandle, act: Act) {
    match act {
        Act::Place(placement) => send(app, Event::Placed(placement)),
        // Na bok: przekazanie pierwszego planu czeka na tamten program, a to jest wątek naszych okien.
        Act::Pick(id) => {
            hide(app);
            thread::spawn(move || win::activate(HWND(id as _)));
        }
        // Podgląd zostaje: zniknie z niego samo okno, gdy program naprawdę je zamknie.
        Act::Shut(id) => taskbar::close(HWND(id as _)),
    }
}

impl Host {
    fn new(app: AppHandle, hwnd: HWND) -> Self {
        let (pose, thumbs) = (Pose::default(), Vec::new());
        Host { app, hwnd, seq: 0, pending: None, open: None, thumbs, pose, motion: None }
    }

    fn run(mut self, events: Receiver<Event>) {
        loop {
            let event = if self.motion.is_some() {
                events.try_recv().ok() // tempo nadaje DwmFlush w `advance`
            } else if self.open.is_some() || self.pending.is_some() {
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
            if let Some(event) = event {
                self.handle(event);
            }
            self.dwell();
            self.watch();
            self.advance();
        }
    }

    /// Okno powstaje, gdy kursor pierwszy raz wejdzie na program z kilkoma oknami. Schowane nic nie waży, więc zostaje.
    fn prepare(&mut self) {
        let owner = self.app.clone();
        let spec = Spec::overlay(LABEL, words::pick("Podgląd okien", "Window previews"), win::AWAY);
        let made = faces::open(&self.app, spec, move || Panel::new(Rc::new(move |act| take(&owner, act))));
        self.hwnd = made.unwrap_or_default();
    }

    fn panel(&self, work: impl FnOnce(&mut Stage<Panel>) + Send + 'static) {
        faces::post(&self.app, move |host| {
            host.with(LABEL, work);
        });
    }

    fn handle(&mut self, event: Event) {
        let now = Instant::now(); // `DWELL` biegnie od najechania, a nie od chwili, gdy powstanie okno
        if matches!(event, Event::Hover(_) | Event::Show(_)) {
            self.prepare();
        }
        match event {
            Event::Hover(tile) => {
                // Nad otwartym Startem podgląd tylko by go zasłaniał.
                if self.app.state::<Dock>().popup.lock().unwrap().is_some() {
                    return;
                }
                match &self.open {
                    Some(open) if !open.closing && open.tile.same(&tile) => {}
                    Some(_) => self.show(tile),
                    None => self.pending = Some((tile, now)),
                }
            }
            Event::Show(tile) => match &mut self.open {
                Some(open) if !open.closing && open.tile.same(&tile) => open.away = None,
                _ => self.show(tile),
            },
            Event::Placed(placement) if placement.seq == self.seq => self.place(placement),
            Event::Placed(_) => {} // odpowiedź na nieaktualny już układ
            Event::Refresh => {
                if self.open.as_ref().is_some_and(|open| !open.closing) {
                    self.publish();
                }
            }
            Event::Pass => self.pending = None,
            Event::Hide => {
                self.pending = None;
                self.close();
            }
        }
    }

    fn dwell(&mut self) {
        let ready = self.pending.take_if(|(_, since)| since.elapsed() >= DWELL);
        let Some((tile, _)) = ready else { return };
        let here = tile.locate(&self.app).is_some_and(|Place { area, .. }| cursor().is_some_and(|c| contains(&area, c)));
        if here && !pressed() {
            self.show(tile);
        }
    }

    fn show(&mut self, tile: Tile) {
        self.pending = None;
        let Some(Place { area, bar, side, screen }) = tile.locate(&self.app) else { return };
        tip::hide(&self.app); // podgląd mówi to samo i więcej
        let strip = strip(side, &bar, &screen);
        let before = self.open.take();
        if before.as_ref().is_some_and(|b| b.strip != strip) {
            self.vanish();
        }
        // Na monitorze o innej skali Windows sam zmienia rozmiar przenoszonego okna, stąd drugi raz.
        win::place(self.hwnd, &strip);
        win::place(self.hwnd, &strip);
        self.open = Some(Open {
            tile,
            area,
            // Stary panel jest na ekranie, dopóki nie ułoży się nowy.
            frame: before.filter(|b| b.strip == strip).and_then(|b| b.frame),
            strip,
            side,
            monitor: screen.monitor,
            scale: screen.scale,
            away: None,
            closing: false,
        });
        self.publish();
    }

    /// Daje panelowi listę okien do narysowania. Miniatury wejdą na miejsca, gdy odpowie.
    fn publish(&mut self) {
        let Some(open) = &self.open else { return };
        let bar = self.app.state::<Taskbar>();
        match bar.group(&open.tile.target) {
            Some(group) => self.fill(group, bar.last_active().0 as isize),
            None => self.close(),
        }
    }

    fn fill(&mut self, group: taskbar::Group, active: isize) {
        let Some(open) = &self.open else { return };
        let mut windows = Vec::new();
        for w in group.windows {
            if !self.thumbs.iter().any(|t| t.id == w.id) {
                self.thumbs.extend(Thumb::new(self.hwnd, w.id));
            }
            let size = self.thumbs.iter().find(|t| t.id == w.id).map(Thumb::size).unwrap_or_default();
            let (width, height) = (size.cx, size.cy);
            windows.push(Card { active: w.id == active, id: w.id, title: w.title, width, height });
        }
        self.seq = self.seq.wrapping_add(1);
        let css = |px: i32| px as f64 / open.scale;
        let view = View {
            seq: self.seq,
            fresh: !win::is_visible(self.hwnd),
            target: group.target,
            name: group.name,
            windows,
            center: css((open.area.left + open.area.right) / 2 - open.monitor.left),
            left: css(open.strip.left - open.monitor.left),
            top: css(open.strip.top - open.monitor.top),
            width: css(open.strip.right - open.strip.left),
            height: css(open.strip.bottom - open.strip.top),
            below: open.side == Side::Top,
            side: open.side,
            middle: css((open.area.top + open.area.bottom) / 2 - open.strip.top),
        };
        if let Some(view) = to(&view) {
            self.panel(move |stage| stage.view.set(view, &mut stage.cx)); // odpowie przez `Event::Placed`
        }
    }

    fn place(&mut self, placement: Placement) {
        let Some(open) = self.open.as_mut().filter(|open| !open.closing) else { return };
        let frame = Area::from(placement.frame).at((0, 0), open.scale);
        open.frame = Some(moved(frame, (open.strip.left, open.strip.top)));
        self.thumbs.retain_mut(|thumb| {
            let spot = placement.thumbs.iter().find(|s| s.id == thumb.id);
            thumb.spot = spot.map(|s| Area::from(s.area).at((0, 0), open.scale));
            thumb.spot.is_some()
        });

        let (x, y) = (f64::from(placement.shift.0) * open.scale, f64::from(placement.shift.1) * open.scale);
        // Samo odświeżenie listy okien nie zaczyna ruchu ani nie przerywa trwającego.
        if (x, y) != (0.0, 0.0) {
            let from = Pose { x, y, opacity: self.pose.opacity };
            let to = Pose { opacity: 1.0, ..Default::default() };
            self.motion = Some(Motion { since: Instant::now(), from, to });
            self.pose = from;
        }
        // W drodze widać i obecne, i docelowe położenie.
        win::clip(self.hwnd, &union(&frame, &moved(frame, self.pose.offset())));
        self.draw();
        if !win::is_visible(self.hwnd) {
            faces::ask(&self.app, |host| host.show(LABEL, true));
            win::raise(self.hwnd);
        }
    }

    /// Chowa podgląd, gdy mysz odeszła, wciśnięto przycisk gdzie indziej albo zniknął sam pasek.
    fn watch(&mut self) {
        let Some(open) = self.open.as_mut().filter(|open| !open.closing) else { return };
        let Some(cursor) = cursor() else { return };
        // Szczelina między kafelkiem a panelem też się liczy, inaczej wolny ruch gubiłby podgląd.
        let bridge = open.frame.map(|f| bridge(open.side, &open.area, &f));
        let zone = [Some(open.area), open.frame, bridge];
        let inside = zone.iter().flatten().any(|r| contains(r, cursor));
        if inside {
            open.away = None;
        }
        let gone = !unsafe { IsWindowVisible(HWND(open.tile.panel as _)) }.as_bool();
        let left = !inside && open.away.get_or_insert_with(Instant::now).elapsed() > AWAY;
        if gone || left || (!inside && pressed()) {
            self.close();
        }
    }

    fn close(&mut self) {
        let Some(open) = self.open.as_mut().filter(|open| !open.closing) else { return };
        open.closing = true;
        let to = Pose { opacity: 0.0, ..self.pose };
        self.motion = Some(Motion { since: Instant::now(), from: self.pose, to });
        self.panel(|stage| stage.view.leave(&mut stage.cx));
    }

    fn advance(&mut self) {
        let Some(motion) = &self.motion else { return };
        let progress = (motion.since.elapsed().as_secs_f64() / MOTION.as_secs_f64()).min(1.0);
        self.pose = motion.pose(progress);
        self.draw();
        if progress < 1.0 {
            // Czeka na następną klatkę ekranu; po błędzie nie wolno kręcić się bez przerwy.
            if unsafe { DwmFlush() }.is_err() {
                thread::sleep(Duration::from_millis(8));
            }
            return;
        }
        self.motion = None;
        match &self.open {
            Some(Open { closing: true, .. }) => {
                self.open = None;
                self.vanish();
            }
            Some(Open { frame: Some(frame), strip, .. }) => {
                win::clip(self.hwnd, &moved(*frame, (-strip.left, -strip.top)));
            }
            _ => {}
        }
    }

    fn vanish(&mut self) {
        faces::ask(&self.app, |host| host.show(LABEL, false));
        self.thumbs.clear();
        (self.pose, self.motion) = (Pose::default(), None);
    }

    fn draw(&self) {
        self.thumbs.iter().for_each(|thumb| thumb.draw(self.pose.offset(), self.pose.opacity));
    }
}

impl Tile {
    fn same(&self, other: &Tile) -> bool {
        self.target == other.target && self.panel == other.panel
    }

    fn locate(&self, app: &AppHandle) -> Option<Place> {
        let panel = HWND(self.panel as _);
        let mut window = RECT::default();
        let found: Result<()> = unsafe { GetWindowRect(panel, &mut window) };
        found.ok()?;
        let screen = win::screen_of(panel)?;
        let area = self.area.at((window.left, window.top), screen.scale);
        // Okno doku jest dużo większe od samego doku, a ikony rosną pod kursorem i rozsuwają sąsiednie.
        let Some(bar) = app.state::<Dock>().bar_of(self.panel) else {
            let side = if window.top <= screen.monitor.top { Side::Top } else { Side::Bottom };
            // Okno wyspy jest dużo większe od samej pigułki.
            let pill = app.try_state::<Pills>().and_then(|pills| pills.of(self.panel));
            return Some(Place { area, bar: pill.unwrap_or(window), side, screen });
        };
        let side = app.state::<Dock>().side();
        let spread = (area.right - area.left) / 3;
        let area = match side {
            Side::Left | Side::Right => RECT { top: area.top - spread, bottom: area.bottom + spread, ..bar },
            _ => RECT { left: area.left - spread, right: area.right + spread, ..bar },
        };
        Some(Place { area, bar, side, screen })
    }
}

/// Kafelek i cały pasek na ekranie oraz monitor, na którym leżą.
pub struct Place {
    pub area: RECT,
    pub bar: RECT,
    pub side: Side,
    pub screen: Screen,
}

/// Pas, na którym staje panel. Nie zależy od kafelka, więc przejście na inny niczego nie przestawia.
fn strip(side: Side, bar: &RECT, Screen { monitor, work, scale }: &Screen) -> RECT {
    let px = |v: f64| (v * scale).round() as i32;
    let (height, width) = (px(HEIGHT), px(WIDTH));
    match side {
        Side::Top => RECT { top: bar.bottom, bottom: (bar.bottom + height).min(monitor.bottom), ..*monitor },
        Side::Bottom => RECT { top: (bar.top - height).max(monitor.top), bottom: bar.top, ..*monitor },
        Side::Left => RECT { left: bar.right, top: work.top, right: (bar.right + width).min(monitor.right), bottom: monitor.bottom },
        Side::Right => RECT { left: (bar.left - width).max(monitor.left), top: work.top, right: bar.left, bottom: monitor.bottom },
    }
}

/// Szczelina między kafelkiem a panelem.
fn bridge(side: Side, area: &RECT, frame: &RECT) -> RECT {
    match side {
        Side::Top => RECT { bottom: frame.top, ..*area },
        Side::Bottom => RECT { top: frame.bottom, ..*area },
        Side::Left => RECT { right: frame.left, ..*area },
        Side::Right => RECT { left: frame.right, ..*area },
    }
}

pub fn cursor() -> Option<POINT> {
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point) }.ok().map(|_| point)
}

fn pressed() -> bool {
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON]
        .iter()
        .any(|key| unsafe { GetAsyncKeyState(key.0 as i32) } < 0)
}

fn moved(r: RECT, (x, y): (i32, i32)) -> RECT {
    RECT { left: r.left + x, top: r.top + y, right: r.right + x, bottom: r.bottom + y }
}

fn union(a: &RECT, b: &RECT) -> RECT {
    RECT {
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
    }
}

/// Podgląd tych okien poza ekranem. Oddaje obraz gotowego panelu i miejsca miniatur na nim.
#[cfg(test)]
pub fn trial<R>(app: &AppHandle, windows: &[HWND], shot: impl FnOnce(HWND) -> R) -> Option<(R, Vec<RECT>)> {
    let (sender, events) = channel();
    app.manage(Preview(sender));
    let mut host = Host::new(app.clone(), HWND::default());
    host.prepare();
    let monitor = RECT { left: -20000, top: -20000, right: -18080, bottom: -18920 };
    let bar = RECT { bottom: monitor.top + 32, ..monitor };
    let strip = strip(Side::Top, &bar, &Screen { monitor, work: monitor, scale: 1.0 });
    win::place(host.hwnd, &strip);
    let area = RECT { left: monitor.left + 900, right: monitor.left + 940, ..bar };
    let tile = Tile { target: "C:/na niby/program.exe".into(), area: Area { x: 0.0, y: 0.0, width: 40.0, height: 32.0 }, panel: 0 };
    host.open = Some(Open { tile, area, frame: None, strip, side: Side::Top, monitor, scale: 1.0, away: None, closing: false });
    let windows = windows.iter().map(|hwnd| taskbar::Win { id: hwnd.0 as isize, title: "Okno na niby".into() }).collect(); // bez tłumaczenia
    host.fill(taskbar::Group { target: "C:/na niby/program.exe".into(), name: "Program".into(), windows, active: true }, 0);
    let Event::Placed(placement) = events.recv_timeout(Duration::from_secs(3)).ok()? else { return None };
    host.place(placement);
    while host.motion.is_some() {
        host.advance();
    }
    thread::sleep(Duration::from_millis(400));
    let spots = host.thumbs.iter().filter_map(|thumb| thumb.spot).collect();
    let shot = shot(host.hwnd);
    host.close();
    while host.motion.is_some() {
        host.advance();
    }
    assert!(!win::is_visible(host.hwnd));
    Some((shot, spots))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn area_follows_monitor_and_scale() {
        let area = Area { x: 100.0, y: 6.0, width: 40.0, height: 34.0 };
        let want = RECT { left: -2410, top: 1401, right: -2350, bottom: 1452 };
        assert_eq!(area.at((-2560, 1392), 1.5), want);
    }

    #[test]
    fn previews_stand_beside_a_dock_at_the_side_and_never_over_it() {
        let monitor = RECT { left: 0, top: 0, right: 2560, bottom: 1440 };
        let screen = Screen { monitor, work: RECT { left: 84, top: 32, bottom: 1392, ..monitor }, scale: 1.0 };
        let dock = RECT { left: 8, top: 390, right: 98, bottom: 1034 };
        assert_eq!(strip(Side::Left, &dock, &screen), RECT { left: 98, top: 32, right: 470, bottom: 1440 });
        let dock = RECT { left: 2462, right: 2552, ..dock };
        assert_eq!(strip(Side::Right, &dock, &screen), RECT { left: 2090, top: 32, right: 2462, bottom: 1440 });
        // Nad paskiem i pod nim tak jak zawsze: cała szerokość monitora.
        let bar = RECT { top: 1392, ..monitor };
        assert_eq!(strip(Side::Bottom, &bar, &screen), RECT { top: 952, bottom: 1392, ..monitor });
        assert_eq!(strip(Side::Top, &RECT { bottom: 32, ..monitor }, &screen), RECT { top: 32, bottom: 472, ..monitor });

        let (icon, panel) = (RECT { left: 8, top: 500, right: 98, bottom: 578 }, RECT { left: 106, top: 400, right: 380, bottom: 700 });
        assert_eq!(bridge(Side::Left, &icon, &panel), RECT { right: 106, ..icon });
        let (icon, panel) = (RECT { left: 2462, right: 2552, ..icon }, RECT { left: 2180, right: 2454, ..panel });
        assert_eq!(bridge(Side::Right, &icon, &panel), RECT { left: 2454, ..icon });
    }

    #[test]
    fn motion_ends_exactly_in_place() {
        let from = Pose { x: 40.0, y: 8.0, opacity: 0.0 };
        let motion = Motion { since: Instant::now(), from, to: Pose { opacity: 1.0, ..Default::default() } };
        let end = motion.pose(1.0);
        assert_eq!((end.x, end.y, end.opacity), (0.0, 0.0, 1.0));
    }
}
