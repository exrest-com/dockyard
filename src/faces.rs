//! Okna, które rysujemy sami (`crates/canvas`), bez przeglądarki. Mają jeden wspólny wątek, który śpi, gdy nic się nie rusza.
//! Tu jest to, co łączy je z programem: styl, motyw Windows, tapeta pod szkłem i podpowiedzi.

use crate::{bars, glass, look, shell, tip, win};
use canvas::{
    geom::Size,
    gfx::Picture,
    host::{self, Host, Remote, Spec},
    stage::{Order, View},
    wall::blurred,
};
use std::{
    collections::HashMap,
    rc::Rc,
    sync::Mutex,
    thread,
};
use tauri::{AppHandle, Listener, Manager};
use windows::Win32::{
    Foundation::{HWND, POINT},
    UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS},
};
use windows_registry::CURRENT_USER;

pub struct Faces {
    remote: Remote,
    /// Etykieta → okno, żeby inne wątki nie musiały o nie pytać wątku okien.
    windows: Mutex<HashMap<String, isize>>,
}

pub fn start(app: &AppHandle) -> windows::core::Result<()> {
    let remote = host::start()?;
    app.manage(Faces { remote: remote.clone(), windows: Mutex::default() });
    let owner = app.clone();
    remote.post(move |host| {
        let tips = owner.clone();
        host.on_order(move |host, hwnd, order| match order {
            Order::Tip(Some((text, area))) => tip::over(&tips, hwnd, area, text),
            Order::Tip(None) => tip::hide(&tips),
            // Alt+F4: okno znika tak samo jak po Esc. Na bok, bo zamykanie bierze blokady, na które ten wątek nie może czekać.
            Order::Close => {
                let (app, label) = (tips.clone(), host.label(hwnd).unwrap_or_default().to_owned());
                thread::spawn(move || crate::close(&app, &label));
            }
            Order::Minimize | Order::Maximize => {} // spełnia je samo okno
        });
        host.on_setting(move |host| dress(&owner, host));
    });
    redress(app);
    paper(app);
    let owner = app.clone();
    app.listen_any("look", move |event| {
        // W zdarzeniu jest też numer zmiany układu, na którą pasek i dok zjeżdżają z ekranu.
        if let Some(look) = serde_json::from_str(event.payload()).inspect_err(|e| eprintln!("styl: {e}")).ok() {
            post(&owner, move |host| wear(host, look));
        }
    });
    let owner = app.clone();
    app.listen_any("wallpaper", move |_| paper(&owner));
    Ok(())
}

/// Praca w wątku okien, bez czekania na nią.
pub fn post(app: &AppHandle, job: impl FnOnce(&mut Host) + Send + 'static) {
    if let Some(faces) = app.try_state::<Faces>() {
        faces.remote.post(job);
    }
}

/// Praca w wątku okien, na której wynik się czeka. Nie wolno stamtąd.
pub fn ask<R: Send + 'static>(app: &AppHandle, job: impl FnOnce(&mut Host) -> R + Send + 'static) -> Option<R> {
    app.try_state::<Faces>()?.remote.ask(job)
}

pub fn hwnd(app: &AppHandle, label: &str) -> Option<HWND> {
    app.try_state::<Faces>()?.windows.lock().unwrap().get(label).map(|hwnd| HWND(*hwnd as _))
}

pub fn label(app: &AppHandle, hwnd: HWND) -> Option<String> {
    let faces = app.try_state::<Faces>()?;
    let windows = faces.windows.lock().unwrap();
    windows.iter().find(|(_, known)| **known == hwnd.0 as isize).map(|(label, _)| label.clone())
}

/// Robi ukryte okno; to, które już jest, zostaje.
pub fn open<V: View>(app: &AppHandle, spec: Spec, view: impl FnOnce() -> V + Send + 'static) -> Option<HWND> {
    if let Some(hwnd) = hwnd(app, &spec.label) {
        return Some(hwnd);
    }
    let owner = app.clone();
    ask(app, move |host| build(&owner, host, spec, view).map(|hwnd| hwnd.0 as isize))?.map(|hwnd| HWND(hwnd as _))
}

/// To samo w wątku okien. Dwa inne wątki mogły chcieć tego okna naraz.
pub fn build<V: View>(app: &AppHandle, host: &mut Host, spec: Spec, view: impl FnOnce() -> V) -> Option<HWND> {
    if let Some(hwnd) = host.hwnd(&spec.label) {
        return Some(hwnd);
    }
    let label = spec.label.clone();
    match host.open(spec, view()) {
        Ok(hwnd) => {
            app.state::<Faces>().windows.lock().unwrap().insert(label, hwnd.0 as isize);
            Some(hwnd)
        }
        Err(e) => {
            eprintln!("okno {label}: {e}");
            None
        }
    }
}

pub fn close(app: &AppHandle, label: &str) {
    let known = app.try_state::<Faces>().and_then(|faces| faces.windows.lock().unwrap().remove(label));
    if known.is_some() {
        let label = label.to_owned();
        post(app, move |host| host.close(&label));
    }
}

/// Styl, język albo motyw są inne.
pub fn redress(app: &AppHandle) {
    let owner = app.clone();
    post(app, move |host| dress(&owner, host));
}

fn dress(app: &AppHandle, host: &mut Host) {
    let look = serde_json::to_value(look::look(app.clone())).and_then(serde_json::from_value).unwrap_or_else(|e| {
        eprintln!("styl: {e}");
        face::look::Look::default()
    });
    wear(host, look);
}

fn wear(host: &mut Host, look: face::look::Look) {
    face::theme::set(look, is_light());
    host.set_still(!is_moving());
    bars::dress(host);
    host.redress();
}

fn is_light() -> bool {
    CURRENT_USER.open(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").and_then(|key| key.get_u32("AppsUseLightTheme")).is_ok_and(|light| light != 0)
}

/// Człowiek mógł wyłączyć animacje w ustawieniach dostępności Windows.
fn is_moving() -> bool {
    let mut on = windows::core::BOOL::from(true);
    let _ = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    on.as_bool()
}

/// Czyta i rozmywa tapety poza wątkiem okien, bo to trwa.
fn paper(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || {
        let _com = shell::Com::new();
        let walls: Vec<_> = glass::papers().into_iter().filter_map(|(monitor, png, stretch)| {
            let picture = Picture::decode(&png, 640)?;
            let scale = win::screen_at(POINT { x: monitor.left, y: monitor.top })?.scale as f32;
            let size = Size { w: (monitor.right - monitor.left) as f32 / scale, h: (monitor.bottom - monitor.top) as f32 / scale };
            Some((monitor, blurred(&picture, size, stretch)))
        }).collect();
        post(&app, move |host| host.set_walls(walls.into_iter().map(|(monitor, wall)| (monitor, Rc::new(wall))).collect()));
    });
}
