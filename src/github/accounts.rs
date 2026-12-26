//! Konta z okna GitHuba: które wybrać i logowanie do następnego. Wszystko trzyma `gh`, więc zmiana działa w całym komputerze.

use super::{forget, tell, Github};
use github::{Gh, Login, Trouble};
use serde::Serialize;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc,
    },
    thread,
};
use tauri::{async_runtime::spawn_blocking, AppHandle, Manager};

/// Trwające logowanie.
#[derive(Clone, Default)]
pub struct Signing {
    stop: Arc<AtomicBool>,
    code: Option<String>,
}

/// Jak stoi logowanie, dla strony.
#[derive(Clone, Default, Serialize)]
pub struct Step {
    on: bool,
    /// Kod do przepisania na stronie GitHuba; `None`, dopóki `gh` go nie poda.
    code: Option<String>,
    trouble: Option<Trouble>,
}

#[tauri::command]
pub async fn github_accounts() -> Result<Vec<Login>, Trouble> {
    spawn_blocking(|| Gh::find()?.logins()).await.map_err(|e| Trouble::Other(e.to_string()))?
}

#[tauri::command]
pub async fn github_switch(app: AppHandle, login: String) -> Result<(), Trouble> {
    spawn_blocking(move || {
        Gh::find()?.switch(&login)?;
        forget(&app);
        Ok(())
    })
    .await
    .map_err(|e| Trouble::Other(e.to_string()))?
}

#[tauri::command]
pub fn github_signing(app: AppHandle) -> Step {
    let state = app.state::<Github>();
    let signing = state.signing.lock().unwrap();
    signing.as_ref().map_or_else(Step::default, |signing| Step { on: true, code: signing.code.clone(), trouble: None })
}

/// Zaczyna logowanie. O kodzie i o końcu strona dowiaduje się ze zdarzenia, bo okienko można w tym czasie zamknąć.
#[tauri::command]
pub async fn github_sign_in(app: AppHandle) -> Result<(), Trouble> {
    let gh = Gh::find()?;
    let signing = Signing::default();
    {
        let state = app.state::<Github>();
        let mut now = state.signing.lock().unwrap();
        if now.is_some() {
            return Ok(());
        }
        *now = Some(signing.clone());
    }
    thread::spawn(move || {
        let state = app.state::<Github>();
        let done = gh.sign_in(&signing.stop, &mut |code| {
            if let Some(now) = state.signing.lock().unwrap().as_mut() {
                now.code = Some(code);
            }
            tell(&app, "github-signing", &github_signing(app.clone()));
        });
        *state.signing.lock().unwrap() = None;
        if done == Ok(true) {
            forget(&app);
        }
        tell(&app, "github-signing", &Step { trouble: done.err(), ..Step::default() });
    });
    Ok(())
}

#[tauri::command]
pub fn github_sign_in_stop(app: AppHandle) {
    if let Some(signing) = app.state::<Github>().signing.lock().unwrap().as_ref() {
        signing.stop.store(true, Relaxed);
    }
}
