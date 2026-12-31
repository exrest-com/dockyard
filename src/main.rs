#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accounts;
mod aeri;
mod agent;
mod agent_sign;
mod autohide;
mod autostart;
mod bars;
mod browsers;
mod calendars;
mod center;
mod center_window;
mod computer;
mod config;
mod consent;
mod control;
mod dock;
mod drop;
mod edge;
mod events;
mod faces;
mod fans;
mod file_orders;
mod files;
mod github;
mod github_window;
mod glass;
mod install;
mod keys;
mod language;
mod launchpad;
mod limits;
mod live;
mod music;
mod load;
mod look;
mod menu;
mod native;
mod notices;
mod openbot;
mod own;
mod pane;
mod pill;
mod pins;
mod popups;
mod power;
mod preview;
mod quick;
mod search;
mod shell;
mod start_icon;
mod style;
mod taskbar;
mod tip;
mod trash;
mod tray;
#[cfg(test)]
mod trial;
mod update;
mod usage;
mod user;
mod voice;
mod weather;
mod win;

use agent::Agent;
use center::Part;
use config::{Config, Item, Store};
use dock::Dock;
use pane::Pane;
use pins::{publish, Pin, Pins};
use search::Found;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use crate::events::Emitter;
use tauri::{
    async_runtime::spawn_blocking,
    menu::{CheckMenuItemBuilder, Menu, MenuBuilder, MenuEvent, MenuItemBuilder},
    AppHandle, Manager, RunEvent, Window, WindowEvent, Wry,
};
use tauri_plugin_autostart::MacosLauncher;
use style::{Piece, Spot};
use taskbar::{Group, Taskbar};
use tray::Tray;
use weather::{Cache, Located, Place};
use win::Screen;
use windows::Win32::{
    Foundation::{HWND, RECT},
    UI::{
        Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_CONTROL, VK_ESCAPE, VK_LWIN, VK_SHIFT},
    },
};

type Reply<T> = Result<T, String>;

const ICON_SIZE: i32 = 64;

/// Okienka otwierane nad paskiem.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Popup {
    Picker,
    Start,
    Search,
    Weather,
    Calendar,
    Quick,
    Music,
    Tray,
    Github,
    Limits,
    Openbot,
    Notices,
    Launchpad,
}

impl Popup {
    const ALL: [Popup; 13] = [
        Popup::Start, Popup::Search, Popup::Launchpad, Popup::Weather, Popup::Calendar, Popup::Quick, Popup::Music, Popup::Tray, Popup::Github, Popup::Limits, Popup::Openbot, Popup::Notices, Popup::Picker,
    ];
    /// Przezroczysty zapas wokół okienka na cień i zaokrąglone rogi, taki sam jak w popup.css.
    const ROOM: (f64, f64) = (8.0, 10.0);

    /// Etykieta okna, tytuł i rozmiar tego, co widać.
    fn shape(self) -> (&'static str, &'static str, (f64, f64)) {
        match self {
            Popup::Picker => ("picker", words::pick("Dodaj aplikację", "Add app"), (380.0, 480.0)),
            Popup::Start => ("start", "Start", (780.0, 660.0)),
            Popup::Search => ("search", words::pick("Szukaj", "Search"), (660.0, 620.0)),
            Popup::Weather => ("weather", words::pick("Pogoda", "Weather"), (360.0, 464.0)),
            // Najwyższe, na ile pozwalamy, jak centrum sterowania. Bez połączonego kalendarza karta ma 384.
            Popup::Calendar => ("calendar", words::pick("Kalendarz", "Calendar"), (340.0, 760.0)),
            // Najwyższe, na ile pozwalamy; do treści przycina je `quick::quick_fit`.
            Popup::Quick => ("quick", words::pick("Centrum sterowania", "Control center"), (360.0, 760.0)),
            // Tak samo: karta zajmuje tyle, ile trzeba.
            Popup::Music => ("music", words::pick("Muzyka", "Music"), (320.0, 640.0)),
            Popup::Tray => ("tray", words::pick("Ukryte ikony", "Hidden icons"), (384.0, 440.0)),
            Popup::Github => ("github", "GitHub", (1000.0, 700.0)),
            // Najwyższe, na ile pozwalamy, jak muzyka.
            Popup::Limits => ("limits", words::pick("Limity", "Limits"), (340.0, 560.0)),
            Popup::Openbot => ("openbot", "OpenBot", (340.0, 560.0)),
            Popup::Notices => ("notices", words::pick("Powiadomienia", "Notifications"), (384.0, 620.0)),
            // Zajmuje cały ekran, a ile dokładnie, mówi `launchpad::area`.
            Popup::Launchpad => ("launchpad", "Launchpad", (0.0, 0.0)),
        }
    }

    /// Rozmiar tego, co widać, w obecnym stylu.
    fn size(self, app: &AppHandle) -> (f64, f64) {
        let usual = self.shape().2;
        if pill::is_on(app) { pill::size(self, usual) } else { usual }
    }

    /// Element paska, który je otwiera.
    fn piece(self) -> Option<Piece> {
        Some(match self {
            Popup::Start => Piece::Start,
            Popup::Search => Piece::Search,
            Popup::Weather => Piece::Weather,
            Popup::Calendar => Piece::Clock,
            Popup::Quick => Piece::Status,
            Popup::Music => Piece::Music,
            Popup::Tray => Piece::Tray,
            Popup::Github => Piece::Github,
            Popup::Limits => Piece::Limits,
            Popup::Openbot => Piece::Openbot,
            Popup::Notices => Piece::Notices,
            Popup::Picker | Popup::Launchpad => return None,
        })
    }

    /// Przełącznik okienka i skrót, którym Windows otwiera swoje, gdy nasze jest wyłączone.
    fn native(self) -> Option<(Part, &'static [VIRTUAL_KEY])> {
        const S: VIRTUAL_KEY = VIRTUAL_KEY(b'S' as u16);
        const A: VIRTUAL_KEY = VIRTUAL_KEY(b'A' as u16);
        const N: VIRTUAL_KEY = VIRTUAL_KEY(b'N' as u16);
        match self {
            Popup::Start => Some((Part::Start, &[VK_LWIN])),
            Popup::Search => Some((Part::Search, &[VK_LWIN, S])),
            Popup::Quick => Some((Part::Quick, &[VK_LWIN, A])),
            Popup::Calendar => Some((Part::Calendar, &[VK_LWIN, N])),
            _ => None,
        }
    }
}

/// Tyle trwa animacja znikania okienka.
pub const FADE: Duration = Duration::from_millis(110);

/// Przy której krawędzi monitora stoi okienko.
pub enum Side {
    Left,
    Center,
    Right,
    /// Nad przyciskiem o takim środku, w pikselach ekranu.
    Over(i32),
}

/// Od której linii ekranu okienko się zaczyna i w którą stronę rośnie.
pub enum Line {
    Above(i32),
    Below(i32),
}

/// Krawędź paska, przy której otwierają się okienka.
pub fn bar_line(app: &AppHandle, screen: &Screen) -> Line {
    if !app.state::<Taskbar>().raised() {
        return Line::Above(screen.work.bottom);
    }
    let height = app.state::<Store>().peek(|config| {
        let bar = &config.look.style().bar;
        bar.height + if bar.island { pill::DROP } else { 0.0 }
    });
    let bar = screen.monitor.top + (height * screen.scale).round() as i32;
    Line::Below(screen.work.top.max(bar)) // Windows mógł nie oddać miejsca na pasek
}

/// Miejsce okna przy linii `line`. Rozmiar dotyczy tego, co widać, bez przezroczystego zapasu.
fn popup_area(screen: &Screen, size: (f64, f64), side: Side, line: Line) -> RECT {
    let work = screen.work;
    let px = |v: f64| (v * screen.scale).round() as i32;
    let (room, gap) = (px(Popup::ROOM.0), px(Popup::ROOM.1));
    let width = px(size.0).min(work.right - work.left - 2 * room) + 2 * room;
    let free = match line {
        Line::Above(floor) => floor - work.top,
        Line::Below(ceiling) => work.bottom - ceiling,
    };
    let height = px(size.1).min(free - 2 * gap) + 2 * gap;
    let top = match line {
        Line::Above(floor) => floor - height,
        Line::Below(ceiling) => ceiling,
    };
    let left = match side {
        Side::Left => work.left,
        Side::Center => (work.left + work.right - width) / 2,
        Side::Right => work.right - width,
        Side::Over(center) => (center - width / 2).min(work.right - width).max(work.left),
    };
    RECT { left, top, right: left + width, bottom: top + height }
}

/// Tylko jedno okienko naraz może się właśnie otwierać lub zamykać.
#[derive(Default)]
struct PopupTurn(Mutex<()>);

/// Ikony już odczytane w tej sesji: `target` → data URI.
#[derive(Default)]
struct Icons(Mutex<HashMap<String, String>>);

fn report(app: &AppHandle, message: String) {
    if !center::is_on(app, Part::Shelf) {
        app.state::<Dock>().show_for(Duration::from_secs(5)); // komunikat pojawia się nad półką
    }
    bars::problem(app, message);
}

/// Nasze okna, które zachowują się jak okna zwykłych programów: mają ikonę na pasku i nie chowają się same.
pub fn is_app_window(hwnd: HWND) -> bool {
    music::is_player(hwnd) || own::behind(hwnd).is_some()
}

fn items(app: AppHandle) -> Vec<Pin> {
    pins::list(&app)
}

/// Otwarte programy dla świeżo wczytanego doku.
fn groups(app: AppHandle) -> Vec<Group> {
    app.state::<Taskbar>().groups.lock().unwrap().clone()
}

async fn icon(app: AppHandle, target: String) -> Reply<String> {
    if let Some(hit) = app.state::<Icons>().0.lock().unwrap().get(&target) {
        return Ok(hit.clone());
    }
    let key = target.clone();
    let kept = app.state::<Store>().icon_file(&target);
    let png = spawn_blocking(move || match kept.as_ref().and_then(|file| fs::read(file).ok()).or_else(|| own_icon(&target)) {
        Some(png) => Ok(png),
        None => shell::icon_png(&target, ICON_SIZE).inspect(|png| {
            if let Some(file) = kept {
                let _ = fs::write(file, png);
            }
        }),
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.message())?;
    let uri = shell::data_uri(&png);
    app.state::<Icons>().0.lock().unwrap().insert(key, uri.clone());
    Ok(uri)
}

/// Obrazek tego, co jest częścią programu, a nie plikiem na dysku.
fn own_icon(target: &str) -> Option<Vec<u8>> {
    match target {
        music::TARGET => Some(music::icon()),
        launchpad::TARGET => Some(launchpad::icon()),
        _ => own::named(target).map(|own| own.icon()),
    }
}

/// Duża ikona do Launchpada. Zapamiętuje ją `face::album`.
fn large_icon(target: &str) -> windows::core::Result<Vec<u8>> {
    own_icon(target).map_or_else(|| shell::icon_png(target, 128), Ok)
}

async fn launch(pane: Pane, target: String) -> Reply<()> {
    if dock::is_shelf(pane.label()) && target != launchpad::TARGET {
        hide_popup(pane.app()); // dok jest nad Launchpadem, a program ma się otworzyć na wierzchu
    }
    launch_on(pane.app(), target, pane.screen()).await
}

/// `screen` to monitor, na którym kliknięto.
async fn launch_on(app: &AppHandle, target: String, screen: Option<Screen>) -> Reply<()> {
    let app = app.clone();
    let open = move || match target.as_str() {
        music::TARGET => music::open_chosen(&app),
        launchpad::TARGET => show_popup(&app, Popup::Launchpad, screen, None).map_err(|e| e.to_string()),
        "dockyard:github" => github_window::open(&app, None),
        "dockyard:center" => center_window::open(&app, None),
        "dockyard:files" => files::open(&app, None, None),
        _ if pins::is_gap(&target) => Ok(()),
        _ if files::take(&app, &target)? => Ok(()),
        _ => shell::launch(&target).map_err(|e| e.message()),
    };
    spawn_blocking(open).await.map_err(|e| e.to_string())?
}

/// Aplikacja z menu Start i to, jak długo jej ostatnio używano.
#[derive(Serialize)]
struct App {
    #[serde(flatten)]
    item: Item,
    used: u32,
}

async fn list_apps(with_launchpad: bool) -> Reply<Vec<App>> {
    let mut own = vec![files::WINDOW.item(), center_window::WINDOW.item()];
    if with_launchpad {
        own.push(launchpad::item());
    }
    let list = || {
        let used = usage::seconds_by_app();
        let known = |item: &Item| {
            let id = item.target.rsplit_once(shell::APPS_FOLDER).map_or("", |(_, id)| id);
            used.get(&id.trim_start_matches('\\').to_lowercase()).copied().unwrap_or(0)
        };
        let apps = shell::list_apps()?.into_iter().chain(own);
        Ok(apps.map(|item| App { used: known(&item), item }).collect())
    };
    spawn_blocking(list).await.map_err(|e| e.to_string())?.map_err(|e: windows::core::Error| e.message())
}

fn toggle_app(app: AppHandle, item: Item) -> Reply<()> {
    let store = app.state::<Store>();
    if store.get().items.iter().any(|i| i.target == item.target) {
        return drop_item(&app, &item.target);
    }
    publish(&app, store.update(|c| c.items.push(item))?);
    Ok(())
}

/// Zdejmuje pozycję z półki razem z zapamiętaną ikoną, bo pod tą ścieżką może się pojawić coś innego.
fn drop_item(app: &AppHandle, target: &str) -> Reply<()> {
    app.state::<Icons>().0.lock().unwrap().remove(target);
    publish(app, app.state::<Store>().remove(target)?);
    Ok(())
}

/// Pliki upuszczone na półkę. Zwraca te, które już tam były, żeby półka mogła je wskazać.
async fn add_paths(
    app: AppHandle,
    paths: Vec<PathBuf>,
    index: Option<usize>,
) -> Reply<Vec<String>> {
    app.state::<Dock>().show_for(Duration::from_millis(1800));
    let store = app.state::<Store>();
    let mut present = Vec::new();
    for (offset, path) in paths.iter().enumerate() {
        let place = index.map(|i| store.peek(|config| pins::place(config, i + offset)));
        let added = store.add_path(path, place)?;
        // Kopia skrótu dostaje obrazek oryginału, który UI pokazuje już w trakcie przeciągania.
        let source = path.to_string_lossy().into_owned();
        if let (Ok(uri), Some(file)) = (icon(app.clone(), source).await, store.icon_file(&added.target)) {
            let _ = fs::write(file, shell::from_data_uri(&uri));
            app.state::<Icons>().0.lock().unwrap().insert(added.target.clone(), uri);
        }
        if !added.is_new {
            present.push(added.target);
        }
        publish(&app, added.config);
    }
    Ok(present)
}

/// Nowy separator za pozycją `after`, a bez niej między ostatnimi ikonami.
fn add_gap(app: AppHandle, after: Option<String>) -> Reply<()> {
    let config = app.state::<Store>().update(|c| pins::add_gap(c, after.as_deref()))?;
    publish(&app, config);
    Ok(())
}

fn reorder(app: AppHandle, targets: Vec<String>) -> Reply<()> {
    let config = app.state::<Store>().update(|c| pins::arrange(c, &targets))?;
    publish(&app, config);
    Ok(())
}

// Komendy tworzące okna muszą być async: synchroniczne blokują wątek główny na Windows.
/// Okienko pojawia się na tym monitorze, na którym kliknięto.
async fn open_popup(pane: Pane, name: Popup, area: Option<preview::Area>, about: Option<String>) -> Reply<()> {
    let (screen, center) = middle_of(&pane, area);
    show_popup_about(pane.app(), name, about, screen, center).map_err(|e| e.to_string())
}

/// Na którym ekranie jest kliknięte miejsce i gdzie ma środek, w pikselach ekranu.
fn middle_of(pane: &Pane, area: Option<preview::Area>) -> (Option<Screen>, Option<i32>) {
    let screen = pane.screen();
    let center = || {
        let area = area?.at(pane.corner()?, screen.as_ref()?.scale);
        Some((area.left + area.right) / 2)
    };
    let center = center();
    (screen, center)
}

/// Chowa okienko albo rozmowę z asystentem, zależnie od tego, które okno o to prosi.
fn close(app: &AppHandle, label: &str) {
    match label {
        agent::LABEL => app.state::<Arc<Agent>>().hide(),
        music::PLAYER => music::close(app),
        _ if label == files::WINDOW.label => files::close(app),
        _ => own::labeled(label).map_or_else(|| hide_popup(app), |own| own.close(app)),
    }
}

/// Zaraz po pasku powstaje menu, które otwiera klawisz Windows.
fn prepare_popups(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1500));
        popups::prepare(&app);
    });
}

pub fn hide_popup(app: &AppHandle) {
    let dock = app.state::<Dock>();
    let Some(popup) = dock.popup.lock().unwrap().take() else { return };
    match popup {
        Popup::Limits => drop(limits::aim(app, None)),
        Popup::Openbot => drop(openbot::aim(app, None)),
        Popup::Notices => notices::closed(app),
        _ => {}
    }
    let app = app.clone();
    let _ = app.emit("close", popup); // słucha tego połączenie z Aeri
    popups::close(&app, popup);
    let fade = pill::shrink(&app, popup).unwrap_or(FADE);
    std::thread::spawn(move || {
        std::thread::sleep(fade);
        popups::put_away(&app, popup);
    });
}

/// Otwiera okienko nad paskiem; gdy jest już otwarte, zamyka je. `over` to środek klikniętego przycisku.
fn show_popup(app: &AppHandle, popup: Popup, screen: Option<Screen>, over: Option<i32>) -> tauri::Result<()> {
    show_popup_about(app, popup, None, screen, over)
}

/// `about`: jedyne konto w okienku limitów albo agent, z którym otwiera się rozmowa.
fn show_popup_about(app: &AppHandle, popup: Popup, about: Option<String>, screen: Option<Screen>, over: Option<i32>) -> tauri::Result<()> {
    let turn = app.state::<PopupTurn>();
    let _turn = turn.0.lock().unwrap();
    let dock = app.state::<Dock>();
    let other = match popup {
        Popup::Limits => limits::aim(app, about),
        Popup::Openbot => openbot::aim(app, about),
        _ => false,
    };
    if other {
        // Okienko o kimś innym przesuwa się nad kliknięte pole, a nie zamyka.
        dock.popup.lock().unwrap().take_if(|open| *open == popup);
    }
    let before = *dock.popup.lock().unwrap();
    hide_popup(app);
    preview::hide(app);
    if before == Some(popup) {
        return Ok(());
    }
    if let Some((_, keys)) = popup.native().filter(|(part, _)| !center::is_on(app, *part)) {
        win::press(keys);
        return Ok(());
    }

    if popup == Popup::Openbot {
        openbot::notice::clear(app);
    }
    let grows = pill::is_on(app) && pill::grows(popup);
    let (screen, area) = popup_spot(app, popup, screen, over, grows).ok_or(tauri::Error::WindowNotFound)?;
    // Na małym ekranie karta bywa mniejsza, niż chce.
    let css = |v: i32, room: f64| f64::from(v) / screen.scale - 2.0 * room;
    let card = (css(area.right - area.left, Popup::ROOM.0), css(area.bottom - area.top, Popup::ROOM.1));
    *app.state::<Dock>().popup.lock().unwrap() = Some(popup);
    let seed = grows.then(|| pill::grow(app, popup, &screen, card)).flatten();
    let Some(hwnd) = popups::open(app, popup, area, seed) else {
        hide_popup(app);
        return Err(tauri::Error::WindowNotFound);
    };
    if popup == Popup::Limits {
        limits::tell(app); // okienko mogło zapamiętać, że było o jednym koncie
    }
    app.emit("open", popup)?; // słucha tego połączenie z Aeri
    win::activate(hwnd);
    if grows {
        pill::float(app, &screen);
    }
    Ok(())
}

/// Na którym monitorze i gdzie na nim stanie okienko, razem z zapasem na cień.
fn popup_spot(app: &AppHandle, popup: Popup, screen: Option<Screen>, over: Option<i32>, grows: bool) -> Option<(Screen, RECT)> {
    let size = popup.size(app);
    if popup == Popup::Picker {
        let (screen, side, line) = dock::picker_place(app, size)?;
        let area = popup_area(&screen, size, side, line);
        return Some((screen, area));
    }
    let screen = screen.or_else(win::primary_screen)?;
    if popup == Popup::Launchpad {
        let area = launchpad::area(app, &screen);
        return Some((screen, area));
    }
    let (side, line) = if grows {
        // W wyspie każde okienko staje na środku, dokładnie na pigułce, i z niej wyrasta.
        let RECT { left, top, right, .. } = screen.monitor;
        (Side::Over((left + right) / 2), Line::Below(top + ((pill::DROP - Popup::ROOM.1) * screen.scale).round() as i32))
    } else {
        let spot = popup.piece().and_then(|piece| app.state::<Store>().peek(|config| config.look.style().holds(piece)));
        (side_of(popup, spot, over), bar_line(app, &screen))
    };
    let area = popup_area(&screen, size, side, line);
    Some((screen, area))
}

/// Okienko staje przy swoim przycisku. Start i szukajka są na środku ekranu, dopóki na środku jest ich przycisk.
fn side_of(popup: Popup, spot: Option<Spot>, over: Option<i32>) -> Side {
    match (spot, over) {
        (None, _) => Side::Center,
        (Some(Spot::Center), _) if matches!(popup, Popup::Start | Popup::Search) => Side::Center,
        (Some(_), Some(center)) => Side::Over(center),
        (Some(Spot::Left), None) => Side::Left,
        (Some(Spot::Center), None) => Side::Center,
        (Some(Spot::Right), None) => Side::Right,
    }
}

/// Czeka, aż menu, które zatrzymuje wątek główny, odda pierwszy plan. Dopiero potem nasze okno zostanie na wierzchu.
pub fn when_free(app: &AppHandle) {
    let (free, wait) = std::sync::mpsc::channel();
    let tell = move || {
        let _ = free.send(());
    };
    if app.run_on_main_thread(tell).is_ok() {
        let _ = wait.recv();
    }
}

/// Otwiera okienko z miejsca, które nie może na to czekać, np. z menu.
fn open_soon(app: &AppHandle, popup: Popup) {
    let app = app.clone();
    std::thread::spawn(move || {
        when_free(&app);
        if let Err(e) = show_popup(&app, popup, None, None) {
            eprintln!("okienko: {e}");
        }
    });
}

/// Tak uruchamia nas Windows po zalogowaniu.
const AUTOSTART: &str = "--autostart";

/// Ponowne uruchomienie programu pokazuje centrum. To jedyna droga do niego, gdy pasek i półka są wyłączone.
fn started_again(app: &AppHandle, args: &[String]) {
    if !args.iter().any(|arg| arg == AUTOSTART) {
        center_window::open_soon(app);
    }
}

/// Wybór w Starcie: okienko znika od razu, nie czekając na uruchomienie programu.
async fn open_from_popup(pane: Pane, target: String) {
    let (app, screen) = (pane.app(), pane.screen());
    hide_popup(app);
    if let Err(message) = launch_on(app, target, screen).await {
        report(app, message);
    }
}

async fn find_files(query: String) -> Reply<Vec<Found>> {
    spawn_blocking(move || search::files(&query)).await.map_err(|e| e.to_string())
}

async fn recent_files() -> Reply<Vec<Found>> {
    spawn_blocking(search::recent).await.map_err(|e| e.to_string())
}

/// Wyłączenie urwałoby plik w połowie kopiowania, a ten zostałby pod właściwą nazwą. Tak samo program w trakcie instalowania.
pub fn at_rest(app: &AppHandle, action: power::Action) -> Reply<()> {
    match action {
        power::Action::Lock => Ok(()),
        _ => files::finished().and_then(|_| install::idle(app)),
    }
}

async fn turn_off(app: AppHandle, action: power::Action) -> Reply<()> {
    hide_popup(&app);
    let done = at_rest(&app, action).and_then(|_| power::run(action));
    done.inspect_err(|message| report(&app, message.clone()))
}

/// Menu pozycji w Starcie i w wynikach wyszukiwania.
async fn entry_menu(pane: Pane, item: Item) -> Reply<()> {
    let app = pane.app();
    let pinned = app.state::<Store>().get().items.iter().any(|i| i.target == item.target);
    let build = || {
        let toggle = serde_json::to_string(&item)?;
        let mut menu = MenuBuilder::new(app).text(format!("open:{}", item.target), words::pick("Otwórz", "Open")).text(
            format!("toggle:{toggle}"),
            if pinned { words::pick("Usuń z półki", "Remove from shelf") } else { words::pick("Dodaj do półki", "Add to shelf") },
        );
        if PathBuf::from(&item.target).is_absolute() {
            menu = menu.text(format!("reveal:{}", item.target), words::pick("Pokaż w folderze", "Show in folder"));
        }
        menu.build()
    };
    menu::show(&pane, build()).map_err(|e| e.to_string())
}

#[derive(Serialize)]
struct Weather {
    place: Option<Place>,
    show_place: bool,
    options: weather::Options,
    data: Option<Value>,
}

/// Prognoza dla zapisanej miejscowości; bez niej puste dane.
async fn weather(app: AppHandle) -> Reply<Weather> {
    let Config { place, show_place, weather_look: options, .. } = app.state::<Store>().get();
    let Some(place) = place else {
        return Ok(Weather { place: None, show_place, options, data: None });
    };
    spawn_blocking(move || {
        // Bez nowego położenia zostaje ostatnie znane: lepsza taka pogoda niż żadna.
        let place = match place.auto {
            true => weather::locate(&app.state::<Located>()).unwrap_or_else(|_| weather::here(place.latitude, place.longitude)),
            false => place,
        };
        let data = weather::forecast(&app.state::<Cache>(), &place)?;
        Ok(Weather { place: Some(place), show_place, options, data: Some(data) })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Położenie komputera. Zapisuje je dopiero `set_place`, bo człowiek mógł tymczasem wybrać co innego.
async fn my_location(app: AppHandle) -> Reply<Place> {
    spawn_blocking(move || weather::ask_windows(&app.state::<Located>())).await.map_err(|e| e.to_string())?
}

async fn find_place(query: String) -> Reply<Vec<Place>> {
    spawn_blocking(move || weather::search(&query)).await.map_err(|e| e.to_string())?
}

async fn set_place(app: AppHandle, place: Place) -> Reply<()> {
    store_place(&app, place)
}

/// Czy pogoda podpisuje się nazwą miejscowości.
async fn show_place(app: AppHandle, on: bool) -> Reply<()> {
    app.state::<Store>().update(|c| c.show_place = on)?;
    app.state::<Cache>().redraw();
    app.emit("place", ()).map_err(|e| e.to_string())
}

/// Jedna zmiana w wyglądzie pogody. Paski, okienko i Centrum pytają potem od nowa, ale serwis pogodowy już nie.
async fn weather_option(app: AppHandle, change: weather::Change) -> Reply<()> {
    app.state::<Store>().update(|c| c.weather_look.set(change))?;
    app.state::<Cache>().redraw();
    app.emit("place", ()).map_err(|e| e.to_string())
}

/// To, co o pogodzie jest w ustawieniach. W odróżnieniu od prognozy nie potrzebuje internetu.
#[derive(Serialize)]
struct Kept {
    place: Option<String>,
    region: String,
    /// Miejsce podaje usługa lokalizacji Windows.
    auto: bool,
    show_place: bool,
    options: weather::Options,
}

async fn place_kept(app: AppHandle) -> Kept {
    app.state::<Store>().peek(|config| {
        let place = config.place.as_ref();
        Kept {
            place: place.map(|place| place.name.clone()),
            region: place.map(|place| place.region.clone()).unwrap_or_default(),
            auto: place.is_some_and(|place| place.auto),
            show_place: config.show_place,
            options: config.weather_look.clone(),
        }
    })
}

fn store_place(app: &AppHandle, place: Place) -> Reply<()> {
    app.state::<Store>().update(|c| c.place = Some(place))?;
    app.emit("place", ()).map_err(|e| e.to_string())
}

/// Coś już stoi i odpowiada, więc ta wersja działa.
fn proven(app: &AppHandle) {
    // Autostart dopiero teraz: gdyby ta wersja nie wstała, wróci poprzednia, a ona zna tylko dawny wpis. Kopie do prób go nie ruszają.
    if update::alive() && !cfg!(debug_assertions) {
        let app = app.clone();
        std::thread::spawn(move || autostart::settle(&app));
    }
}

/// Funkcje systemowe otwieramy ich własnymi skrótami klawiszowymi.
fn system(action: String) {
    let with_win = |key: char| win::press(&[VK_LWIN, VIRTUAL_KEY(key as u16)]);
    match action.as_str() {
        "quick" => with_win('A'),
        "notifications" => with_win('N'),
        "desktop" => with_win('D'),
        "tasks" => win::press(&[VK_CONTROL, VK_SHIFT, VK_ESCAPE]),
        _ => {}
    }
}

/// Kliknięcie ikony otwartej aplikacji: przełącz, zminimalizuj albo daj wybrać okno.
async fn click_app(pane: Pane, target: String, area: preview::Area) {
    let app = pane.app();
    let Some(group) = app.state::<Taskbar>().group(&target) else { return };
    if group.active && group.windows.len() > 1 {
        return preview::show(&pane, target, area);
    }
    preview::hide(app);
    if let [only] = group.windows.as_slice() {
        let hwnd = HWND(only.id as _);
        if group.active {
            taskbar::minimize(hwnd);
        } else {
            win::activate(hwnd);
        }
    } else {
        // Od razu ostatnio używane okno; podgląd pojawia się dopiero przy kolejnym kliknięciu.
        win::activate(taskbar::front_most(&group));
    }
}

async fn app_menu(pane: Pane, target: Option<String>, item: Option<String>) -> Reply<()> {
    let app = pane.app();
    let group = target.and_then(|target| app.state::<Taskbar>().group(&target));
    let Some(group) = group else {
        return if dock::is_shelf(pane.label()) { show_menu(pane, item).await } else { Ok(()) };
    };
    let target = &group.target;
    let pinned = item.map_or_else(|| pins::standing_for(app, target), |id| app.state::<Store>().get().items.into_iter().find(|i| i.target == id));
    let build = || {
        let open = if target == music::TARGET || own::named(target).is_some() { words::pick("Pokaż okno", "Show window") } else { words::pick("Nowe okno", "New window") };
        let mut menu = MenuBuilder::new(app).text(format!("open:{target}"), open);
        match &pinned {
            Some(item) if dock::is_shelf(pane.label()) => {
                menu = menu.text(format!("remove:{}", item.target), words::pick("Usuń z półki", "Remove from shelf")).text(format!("gap:{}", item.target), gap_after());
            }
            Some(_) => {}
            None => menu = menu.text(format!("pin:{target}"), words::pick("Dodaj do półki", "Add to shelf")),
        }
        let close = match group.windows.len() {
            1 => words::pick("Zamknij okno", "Close window").to_string(),
            n => words::say!("Zamknij wszystkie okna ({n})", "Close all windows ({n})"),
        };
        menu.separator().text(format!("close:{target}"), close).build()
    };
    menu::show(&pane, build()).map_err(|e| e.to_string())
}

async fn show_menu(pane: Pane, target: Option<String>) -> Reply<()> {
    let menu = main_menu(pane.app(), target, dock::is_shelf(pane.label()));
    menu::show(&pane, menu).map_err(|e| e.to_string())
}

/// Pojedynczy & w menu Windows oznacza podkreślenie następnej litery.
fn escape(text: &str) -> String {
    text.replace('&', "&&")
}

// Wybór języka w chwili otwarcia menu, nie w stałej.
fn gap_after() -> &'static str {
    words::pick("Dodaj separator za tą ikoną", "Add a separator after this icon")
}

/// `shelf`: menu otwarto na półce, a nie na pasku.
fn main_menu(app: &AppHandle, target: Option<String>, shelf: bool) -> tauri::Result<Menu<Wry>> {
    let config = app.state::<Store>().get();
    let mut menu = MenuBuilder::new(app);
    let item = config.items.iter().find(|i| Some(&i.target) == target.as_ref());
    if let Some(item) = item {
        let gap = pins::is_gap(&item.target);
        let label = if gap { words::pick("Usuń separator", "Remove separator").into() } else { words::say!("Usuń „{}” z półki", "Remove “{}” from shelf", escape(&item.name)) };
        let remove = MenuItemBuilder::with_id(format!("remove:{}", item.target), label);
        menu = menu.item(&remove.build(app)?);
        if !gap {
            menu = menu.text(format!("gap:{}", item.target), gap_after());
        }
        menu = menu.separator();
    }
    menu = menu.text("center", words::pick("Centrum Dockyard…", "Dockyard Center…")).separator();
    if config.parts.shelf {
        menu = menu.text("add", words::pick("Dodaj aplikację do półki…", "Add app to shelf…"));
    }
    if shelf && item.is_none() {
        menu = menu.text("gap:", words::pick("Dodaj separator", "Add separator"));
    }
    let bar = CheckMenuItemBuilder::with_id("bar", words::pick("Własny pasek zamiast windowsowego", "Own bar instead of the Windows one")).checked(config.replace_taskbar).build(app)?;
    menu.text("open:taskmgr.exe", words::pick("Menedżer zadań", "Task Manager"))
        .separator()
        .item(&bar)
        .separator()
        .text("quit", words::pick("Zamknij i przywróć pasek Windows", "Close and restore the Windows bar"))
        .build()
}

/// Zamyka program; pasek Windows wraca razem z nim.
fn quit(app: AppHandle) -> Reply<()> {
    files::finished()?;
    install::idle(&app)?;
    app.exit(0);
    Ok(())
}

fn on_menu(app: &AppHandle, event: MenuEvent) {
    let result = match event.id().as_ref() {
        "center" => {
            center_window::open_soon(app);
            Ok(())
        }
        "add" => {
            open_soon(app, Popup::Picker);
            Ok(())
        }
        "bar" => {
            // Osobno, bo zmiana czeka na inne wątki, a one mogą czekać na ten.
            let app = app.clone();
            std::thread::spawn(move || {
                if let Err(message) = center::set(&app, Part::Bar, !center::is_on(&app, Part::Bar)) {
                    report(&app, message);
                }
            });
            Ok(())
        }
        "trash-hide" => {
            trash::hide(app);
            Ok(())
        }
        "quit" => quit(app.clone()),
        id => match id.split_once(':') {
            Some((action, target)) => on_app_menu(app, action, target),
            None => Ok(()),
        },
    };
    if let Err(message) = result {
        report(app, message);
    }
}

/// Pozycje menu dotyczące konkretnej aplikacji lub okna, zapisane jako `akcja:cel`.
fn on_app_menu(app: &AppHandle, action: &str, target: &str) -> Reply<()> {
    let store = app.state::<Store>();
    let group = app.state::<Taskbar>().group(target);
    match (action, group) {
        ("remove", _) => drop_item(app, target)?,
        ("gap", _) => add_gap(app.clone(), Some(target.to_owned()))?,
        ("trash-empty", _) => trash::empty(app, target),
        ("open", _) => {
            let (app, target) = (app.clone(), target.to_owned());
            tauri::async_runtime::spawn(async move {
                if let Err(message) = launch_on(&app, target, None).await {
                    report(&app, message);
                }
            });
        }
        ("toggle", _) => {
            let item = serde_json::from_str(target).map_err(|e| e.to_string())?;
            toggle_app(app.clone(), item)?;
        }
        ("reveal", _) => {
            let (app, path) = (app.clone(), target.to_owned());
            // Okno powstaje poza wątkiem okien, bo inaczej czekałoby samo na siebie.
            std::thread::spawn(move || {
                when_free(&app);
                if let Err(message) = files::reveal(&app, &path) {
                    report(&app, message);
                }
            });
        }
        ("pin", Some(group)) => {
            let item = Item { name: group.name, target: group.target };
            publish(app, store.update(|c| c.items.push(item))?);
        }
        ("close", Some(group)) => {
            group.windows.iter().for_each(|w| taskbar::close(HWND(w.id as _)));
        }
        _ => {}
    }
    Ok(())
}

/// Alt+F4 w okienku tylko je chowa, bo przyda się przy następnym otwarciu.
fn on_window_event(window: &Window, event: &WindowEvent) {
    if own::labeled(window.label()).is_some() {
        return; // zwykłe okno: zamknięte naprawdę znika
    }
    if let WindowEvent::CloseRequested { api, .. } = event {
        api.prevent_close();
        close(window.app_handle(), window.label());
    }
}

/// Zniknięcie ostatniego okna nie kończy programu: gdy pasek i półka są wyłączone, żadnego może nie być.
fn outlive(event: &RunEvent) {
    if let RunEvent::ExitRequested { code: None, api, .. } = event {
        api.prevent_exit();
    }
}

fn main() {
    // Stara wersja sprawdza tak nowy plik i czeka na odpowiedź, więc przed wszystkim innym.
    if let Some(code) = update::introduce() {
        std::process::exit(code);
    }
    // Pośrednik dla Claude: bez okien, więc przed wszystkim innym.
    if std::env::args().nth(1).as_deref() == Some("--mcp") {
        std::process::exit(link::run_proxy());
    }
    // Usługa wentylatorów i jej instalacja, też bez okien.
    if let Some(code) = ::fans::helper(std::env::args().nth(1).as_deref()) {
        std::process::exit(code);
    }
    if native::run_as_guard() {
        return;
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| started_again(app, &args)))
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec![AUTOSTART])))
        .on_menu_event(on_menu)
        .on_window_event(on_window_event)
        .setup(|app| {
            words::set(words::Language::System); // ustawienia z pierwszego uruchomienia mają w sobie słowa, na przykład zwrot wywołujący asystenta
            app.manage(Store::open(app.path().app_config_dir()?));
            language::start(app.handle());
            app.manage(Dock::default());
            app.manage(Icons::default());
            app.manage(Pins::default());
            app.manage(Taskbar::default());
            app.manage(pill::Pills::default());
            app.manage(Tray::default());
            app.manage(load::Meter::default());
            app.manage(Cache::default());
            app.manage(install::Install::default());
            app.manage(Located::default());
            app.manage(PopupTurn::default());
            github_window::start(app.handle());
            center_window::start(app.handle());
            app.manage(files::Files::default());
            files::start(app.handle());
            app.manage(trash::Trash::default());
            own::put_on_shelf(app.handle());
            faces::start(app.handle())?;
            let serve_bars = bars::start(app.handle());
            popups::start(app.handle());
            dock::start(app.handle())?;
            drop::start(app.handle().clone());
            trash::settle(app.handle());
            preview::start(app.handle().clone());
            tip::start(app.handle().clone());
            tray::start(app.handle().clone());
            quick::start(app.handle());
            music::start(app.handle());
            github::start(app.handle());
            accounts::start(app.handle());
            limits::start(app.handle());
            openbot::start(app.handle());
            notices::start(app.handle());
            calendars::start(app.handle());
            fans::start(app.handle());
            update::start(app.handle());
            voice::start(app.handle())?;
            agent::start(app.handle());
            keys::settle(app.handle());
            serve_bars();
            taskbar::start(app.handle().clone()); // pasek od razu pyta wszystkich powyżej o dane
            prepare_popups(app.handle().clone());
            // Bez paska i półki nic by nie pokazało, że program ruszył.
            let seen = [Part::Bar, Part::Shelf].into_iter().any(|part| center::is_on(app.handle(), part));
            if !seen {
                started_again(app.handle(), &std::env::args().collect::<Vec<_>>());
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("nie udało się uruchomić Dockyard")
        .run(|app, event| {
            outlive(&event);
            if let RunEvent::Exit = event {
                update::leave(app);
                own::ALL.iter().for_each(|own| own.remember(app));
                if let Some(voice) = app.try_state::<voice::Voice>() {
                    voice.quit();
                }
                native::release();
            }
        });
}
