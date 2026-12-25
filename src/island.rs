//! Wyspa: asystent u góry ekranu, gdy okno rozmowy jest schowane. Mówi, co robi, i słucha.
//! Rysuje ją i sama o sobie decyduje strona; tutaj jest tylko okno przycięte do jej kształtu.
//! Obok poświata spływająca od górnej krawędzi i krąg, który pokazuje miejsce klikane przez asystenta.

use crate::{overlay, win, Popup};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use windows::Win32::Foundation::{HWND, POINT, RECT};

const ISLAND: &str = "island";
const TOUCH: &str = "touch";
const AURA: &str = "aura";
/// Największa wyspa, jaką może pokazać strona.
const SIZE: (f64, f64) = (340.0, 350.0);
/// Poświata zajmuje tyle szerokości ekranu, ale nie więcej niż tyle pikseli.
const GLOW: (f64, f64, f64) = (0.7, 1500.0, 240.0);
/// Spóźnione „już zgasłam” nie może schować poświaty zapalonej od nowa.
static GLOWING: AtomicBool = AtomicBool::new(false);

/// Bok kwadratowego okna z kręgiem, taki sam jak w ui/touch.html.
const RING: f64 = 72.0;

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let aura = overlay(app, AURA, "Poświata asystenta", true)?;
    // Poświata trzyma też mikrofon i głośnik rozmowy na żywo.
    crate::live::guard_microphone(&aura)?;
    overlay(app, ISLAND, "Wyspa asystenta", false)?;
    // Krąg przepuszcza kliknięcia, bo pojawia się dokładnie tam, gdzie asystent zaraz kliknie.
    overlay(app, TOUCH, "Miejsce kliknięcia", true).map(drop)
}

/// Strona podaje rozmiar wyspy przed każdą zmianą kształtu; zero ją chowa.
/// Okno ma stały rozmiar i tylko zmienia obrys, dzięki czemu nic przy tym nie miga.
#[tauri::command]
pub fn island_shape(window: WebviewWindow, width: f64, height: f64) {
    let (Ok(hwnd), Some(screen)) = (window.hwnd(), win::primary_screen()) else { return };
    let hwnd = HWND(hwnd.0);
    if width <= 0.0 || height <= 0.0 {
        return win::set_visible(hwnd, false);
    }
    let px = |v: f64| (v * screen.scale).round() as i32;
    let whole = |size: (f64, f64)| (px(size.0 + 2.0 * Popup::ROOM.0), px(size.1 + 2.0 * Popup::ROOM.1));
    let ((full_width, full_height), (width, height)) = (whole(SIZE), whole((width, height)));
    let (left, top) = ((screen.work.left + screen.work.right - full_width) / 2, screen.work.top);
    win::place(hwnd, &RECT { left, top, right: left + full_width, bottom: top + full_height });
    let side = (full_width - width) / 2;
    win::clip(hwnd, &RECT { left: side, top: 0, right: side + width, bottom: height });
    win::raise(hwnd);
}

/// Zapala poświatę w podanym nastroju; bez nastroju każe jej zgasnąć.
#[tauri::command]
pub fn aura(app: AppHandle, mood: Option<String>) {
    GLOWING.store(mood.is_some(), SeqCst);
    if let (Some(aura), Some(screen), true) = (overlay_of(&app, AURA), win::primary_screen(), mood.is_some()) {
        let area = screen.work;
        let width = (((area.right - area.left) as f64 * GLOW.0).min(GLOW.1 * screen.scale)) as i32;
        let (left, height) = ((area.left + area.right - width) / 2, (GLOW.2 * screen.scale) as i32);
        win::place(aura, &RECT { left, top: area.top, right: left + width, bottom: area.top + height });
        win::raise(aura);
        // Wyspa zostaje nad swoją poświatą.
        if let Some(island) = overlay_of(&app, ISLAND).filter(|island| win::is_visible(*island)) {
            win::raise(island);
        }
    }
    let _ = app.emit_to(AURA, "aura", mood);
}

#[tauri::command]
pub fn aura_over(app: AppHandle) {
    if let Some(aura) = overlay_of(&app, AURA).filter(|_| !GLOWING.load(SeqCst)) {
        win::set_visible(aura, false);
    }
}

fn overlay_of(app: &AppHandle, label: &str) -> Option<HWND> {
    Some(HWND(app.get_webview_window(label)?.hwnd().ok()?.0))
}

/// Pokazuje krąg na środku prostokąta. Nie czeka na okno, żeby nie opóźnić kliknięcia.
pub fn touch(app: &AppHandle, [left, top, right, bottom]: [i32; 4]) {
    let Some(window) = app.get_webview_window(TOUCH) else { return };
    let center = POINT { x: (left + right) / 2, y: (top + bottom) / 2 };
    let (Ok(hwnd), Some(screen)) = (window.hwnd(), win::screen_at(center)) else { return };
    win::show_at(HWND(hwnd.0), (center.x, center.y), (RING * screen.scale) as i32);
    let _ = app.emit_to(TOUCH, "touch", ());
}

#[tauri::command]
pub fn touch_over(window: WebviewWindow) {
    if let Ok(hwnd) = window.hwnd() {
        win::set_visible(HWND(hwnd.0), false);
    }
}
