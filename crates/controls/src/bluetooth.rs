//! Bluetooth: włącznik i sparowane urządzenia.

use crate::{radio, Reply};
use serde::Serialize;
use windows::{
    core::{h, IInspectable, Interface, Result, RuntimeType, HSTRING},
    Devices::{
        Bluetooth::{BluetoothDevice, BluetoothLEDevice},
        Enumeration::{DeviceInformation, DeviceInformationKind, DeviceWatcher},
        Radios::RadioKind,
    },
    Foundation::{IReference, TypedEventHandler},
};
use windows_collections::IIterable;

const CONNECTED: &HSTRING = h!("System.Devices.Aep.IsConnected");

#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct Bluetooth {
    pub on: bool,
    pub devices: Vec<Device>,
}

#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct Device {
    pub name: String,
    pub connected: bool,
}

/// Puste, gdy komputer nie ma Bluetooth.
pub fn read() -> Option<Bluetooth> {
    let on = radio::is_on(&radio::find(RadioKind::Bluetooth)?);
    let selectors = if on { selectors() } else { Vec::new() };
    let found = selectors.iter().filter_map(|selector| paired(selector).ok()).flatten();
    Some(Bluetooth { on, devices: merge(found) })
}

pub fn switch(on: bool) -> Reply<()> {
    radio::switch(RadioKind::Bluetooth, on)
}

/// Zwykły Bluetooth i jego energooszczędna odmiana to w Windows dwa osobne światy.
fn selectors() -> Vec<HSTRING> {
    let both = [
        BluetoothDevice::GetDeviceSelectorFromPairingState(true),
        BluetoothLEDevice::GetDeviceSelectorFromPairingState(true),
    ];
    both.into_iter().flatten().collect()
}

fn properties() -> IIterable<HSTRING> {
    vec![CONNECTED.clone()].into()
}

fn paired(selector: &HSTRING) -> Result<Vec<Device>> {
    let kind = DeviceInformationKind::AssociationEndpoint;
    let found = DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(selector, &properties(), kind)?.get()?;
    let device = |info: DeviceInformation| -> Result<Device> {
        let connected = info.Properties()?.Lookup(CONNECTED).and_then(|value: IInspectable| {
            value.cast::<IReference<bool>>()?.Value()
        });
        Ok(Device { name: info.Name()?.to_string(), connected: connected.unwrap_or(false) })
    };
    Ok(found.into_iter().filter_map(|info| device(info).ok()).collect())
}

/// Słuchawki potrafią być naraz na obu listach.
fn merge(found: impl Iterator<Item = Device>) -> Vec<Device> {
    let mut devices: Vec<Device> = Vec::new();
    for device in found.filter(|device| !device.name.trim().is_empty()) {
        match devices.iter_mut().find(|known| known.name == device.name) {
            Some(known) => known.connected |= device.connected,
            None => devices.push(device),
        }
    }
    devices.sort_by_key(|device| (!device.connected, device.name.to_lowercase()));
    devices
}

fn relay<T: RuntimeType + 'static>(changed: impl Fn() + Send + 'static) -> TypedEventHandler<DeviceWatcher, T> {
    TypedEventHandler::new(move |_, _| {
        changed();
        Ok(())
    })
}

/// Nasłuch działa, dopóki żyje ta wartość.
pub struct Watch {
    _radio: Option<radio::Watch>,
    watchers: Vec<DeviceWatcher>,
}

pub fn watch(changed: impl Fn() + Clone + Send + Sync + 'static) -> Watch {
    let start = |selector: &HSTRING| -> Result<DeviceWatcher> {
        let kind = DeviceInformationKind::AssociationEndpoint;
        let watcher = DeviceInformation::CreateWatcherWithKindAqsFilterAndAdditionalProperties(selector, &properties(), kind)?;
        watcher.Added(&relay(changed.clone()))?;
        watcher.Updated(&relay(changed.clone()))?;
        watcher.Removed(&relay(changed.clone()))?;
        watcher.Start()?;
        Ok(watcher)
    };
    let watchers = selectors().iter().filter_map(|selector| start(selector).ok()).collect();
    Watch { _radio: radio::watch(RadioKind::Bluetooth, changed), watchers }
}

impl Drop for Watch {
    fn drop(&mut self) {
        for watcher in &self.watchers {
            let _ = watcher.Stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_both_kinds() {
        let device = |name: &str, connected| Device { name: name.into(), connected };
        let found = [device("Mysz", false), device("Słuchawki", false), device("", true), device("Słuchawki", true)];
        assert_eq!(merge(found.into_iter()), [device("Słuchawki", true), device("Mysz", false)]);
    }
}
