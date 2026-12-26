//! Zegary z obciążeniem komputera na pasku albo w okienku z ukrytymi ikonami. Mierzymy tylko wtedy,
//! gdy strona pyta, a pyta, dopóki zegary są na ekranie.

use crate::Reply;
use controls::load::{self, Load, Ticks};
use std::{
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};
use tauri::{async_runtime::spawn_blocking, AppHandle, Manager};

/// Krótszy pomiar procesora skacze od zera do stu, starszy opowiada o przeszłości.
const SHORTEST: Duration = Duration::from_millis(200);
const OLDEST: Duration = Duration::from_secs(4);

/// Paski na dwóch monitorach pytają prawie naraz, więc drugi dostaje ten sam pomiar.
const SHARED: Duration = Duration::from_millis(900);

#[derive(Default)]
pub struct Meter {
    ticks: Mutex<Option<(Instant, Ticks)>>,
    last: Mutex<Option<(Instant, Load)>>,
}

#[tauri::command]
pub async fn load_state(app: AppHandle) -> Reply<Load> {
    spawn_blocking(move || now(&app)).await.map_err(|e| e.to_string())
}

pub fn now(app: &AppHandle) -> Load {
    let load = app.state::<Meter>().read();
    // Dokładniejsza niż z cudzego programu, ale tylko przy włączonym odczycie płyty głównej.
    Load { cpu_heat: crate::fans::cpu_heat(app).or(load.cpu_heat), ..load }
}

impl Meter {
    /// Blokada trwa przez cały pomiar: kto zapyta w jego trakcie, poczeka na wynik.
    fn read(&self) -> Load {
        let mut last = self.last.lock().unwrap();
        if let Some((_, load)) = last.as_ref().filter(|(at, _)| at.elapsed() < SHARED) {
            return load.clone();
        }
        let load = load::read(self.cpu());
        *last = Some((Instant::now(), load.clone()));
        load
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
