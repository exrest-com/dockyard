//! Zmiana języka w działającym programie. Napisy powstają razem z widokiem, więc każdy robi się od nowa.

use crate::{center_window, config::Store, faces, files, own, pins, popups, win, Reply};
use serde::Serialize;
use crate::events::Emitter;
use tauri::{AppHandle, Manager};
use words::Language;

/// Od tego zaczyna się program, zanim powstanie pierwsze okno.
pub fn start(app: &AppHandle) {
    words::set(app.state::<Store>().peek(|config| config.language));
}

#[derive(Serialize)]
pub struct View {
    chosen: Language,
    /// Język, który wychodzi z tego wyboru: `pl` albo `en`.
    now: &'static str,
}

pub async fn language_state(app: AppHandle) -> View {
    View { chosen: app.state::<Store>().peek(|config| config.language), now: words::code() }
}

pub async fn language_set(app: AppHandle, language: Language) -> Reply<()> {
    app.state::<Store>().update(|config| config.language = language)?;
    let before = words::code();
    words::set(language);
    if words::code() == before {
        return Ok(());
    }
    own::ALL.iter().filter(|own| own.exists()).for_each(|own| win::set_title(own.hwnd(), own.name()));
    files::renew(&app); // nazywa się tak jak otwarty folder
    center_window::renew(&app);
    popups::renew(&app);
    faces::redress(&app);
    let _ = app.emit("items", pins::list(&app)); // nazwy naszych okien na półce
    Ok(())
}
