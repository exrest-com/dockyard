//! Wybrany styl w działającym programie: rozsyła go stronom i wykonuje polecenia z centrum.

use crate::{
    agent::Agent,
    config::{Config, Store},
    shell,
    style::{Choice, Edge, Shelf, State, Style},
    Reply,
};
use serde::Serialize;
use std::{
    sync::{
        atomic::{AtomicU32, Ordering::SeqCst},
        Arc,
    },
    thread,
    time::Duration,
};
use tauri::{async_runtime::spawn_blocking, AppHandle, Emitter, Manager};

/// To, co dostaje każda strona.
#[derive(Clone, Serialize)]
pub struct Look {
    style: Style,
    docked: bool,
}

/// Czy dok na dole naprawdę trzyma otwarte programy. Bez własnego paska zostają na windowsowym.
fn docked(config: &Config) -> bool {
    config.replace_taskbar && config.parts.shelf && config.look.style().dock.apps
}

#[tauri::command]
pub fn look(app: AppHandle) -> Look {
    app.state::<Store>().peek(|config| {
        let mut style = config.look.style().clone();
        if !config.replace_taskbar {
            style.bar.edge = Edge::Bottom; // okienka otwierają się wtedy nad paskiem Windows
        }
        Look { style, docked: docked(config) }
    })
}

/// Mówi stronom, jak mają teraz wyglądać.
pub fn announce(app: &AppHandle) {
    let _ = app.emit("look", look(app.clone()));
    follow_bar(app);
}

/// Pasek mógł przejść na drugą stronę ekranu, więc otwarte centrum i okno asystenta idą za nim. Chwilę później,
/// bo najpierw musi ruszyć sam pasek; przy przeciąganiu suwaka liczy się tylko ostatnia zmiana.
fn follow_bar(app: &AppHandle) {
    static LAST: AtomicU32 = AtomicU32::new(0);
    let mine = LAST.fetch_add(1, SeqCst) + 1;
    let app = app.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(350));
        if LAST.load(SeqCst) == mine {
            crate::settle_center(&app);
            app.state::<Arc<Agent>>().settle();
        }
    });
}

pub fn shelf(app: &AppHandle) -> Shelf {
    Shelf(app.state::<Store>().folder().join("styles"))
}

pub fn choose(app: &AppHandle, choice: Choice) -> Reply<()> {
    app.state::<Store>().update(|config| config.look = choice)?;
    announce(app);
    Ok(())
}

fn state(app: &AppHandle) -> State {
    let config = app.state::<Store>().get();
    shelf(app).state(&config.look, docked(&config))
}

/// Czyta pliki, więc poza wątkiem okien; po zmianie zwraca od razu nowy stan.
async fn done(app: AppHandle, change: impl FnOnce(&AppHandle) -> Reply<()> + Send + 'static) -> Reply<State> {
    let work = move || change(&app).map(|()| state(&app));
    spawn_blocking(work).await.map_err(|e| e.to_string())?
}

fn current(app: &AppHandle) -> Choice {
    app.state::<Store>().peek(|config| config.look.clone())
}

#[tauri::command]
pub async fn styles_state(app: AppHandle) -> Reply<State> {
    done(app, |_| Ok(())).await
}

#[tauri::command]
pub async fn styles_use(app: AppHandle, id: String) -> Reply<State> {
    done(app, move |app| choose(app, shelf(app).find(&id)?)).await
}

#[tauri::command]
pub async fn styles_change(app: AppHandle, style: Style) -> Reply<State> {
    done(app, move |app| choose(app, current(app).changed(style))).await
}

#[tauri::command]
pub async fn styles_save(app: AppHandle, name: String) -> Reply<State> {
    done(app, move |app| choose(app, shelf(app).save(&current(app), &name)?)).await
}

#[tauri::command]
pub async fn styles_remove(app: AppHandle, id: String) -> Reply<State> {
    done(app, move |app| shelf(app).remove(&id)).await
}

#[tauri::command]
pub async fn styles_folder(app: AppHandle) -> Reply<()> {
    let folder = shelf(&app).0;
    let open = move || {
        std::fs::create_dir_all(&folder).map_err(|e| format!("Nie udało się utworzyć folderu: {e}"))?;
        shell::launch(&folder.to_string_lossy()).map_err(|e| e.message())
    };
    spawn_blocking(open).await.map_err(|e| e.to_string())?
}
