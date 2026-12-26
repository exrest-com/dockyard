//! Sieci bezprzewodowe w zasięgu i łączenie z tymi, które Windows już zna.

use crate::{radio, text, Reply};
use serde::Serialize;
use std::{ffi::c_void, mem::offset_of, ops::Deref, ptr, sync::mpsc::channel, time::Duration};
use windows::{
    core::{GUID, HSTRING, PCWSTR},
    Devices::Radios::RadioKind,
    Win32::{
        Foundation::{ERROR_ACCESS_DENIED, HANDLE},
        NetworkManagement::WiFi::{
            dot11_BSS_type_any, wlan_connection_mode_profile, wlan_notification_acm_connection_complete,
            wlan_notification_acm_connection_start, wlan_notification_acm_disconnected,
            wlan_notification_acm_interface_arrival, wlan_notification_acm_interface_removal,
            wlan_notification_acm_scan_complete, wlan_notification_acm_scan_list_refresh, WlanCloseHandle,
            WlanConnect, WlanEnumInterfaces, WlanFreeMemory, WlanGetAvailableNetworkList, WlanOpenHandle,
            WlanRegisterNotification, WlanScan, L2_NOTIFICATION_DATA, WLAN_AVAILABLE_NETWORK,
            WLAN_AVAILABLE_NETWORK_CONNECTED, WLAN_AVAILABLE_NETWORK_HAS_PROFILE, WLAN_AVAILABLE_NETWORK_LIST,
            WLAN_CONNECTION_NOTIFICATION_DATA, WLAN_CONNECTION_PARAMETERS, WLAN_INTERFACE_INFO_LIST,
            WLAN_NOTIFICATION_ACM, WLAN_NOTIFICATION_SOURCE_ACM,
        },
    },
};

// Pakiet `windows` deklaruje bufor jako tylko do czytania, choć Windows do niego pisze.
#[link(name = "wlanapi", kind = "raw-dylib")]
extern "system" {
    fn WlanReasonCodeToString(reason: u32, size: u32, buffer: *mut u16, reserved: *const c_void) -> u32;
}

const VERSION: u32 = 2;
const PATIENCE: Duration = Duration::from_secs(25);

#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct Wifi {
    pub on: bool,
    /// Windows pokazuje listę sieci tylko programom z dostępem do lokalizacji.
    pub blocked: bool,
    pub networks: Vec<Network>,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize)]
pub struct Network {
    pub name: String,
    pub signal: u8,
    pub secured: bool,
    pub connected: bool,
    /// Windows zna już tę sieć i jej hasło.
    pub known: bool,
    #[serde(skip)]
    profile: String,
}

/// Puste, gdy komputer nie ma karty Wi-Fi.
pub fn read() -> Option<Wifi> {
    let wlan = Wlan::open()?;
    let card = wlan.card()?;
    let on = radio::find(RadioKind::WiFi).is_none_or(|radio| radio::is_on(&radio));
    let found = if on { wlan.networks(&card) } else { Ok(Vec::new()) };
    Some(Wifi { on, blocked: found == Err(ERROR_ACCESS_DENIED.0), networks: found.unwrap_or_default() })
}

/// Prosi kartę o rozejrzenie się; wynik ogłosi nasłuch.
pub fn scan() {
    if let Some((wlan, card)) = Wlan::open().and_then(|wlan| wlan.card().map(|card| (wlan, card))) {
        unsafe { WlanScan(wlan.0, &card, None, None, None) };
    }
}

pub fn switch(on: bool) -> Reply<()> {
    radio::switch(RadioKind::WiFi, on)
}

/// Łączy z zapamiętaną siecią i czeka na wynik.
pub fn join(name: &str) -> Reply<()> {
    let missing = words::pick("Nie znaleziono karty Wi-Fi.", "No Wi-Fi adapter was found.");
    let wlan = Wlan::open().ok_or(missing)?;
    let card = wlan.card().ok_or(missing)?;
    let network = wlan.networks(&card).unwrap_or_default().into_iter().find(|network| network.name == name);
    let network = network.ok_or_else(|| words::say!("Sieć „{name}” zniknęła z zasięgu.", "The network “{name}” is out of range."))?;
    if !network.known {
        return Err(words::say!(
            "Windows nie zna jeszcze hasła do sieci „{name}”. Połącz się z nią w ustawieniach.",
            "Windows does not know the password for “{name}” yet. Connect to it in Settings."
        ));
    }

    let (sender, results) = channel();
    let wanted = (card, network.profile.clone());
    let ear = Ear::new(move |heard| {
        // W tym samym czasie Windows może sam łączyć inną kartę albo inną sieć.
        if let Some(attempt) = heard.filter(|attempt| (attempt.card, &attempt.profile) == (wanted.0, &wanted.1)) {
            let _ = sender.send(attempt.reason);
        }
    });
    let _ear = ear.ok_or_else(|| {
        words::pick("Usługa Wi-Fi w Windows nie odpowiada.", "The Windows Wi-Fi service is not responding.")
    })?;
    let profile = HSTRING::from(&network.profile);
    let request = WLAN_CONNECTION_PARAMETERS {
        wlanConnectionMode: wlan_connection_mode_profile,
        strProfile: PCWSTR(profile.as_ptr()),
        dot11BssType: dot11_BSS_type_any,
        ..Default::default()
    };
    let code = unsafe { WlanConnect(wlan.0, &card, &request, None) };
    if code != 0 {
        eprintln!("łączenie z Wi-Fi: błąd {code}");
        return Err(words::say!(
            "Windows nie zaczął łączyć się z siecią „{name}”.",
            "Windows did not start connecting to “{name}”."
        ));
    }
    match results.recv_timeout(PATIENCE) {
        Ok(0) => Ok(()),
        Ok(reason) => {
            let why = describe(reason);
            let told = words::say!("Nie udało się połączyć z siecią „{name}”. {why}", "Could not connect to “{name}”. {why}");
            Err(told.trim_end().into())
        }
        Err(_) => Err(words::say!("Sieć „{name}” nie odpowiada.", "The network “{name}” is not responding.")),
    }
}

/// Powód słowami Windows, w języku systemu.
fn describe(reason: u32) -> String {
    let mut buffer = [0u16; 512];
    match unsafe { WlanReasonCodeToString(reason, buffer.len() as u32, buffer.as_mut_ptr(), ptr::null()) } {
        0 => text(&buffer),
        _ => String::new(),
    }
}

/// Ta sama sieć pojawia się osobno z profilem i bez niego, a także na kilku nadajnikach.
fn merge(found: impl Iterator<Item = Network>) -> Vec<Network> {
    let mut networks: Vec<Network> = Vec::new();
    for network in found.filter(|network| !network.name.trim().is_empty()) {
        let Some(known) = networks.iter_mut().find(|other| other.name == network.name) else {
            networks.push(network);
            continue;
        };
        known.signal = known.signal.max(network.signal);
        known.connected |= network.connected;
        known.secured |= network.secured;
        if network.known && !known.known {
            (known.known, known.profile) = (true, network.profile);
        }
    }
    networks.sort_by_key(|n| (!n.connected, !n.known, std::cmp::Reverse(n.signal), n.name.to_lowercase()));
    networks
}

fn network(raw: &WLAN_AVAILABLE_NETWORK) -> Network {
    let ssid = &raw.dot11Ssid;
    let len = (ssid.uSSIDLength as usize).min(ssid.ucSSID.len());
    Network {
        name: String::from_utf8_lossy(&ssid.ucSSID[..len]).into_owned(),
        signal: raw.wlanSignalQuality.min(100) as u8,
        secured: raw.bSecurityEnabled.as_bool(),
        connected: raw.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0,
        known: raw.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE != 0,
        profile: text(&raw.strProfileName),
    }
}

/* ---- usługa Wi-Fi ---- */

struct Wlan(HANDLE);

impl Wlan {
    fn open() -> Option<Self> {
        let (mut version, mut handle) = (0, HANDLE::default());
        let code = unsafe { WlanOpenHandle(VERSION, None, &mut version, &mut handle) };
        (code == 0).then_some(Wlan(handle))
    }

    fn card(&self) -> Option<GUID> {
        let mut list = Shared::<WLAN_INTERFACE_INFO_LIST>(ptr::null_mut());
        if unsafe { WlanEnumInterfaces(self.0, None, &mut list.0) } != 0 || list.0.is_null() {
            return None;
        }
        (list.dwNumberOfItems > 0).then(|| list.InterfaceInfo[0].InterfaceGuid)
    }

    /// Błąd to kod Windows.
    fn networks(&self, card: &GUID) -> Result<Vec<Network>, u32> {
        let mut list = Shared::<WLAN_AVAILABLE_NETWORK_LIST>(ptr::null_mut());
        let code = unsafe { WlanGetAvailableNetworkList(self.0, card, 0, None, &mut list.0) };
        if code != 0 || list.0.is_null() {
            return Err(code);
        }
        // Tablica jest dłuższa, niż mówi jej typ, więc bierzemy ją po surowym wskaźniku.
        let found = unsafe {
            let first = ptr::addr_of!((*list.0).Network).cast::<WLAN_AVAILABLE_NETWORK>();
            std::slice::from_raw_parts(first, list.dwNumberOfItems as usize)
        };
        Ok(merge(found.iter().map(network)))
    }
}

impl Drop for Wlan {
    fn drop(&mut self) {
        unsafe { WlanCloseHandle(self.0, None) };
    }
}

/// Pamięć przydzielona przez usługę Wi-Fi.
struct Shared<T>(*mut T);

impl<T> Deref for Shared<T> {
    type Target = T;
    fn deref(&self) -> &T {
        unsafe { &*self.0 }
    }
}

impl<T> Drop for Shared<T> {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { WlanFreeMemory(self.0 as *const c_void) }
        }
    }
}

/* ---- powiadomienia ---- */

/// Zakończona próba połączenia.
#[derive(Debug, PartialEq)]
struct Attempt {
    card: GUID,
    profile: String,
    /// Zero oznacza sukces.
    reason: u32,
}

/// Dostaje próbę połączenia, a przy każdej innej zmianie nic.
type Listener = Box<dyn Fn(Option<Attempt>) + Send + Sync>;

/// Nasłuch działa, dopóki żyje ta wartość.
pub struct Ear {
    wlan: Option<Wlan>,
    listener: *mut Listener,
}

unsafe impl Send for Ear {}

impl Ear {
    fn new(listener: impl Fn(Option<Attempt>) + Send + Sync + 'static) -> Option<Self> {
        let wlan = Wlan::open()?;
        let handle = wlan.0;
        let listener = Box::into_raw(Box::new(Box::new(listener) as Listener));
        let ear = Ear { wlan: Some(wlan), listener };
        let source = WLAN_NOTIFICATION_SOURCE_ACM;
        let code = unsafe {
            WlanRegisterNotification(handle, source, true, Some(hear), Some(listener as *const c_void), None, None)
        };
        (code == 0).then_some(ear)
    }
}

impl Drop for Ear {
    fn drop(&mut self) {
        // Zamknięcie czeka na trwające wywołanie `hear`, więc dopiero po nim wolno zwolnić pamięć.
        self.wlan.take();
        drop(unsafe { Box::from_raw(self.listener) });
    }
}

unsafe fn attempt(data: &L2_NOTIFICATION_DATA) -> Option<Attempt> {
    // Na końcu jest tekst zmiennej długości, więc danych bywa mniej, niż mówi typ.
    let whole = data.dwDataSize as usize >= offset_of!(WLAN_CONNECTION_NOTIFICATION_DATA, strProfileXml);
    let details = data.pData.cast::<WLAN_CONNECTION_NOTIFICATION_DATA>();
    (whole && !details.is_null()).then(|| Attempt {
        card: data.InterfaceGuid,
        profile: text(&ptr::addr_of!((*details).strProfileName).read_unaligned()),
        reason: ptr::addr_of!((*details).wlanReasonCode).read_unaligned(),
    })
}

unsafe extern "system" fn hear(data: *mut L2_NOTIFICATION_DATA, listener: *mut c_void) {
    let (data, listener) = (&*data, &*(listener as *const Listener));
    match WLAN_NOTIFICATION_ACM(data.NotificationCode as i32) {
        code if code == wlan_notification_acm_connection_complete => listener(attempt(data)),
        code if [
            wlan_notification_acm_connection_start,
            wlan_notification_acm_disconnected,
            wlan_notification_acm_interface_arrival,
            wlan_notification_acm_interface_removal,
            wlan_notification_acm_scan_complete,
            wlan_notification_acm_scan_list_refresh,
        ]
        .contains(&code) =>
        {
            listener(None)
        }
        _ => {}
    }
}

/// Zmiany listy sieci, połączenia i samej karty.
pub fn watch(changed: impl Fn() + Send + Sync + 'static) -> Option<Ear> {
    Ear::new(move |_| changed())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(name: &str, signal: u8, known: bool) -> Network {
        let profile = if known { format!("profil {name}") } else { String::new() };
        Network { name: name.into(), signal, known, profile, ..Default::default() }
    }

    #[test]
    fn merges_repeated_networks() {
        let connected = Network { connected: true, ..seen("Dom", 60, true) };
        let found = [seen("Sąsiad", 90, false), seen("Dom", 80, false), seen("", 99, false), seen("Praca", 20, true), connected];
        let networks = merge(found.into_iter());
        let names: Vec<&str> = networks.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["Dom", "Praca", "Sąsiad"]);
        assert_eq!((networks[0].signal, networks[0].profile.as_str()), (80, "profil Dom"));
        assert!(networks[0].connected && networks[0].known);
    }

    #[test]
    fn reads_raw_network() {
        let mut raw = WLAN_AVAILABLE_NETWORK { wlanSignalQuality: 130, dwFlags: 2, ..Default::default() };
        raw.dot11Ssid.uSSIDLength = 5;
        raw.dot11Ssid.ucSSID[..5].copy_from_slice("Łódź!".as_bytes().get(..5).unwrap());
        let network = network(&raw);
        assert!(network.name.starts_with("Łó"));
        assert_eq!((network.signal, network.known, network.connected), (100, true, false));
    }

    #[test]
    fn tells_whose_attempt_ended() {
        let mut details = WLAN_CONNECTION_NOTIFICATION_DATA { wlanReasonCode: 7, ..Default::default() };
        "Dom".encode_utf16().enumerate().for_each(|(i, c)| details.strProfileName[i] = c);
        let mut data = L2_NOTIFICATION_DATA {
            InterfaceGuid: GUID::from_u128(5),
            dwDataSize: size_of::<WLAN_CONNECTION_NOTIFICATION_DATA>() as u32,
            pData: &mut details as *mut _ as *mut c_void,
            ..Default::default()
        };
        let ended = Attempt { card: GUID::from_u128(5), profile: "Dom".into(), reason: 7 };
        assert_eq!(unsafe { attempt(&data) }, Some(ended));
        data.dwDataSize = 4;
        assert_eq!(unsafe { attempt(&data) }, None);
    }

    #[test]
    fn explains_reasons_in_words() {
        const WRONG_KEY: u32 = 0x00048005;
        assert!(!describe(WRONG_KEY).is_empty());
    }
}
