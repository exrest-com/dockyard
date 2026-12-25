//! Duże okno GitHuba: ta sama strona co w okienku nad paskiem, ale w zwykłym oknie. Można je
//! powiększyć, zostawić otwarte obok pracy i znaleźć na pasku. Belkę tytułu i jej przyciski rysuje strona.

use crate::{
    config::{Item, Store},
    hide_popup, page, report, shell,
    win::{self, Frame, Screen},
    Reply,
};
use serde::Deserialize;
use serde_json::Value;
use std::{
    sync::{
        atomic::{AtomicIsize, Ordering::SeqCst},
        Mutex,
    },
    thread,
};
use tauri::{
    async_runtime::spawn_blocking,
    webview::{Color, PageLoadEvent},
    AppHandle, Emitter, Manager, State, Theme, WebviewWindow, WindowEvent,
};
use windows::Win32::Foundation::HWND;

pub const LABEL: &str = "github-window";
/// Tak okno nazywa się na pasku i na półce.
pub const TARGET: &str = "dockyard:github";
const NAME: &str = "GitHub";
const ICON: &[u8] = include_bytes!("../icons/github.png");
const SIZE: (f64, f64) = (1280.0, 860.0);
const LEAST: (f64, f64) = (760.0, 480.0);

/// Okno (HWND) albo zero.
static WINDOW: AtomicIsize = AtomicIsize::new(0);
/// Drugie szybkie kliknięcie nie może otworzyć drugiego okna.
static TURN: Mutex<()> = Mutex::new(());

/// Gdzie człowiek był w okienku. Zna to tylko strona, więc przekazujemy bez zaglądania.
#[derive(Default)]
pub struct Place(Mutex<Option<Value>>);

pub fn exists() -> bool {
    WINDOW.load(SeqCst) != 0
}

pub fn is_it(hwnd: HWND) -> bool {
    !hwnd.is_invalid() && hwnd.0 as isize == WINDOW.load(SeqCst)
}

/// Jak okno przedstawia się na pasku.
pub fn item() -> Item {
    Item { name: NAME.into(), target: TARGET.into() }
}

pub fn icon() -> Vec<u8> {
    ICON.to_vec()
}

/// Otwiera okno albo wyciąga na wierzch to, które już jest. Bez miejsca zostaje tam, gdzie było.
pub fn open(app: &AppHandle, place: Option<Value>) -> Reply<()> {
    let _turn = TURN.lock().unwrap();
    let screen = win::screen_of(win::front());
    let moved = place.is_some();
    if moved {
        *app.state::<Place>().0.lock().unwrap() = place;
    }
    hide_popup(app);
    if let Some(window) = app.get_webview_window(LABEL) {
        if moved {
            let _ = app.emit_to(LABEL, "github-place", ());
        }
        win::activate(HWND(window.hwnd().map_err(|e| e.to_string())?.0));
        return Ok(());
    }
    build(app, screen).map_err(|e| format!("Nie udało się otworzyć okna GitHuba: {e}"))
}

fn build(app: &AppHandle, screen: Option<Screen>) -> tauri::Result<()> {
    // Strona rysuje się chwilę po oknie; bez tego przy powiększaniu widać by było biały brzeg.
    let light = app.get_webview_window("github").and_then(|popup| popup.theme().ok()) == Some(Theme::Light);
    let back = if light { Color(244, 244, 245, 255) } else { Color(28, 28, 30, 255) };
    let frame = app.state::<Store>().peek(|config| config.github_frame).or(screen.map(|screen| middle(&screen)));
    let mut builder = page::window(app, LABEL, "github.html")
        .title(NAME)
        .inner_size(SIZE.0, SIZE.1)
        .min_inner_size(LEAST.0, LEAST.1)
        .background_color(back)
        .decorations(false)
        .visible(false)
        .on_document_title_changed(|window, title| {
            let _ = window.set_title(&title);
        })
        .on_page_load(|window, page| {
            if page.event() == PageLoadEvent::Finished {
                let _ = show(&window).inspect_err(|e| eprintln!("okno GitHuba: {e}"));
            }
        });
    if let Some(icon) = shell::window_icon(ICON) {
        builder = builder.icon(icon)?;
    }
    let window = builder.build()?;
    let hwnd = HWND(window.hwnd()?.0);
    if let Some(frame) = frame {
        win::set_frame(hwnd, &frame);
    }
    WINDOW.store(hwnd.0 as isize, SeqCst);
    let app = app.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::CloseRequested { .. } => remember(&app),
        WindowEvent::Destroyed => WINDOW.store(0, SeqCst),
        _ => {}
    });
    Ok(())
}

/// Pierwszy raz okno staje na środku ekranu, na którym człowiek kliknął.
fn middle(screen: &Screen) -> Frame {
    let work = screen.work;
    let fit = |size: f64, room: i32| ((size * screen.scale).round() as i32).min(room * 94 / 100);
    let (width, height) = (fit(SIZE.0, work.right - work.left), fit(SIZE.1, work.bottom - work.top));
    let (left, top) = ((work.left + work.right - width) / 2, (work.top + work.bottom - height) / 2);
    Frame { left, top, right: left + width, bottom: top + height, maximized: false }
}

fn show(window: &WebviewWindow) -> tauri::Result<()> {
    if window.is_visible()? {
        return Ok(()); // strona wczytała się ponownie
    }
    if window.state::<Store>().peek(|config| config.github_frame.is_some_and(|frame| frame.maximized)) {
        window.maximize()?;
    }
    window.show()?;
    let hwnd = window.hwnd()?.0 as isize;
    thread::spawn(move || win::activate(HWND(hwnd as _)));
    Ok(())
}

/// Następnym razem okno otworzy się tam, gdzie je zamknięto.
pub fn remember(app: &AppHandle) {
    if !exists() {
        return;
    }
    let Some(frame) = win::frame(HWND(WINDOW.load(SeqCst) as _)) else { return };
    let store = app.state::<Store>();
    if store.peek(|config| config.github_frame != Some(frame)) {
        let _ = store.update(|config| config.github_frame = Some(frame)).inspect_err(|e| eprintln!("okno GitHuba: {e}"));
    }
}

/// Przycisk w okienku: to samo miejsce w dużym oknie.
#[tauri::command]
pub async fn github_window(app: AppHandle, place: Value) -> Reply<()> {
    let own = app.clone();
    let opened = spawn_blocking(move || open(&own, Some(place))).await.map_err(|e| e.to_string())?;
    opened.inspect_err(|message| report(&app, message.clone())) // okienko już się schowało
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Button {
    Minimize,
    Maximize,
    Close,
}

/// Przyciski, które w zwykłej belce ma Windows. Drugie powiększenie przywraca poprzedni rozmiar.
#[tauri::command]
pub fn github_button(window: WebviewWindow, button: Button) -> Reply<()> {
    match button {
        Button::Minimize => window.minimize(),
        Button::Maximize if window.is_maximized().unwrap_or(false) => window.unmaximize(),
        Button::Maximize => window.maximize(),
        Button::Close => window.close(),
    }
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn github_maximized(window: WebviewWindow) -> bool {
    window.is_maximized().unwrap_or(false)
}

/// Strona pyta, od czego ma zacząć.
#[tauri::command]
pub fn github_place(place: State<Place>) -> Option<Value> {
    place.0.lock().unwrap().take()
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::RECT;

    #[test]
    fn first_window_fits_in_the_middle_of_the_screen() {
        let screen = |right, bottom, scale| Screen { monitor: RECT { left: 0, top: 0, right, bottom }, work: RECT { left: 0, top: 0, right, bottom: bottom - 48 }, scale };
        let frame = middle(&screen(2560, 1440, 1.0));
        assert_eq!((frame.left, frame.top, frame.right, frame.bottom), (640, 266, 1920, 1126));
        let frame = middle(&screen(1366, 768, 1.25));
        assert_eq!((frame.right - frame.left, frame.bottom - frame.top), (1284, 676));
        assert!(frame.left > 0 && frame.top > 0);
    }

    #[test]
    fn has_an_icon() {
        assert!(shell::window_icon(ICON).is_some_and(|icon| icon.width() == 256));
    }
}
