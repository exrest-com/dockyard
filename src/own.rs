//! Nasze duże okna, które zachowują się jak okna zwykłych programów: mają ikonę na pasku, nie chowają się same i pamiętają,
//! gdzie stały. Belkę tytułu i jej przyciski rysuje strona.

use crate::{
    center_window,
    config::{Config, Item, Store},
    files, github_window, hide_popup, launchpad, page, shell,
    win::{self, Frame, Screen},
    Reply,
};
use serde::{Deserialize, Serialize};
use words::say;
use std::{
    sync::{
        atomic::{AtomicIsize, Ordering::SeqCst},
        Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{
    webview::{Color, PageLoadEvent},
    AppHandle, Emitter, Manager, Theme, WebviewWindow, WebviewWindowBuilder, WindowEvent, Wry,
};
use windows::Win32::Foundation::{HWND, POINT};

/// Przy przesuwaniu Windows podaje nowe miejsce nawet tysiąc razy na sekundę, a ekran i tak nie pokaże więcej.
const STEP: Duration = Duration::from_millis(4);

/// Gdzie okno stoi na swoim monitorze i jak duży jest ten monitor, w pikselach CSS. Pod to strona dopasowuje tapetę za szkłem.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Spot {
    /// Róg monitora na pulpicie. Po nim strona poznaje, że okno przeszło na inny, z inną tapetą.
    monitor: (i32, i32),
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Spot {
    fn of(hwnd: HWND) -> Option<Self> {
        Some(Self::on(&win::screen_of(hwnd)?, win::corner(hwnd)?))
    }

    fn on(screen: &Screen, corner: POINT) -> Self {
        let (monitor, css) = (screen.monitor, |v: i32| f64::from(v) / screen.scale);
        Self {
            monitor: (monitor.left, monitor.top),
            x: css(corner.x - monitor.left),
            y: css(corner.y - monitor.top),
            width: css(monitor.right - monitor.left),
            height: css(monitor.bottom - monitor.top),
        }
    }
}

pub struct Own {
    /// Etykieta okna; jego strona to `page`.
    pub label: &'static str,
    page: &'static str,
    /// Tak okno nazywa się na pasku i na półce.
    pub target: &'static str,
    /// Nazwa po polsku i po angielsku.
    names: (&'static str, &'static str),
    icon: &'static [u8],
    size: (f64, f64),
    least: (f64, f64),
    /// Gdzie w ustawieniach jest jego ostatnie miejsce.
    frame: fn(&mut Config) -> &mut Option<Frame>,
    /// Okno (HWND) albo zero.
    window: AtomicIsize,
    /// Drugie szybkie kliknięcie nie może otworzyć drugiego okna.
    turn: Mutex<()>,
    stage: Mutex<Stage>,
}

/// Okno można zbudować na zapas, gdy kursor stoi na jego ikonie. Czeka wtedy ukryte, aż człowiek naprawdę je otworzy.
#[derive(Clone, Copy, Default)]
struct Stage {
    asked: bool,
    loaded: bool,
    /// Które to z kolei okno. Wieść o zniknięciu poprzedniego może przyjść, gdy następne już powstaje.
    number: u32,
}

type Shape = fn(WebviewWindowBuilder<'_, Wry, AppHandle>) -> WebviewWindowBuilder<'_, Wry, AppHandle>;

/// Wszystkie takie okna programu.
pub static ALL: [&Own; 3] = [&github_window::WINDOW, &files::WINDOW, &center_window::WINDOW];

/// Okno, które na pasku i na półce nazywa się `target`.
pub fn named(target: &str) -> Option<&'static Own> {
    ALL.into_iter().find(|own| own.target == target)
}

/// Nasze okno o tym uchwycie.
pub fn behind(hwnd: HWND) -> Option<&'static Own> {
    ALL.into_iter().find(|own| own.is_it(hwnd))
}

pub fn labeled(label: &str) -> Option<&'static Own> {
    ALL.into_iter().find(|own| own.label == label)
}

/// Raz, po pierwszym uruchomieniu wersji, która je ma, stawia ikony Pliki i Launchpad na początku półki.
pub fn put_on_shelf(app: &AppHandle) {
    let store = app.state::<Store>();
    if store.peek(|config| config.own_tiles) {
        return;
    }
    let _ = store.update(place_tiles).inspect_err(|e| eprintln!("półka: {e}"));
}

fn place_tiles(config: &mut Config) {
    let new = [files::WINDOW.item(), launchpad::item()].into_iter().filter(|new| config.items.iter().all(|item| item.target != new.target));
    config.items = new.collect::<Vec<_>>().into_iter().chain(std::mem::take(&mut config.items)).collect();
    config.own_tiles = true;
}

impl Own {
    #[allow(clippy::too_many_arguments)] // wołane tylko przy opisie okna, gdzie każda wartość jest podpisana
    pub const fn new(
        label: &'static str,
        page: &'static str,
        target: &'static str,
        names: (&'static str, &'static str),
        icon: &'static [u8],
        size: (f64, f64),
        least: (f64, f64),
        frame: fn(&mut Config) -> &mut Option<Frame>,
    ) -> Self {
        Self { label, page, target, names, icon, size, least, frame, window: AtomicIsize::new(0), turn: Mutex::new(()), stage: Mutex::new(Stage { asked: false, loaded: false, number: 0 }) }
    }

    pub fn name(&self) -> &'static str {
        words::pick(self.names.0, self.names.1)
    }

    /// Okno zbudowane tylko na zapas się nie liczy.
    pub fn exists(&self) -> bool {
        self.window.load(SeqCst) != 0
    }

    /// Próba buduje okno sama, poza ekranem (`src/trial.rs`).
    #[cfg(test)]
    pub fn adopt(&self, hwnd: HWND) {
        self.window.store(hwnd.0 as isize, SeqCst);
    }

    pub fn hwnd(&self) -> HWND {
        HWND(self.window.load(SeqCst) as _)
    }

    fn is_it(&self, hwnd: HWND) -> bool {
        !hwnd.is_invalid() && hwnd == self.hwnd()
    }

    /// Jak okno przedstawia się na pasku.
    pub fn item(&self) -> Item {
        Item { name: self.name().into(), target: self.target.into() }
    }

    pub fn icon(&self) -> Vec<u8> {
        self.icon.to_vec()
    }

    /// Otwiera okno albo wyciąga na wierzch to, które już jest. `before` dowiaduje się, czy już było: pod tą samą blokadą,
    /// więc nic nie zmieni się po drodze. `made` dostaje świeżo zbudowane okno.
    pub fn open(
        &'static self,
        app: &AppHandle,
        before: impl FnOnce(bool),
        shape: Shape,
        made: impl FnOnce(&WebviewWindow),
    ) -> Reply<()> {
        let _turn = self.turn.lock().unwrap();
        let screen = win::screen_of(win::front());
        let window = app.get_webview_window(self.label);
        before(window.is_some());
        hide_popup(app);
        let failed = |e: tauri::Error| say!("Nie udało się otworzyć okna {}: {e}", "The {} window could not be opened: {e}", self.name());
        let Some(window) = window else {
            let window = self.build(app, true, shape).map_err(failed)?;
            self.enter(app, &window, screen).map_err(failed)?;
            made(&window);
            return Ok(());
        };
        if std::mem::replace(&mut self.stage.lock().unwrap().asked, true) {
            win::activate(HWND(window.hwnd().map_err(|e| e.to_string())?.0));
            return Ok(());
        }
        self.enter(app, &window, screen).map_err(failed)?;
        page::sleep(&window, false);
        // Niewczytane pokaże się samo, jak zwykle.
        if self.stage.lock().unwrap().loaded {
            self.show(&window).map_err(failed)?;
        }
        Ok(())
    }

    /// Buduje okno na zapas. Nikt go nie widzi i nie ma go na pasku. `before` woła tylko wtedy, gdy okna jeszcze nie ma.
    pub fn prepare(&'static self, app: &AppHandle, before: impl FnOnce(), shape: Shape, made: impl FnOnce(&WebviewWindow)) -> tauri::Result<()> {
        let _turn = self.turn.lock().unwrap();
        if app.get_webview_window(self.label).is_none() {
            before();
            let window = self.build(app, false, shape)?;
            page::cover(&window);
            made(&window);
        }
        Ok(())
    }

    /// Oddaje okno zbudowane na zapas, którego nikt nie otworzył.
    pub fn give_up(&self, app: &AppHandle, close: impl FnOnce(&WebviewWindow)) {
        let _turn = self.turn.lock().unwrap();
        if let Some(window) = app.get_webview_window(self.label).filter(|_| !self.stage.lock().unwrap().asked) {
            close(&window);
        }
    }

    /// Od teraz to zwykłe okno: staje tam, gdzie było ostatnio, i trafia na pasek.
    fn enter(&self, app: &AppHandle, window: &WebviewWindow, screen: Option<Screen>) -> tauri::Result<()> {
        let hwnd = HWND(window.hwnd()?.0);
        if let Some(frame) = self.kept(app).or(screen.map(|screen| self.middle(&screen))) {
            win::set_frame(hwnd, &frame);
        }
        self.window.store(hwnd.0 as isize, SeqCst);
        Ok(())
    }

    fn build(
        &'static self,
        app: &AppHandle,
        asked: bool,
        shape: Shape,
    ) -> tauri::Result<WebviewWindow> {
        let number = {
            let mut stage = self.stage.lock().unwrap();
            *stage = Stage { asked, loaded: false, number: stage.number.wrapping_add(1) };
            stage.number
        };
        // Strona rysuje się chwilę po oknie; bez tego przy powiększaniu widać by było biały brzeg.
        let light = app.webview_windows().into_values().find_map(|window| window.theme().ok()) == Some(Theme::Light);
        let back = if light { Color(244, 244, 245, 255) } else { Color(28, 28, 30, 255) };
        let mut builder = shape(page::window(app, self.label, self.page))
            .title(self.name())
            .inner_size(self.size.0, self.size.1)
            .min_inner_size(self.least.0, self.least.1)
            .background_color(back)
            .decorations(false)
            .visible(false)
            .focused(asked) // zrobione na zapas zabrałoby klawiaturę oknu, w którym człowiek właśnie pisze
            .on_document_title_changed(|window, title| {
                let _ = window.set_title(&title);
            })
            .on_page_load(|window, page| {
                if page.event() != PageLoadEvent::Finished {
                    return;
                }
                let asked = {
                    let mut stage = self.stage.lock().unwrap();
                    stage.loaded = true;
                    stage.asked
                };
                match asked {
                    true => drop(self.show(&window).inspect_err(|e| eprintln!("okno {}: {e}", self.label))),
                    false => page::sleep(&window, true),
                }
            });
        if let Some(icon) = shell::window_icon(self.icon) {
            builder = builder.icon(icon)?;
        }
        let window = builder.build()?;
        self.follow(&window);
        let app = app.clone();
        window.on_window_event(move |event| match event {
            WindowEvent::CloseRequested { .. } => self.remember(&app),
            WindowEvent::Destroyed if self.stage.lock().unwrap().number == number => self.window.store(0, SeqCst),
            _ => {}
        });
        Ok(window)
    }

    /// Mówi stronie, dokąd okno jedzie. Sama się tego nie dowie, a tapeta za szkłem ma zostać na miejscu.
    pub fn follow(&'static self, window: &WebviewWindow) {
        let (app, told) = (window.app_handle().clone(), Mutex::new(None::<Instant>));
        window.on_window_event(move |event| {
            if !matches!(event, WindowEvent::Moved(_)) {
                return;
            }
            let mut told = told.lock().unwrap();
            if told.is_none_or(|at| at.elapsed() >= STEP) {
                if let Some(spot) = Spot::of(self.hwnd()) {
                    *told = Some(Instant::now());
                    let _ = app.emit_to(self.label, "own-spot", spot);
                }
            }
        });
    }

    fn kept(&self, app: &AppHandle) -> Option<Frame> {
        *(self.frame)(&mut app.state::<Store>().get())
    }

    /// Pierwszy raz okno staje na środku ekranu, na którym człowiek kliknął.
    fn middle(&self, screen: &Screen) -> Frame {
        let work = screen.work;
        let fit = |size: f64, room: i32| ((size * screen.scale).round() as i32).min(room * 94 / 100);
        let (width, height) = (fit(self.size.0, work.right - work.left), fit(self.size.1, work.bottom - work.top));
        let (left, top) = ((work.left + work.right - width) / 2, (work.top + work.bottom - height) / 2);
        Frame { left, top, right: left + width, bottom: top + height, maximized: false }
    }

    fn show(&self, window: &WebviewWindow) -> tauri::Result<()> {
        if window.is_visible()? {
            return Ok(()); // strona wczytała się ponownie
        }
        if self.kept(window.app_handle()).is_some_and(|frame| frame.maximized) {
            window.maximize()?;
        }
        window.show()?;
        let hwnd = window.hwnd()?.0 as isize;
        thread::spawn(move || win::activate(HWND(hwnd as _)));
        Ok(())
    }

    /// Następnym razem okno otworzy się tam, gdzie je zamknięto.
    pub fn remember(&self, app: &AppHandle) {
        if !self.exists() {
            return;
        }
        let Some(frame) = win::frame(self.hwnd()) else { return };
        if self.kept(app) != Some(frame) {
            let _ = app.state::<Store>().update(|config| *(self.frame)(config) = Some(frame)).inspect_err(|e| eprintln!("okno {}: {e}", self.label));
        }
    }
}

/// Gdzie stoi okno, które pyta.
#[tauri::command]
pub fn own_spot(window: WebviewWindow) -> Option<Spot> {
    Spot::of(HWND(window.hwnd().ok()?.0))
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Button {
    Minimize,
    Maximize,
    Close,
    /// Człowiek złapał za belkę w miejscu, którego przeglądarka sama za belkę nie uważa.
    Move,
}

/// Przyciski, które w zwykłej belce ma Windows. Drugie powiększenie przywraca poprzedni rozmiar.
pub fn press(window: &WebviewWindow, button: Button) -> Reply<()> {
    match button {
        Button::Minimize => window.minimize(),
        Button::Maximize if window.is_maximized().unwrap_or(false) => window.unmaximize(),
        Button::Maximize => window.maximize(),
        Button::Close => window.close(),
        Button::Move => window.start_dragging(),
    }
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::RECT;

    #[test]
    fn first_window_fits_in_the_middle_of_the_screen() {
        let screen = |right, bottom, scale| Screen { monitor: RECT { left: 0, top: 0, right, bottom }, work: RECT { left: 0, top: 0, right, bottom: bottom - 48 }, scale };
        let frame = github_window::WINDOW.middle(&screen(2560, 1440, 1.0));
        assert_eq!((frame.left, frame.top, frame.right, frame.bottom), (640, 266, 1920, 1126));
        let frame = github_window::WINDOW.middle(&screen(1366, 768, 1.25));
        assert_eq!((frame.right - frame.left, frame.bottom - frame.top), (1284, 676));
        assert!(frame.left > 0 && frame.top > 0);
    }

    #[test]
    fn spot_is_counted_from_the_corner_of_its_monitor() {
        let side = |left, right, scale| Screen { monitor: RECT { left, top: -200, right, bottom: 1240 }, work: RECT::default(), scale };
        let spot = Spot::on(&side(-2560, 0, 1.0), POINT { x: -2000, y: 100 });
        assert_eq!(spot, Spot { monitor: (-2560, -200), x: 560.0, y: 300.0, width: 2560.0, height: 1440.0 });
        assert_eq!(Spot::on(&side(0, 2560, 1.25), POINT { x: 250, y: -200 }), Spot { monitor: (0, -200), x: 200.0, y: 0.0, width: 2048.0, height: 1152.0 });
    }

    #[test]
    fn own_tiles_come_first_and_only_once() {
        let mut config = Config { items: vec![Item { name: "Gra".into(), target: "gra".into() }], ..Config::default() };
        place_tiles(&mut config);
        let targets = |config: &Config| config.items.iter().map(|item| item.target.clone()).collect::<Vec<_>>();
        assert_eq!(targets(&config), ["dockyard:files", launchpad::TARGET, "gra"]);
        place_tiles(&mut config);
        assert_eq!(config.items.len(), 3);
    }

    #[test]
    fn every_window_has_an_icon_and_its_own_names() {
        for (index, own) in ALL.into_iter().enumerate() {
            assert!(shell::window_icon(own.icon).is_some_and(|icon| icon.width() == 256), "{}", own.label);
            assert!(ALL[..index].iter().all(|other| other.label != own.label && other.target != own.target));
            assert_eq!(named(own.target).map(|own| own.label), Some(own.label));
        }
    }
}
