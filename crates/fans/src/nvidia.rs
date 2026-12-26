//! Karty NVIDIA przez `nvml.dll`, która jest częścią sterownika karty. Czytać może każdy, zmieniać obroty tylko
//! administrator. Opis funkcji: https://docs.nvidia.com/deploy/nvml-api/latest/api/group__nvmlDeviceCommands.html

use crate::{Fan, Hands, Reading, Sensor, Source};
use std::{ffi::c_char, ffi::c_void, mem, ptr};
use windows::{
    core::{w, PCSTR},
    Win32::{
        Foundation::{FreeLibrary, HMODULE},
        System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32},
    },
};

const FINE: u32 = 0;
const NOT_SUPPORTED: u32 = 3;
const NO_PERMISSION: u32 = 4;
const CORE: u32 = 0;
/// Próg „najwyższa zalecana temperatura”.
const GPU_MAX: u32 = 3;
const AUTO: u32 = 0;
/// Tyle, gdy karta nie zna swojego progu.
const HOT: u8 = 88;

type Card = *mut c_void;

macro_rules! library {
    ($($name:ident = $symbol:literal ($($arg:ty),*);)* ? $($maybe:ident = $extra:literal ($($more:ty),*);)*) => {
        struct Library {
            module: HMODULE,
            $($name: unsafe extern "C" fn($($arg),*) -> u32,)*
            $($maybe: Option<unsafe extern "C" fn($($more),*) -> u32>,)*
        }

        impl Library {
            unsafe fn bind(module: HMODULE) -> Option<Self> {
                Some(Self {
                    module,
                    $($name: mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "C" fn($($arg),*) -> u32>(symbol(module, $symbol)?),)*
                    $($maybe: symbol(module, $extra).map(|found| mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "C" fn($($more),*) -> u32>(found)),)*
                })
            }
        }
    };
}

library! {
    init = c"nvmlInit_v2" ();
    shutdown = c"nvmlShutdown" ();
    count = c"nvmlDeviceGetCount_v2" (*mut u32);
    card = c"nvmlDeviceGetHandleByIndex_v2" (u32, *mut Card);
    name = c"nvmlDeviceGetName" (Card, *mut c_char, u32);
    uuid = c"nvmlDeviceGetUUID" (Card, *mut c_char, u32);
    heat = c"nvmlDeviceGetTemperature" (Card, u32, *mut u32);
    ?
    fans = c"nvmlDeviceGetNumFans" (Card, *mut u32);
    range = c"nvmlDeviceGetMinMaxFanSpeed" (Card, *mut u32, *mut u32);
    speed = c"nvmlDeviceGetFanSpeed_v2" (Card, u32, *mut u32);
    threshold = c"nvmlDeviceGetTemperatureThreshold" (Card, u32, *mut u32);
    target = c"nvmlDeviceGetTargetFanSpeed" (Card, u32, *mut u32);
    policy = c"nvmlDeviceGetFanControlPolicy_v2" (Card, u32, *mut u32);
    rpm = c"nvmlDeviceGetFanSpeedRPM" (Card, *mut Rpm);
    set = c"nvmlDeviceSetFanSpeed_v2" (Card, u32, u32);
    set_default = c"nvmlDeviceSetDefaultFanSpeed_v2" (Card, u32);
    set_policy = c"nvmlDeviceSetFanControlPolicy" (Card, u32, u32);
}

#[repr(C)]
struct Rpm {
    version: u32,
    fan: u32,
    speed: u32,
}

unsafe fn symbol(module: HMODULE, name: &std::ffi::CStr) -> Option<unsafe extern "system" fn() -> isize> {
    GetProcAddress(module, PCSTR(name.as_ptr().cast()))
}

impl Drop for Library {
    fn drop(&mut self) {
        unsafe {
            let _ = FreeLibrary(self.module);
        }
    }
}

struct Device {
    card: Card,
    id: String,
    name: String,
    hot: u8,
    range: (u8, u8),
    fans: u32,
}

pub struct Nvidia {
    library: Library,
    devices: Vec<Device>,
}

// Biblioteka pozwala wołać się z dowolnego wątku.
unsafe impl Send for Nvidia {}

impl Nvidia {
    /// Czy w systemie w ogóle jest sterownik NVIDIA.
    pub fn is_present() -> bool {
        load().map(|module| unsafe { FreeLibrary(module) }).is_ok()
    }

    /// Błąd mówi człowiekowi, czemu Dockyard nie może sterować kartą.
    pub fn open() -> Result<Self, String> {
        let missing = || "Na razie Dockyard steruje tylko kartami NVIDIA z zainstalowanym sterownikiem.".to_owned(); // bez tłumaczenia
        let library = unsafe {
            let module = load().map_err(|_| missing())?;
            Library::bind(module).ok_or_else(|| {
                let _ = FreeLibrary(module);
                missing()
            })?
        };
        if unsafe { (library.init)() } != FINE {
            return Err(missing());
        }
        // Od tej chwili `drop` ma co zamykać.
        let mut nvidia = Self { library, devices: Vec::new() };
        let count = ask(|slot| unsafe { (nvidia.library.count)(slot) }).unwrap_or(0);
        nvidia.devices = (0..count).filter_map(|index| nvidia.device(index)).collect();
        match nvidia.devices.iter().any(|device| device.fans > 0) {
            true => Ok(nvidia),
            false if nvidia.devices.is_empty() => Err(missing()),
            false => Err("Ta karta nie pozwala programom sterować wentylatorem. Tak jest w większości laptopów.".into()), // bez tłumaczenia
        }
    }

    fn device(&self, index: u32) -> Option<Device> {
        let library = &self.library;
        let mut card = ptr::null_mut();
        if unsafe { (library.card)(index, &mut card) } != FINE {
            return None;
        }
        let id = text(|buffer, size| unsafe { (library.uuid)(card, buffer, size) })?;
        let name = text(|buffer, size| unsafe { (library.name)(card, buffer, size) }).unwrap_or_else(|| "Karta NVIDIA".into()); // bez tłumaczenia
        let limit = library.threshold.and_then(|get| ask(|slot| unsafe { get(card, GPU_MAX, slot) }));
        // Bez zakresu obrotów albo bez pewnej drogi powrotnej do automatu nie zaczynamy.
        let policy = library.policy.and_then(|get| ask(|slot| unsafe { get(card, 0, slot) }));
        let whole = policy.and(library.set).and(library.set_default).and(library.range);
        let range = whole.and_then(|get| {
            let (mut low, mut high) = (0, 0);
            (unsafe { get(card, &mut low, &mut high) } == FINE && 0 < low && low < high && high <= 100).then_some((low as u8, high as u8))
        });
        let fans = range.and(library.fans).and_then(|get| ask(|slot| unsafe { get(card, slot) })).unwrap_or(0).min(8);
        Some(Device {
            card,
            id,
            name,
            hot: limit.map_or(HOT, |limit| limit.saturating_sub(2).clamp(75, 95) as u8),
            range: range.unwrap_or((0, 100)),
            fans,
        })
    }

    fn fan(&self, device: &Device, index: u32) -> Fan {
        let library = &self.library;
        let get = |call: Option<unsafe extern "C" fn(Card, u32, *mut u32) -> u32>| call.and_then(|get| ask(|slot| unsafe { get(device.card, index, slot) }));
        let percent = |value: u32| u8::try_from(value).ok().filter(|value| *value <= 100);
        let mut rpm = Rpm { version: size_of::<Rpm>() as u32 | 1 << 24, fan: index, speed: 0 };
        let known = library.rpm.is_some_and(|get| unsafe { get(device.card, &mut rpm) } == FINE);
        Fan {
            id: format!("{}/fan{index}", device.id),
            name: if device.fans == 1 { "Wentylator".into() } else { format!("Wentylator {}", index + 1) }, // bez tłumaczenia
            device: device.name.clone(),
            pump: false,
            min: device.range.0,
            max: device.range.1,
            rest: true,
            own: Some(format!("{}/core", device.id)),
            speed: get(library.speed).and_then(percent),
            rpm: known.then_some(rpm.speed),
            hands: get(library.policy).map(|policy| if policy == AUTO { Hands::Auto } else { Hands::Manual }),
            target: get(library.target).and_then(percent),
        }
    }

    /// Karta i numer wentylatora ukryte w jego nazwie.
    fn find(&self, fan: &str) -> Result<(&Device, u32), String> {
        let (card, index) = fan.rsplit_once("/fan").ok_or("Nie ma takiego wentylatora.")?; // bez tłumaczenia
        let device = self.devices.iter().find(|device| device.id == card).ok_or("Tej karty nie ma już w komputerze.")?; // bez tłumaczenia
        let index = index.parse().ok().filter(|index| *index < device.fans).ok_or("Nie ma takiego wentylatora.")?; // bez tłumaczenia
        Ok((device, index))
    }
}

impl Drop for Nvidia {
    fn drop(&mut self) {
        unsafe {
            (self.library.shutdown)();
        }
    }
}

impl Source for Nvidia {
    fn read(&mut self) -> Reading {
        let many = self.devices.len() > 1;
        let sensors = self.devices.iter().map(|device| Sensor {
            id: format!("{}/core", device.id),
            name: if many { device.name.clone() } else { "Karta graficzna".into() }, // bez tłumaczenia
            heat: ask(|slot| unsafe { (self.library.heat)(device.card, CORE, slot) }).and_then(|heat| u8::try_from(heat).ok()).filter(|heat| (1..=150).contains(heat)),
            hot: device.hot,
        });
        let this = &*self;
        let fans = this.devices.iter().flat_map(|device| (0..device.fans).map(move |index| this.fan(device, index)));
        Reading { sensors: sensors.collect(), fans: fans.collect() }
    }

    fn set(&mut self, fan: &str, speed: u8) -> Result<(), String> {
        let (device, index) = self.find(fan)?;
        let set = self.library.set.ok_or("Sterownik karty jest za stary.")?; // bez tłumaczenia
        let speed = speed.clamp(device.range.0, device.range.1);
        understand(unsafe { set(device.card, index, speed.into()) })
    }

    fn release(&mut self, fan: &str) -> Result<(), String> {
        let (device, index) = self.find(fan)?;
        let give = self.library.set_default.ok_or("Sterownik karty jest za stary.")?; // bez tłumaczenia
        understand(unsafe { give(device.card, index) })?;
        let returned = || self.fan(device, index).hands == Some(Hands::Auto);
        if let Some(policy) = self.library.set_policy.filter(|_| !returned()) {
            // Część sterowników po powrocie do zwykłych obrotów i tak zostaje w trybie ręcznym.
            unsafe { policy(device.card, index, AUTO) };
        }
        match returned() {
            true => Ok(()),
            false => Err("Karta nie chce wrócić do własnego sterowania.".into()), // bez tłumaczenia
        }
    }
}

/// Tylko z folderu systemu: podłożona obok programu biblioteka dostałaby prawa usługi.
fn load() -> windows::core::Result<HMODULE> {
    unsafe { LoadLibraryExW(w!("nvml.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
}

fn ask(get: impl FnOnce(*mut u32) -> u32) -> Option<u32> {
    let mut value = 0;
    (get(&mut value) == FINE).then_some(value)
}

fn text(get: impl FnOnce(*mut c_char, u32) -> u32) -> Option<String> {
    let mut buffer = [0u8; 96];
    if get(buffer.as_mut_ptr().cast(), buffer.len() as u32) != FINE {
        return None;
    }
    let end = buffer.iter().position(|byte| *byte == 0)?;
    Some(String::from_utf8_lossy(&buffer[..end]).into_owned())
}

fn understand(code: u32) -> Result<(), String> {
    match code {
        FINE => Ok(()),
        NO_PERMISSION => Err("Karta wymaga uprawnień administratora.".into()), // bez tłumaczenia
        NOT_SUPPORTED => Err("Ta karta nie pozwala programom sterować wentylatorem.".into()), // bez tłumaczenia
        code => Err(format!("Karta odmówiła zmiany obrotów (błąd {code}).")), // bez tłumaczenia
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tylko czyta, niczego nie zmienia.
    #[test]
    #[ignore = "wymaga karty NVIDIA"]
    fn reads_this_card() {
        let start = std::time::Instant::now();
        let mut nvidia = Nvidia::open().unwrap();
        println!("otwarcie: {:?}", start.elapsed());
        let start = std::time::Instant::now();
        let reading = nvidia.read();
        println!("odczyt: {:?}", start.elapsed());
        for sensor in &reading.sensors {
            println!("{} {:?}, za gorąco od {}", sensor.name, sensor.heat, sensor.hot);
        }
        for fan in &reading.fans {
            println!("{} {}-{}% teraz {:?}%, {:?} obr./min, {:?}, cel {:?}", fan.name, fan.min, fan.max, fan.speed, fan.rpm, fan.hands, fan.target);
        }
        assert!(reading.sensors[0].heat.is_some() && !reading.fans.is_empty());
        assert!(nvidia.find("nie ma").is_err() && nvidia.find(&format!("{}9", reading.fans[0].id)).is_err());
        let start = std::time::Instant::now();
        drop(nvidia);
        println!("zamknięcie: {:?}", start.elapsed());
    }
}
