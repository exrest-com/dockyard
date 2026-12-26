//! Jasność ekranów: wbudowanego przez WMI, a monitorów przez DDC/CI, czyli kablem od obrazu.

use crate::{explain, text, Reply};
use serde::Serialize;
use std::{collections::HashMap, sync::Mutex, thread, time::Duration};
use windows::{
    core::{w, Error, Result, BOOL, BSTR, PCWSTR},
    Win32::{
        Devices::Display::{
            DestroyPhysicalMonitors, DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes,
            GetNumberOfPhysicalMonitorsFromHMONITOR, GetPhysicalMonitorsFromHMONITOR,
            GetVCPFeatureAndVCPFeatureReply, QueryDisplayConfig, SetVCPFeature,
            DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
            DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO,
            DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME, PHYSICAL_MONITOR,
            QDC_ONLY_ACTIVE_PATHS,
        },
        Foundation::{ERROR_NOT_FOUND, HANDLE, LPARAM, RECT, TRUE},
        Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW},
        System::{
            Com::{
                CoCreateInstance, CoSetProxyBlanket, CLSCTX_INPROC_SERVER, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
            },
            Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE},
            Variant::VARIANT,
            Wmi::{
                IWbemClassObject, IWbemLocator, IWbemServices, WbemLocator, WBEM_FLAG_FORWARD_ONLY,
                WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE,
            },
        },
    },
};

/// Pozycja „jasność” w standardzie poleceń dla monitorów.
const LUMINANCE: u8 = 0x10;
/// Monitor nie nadąża z odpowiedzią na dwa pytania naraz ani tuż po sobie.
static CABLE: Mutex<()> = Mutex::new(());
const BREATH: Duration = Duration::from_millis(45);

#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct Screen {
    /// Zapis wewnętrzny, zrozumiały tylko dla `set`.
    pub id: String,
    pub name: String,
    pub level: u8,
}

/// Tylko te ekrany, których jasność naprawdę da się zmienić.
pub fn read() -> Vec<Screen> {
    let mut screens = panel::read().unwrap_or_default();
    screens.extend(monitors());
    screens
}

pub fn set(id: &str, level: u8) -> Reply<()> {
    let level = level.min(100);
    let result = match id.strip_prefix("panel:") {
        Some(name) => panel::set(name, level),
        None => set_monitor(id, level),
    };
    result.map_err(explain(words::pick("Nie udało się zmienić jasności. Ekran nie odpowiada.", "Could not change the brightness. The screen is not responding.")))
}

/* ---- monitory ---- */

fn monitors() -> Vec<Screen> {
    let _turn = CABLE.lock().unwrap();
    let mut names = names();
    let mut screens = Vec::new();
    for Display { device, monitor, .. } in displays() {
        for (index, physical) in Physical::all(monitor).0.iter().enumerate() {
            if let Some((level, _)) = luminance(physical.hPhysicalMonitor) {
                let name = names.remove(&device).filter(|name| !name.is_empty()).unwrap_or_else(|| "Monitor".into());
                screens.push(Screen { id: format!("{device}:{index}"), name, level });
            }
        }
    }
    tell_apart(&mut screens);
    screens
}

/// Dwa takie same monitory rozróżnia miejsce na biurku; `screens` idą od lewej do prawej.
fn tell_apart(screens: &mut [Screen]) {
    let names: Vec<String> = screens.iter().map(|screen| screen.name.clone()).collect();
    for (index, screen) in screens.iter_mut().enumerate() {
        let same = names.iter().filter(|name| **name == screen.name).count();
        let place = names[..index].iter().filter(|name| **name == screen.name).count();
        match (same, place) {
            (1, _) => {}
            (2, 0) => screen.name += words::pick(" (lewy)", " (left)"),
            (2, _) => screen.name += words::pick(" (prawy)", " (right)"),
            _ => screen.name += &format!(" ({})", place + 1),
        }
    }
}

fn set_monitor(id: &str, level: u8) -> Result<()> {
    let _turn = CABLE.lock().unwrap();
    let missing = || Error::from(ERROR_NOT_FOUND);
    let (device, index) = id.rsplit_once(':').ok_or_else(missing)?;
    let display = displays().into_iter().find(|display| display.device == device).ok_or_else(missing)?;
    let all = Physical::all(display.monitor);
    let index: usize = index.parse().map_err(|_| missing())?;
    let physical = all.0.get(index).ok_or_else(missing)?.hPhysicalMonitor;
    let (_, most) = luminance(physical).ok_or_else(missing)?;
    thread::sleep(BREATH);
    let done = unsafe { SetVCPFeature(physical, LUMINANCE, from_percent(level, most)) } != 0;
    let result = if done { Ok(()) } else { Err(Error::from_win32()) };
    thread::sleep(BREATH);
    result
}

/// Jasność w procentach i największa wartość w skali monitora.
fn luminance(monitor: HANDLE) -> Option<(u8, u32)> {
    // Pojedyncze pytanie bywa gubione na kablu.
    (0..3).find_map(|attempt| {
        if attempt > 0 {
            thread::sleep(BREATH);
        }
        let (mut now, mut most) = (0, 0);
        let answered = unsafe { GetVCPFeatureAndVCPFeatureReply(monitor, LUMINANCE, None, &mut now, Some(&mut most)) };
        (answered != 0 && most > 0).then(|| (to_percent(now, most), most))
    })
}

fn to_percent(value: u32, most: u32) -> u8 {
    crate::percent(value as f32 / most as f32)
}

fn from_percent(level: u8, most: u32) -> u32 {
    (f32::from(level) / 100.0 * most as f32).round() as u32
}

/// Uchwyty fizycznych monitorów zwalniane po użyciu.
struct Physical(Vec<PHYSICAL_MONITOR>);

impl Physical {
    fn all(monitor: HMONITOR) -> Self {
        let mut count = 0;
        unsafe {
            if GetNumberOfPhysicalMonitorsFromHMONITOR(monitor, &mut count).is_err() {
                return Physical(Vec::new());
            }
            let mut all = vec![PHYSICAL_MONITOR::default(); count as usize];
            match GetPhysicalMonitorsFromHMONITOR(monitor, &mut all) {
                Ok(()) => Physical(all),
                Err(_) => Physical(Vec::new()),
            }
        }
    }
}

impl Drop for Physical {
    fn drop(&mut self) {
        if !self.0.is_empty() {
            let _ = unsafe { DestroyPhysicalMonitors(&self.0) };
        }
    }
}

struct Display {
    /// Nazwa systemowa, np. `\\.\DISPLAY1`.
    device: String,
    monitor: HMONITOR,
    corner: (i32, i32),
}

/// Podłączone monitory od lewej do prawej.
fn displays() -> Vec<Display> {
    unsafe extern "system" fn collect(monitor: HMONITOR, _: HDC, _: *mut RECT, found: LPARAM) -> BOOL {
        (*(found.0 as *mut Vec<HMONITOR>)).push(monitor);
        TRUE
    }
    let mut found: Vec<HMONITOR> = Vec::new();
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(collect), LPARAM(&mut found as *mut _ as isize)) };
    let describe = |monitor: HMONITOR| {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        let known = unsafe { GetMonitorInfoW(monitor, &mut info as *mut _ as *mut _) }.as_bool();
        let place = info.monitorInfo.rcMonitor;
        known.then(|| Display { device: text(&info.szDevice), monitor, corner: (place.left, place.top) })
    };
    let mut displays: Vec<Display> = found.into_iter().filter_map(describe).collect();
    displays.sort_by_key(|display| display.corner);
    displays
}

/// Nazwy z tabliczek znamionowych monitorów według nazwy systemowej.
fn names() -> HashMap<String, String> {
    let (mut paths, mut modes) = (0, 0);
    let mut names = HashMap::new();
    unsafe {
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes).is_err() {
            return names;
        }
        let mut path = vec![DISPLAYCONFIG_PATH_INFO::default(); paths as usize];
        let mut mode = vec![DISPLAYCONFIG_MODE_INFO::default(); modes as usize];
        let read = QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut paths, path.as_mut_ptr(), &mut modes, mode.as_mut_ptr(), None);
        if read.is_err() {
            return names;
        }
        for path in &path[..paths as usize] {
            let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                    size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                    adapterId: path.sourceInfo.adapterId,
                    id: path.sourceInfo.id,
                },
                ..Default::default()
            };
            let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                    size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
                    adapterId: path.targetInfo.adapterId,
                    id: path.targetInfo.id,
                },
                ..Default::default()
            };
            if DisplayConfigGetDeviceInfo(&mut source.header) == 0 && DisplayConfigGetDeviceInfo(&mut target.header) == 0 {
                names.insert(text(&source.viewGdiDeviceName), text(&target.monitorFriendlyDeviceName));
            }
        }
    }
    names
}

/* ---- ekran wbudowany ---- */

mod panel {
    use super::*;

    const NAME: PCWSTR = w!("InstanceName");

    fn connect() -> Result<IWbemServices> {
        unsafe {
            let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
            let none = BSTR::new();
            let service = locator.ConnectServer(&BSTR::from("ROOT\\WMI"), &none, &none, &none, 0, &none, None)?;
            CoSetProxyBlanket(
                &service,
                RPC_C_AUTHN_WINNT,
                RPC_C_AUTHZ_NONE,
                None,
                RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
            )?;
            Ok(service)
        }
    }

    fn query(service: &IWbemServices, class: &str) -> Result<Vec<IWbemClassObject>> {
        let text = BSTR::from(format!("SELECT * FROM {class} WHERE Active = TRUE"));
        let flags = WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY;
        let found = unsafe { service.ExecQuery(&BSTR::from("WQL"), &text, flags, None)? };
        let mut objects = Vec::new();
        loop {
            let (mut next, mut count) = ([None], 0);
            unsafe { found.Next(WBEM_INFINITE, &mut next, &mut count) }.ok()?;
            match next {
                [Some(object)] => objects.push(object),
                [None] => return Ok(objects),
            }
        }
    }

    fn get(object: &IWbemClassObject, name: PCWSTR) -> Result<VARIANT> {
        let mut value = VARIANT::default();
        unsafe { object.Get(name, 0, &mut value, None, None)? };
        Ok(value)
    }

    pub fn read() -> Result<Vec<Screen>> {
        let service = connect()?;
        let screen = |object: &IWbemClassObject| -> Result<Screen> {
            let level = get(object, w!("CurrentBrightness"))?.to_string().parse().unwrap_or(0);
            let id = format!("panel:{}", get(object, NAME)?);
            Ok(Screen { id, name: words::pick("Ekran komputera", "Built-in screen").into(), level })
        };
        Ok(query(&service, "WmiMonitorBrightness")?.iter().filter_map(|object| screen(object).ok()).collect())
    }

    pub fn set(name: &str, level: u8) -> Result<()> {
        let service = connect()?;
        let class = BSTR::from("WmiMonitorBrightnessMethods");
        let method = BSTR::from("WmiSetBrightness");
        let objects = query(&service, "WmiMonitorBrightnessMethods")?;
        let object = objects.iter().find(|object| get(object, NAME).is_ok_and(|known| known.to_string() == name));
        let path = BSTR::from(get(object.ok_or(ERROR_NOT_FOUND)?, w!("__PATH"))?.to_string());
        unsafe {
            let (mut definition, mut inputs) = (None, None);
            service.GetObject(&class, Default::default(), None, Some(&mut definition), None)?;
            let definition: IWbemClassObject = definition.ok_or(ERROR_NOT_FOUND)?;
            definition.GetMethod(&method, 0, &mut inputs, &mut None)?;
            let inputs = inputs.ok_or(ERROR_NOT_FOUND)?.SpawnInstance(0)?;
            inputs.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0)?;
            inputs.Put(w!("Brightness"), 0, &VARIANT::from(level), 0)?;
            service.ExecMethod(&path, &method, Default::default(), None, &inputs, None, None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_monitor_scale() {
        assert_eq!((to_percent(100, 100), to_percent(64, 255), to_percent(0, 80)), (100, 25, 0));
        assert_eq!((from_percent(100, 80), from_percent(50, 255), from_percent(0, 100)), (80, 128, 0));
        assert!((0..=100).all(|level| to_percent(from_percent(level, 100), 100) == level));
    }

    #[test]
    fn tells_twin_monitors_apart() {
        let name = |names: &[&str]| -> Vec<String> {
            let screen = |name: &&str| Screen { id: String::new(), name: name.to_string(), level: 0 };
            let mut screens: Vec<Screen> = names.iter().map(screen).collect();
            tell_apart(&mut screens);
            screens.into_iter().map(|screen| screen.name).collect()
        };
        assert_eq!(name(&["A", "B", "A"]), ["A (lewy)", "B", "A (prawy)"]);
        assert_eq!(name(&["A", "A", "A"]), ["A (1)", "A (2)", "A (3)"]);
    }

    #[test]
    fn refuses_unknown_screen() {
        let _com = crate::Com::new();
        assert!(set("nie ma takiego", 50).is_err());
        assert!(set(r"\\.\DISPLAY99:0", 50).is_err());
    }
}
