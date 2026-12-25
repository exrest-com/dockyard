//! Zegary z obciążeniem komputera na pasku albo w okienku z ukrytymi ikonami. Mierzymy tylko wtedy,
//! gdy strona pyta, a pyta, dopóki zegary są na ekranie.

use crate::Reply;
use controls::load::{self, Load, Ticks};
use std::{
    path::Path,
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};
use tauri::{async_runtime::spawn_blocking, AppHandle, Manager};

/// Krótszy pomiar procesora skacze od zera do stu, starszy opowiada o przeszłości.
const SHORTEST: Duration = Duration::from_millis(200);
const OLDEST: Duration = Duration::from_secs(4);
/// Zna temperaturę procesora i podaje ją innym programom.
const HELPER: &str = r"C:\Program Files (x86)\MSI Afterburner\MSIAfterburner.exe";

/// Paski na dwóch monitorach pytają prawie naraz, więc drugi dostaje ten sam pomiar.
const SHARED: Duration = Duration::from_millis(900);

#[derive(Default)]
pub struct Meter {
    ticks: Mutex<Option<(Instant, Ticks)>>,
    last: Mutex<Option<(Instant, View)>>,
}

#[derive(Clone, serde::Serialize)]
pub struct View {
    #[serde(flatten)]
    load: Load,
    /// Program, który po uruchomieniu dopowie temperaturę procesora.
    helper: Option<&'static str>,
}

#[tauri::command]
pub async fn load_state(app: AppHandle) -> Reply<View> {
    spawn_blocking(move || {
        app.state::<Meter>().read()
    })
    .await
    .map_err(|e| e.to_string())
}

impl Meter {
    /// Blokada trwa przez cały pomiar: kto zapyta w jego trakcie, poczeka na wynik.
    fn read(&self) -> View {
        let mut last = self.last.lock().unwrap();
        if let Some((_, view)) = last.as_ref().filter(|(at, _)| at.elapsed() < SHARED) {
            return view.clone();
        }
        let load = load::read(self.cpu());
        let helper = (load.cpu_heat.is_none() && Path::new(HELPER).exists()).then_some(HELPER);
        let view = View { load, helper };
        *last = Some((Instant::now(), view.clone()));
        view
    }

    fn cpu(&self) -> u8 {
        let mut last = self.ticks.lock().unwrap();
        let fresh = last.take().filter(|(at, _)| (SHORTEST..OLDEST).contains(&at.elapsed()));
        let before = match fresh {
            Some((_, ticks)) => Some(ticks),
            None => {
                let ticks = Ticks::now();
                thread::sleep(SHORTEST);
                ticks
            }
        };
        let now = Ticks::now();
        *last = now.map(|ticks| (Instant::now(), ticks));
        now.zip(before).map_or(0, |(now, before)| now.busy_since(&before))
    }
}
