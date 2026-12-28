//! Obciążenie komputera: procesor, pamięć, dyski i temperatury. Sam odczyt.

use crate::text;
use serde::Serialize;
use std::{ffi::c_void, mem::size_of, ptr};
use windows::{
    core::{w, PCWSTR},
    Wdk::Graphics::Direct3D::*,
    Win32::{
        Foundation::{CloseHandle, FILETIME},
        Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives},
        System::{
            Memory::{
                MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, VirtualQuery, FILE_MAP_READ, MEMORY_BASIC_INFORMATION, MEM_COMMIT,
            },
            SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
            Threading::GetSystemTimes,
        },
    },
};

/// `DRIVE_FIXED` z nagłówków Windows.
const FIXED: u32 = 3;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Load {
    /// Procent czasu pracy od poprzedniego pomiaru.
    pub cpu: u8,
    pub memory: Space,
    pub disks: Vec<Disk>,
    /// Rdzenie procesora w °C. Windows ich nie zdradza, więc zwykle puste.
    pub cpu_heat: Option<u8>,
    pub gpu: Option<Gpu>,
}

/// Rozmiary w bajtach.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Space {
    pub used: u64,
    pub total: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Disk {
    pub letter: char,
    #[serde(flatten)]
    pub space: Space,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Gpu {
    pub name: String,
    pub heat: u8,
    /// Obroty wentylatora na minutę; zero znaczy, że stoi. Puste, gdy karta ich nie podaje.
    pub fan: Option<u32>,
}

/// Licznik czasu procesora; obciążenie to różnica dwóch takich odczytów.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ticks {
    idle: u64,
    all: u64,
}

impl Ticks {
    pub fn now() -> Option<Self> {
        let (mut idle, mut kernel, mut user) = Default::default();
        unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
        let whole = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
        // Czas jądra zawiera już bezczynność.
        Some(Ticks { idle: whole(idle), all: whole(kernel) + whole(user) })
    }

    pub fn busy_since(&self, before: &Ticks) -> u8 {
        let all = self.all.saturating_sub(before.all);
        let idle = self.idle.saturating_sub(before.idle).min(all);
        match all {
            0 => 0,
            _ => ((all - idle) * 100).div_ceil(all).min(100) as u8,
        }
    }
}

/// Wszystko poza procesorem, bo ten wymaga dwóch pomiarów.
pub fn read(cpu: u8) -> Load {
    Load { cpu, memory: memory(), disks: disks(), cpu_heat: cpu_heat(), gpu: gpu() }
}

fn memory() -> Space {
    let mut now = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    let _ = unsafe { GlobalMemoryStatusEx(&mut now) };
    Space { used: now.ullTotalPhys - now.ullAvailPhys, total: now.ullTotalPhys }
}

/// Ile pamięci ma komputer, w bajtach.
pub fn total_memory() -> u64 {
    memory().total
}

/// Dyski wbudowane. Sieciowe i wymienne potrafią odpowiadać sekundami.
fn disks() -> Vec<Disk> {
    let present = unsafe { GetLogicalDrives() };
    let letters = ('A'..='Z').enumerate().filter(|(i, _)| present & (1 << i) != 0);
    letters
        .filter_map(|(_, letter)| {
            let root = [letter as u16, b':' as u16, b'\\' as u16, 0];
            let root = PCWSTR(root.as_ptr());
            let (mut free, mut total) = (0, 0);
            unsafe {
                if GetDriveTypeW(root) != FIXED {
                    return None;
                }
                GetDiskFreeSpaceExW(root, None, Some(&mut total), Some(&mut free)).ok()?;
            }
            Some(Disk { letter, space: Space { used: total.saturating_sub(free), total } })
        })
        .collect()
}

/// Najmocniejsza karta, czyli ta z największą własną pamięcią. Układ graficzny w procesorze
/// pokazujemy tylko wtedy, gdy nie ma innej.
fn gpu() -> Option<Gpu> {
    let mut list = D3DKMT_ENUMADAPTERS2::default();
    let mut cards = Vec::new();
    unsafe {
        D3DKMTEnumAdapters2(&mut list).ok().ok()?;
        // Zapas na kartę, która doszłaby między pytaniami.
        cards.resize(list.NumAdapters as usize + 2, D3DKMT_ADAPTERINFO::default());
        list = D3DKMT_ENUMADAPTERS2 { NumAdapters: cards.len() as u32, pAdapters: cards.as_mut_ptr() };
        D3DKMTEnumAdapters2(&mut list).ok().ok()?;
    }
    cards.truncate(list.NumAdapters as usize);
    let best = cards.iter().filter_map(|card| measure(card.hAdapter)).max_by_key(|(memory, _)| *memory);
    for card in &cards {
        let _ = unsafe { D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: card.hAdapter }) };
    }
    best.map(|(_, gpu)| gpu)
}

fn measure(card: u32) -> Option<(u64, Gpu)> {
    let mut now = D3DKMT_ADAPTER_PERFDATA::default();
    ask(card, KMTQAITYPE_ADAPTERPERFDATA, &mut now)?;
    // Dziesiąte części stopnia; zero oznacza kartę bez czujnika, np. programową.
    let heat = degrees(now.Temperature as f32 / 10.0)?;
    let mut size = D3DKMT_SEGMENTSIZEINFO::default();
    let _ = ask(card, KMTQAITYPE_GETSEGMENTSIZE, &mut size);
    let empty = [0u16; 260];
    let mut names =
        D3DKMT_ADAPTERREGISTRYINFO { AdapterString: empty, BiosString: empty, DacType: empty, ChipType: empty };
    let _ = ask(card, KMTQAITYPE_ADAPTERREGISTRYINFO, &mut names);
    // Karta bez czujnika obrotów też zgłasza zero, ale nie zna wtedy najwyższych.
    let mut most = D3DKMT_ADAPTER_PERFDATACAPS::default();
    let known = ask(card, KMTQAITYPE_ADAPTERPERFDATA_CAPS, &mut most).is_some() && most.MaxFanRPM > 0;
    let fan = (known || now.FanRPM > 0).then_some(now.FanRPM);
    Some((size.DedicatedVideoMemorySize, Gpu { name: text(&names.AdapterString), heat, fan }))
}

fn ask<T>(card: u32, what: KMTQUERYADAPTERINFOTYPE, answer: &mut T) -> Option<()> {
    let mut query = D3DKMT_QUERYADAPTERINFO {
        hAdapter: card,
        Type: what,
        pPrivateDriverData: answer as *mut T as *mut c_void,
        PrivateDriverDataSize: size_of::<T>() as u32,
    };
    unsafe { D3DKMTQueryAdapterInfo(&mut query) }.ok().ok()
}

/// Odrzuca odczyty, które nie mogą być temperaturą działającego układu.
fn degrees(value: f32) -> Option<u8> {
    (1.0..=150.0).contains(&value).then(|| value.round() as u8)
}

/// Temperatura z MSI Afterburnera, ale tylko gdy człowiek sam go włączył; my go nie uruchamiamy ani nie
/// potrzebujemy. Udostępnia pomiary w pamięci wspólnej, opisanej w jego SDK (`MAHMSharedMemory.h`).
fn cpu_heat() -> Option<u8> {
    unsafe {
        let map = OpenFileMappingW(FILE_MAP_READ.0, false, w!("MAHMSharedMemory")).ok()?;
        let view = MapViewOfFile(map, FILE_MAP_READ, 0, 0, 0);
        let mut heat = None;
        if !view.Value.is_null() {
            let mut area = MEMORY_BASIC_INFORMATION::default();
            let known = VirtualQuery(Some(view.Value), &mut area, size_of::<MEMORY_BASIC_INFORMATION>()) != 0;
            if known && area.State == MEM_COMMIT {
                // Kopia, bo tamten program pisze po niej w każdej chwili. Prawdziwa ma kilkadziesiąt kB.
                let mut copy = vec![0u8; area.RegionSize.min(1 << 20)];
                ptr::copy_nonoverlapping(view.Value as *const u8, copy.as_mut_ptr(), copy.len());
                heat = afterburner(&copy);
            }
            let _ = UnmapViewOfFile(view);
        }
        let _ = CloseHandle(map);
        heat
    }
}

/// Wpis „CPU temperature”, a gdy go nie ma, najcieplejszy rdzeń.
fn afterburner(memory: &[u8]) -> Option<u8> {
    const SIGNATURE: u32 = u32::from_be_bytes(*b"MAHM");
    const CPU_TEMPERATURE: u32 = 0x80;
    // Pięć tekstów po 260 znaków, potem: wartość, zakres (2), flagi, karta, źródło.
    const VALUE: usize = 5 * 260;
    const SOURCE: usize = VALUE + 5 * 4;

    let number = |at: usize| Some(u32::from_le_bytes(memory.get(at..at.checked_add(4)?)?.try_into().ok()?));
    if number(0)? != SIGNATURE || number(4)? < 0x2_0000 {
        return None;
    }
    let (header, count, size) = (number(8)? as usize, number(12)? as usize, number(16)? as usize);
    if size < SOURCE + 4 {
        return None;
    }
    let mut hottest = None;
    for index in 0..count {
        let start = index.checked_mul(size)?.checked_add(header)?;
        let Some(entry) = memory.get(start..start.checked_add(size)?) else { break };
        let field = |at: usize| u32::from_le_bytes([entry[at], entry[at + 1], entry[at + 2], entry[at + 3]]);
        if field(SOURCE) != CPU_TEMPERATURE {
            continue;
        }
        let Some(heat) = degrees(f32::from_bits(field(VALUE))) else { continue };
        if entry.starts_with(b"CPU temperature\0") {
            return Some(heat);
        }
        hottest = hottest.max(Some(heat));
    }
    hottest
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shared(entries: &[(&str, f32, u32)]) -> Vec<u8> {
        let mut memory = Vec::new();
        for number in [0x4D41_484D, 0x2_0000, 32, entries.len() as u32, 1324, 0, 0, 0] {
            memory.extend(u32::to_le_bytes(number));
        }
        for (name, value, source) in entries {
            let mut entry = vec![0u8; 1324];
            entry[..name.len()].copy_from_slice(name.as_bytes());
            entry[1300..1304].copy_from_slice(&value.to_le_bytes());
            entry[1320..].copy_from_slice(&source.to_le_bytes());
            memory.extend(entry);
        }
        memory
    }

    #[test]
    fn counts_work_between_two_moments() {
        let before = Ticks { idle: 1_000, all: 2_000 };
        assert_eq!(Ticks { idle: 1_750, all: 3_000 }.busy_since(&before), 25);
        assert_eq!(Ticks { idle: 1_999, all: 3_000 }.busy_since(&before), 1); // cokolwiek pracuje, to nie zero
        assert_eq!(before.busy_since(&before), 0);
        assert_eq!(Ticks { idle: 0, all: 0 }.busy_since(&before), 0);
    }

    #[test]
    fn prefers_the_whole_processor_over_single_cores() {
        let cores = [("GPU1 temperature", 90.0, 0), ("CPU1 temperature", 61.4, 0x80), ("CPU2 temperature", 66.6, 0x80)];
        assert_eq!(afterburner(&shared(&cores)), Some(67));
        let whole = [cores[1], ("CPU temperature", 63.0, 0x80), cores[2]];
        assert_eq!(afterburner(&shared(&whole)), Some(63));
    }

    #[test]
    fn ignores_missing_and_broken_readings() {
        // Tak Afterburner oznacza pomiar, którego chwilowo nie ma.
        assert_eq!(afterburner(&shared(&[("CPU temperature", f32::MAX, 0x80)])), None);
        assert_eq!(afterburner(&shared(&[("CPU temperature", f32::NAN, 0x80)])), None);
        assert_eq!(afterburner(&[]), None);
        assert_eq!(afterburner(&[0; 4096]), None);
        let mut cut = shared(&[("CPU1 temperature", 50.0, 0x80), ("CPU temperature", 55.0, 0x80)]);
        cut.truncate(32 + 1324 + 100);
        assert_eq!(afterburner(&cut), Some(50));
        let mut endless = shared(&[("CPU temperature", 55.0, 0x80)]);
        endless[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        endless[12..20].fill(0xFF);
        assert_eq!(afterburner(&endless), None);
    }

    #[test]
    fn reads_this_computer() {
        let now = read(Ticks::now().unwrap().busy_since(&Ticks { idle: 0, all: 0 }));
        assert!(now.cpu <= 100 && now.memory.used > 0 && now.memory.used < now.memory.total);
        let system = now.disks.iter().find(|disk| disk.letter == 'C').unwrap();
        assert!(system.space.used > 0 && system.space.used < system.space.total);
        println!("{now:?}");
    }
}
