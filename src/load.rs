//! Zegary z obciążeniem komputera na pasku albo w okienku z ukrytymi ikonami. Mierzymy tylko wtedy,
//! gdy widok pyta, a pyta, dopóki zegary są na ekranie.

use crate::{
    config::{lenient, Store},
    Reply,
};
use controls::load::{self, Load, Ticks};
use serde::{Deserialize, Deserializer, Serialize};
use std::{
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};
use crate::events::Emitter;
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

/// Które zegary człowiek chce widzieć.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Shown {
    cpu: bool,
    memory: bool,
    disk: bool,
    cpu_heat: bool,
    gpu_heat: bool,
}

impl Default for Shown {
    fn default() -> Self {
        Self { cpu: true, memory: true, disk: true, cpu_heat: true, gpu_heat: true }
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Gauge {
    Cpu,
    Memory,
    Disk,
    CpuHeat,
    GpuHeat,
}

impl Shown {
    /// Ostatni zegar zostaje: pusty widget nie mówi, skąd się wziął. Temperatury mogą nie mieć odczytu, więc się nie liczą.
    fn with(mut self, gauge: Gauge, on: bool) -> Option<Self> {
        *match gauge {
            Gauge::Cpu => &mut self.cpu,
            Gauge::Memory => &mut self.memory,
            Gauge::Disk => &mut self.disk,
            Gauge::CpuHeat => &mut self.cpu_heat,
            Gauge::GpuHeat => &mut self.gpu_heat,
        } = on;
        (self.cpu || self.memory || self.disk).then_some(self)
    }
}

pub fn shown_from_file<'de, D: Deserializer<'de>>(from: D) -> Result<Shown, D::Error> {
    let shown: Shown = lenient(from)?.unwrap_or_default();
    Ok(if shown.cpu || shown.memory || shown.disk { shown } else { Shown::default() })
}

pub fn gauges_state(app: AppHandle) -> Shown {
    app.state::<Store>().peek(|config| config.gauges)
}

pub fn gauges_set(app: AppHandle, gauge: Gauge, on: bool) -> Reply<()> {
    let store = app.state::<Store>();
    let next = store.peek(|config| config.gauges).with(gauge, on).ok_or(words::pick("Zostaw choć jeden: procesor, pamięć albo dysk.", "Keep at least one: the processor, memory or the disk."))?;
    store.update(|config| config.gauges = next)?;
    app.emit("gauges", next).map_err(|e| e.to_string())
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_gauge_always_stays_and_a_broken_choice_is_forgotten() {
        let off = |shown: Shown, gauge| shown.with(gauge, false);
        let one = off(Shown::default(), Gauge::Cpu).and_then(|shown| off(shown, Gauge::Memory)).unwrap();
        assert!(!one.cpu && !one.memory && one.disk && off(one, Gauge::Disk).is_none() && off(one, Gauge::GpuHeat).is_some());
        let back = |text: &str| shown_from_file(&mut serde_json::Deserializer::from_str(text)).unwrap();
        assert_eq!((back("7"), back(r#"{ "cpu": false, "memory": false, "disk": false }"#)), (Shown::default(), Shown::default()));
        assert_eq!(back(&serde_json::to_string(&one).unwrap()), one);
    }

    #[test]
    fn the_popup_reads_the_load() {
        use controls::load::{Disk, Gpu, Space};
        let space = Space { used: 3 << 30, total: 8 << 30 };
        let load = Load { cpu: 12, memory: space, disks: vec![Disk { letter: 'C', space }], cpu_heat: None, gpu: Some(Gpu { name: "Karta".into(), heat: 53, fan: Some(0) }) };
        let read = crate::bars::to::<face::meters::Load>(&load).unwrap();
        assert!(read.cpu == 12.0 && read.memory.total == 8 << 30 && read.disks.len() == 1 && read.cpu_heat.is_none() && read.gpu.is_some());
        let one = Shown { disk: false, ..Shown::default() };
        assert!(crate::bars::to::<face::meters::Shown>(&one).is_some_and(|shown| shown.cpu && !shown.disk));
    }
}
