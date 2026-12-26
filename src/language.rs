//! Zmiana języka w działającym programie. Napisy strony są w niej od początku, więc każda wczytuje się od nowa.

use crate::{config::Store, files, island, music, own, pins, Reply};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use words::Language;

/// Rusza przed stroną. Po zmianie języka okno zostaje, a jego skrypt ma w sobie poprzedni, więc nowy leży w pamięci okna.
pub fn script() -> String {
    format!("try {{ window.LANGUAGE = sessionStorage.getItem('language') ?? '{0}' }} catch {{ window.LANGUAGE = '{0}' }}", words::code())
}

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

#[tauri::command]
pub async fn language_state(app: AppHandle) -> View {
    View { chosen: app.state::<Store>().peek(|config| config.language), now: words::code() }
}

#[tauri::command]
pub async fn language_set(app: AppHandle, language: Language) -> Reply<()> {
    files::finished()?; // wynik kopiowania i przycisk „Cofnij” czekają na stronie, która zaraz wczyta się od nowa
    app.state::<Store>().update(|config| config.language = language)?;
    let before = words::code();
    words::set(language);
    if words::code() == before {
        return Ok(());
    }
    let again = format!("sessionStorage.setItem('language', '{}'); location.reload()", words::code());
    for (label, window) in app.webview_windows() {
        // Odtwarzacz to cudza strona, a poświata trzyma mikrofon rozmowy i nie ma napisów.
        if label == music::PLAYER || label == island::AURA {
            continue;
        }
        if let Some(own) = own::labeled(&label) {
            let _ = window.set_title(own.name());
        }
        if let Err(e) = window.eval(&again) {
            eprintln!("język okna {label}: {e}");
        }
    }
    let _ = app.emit("items", pins::list(&app)); // nazwy naszych okien na półce
    Ok(())
}
