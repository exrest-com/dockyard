//! Duże okno GitHuba: ta sama strona co w okienku nad paskiem, ale w zwykłym oknie. Można je
//! powiększyć, zostawić otwarte obok pracy i znaleźć na pasku.

use crate::{own::{self, Button, Own}, report, Reply};
use serde_json::Value;
use std::sync::Mutex;
use tauri::{async_runtime::spawn_blocking, AppHandle, Emitter, Manager, State, WebviewWindow};

pub static WINDOW: Own = Own::new(
    "github-window",
    "github.html",
    "dockyard:github",
    ("GitHub", "GitHub"),
    include_bytes!("../icons/github.png"),
    (1280.0, 860.0),
    (760.0, 480.0),
    |config| &mut config.github_frame,
);

/// Gdzie człowiek był w okienku. Zna to tylko strona, więc przekazujemy bez zaglądania.
#[derive(Default)]
pub struct Place(Mutex<Option<Value>>);

/// Otwiera okno albo wyciąga na wierzch to, które już jest. Bez miejsca zostaje tam, gdzie było.
pub fn open(app: &AppHandle, place: Option<Value>) -> Reply<()> {
    let before = |exists| {
        if place.is_some() {
            *app.state::<Place>().0.lock().unwrap() = place;
            if exists {
                let _ = app.emit_to(WINDOW.label, "github-place", ());
            }
        }
    };
    WINDOW.open(app, before, |window| window, |_| ())
}

/// Przycisk w okienku: to samo miejsce w dużym oknie.
#[tauri::command]
pub async fn github_window(app: AppHandle, place: Value) -> Reply<()> {
    let own = app.clone();
    let opened = spawn_blocking(move || open(&own, Some(place))).await.map_err(|e| e.to_string())?;
    opened.inspect_err(|message| report(&app, message.clone())) // okienko już się schowało
}

#[tauri::command]
pub fn github_button(window: WebviewWindow, button: Button) -> Reply<()> {
    own::press(&window, button)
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
