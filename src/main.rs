#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod aeri;
mod agent;
mod browsers;
mod config;
mod control;
mod dock;
mod drop;
mod github;
mod glass;
mod island;
mod live;
mod music;
mod load;
mod native;
mod power;
mod preview;
mod quick;
mod search;
mod shell;
mod taskbar;
mod tray;
mod usage;
mod user;
mod voice;
mod weather;
mod win;

use agent::Agent;
use config::{Config, Item, Store};
use dock::Dock;
use glass::Backdrop;
use search::Found;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    sync::{atomic::Ordering::Relaxed, Arc, Mutex},
    time::Duration,
};
use tauri::{
    async_runtime::spawn_blocking,
    menu::{CheckMenuItemBuilder, Menu, MenuBuilder, MenuEvent, MenuItemBuilder},
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, RunEvent,
    WebviewUrl, WebviewWindow, WebviewWindowBuilder, Window, WindowEvent, Wry,
};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use taskbar::{Group, Status, Taskbar};
use tray::{Tray, TrayView};
use weather::{Cache, Located, Place};
use win::Screen;
use windows::Win32::{
    Foundation::HWND,
    UI::{
        Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_CONTROL, VK_ESCAPE, VK_LWIN, VK_SHIFT},
        WindowsAndMessaging::GetForegroundWindow,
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
}

impl Popup {
    /// Przezroczysty zapas wokół okienka na cień i zaokrąglone rogi, taki sam jak w popup.css.
    const ROOM: (f64, f64) = (8.0, 10.0);

    /// Etykieta okna, tytuł i rozmiar tego, co widać.
    fn shape(self) -> (&'static str, &'static str, (f64, f64)) {
        match self {
            Popup::Picker => ("picker", "Dodaj aplikację", (380.0, 480.0)),
            Popup::Start => ("start", "Start", (780.0, 660.0)),
            Popup::Search => ("search", "Szukaj", (660.0, 620.0)),
            Popup::Weather => ("weather", "Pogoda", (360.0, 441.0)),
            Popup::Calendar => ("calendar", "Kalendarz", (340.0, 384.0)),
            // Najwyższe, na ile pozwalamy; do treści przycina je `quick::quick_fit`.
            Popup::Quick => ("quick", "Szybkie ustawienia", (360.0, 760.0)),
            // Tak samo: karta zajmuje tyle, ile trzeba.
            Popup::Music => ("music", "Muzyka", (320.0, 640.0)),
            Popup::Tray => ("tray", "Ukryte ikony", (384.0, 440.0)),
            Popup::Github => ("github", "GitHub", (820.0, 640.0)),
        }
    }

    fn window(self, app: &AppHandle) -> tauri::Result<WebviewWindow> {
        let (label, title, _) = self.shape();
        if let Some(window) = app.get_webview_window(label) {
            return Ok(window);
        }
        WebviewWindowBuilder::new(app, label, WebviewUrl::App(format!("{label}.html").into()))
            .title(title)
            .decorations(false)
            .resizable(false)
            .skip_taskbar(true)
            .always_on_top(true)
            .transparent(true)
            .shadow(false)
            .visible(false)
            .build()
    }
}

/// Ukryte, przezroczyste okno zawsze na wierzchu, które nigdy nie zabiera fokusu.
pub fn overlay(app: &AppHandle, label: &str, title: &str, click_through: bool) -> tauri::Result<WebviewWindow> {
    let window = WebviewWindowBuilder::new(app, label, WebviewUrl::App(format!("{label}.html").into()))
        .title(title)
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
    win::make_overlay(HWND(window.hwnd()?.0), click_through);
    Ok(window)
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

/// Ustawia okno nad linią `floor`. Rozmiar dotyczy tego, co widać, bez przezroczystego zapasu.
pub fn place_popup(
    window: &WebviewWindow,
    screen: &Screen,
    size: (f64, f64),
    side: Side,
    floor: i32,
) -> tauri::Result<()> {
    let work = screen.work;
    let px = |v: f64| (v * screen.scale).round() as i32;
    let (room, gap) = (px(Popup::ROOM.0), px(Popup::ROOM.1));
    let width = px(size.0).min(work.right - work.left - 2 * room) + 2 * room;
    let height = px(size.1).min(floor - work.top - 2 * gap) + 2 * gap;
    let left = match side {
        Side::Left => work.left,
        Side::Center => (work.left + work.right - width) / 2,
        Side::Right => work.right - width,
        Side::Over(center) => (center - width / 2).min(work.right - width).max(work.left),
    };
    // Pozycja przed rozmiarem: na monitorze o innej skali Windows sam zmieniłby rozmiar.
    window.set_position(PhysicalPosition::new(left, floor - height))?;
    window.set_size(PhysicalSize::new(width, height))
}

/// Tylko jedno okienko naraz może się właśnie otwierać lub zamykać.
#[derive(Default)]
struct PopupTurn(Mutex<()>);

/// Ikony już odczytane w tej sesji: `target` → data URI.
#[derive(Default)]
struct Icons(Mutex<HashMap<String, String>>);

fn publish(app: &AppHandle, config: Config) {
    let _ = app.emit("items", config.items);
}

fn report(app: &AppHandle, message: String) {
    let _ = app.emit_to("bar", "problem", message);
}

#[tauri::command]
fn items(app: AppHandle) -> Vec<Item> {
    app.state::<Store>().get().items
}

#[tauri::command]
fn set_layout(app: AppHandle, width: f64, height: f64) {
    *app.state::<Dock>().size.lock().unwrap() = Some((width, height));
}

#[tauri::command]
async fn icon(app: AppHandle, target: String) -> Reply<String> {
    if let Some(hit) = app.state::<Icons>().0.lock().unwrap().get(&target) {
        return Ok(hit.clone());
    }
    let key = target.clone();
    let kept = app.state::<Store>().icon_file(&target);
    let png = spawn_blocking(move || match kept.as_ref().and_then(|file| fs::read(file).ok()) {
        Some(png) => Ok(png),
        None if target == music::TARGET => Ok(music::icon()),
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

#[tauri::command]
async fn launch(app: AppHandle, target: String) -> Reply<()> {
    if target == music::TARGET {
        return spawn_blocking(move || music::open_chosen(&app)).await.map_err(|e| e.to_string())?;
    }
    spawn_blocking(move || shell::launch(&target))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.message())
}

/// Aplikacja z menu Start i to, jak długo jej ostatnio używano.
#[derive(Serialize)]
struct App {
    #[serde(flatten)]
    item: Item,
    used: u32,
}

#[tauri::command]
async fn list_apps() -> Reply<Vec<App>> {
    let list = || {
        let used = usage::seconds_by_app();
        let known = |item: &Item| {
            let id = item.target.rsplit_once(shell::APPS_FOLDER).map_or("", |(_, id)| id);
            used.get(&id.trim_start_matches('\\').to_lowercase()).copied().unwrap_or(0)
        };
        let apps = shell::list_apps()?.into_iter();
        Ok(apps.map(|item| App { used: known(&item), item }).collect())
    };
    spawn_blocking(list).await.map_err(|e| e.to_string())?.map_err(|e: windows::core::Error| e.message())
}

#[tauri::command]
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

/// Pliki upuszczone na półkę lub pasek. Zwraca te, które już tam były, żeby UI mogło je wskazać.
#[tauri::command]
async fn add_paths(
    app: AppHandle,
    paths: Vec<PathBuf>,
    index: Option<usize>,
) -> Reply<Vec<String>> {
    app.state::<Dock>().show_for(Duration::from_millis(1800));
    let store = app.state::<Store>();
    let mut present = Vec::new();
    for (offset, path) in paths.iter().enumerate() {
        let added = store.add_path(path, index.map(|i| i + offset))?;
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

#[tauri::command]
fn reorder(app: AppHandle, targets: Vec<String>) -> Reply<()> {
    let place = |i: &Item| targets.iter().position(|t| *t == i.target).unwrap_or(usize::MAX);
    let config = app.state::<Store>().update(|c| c.items.sort_by_key(place))?;
    publish(&app, config);
    Ok(())
}

// Komendy tworzące okna muszą być async: synchroniczne blokują wątek główny na Windows.
/// Okienko pojawia się na tym monitorze, na którym kliknięto.
#[tauri::command]
async fn open_popup(window: WebviewWindow, name: Popup, area: Option<preview::Area>) -> Reply<()> {
    let screen = window.hwnd().ok().and_then(|h| win::screen_of(HWND(h.0)));
    let center = || {
        let corner = window.outer_position().ok()?;
        let area = area?.at((corner.x, corner.y), screen.as_ref()?.scale);
        Some((area.left + area.right) / 2)
    };
    let center = center();
    show_popup(window.app_handle(), name, screen, center).map_err(|e| e.to_string())
}

/// Jak daleko od lewej krawędzi monitora stoi okienko, w pikselach CSS; pod to dopasowuje swoją tapetę.
#[tauri::command]
fn popup_left(window: WebviewWindow) -> f64 {
    let screen = window.hwnd().ok().and_then(|h| win::screen_of(HWND(h.0)));
    let (Some(screen), Ok(corner)) = (screen, window.outer_position()) else { return 0.0 };
    f64::from(corner.x - screen.monitor.left) / screen.scale
}

#[tauri::command]
async fn close_popup(window: WebviewWindow) {
    close(window.app_handle(), window.label());
}

/// Chowa okienko albo rozmowę z asystentem, zależnie od tego, które okno o to prosi.
fn close(app: &AppHandle, label: &str) {
    match label {
        agent::LABEL => app.state::<Arc<Agent>>().hide(),
        music::PLAYER => music::close(app),
        _ => hide_popup(app),
    }
}

/// Które okienko jest otwarte. Pyta o to strona, która wczytała się już po otwarciu.
#[tauri::command]
fn current_popup(window: WebviewWindow) -> Option<String> {
    let app = window.app_handle();
    if window.label() == agent::LABEL {
        return app.state::<Arc<Agent>>().is_shown().then(|| agent::LABEL.into());
    }
    let popup = *app.state::<Dock>().popup.lock().unwrap();
    popup.map(|popup| popup.shape().0.into())
}

/// Okienka powstają zaraz po starcie i czekają ukryte. Tworzone dopiero po kliknięciu otwierały się
/// z opóźnieniem, a drugie, niecierpliwe kliknięcie je zamykało.
fn prepare_popups(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1500));
        for popup in [Popup::Start, Popup::Search, Popup::Weather, Popup::Calendar, Popup::Quick, Popup::Music, Popup::Tray, Popup::Github, Popup::Picker] {
            let _turn = app.state::<PopupTurn>();
            let _turn = _turn.0.lock().unwrap();
            if let Err(e) = popup.window(&app) {
                eprintln!("okienko: {e}");
            }
        }
        if let Err(e) = app.state::<Arc<Agent>>().window() {
            eprintln!("asystent: {e}");
        }
        if let Err(e) = island::create(&app) {
            eprintln!("wyspa: {e}");
        }
    });
}

pub fn hide_popup(app: &AppHandle) {
    let dock = app.state::<Dock>();
    let Some(popup) = dock.popup.lock().unwrap().take() else { return };
    let (label, app) = (popup.shape().0, app.clone());
    let _ = app.emit_to(label, "close", ());
    std::thread::spawn(move || {
        std::thread::sleep(FADE);
        let dock = app.state::<Dock>();
        // Pod blokadą, żeby nie schować okienka, które właśnie ktoś otworzył ponownie.
        let open = dock.popup.lock().unwrap();
        if *open != Some(popup) {
            if let Some(window) = app.get_webview_window(label) {
                let _ = window.hide();
            }
        }
    });
}

/// Otwiera okienko nad paskiem; gdy jest już otwarte, zamyka je. `over` to środek klikniętego przycisku.
fn show_popup(app: &AppHandle, popup: Popup, screen: Option<Screen>, over: Option<i32>) -> tauri::Result<()> {
    let turn = app.state::<PopupTurn>();
    let _turn = turn.0.lock().unwrap();
    let dock = app.state::<Dock>();
    let before = *dock.popup.lock().unwrap();
    hide_popup(app);
    preview::hide(app);
    if before == Some(popup) {
        return Ok(());
    }

    let window = popup.window(app)?;
    let (bar, primary) = dock::bar_rect(app).ok_or(tauri::Error::WindowNotFound)?;
    let screen = screen.filter(|_| popup != Popup::Picker).unwrap_or(primary);
    let (label, title, size) = popup.shape();
    let floor = if popup == Popup::Picker { bar.top } else { screen.work.bottom };
    let side = match popup {
        Popup::Music | Popup::Github => over.map_or(Side::Left, Side::Over),
        Popup::Tray => over.map_or(Side::Right, Side::Over),
        Popup::Weather => Side::Left,
        Popup::Calendar | Popup::Quick => Side::Right,
        _ => Side::Center,
    };
    place_popup(&window, &screen, size, side, floor)?;
    window.set_title(title)?;
    *dock.popup.lock().unwrap() = Some(popup);
    app.emit_to(label, "open", popup)?;
    window.show()?;
    win::activate(HWND(window.hwnd()?.0));
    window.set_focus()
}

/// Wybór w Starcie: okienko znika od razu, nie czekając na uruchomienie programu.
#[tauri::command]
async fn open_from_popup(window: WebviewWindow, target: String) {
    let app = window.app_handle().clone();
    hide_popup(&app);
    if let Err(message) = launch(app.clone(), target).await {
        report(&app, message);
    }
}

#[tauri::command]
async fn find_files(query: String) -> Reply<Vec<Found>> {
    spawn_blocking(move || search::files(&query)).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn recent_files() -> Reply<Vec<Found>> {
    spawn_blocking(search::recent).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn power(window: WebviewWindow, action: power::Action) -> Reply<()> {
    hide_popup(window.app_handle());
    let done = power::run(action);
    done.inspect_err(|message| report(window.app_handle(), message.clone()))
}

/// Menu pozycji w Starcie i w wynikach wyszukiwania.
#[tauri::command]
async fn entry_menu(window: WebviewWindow, item: Item) -> Reply<()> {
    let app = window.app_handle();
    let pinned = app.state::<Store>().get().items.iter().any(|i| i.target == item.target);
    let build = || {
        let toggle = serde_json::to_string(&item)?;
        let mut menu = MenuBuilder::new(app).text(format!("open:{}", item.target), "Otwórz").text(
            format!("toggle:{toggle}"),
            if pinned { "Usuń z półki" } else { "Dodaj do półki" },
        );
        if PathBuf::from(&item.target).is_absolute() {
            menu = menu.text(format!("reveal:{}", item.target), "Pokaż w folderze");
        }
        menu.build()
    };
    popup(&window, build()).map_err(|e| e.to_string())
}

#[tauri::command]
async fn backdrop(window: WebviewWindow) -> Reply<Backdrop> {
    let hwnd = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
    spawn_blocking(move || glass::read(HWND(hwnd as _))).await.map_err(|e| e.to_string())
}

#[derive(Serialize)]
struct Weather {
    place: Option<Place>,
    show_place: bool,
    data: Option<serde_json::Value>,
}

/// Prognoza dla zapisanej miejscowości; bez niej puste dane.
#[tauri::command]
async fn weather(app: AppHandle) -> Reply<Weather> {
    let Config { place, show_place, .. } = app.state::<Store>().get();
    let Some(place) = place else {
        return Ok(Weather { place: None, show_place, data: None });
    };
    spawn_blocking(move || {
        // Bez nowego położenia zostaje ostatnie znane: lepsza taka pogoda niż żadna.
        let place = match place.auto {
            true => weather::locate(&app.state::<Located>()).unwrap_or_else(|_| weather::here(place.latitude, place.longitude)),
            false => place,
        };
        let data = weather::forecast(&app.state::<Cache>(), &place)?;
        Ok(Weather { place: Some(place), show_place, data: Some(data) })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Położenie komputera. Zapisuje je dopiero `set_place`, bo człowiek mógł tymczasem wybrać co innego.
#[tauri::command]
async fn my_location(app: AppHandle) -> Reply<Place> {
    spawn_blocking(move || weather::ask_windows(&app.state::<Located>())).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn find_place(query: String) -> Reply<Vec<Place>> {
    spawn_blocking(move || weather::search(&query)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn set_place(app: AppHandle, place: Place) -> Reply<()> {
    store_place(&app, place)
}

/// Czy pogoda podpisuje się nazwą miejscowości.
#[tauri::command]
async fn show_place(app: AppHandle, on: bool) -> Reply<()> {
    app.state::<Store>().update(|c| c.show_place = on)?;
    app.emit("place", ()).map_err(|e| e.to_string())
}

fn store_place(app: &AppHandle, place: Place) -> Reply<()> {
    app.state::<Store>().update(|c| c.place = Some(place))?;
    app.emit("place", ()).map_err(|e| e.to_string())
}

/// Dane dla świeżo wczytanego paska.
#[derive(Serialize)]
struct Snapshot {
    groups: Vec<Group>,
    status: Option<Status>,
    /// Czy ten pasek jest teraz na ekranie.
    shown: bool,
    /// Czy pokazuje zegary obciążenia.
    meters: bool,
}

/// Odpowiedź strony na pytanie „żyjesz?”.
#[tauri::command]
fn alive(window: WebviewWindow) {
    window.state::<Taskbar>().alive.lock().unwrap().insert(window.label().to_owned());
}

#[tauri::command]
fn panel_ready(window: WebviewWindow) -> Snapshot {
    let bar = window.state::<Taskbar>();
    let groups = bar.groups.lock().unwrap().clone();
    let status = bar.status.lock().unwrap().clone();
    let shown = bar.shown.lock().unwrap().contains(window.label());
    Snapshot { groups, status, shown, meters: window.state::<Store>().get().meters }
}

#[tauri::command]
fn meters_on_bar(app: AppHandle) -> bool {
    app.state::<Store>().get().meters
}

/// Funkcje systemowe otwieramy ich własnymi skrótami klawiszowymi.
#[tauri::command]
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

#[tauri::command]
fn tray_icons(app: AppHandle) -> Vec<TrayView> {
    app.state::<Tray>().view()
}

#[tauri::command]
fn tray_click(app: AppHandle, id: String, button: String) {
    tray::click(&app, &id, &button);
}

/// Kliknięcie ikony otwartej aplikacji: przełącz, zminimalizuj albo daj wybrać okno.
#[tauri::command]
async fn click_app(window: WebviewWindow, target: String, area: preview::Area) {
    let app = window.app_handle();
    let Some(group) = app.state::<Taskbar>().group(&target) else { return };
    if group.active && group.windows.len() > 1 {
        return preview::show(&window, target, area);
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

#[tauri::command]
async fn app_menu(window: WebviewWindow, target: String) -> Reply<()> {
    let app = window.app_handle();
    let Some(group) = app.state::<Taskbar>().group(&target) else { return Ok(()) };
    let pinned = app.state::<Store>().get().items.iter().any(|i| i.target == target);
    let build = || {
        let open = if target == music::TARGET { "Pokaż okno" } else { "Nowe okno" };
        let mut menu = MenuBuilder::new(app).text(format!("open:{target}"), open);
        if !pinned {
            menu = menu.text(format!("pin:{target}"), "Dodaj do półki");
        }
        let close = match group.windows.len() {
            1 => "Zamknij okno".to_string(),
            n => format!("Zamknij wszystkie okna ({n})"),
        };
        menu.separator().text(format!("close:{target}"), close).build()
    };
    popup(&window, build()).map_err(|e| e.to_string())
}

#[tauri::command]
async fn show_menu(window: WebviewWindow, target: Option<String>) -> Reply<()> {
    let menu = main_menu(window.app_handle(), target);
    popup(&window, menu).map_err(|e| e.to_string())
}

/// Pokazuje menu przy kursorze i wraca dopiero po jego zamknięciu.
fn popup(window: &WebviewWindow, menu: tauri::Result<Menu<Wry>>) -> tauri::Result<()> {
    let menu = menu?;
    preview::hide(window.app_handle());
    let dock = window.state::<Dock>();
    let from_dock = window.label() == "bar";
    let before = unsafe { GetForegroundWindow() }.0 as isize;
    dock.menu_open.store(from_dock, Relaxed);
    let result = window.popup_menu(&menu);
    dock.menu_open.store(false, Relaxed);
    // Menu musi na chwilę dostać fokus. Jeśli nic go potem nie przejęło, oddajemy go z powrotem.
    // Robimy to na wątku głównym, żeby najpierw wykonał się wybór z menu.
    let _ = window.run_on_main_thread(move || {
        if win::pid(unsafe { GetForegroundWindow() }) == std::process::id() {
            win::activate_visible(HWND(before as _));
        }
    });
    result
}

/// Pojedynczy & w menu Windows oznacza podkreślenie następnej litery.
fn escape(text: &str) -> String {
    text.replace('&', "&&")
}

fn main_menu(app: &AppHandle, target: Option<String>) -> tauri::Result<Menu<Wry>> {
    let config = app.state::<Store>().get();
    let mut menu = MenuBuilder::new(app);
    if let Some(item) = config.items.iter().find(|i| Some(&i.target) == target.as_ref()) {
        let label = format!("Usuń „{}” z półki", escape(&item.name));
        let remove = MenuItemBuilder::with_id(format!("remove:{}", item.target), label);
        menu = menu.item(&remove.build(app)?).separator();
    }
    let check = |id: &str, label: &str, on: bool| {
        CheckMenuItemBuilder::with_id(id, label).checked(on).build(app)
    };
    let replace = check("replace", "Własny pasek zamiast windowsowego", config.replace_taskbar)?;
    let always = check("always", "Nie chowaj półki pod oknami", config.always_visible)?;
    let meters = check("meters", "Obciążenie komputera na pasku", config.meters)?;
    let github = check("github", "Zmiany z GitHuba na pasku", config.github)?;
    let enabled = app.autolaunch().is_enabled().unwrap_or(false);
    let autostart = check("autostart", "Uruchamiaj razem z Windows", enabled)?;
    menu.text("add", "Dodaj aplikację do półki…")
        .text("open:taskmgr.exe", "Menedżer zadań")
        .separator()
        .items(&[&replace, &always, &meters, &github, &autostart])
        .separator()
        .text("quit", "Zamknij i przywróć pasek Windows")
        .build()
}

fn on_menu(app: &AppHandle, event: MenuEvent) {
    let store = app.state::<Store>();
    let result = match event.id().as_ref() {
        "add" => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move { show_popup(&app, Popup::Picker, None, None) });
            Ok(())
        }
        "replace" => {
            store.update(|c| c.replace_taskbar = !c.replace_taskbar).map(|_| ())
        }
        "always" => store.update(|c| c.always_visible = !c.always_visible).map(|_| ()),
        "meters" => store.update(|c| c.meters = !c.meters).and_then(|c| app.emit("meters", c.meters).map_err(|e| e.to_string())),
        "github" => github::toggle(app),
        "autostart" => {
            let auto = app.autolaunch();
            let enabled = auto.is_enabled().unwrap_or(false);
            let change = if enabled { auto.disable() } else { auto.enable() };
            change.map_err(|e| format!("Nie udało się zmienić autostartu: {e}"))
        }
        "quit" => {
            app.exit(0);
            Ok(())
        }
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
        ("open", _) => {
            let (app, target) = (app.clone(), target.to_owned());
            tauri::async_runtime::spawn(async move {
                if let Err(message) = launch(app.clone(), target).await {
                    report(&app, message);
                }
            });
        }
        ("toggle", _) => {
            let item = serde_json::from_str(target).map_err(|e| e.to_string())?;
            toggle_app(app.clone(), item)?;
        }
        ("reveal", _) => shell::reveal(target)?,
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
    if let WindowEvent::CloseRequested { api, .. } = event {
        api.prevent_close();
        close(window.app_handle(), window.label());
    }
}

fn main() {
    // Pośrednik dla Claude: bez okien, więc przed wszystkim innym.
    if std::env::args().nth(1).as_deref() == Some("--mcp") {
        std::process::exit(link::run_proxy());
    }
    if native::run_as_guard() {
        return;
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|_, _, _| {}))
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, None))
        .invoke_handler(music::fenced(tauri::generate_handler![
            items,
            set_layout,
            icon,
            launch,
            list_apps,
            user::user,
            toggle_app,
            reorder,
            add_paths,
            open_popup,
            popup_left,
            open_from_popup,
            find_files,
            recent_files,
            power,
            entry_menu,
            close_popup,
            current_popup,
            my_location,
            show_menu,
            alive,
            backdrop,
            weather,
            find_place,
            set_place,
            show_place,
            panel_ready,
            meters_on_bar,
            system,
            click_app,
            preview::hover_app,
            preview::place_preview,
            preview::pick_window,
            preview::close_window,
            app_menu,
            tray_click,
            tray_icons,
            load::load_state,
            github::github_news,
            github::github_state,
            github::github_refresh,
            github::github_seen,
            github::github_repo,
            github::github_open,
            github::github_sign_in,
            quick::quick_state,
            quick::quick_set,
            quick::quick_fit,
            island::island_shape,
            island::touch_over,
            island::aura,
            island::aura_over,
            agent::agent_state,
            agent::agent_send,
            agent::ask_assistant,
            agent::toggle_assistant,
            agent::agent_stop,
            agent::agent_reset,
            agent::agent_answer,
            agent::agent_set,
            agent::agent_accounts,
            agent::agent_use_account,
            agent::agent_add_account,
            agent::agent_cancel_login,
            agent::agent_forget_account,
            agent::agent_connections,
            agent::agent_connect,
            voice::voice_state,
            voice::voice_set,
            voice::voice_download,
            voice::voice_cancel,
            voice::voice_remove,
            voice::voice_dictate,
            voice::voice_talk,
            live::live_offer,
            live::live_ready,
            live::live_sound,
            live::live_failed,
            music::music_state,
            music::music_cover,
            music::music_press,
            music::music_play,
            music::music_open,
            music::music_quit,
            music::music_others,
            music::music_place
        ]))
        .on_menu_event(on_menu)
        .on_window_event(on_window_event)
        .setup(|app| {
            app.manage(Store::open(app.path().app_config_dir()?));
            app.manage(Dock::default());
            app.manage(Icons::default());
            app.manage(Taskbar::default());
            app.manage(Tray::default());
            app.manage(load::Meter::default());
            app.manage(Cache::default());
            app.manage(Located::default());
            app.manage(PopupTurn::default());
            let bar = WebviewWindowBuilder::new(app, "bar", WebviewUrl::App("bar.html".into()))
                .title("Półka")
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
            let shelf = dock::start(bar)?;
            drop::start(app.handle().clone(), shelf);
            taskbar::start(app.handle().clone());
            preview::start(app.handle().clone());
            tray::start(app.handle().clone());
            quick::start(app.handle());
            music::start(app.handle());
            github::start(app.handle());
            voice::start(app.handle())?;
            agent::start(app.handle());
            prepare_popups(app.handle().clone());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("nie udało się uruchomić Dockyard")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                if let Some(voice) = app.try_state::<voice::Voice>() {
                    voice.quit();
                }
                native::release();
            }
        });
}
