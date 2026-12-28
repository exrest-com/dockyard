//! Okno Centrum: zwykłe, więc można je powiększyć, zostawić otwarte i znaleźć na pasku.

use crate::{own::{self, Button, Own}, page, report, spare, Reply};
use serde_json::json;
use std::{
    sync::atomic::{AtomicBool, Ordering::SeqCst},
    thread,
};
use tauri::{AppHandle, Emitter, WebviewWindow, WindowEvent};

pub const LABEL: &str = "center-window";

pub static WINDOW: Own = Own::new(
    LABEL,
    "center.html",
    "dockyard:center",
    ("Dockyard", "Dockyard"),
    include_bytes!("../icons/icon.png"),
    (1180.0, 800.0),
    (760.0, 520.0),
    |config| &mut config.center_frame,
);

/// Otwiera okno albo wyciąga na wierzch to, które już jest. Bez działu zostaje w tym, w którym było.
/// Wołane poza wątkiem okien, bo na niego czeka.
pub fn open(app: &AppHandle, section: Option<usize>) -> Reply<()> {
    let before = |exists| {
        let Some(section) = section else { return };
        spare::note(app, LABEL, json!({ "section": section })); // o to pyta każda strona, która się wczytuje
        if exists {
            let _ = app.emit_to(LABEL, "center-section", section);
        }
    };
    WINDOW.open(app, before, |window| window, rest_when_minimized)
}

/// Kursor stoi na zębatce, więc zaraz może paść kliknięcie.
pub fn prepare(app: &AppHandle) -> tauri::Result<()> {
    WINDOW.prepare(app, || (), |window| window, rest_when_minimized)
}

/// Otwiera okno z miejsca, które nie może na to czekać, np. z menu.
pub fn open_soon(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || {
        spare::when_free(&app);
        if let Err(message) = open(&app, None) {
            report(&app, message);
        }
    });
}

/// Zminimalizowanego okna nikt nie widzi, a przeglądarka sama tego nie zauważa: strona rysowałaby się i pytała o wentylatory dalej.
fn rest_when_minimized(window: &WebviewWindow) {
    let (own, resting) = (window.clone(), AtomicBool::new(false));
    window.on_window_event(move |event| {
        if let WindowEvent::Resized(_) = event {
            let minimized = own.is_minimized().unwrap_or(false);
            if resting.swap(minimized, SeqCst) != minimized {
                page::sleep(&own, minimized);
            }
        }
    });
}

#[tauri::command]
pub fn center_button(window: WebviewWindow, button: Button) -> Reply<()> {
    own::press(&window, button)
}

#[tauri::command]
pub fn center_maximized(window: WebviewWindow) -> bool {
    window.is_maximized().unwrap_or(false)
}
