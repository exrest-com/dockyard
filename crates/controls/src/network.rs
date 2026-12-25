//! Jak komputer jest połączony z internetem.

pub use crate::wifi::{join, scan, switch, Network, Wifi};

use crate::{
    radio,
    wifi::{self, Ear},
};
use serde::Serialize;
use windows::{
    core::{Result, GUID},
    Devices::Radios::RadioKind,
    Networking::Connectivity::{
        ConnectionProfile, NetworkConnectivityLevel, NetworkInformation, NetworkStatusChangedEventHandler,
    },
    Win32::NetworkManagement::IpHelper::{ConvertInterfaceGuidToLuid, GetIfEntry2, MIB_IF_ROW2},
};

/// Rodzaje kart według rejestru IANA.
const ETHERNET: u32 = 6;
const WIRELESS: u32 = 71;
const MOBILE: [u32; 2] = [243, 244];
/// Bit `HardwareInterface` w opisie karty.
const HARDWARE: u8 = 1;

#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct Net {
    pub kind: Kind,
    pub name: String,
    pub access: Access,
    /// Nazwa połączenia VPN, przez które idzie ruch.
    pub vpn: Option<String>,
    pub wifi: Option<Wifi>,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Wifi,
    Wired,
    Mobile,
    None,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Access {
    None,
    /// Jest sieć, ale bez internetu.
    Local,
    /// Trzeba się jeszcze zalogować na stronie sieci, np. w hotelu.
    Portal,
    Internet,
}

#[derive(Clone, Debug, PartialEq)]
struct Link {
    /// `None` to tunel VPN i inne karty bez własnego kabla czy anteny.
    kind: Option<Kind>,
    /// Prawdziwa karta, a nie wirtualna, jaką zakłada np. WSL.
    hardware: bool,
    name: String,
    access: Access,
}

pub fn read() -> Net {
    let main = NetworkInformation::GetInternetConnectionProfile().and_then(|profile| link(&profile)).ok();
    let all = || -> Result<Vec<Link>> {
        let profiles = NetworkInformation::GetConnectionProfiles()?;
        Ok(profiles.into_iter().filter_map(|profile| link(&profile).ok()).collect())
    };
    choose(main, all().unwrap_or_default(), wifi::read())
}

fn link(profile: &ConnectionProfile) -> Result<Link> {
    let adapter = profile.NetworkAdapter()?;
    let kind = match adapter.IanaInterfaceType()? {
        ETHERNET => Some(Kind::Wired),
        WIRELESS => Some(Kind::Wifi),
        kind if MOBILE.contains(&kind) => Some(Kind::Mobile),
        _ => None,
    };
    let access = match profile.GetNetworkConnectivityLevel()? {
        NetworkConnectivityLevel::InternetAccess => Access::Internet,
        NetworkConnectivityLevel::ConstrainedInternetAccess => Access::Portal,
        NetworkConnectivityLevel::LocalAccess => Access::Local,
        _ => Access::None,
    };
    let hardware = adapter.NetworkAdapterId().is_ok_and(|id| is_hardware(&id));
    Ok(Link { kind, hardware, name: profile.ProfileName()?.to_string(), access })
}

fn is_hardware(card: &GUID) -> bool {
    let mut row = MIB_IF_ROW2::default();
    unsafe {
        ConvertInterfaceGuidToLuid(card, &mut row.InterfaceLuid).is_ok()
            && GetIfEntry2(&mut row).is_ok()
            && row.InterfaceAndOperStatusFlags._bitfield & HARDWARE != 0
    }
}

/// Gdy ruch idzie przez VPN, pokazujemy też kabel lub Wi-Fi, które go niosą.
fn choose(main: Option<Link>, all: Vec<Link>, wifi: Option<Wifi>) -> Net {
    let carrier = || {
        let real = all.iter().filter(|link| link.kind.is_some() && link.access != Access::None);
        real.max_by_key(|link| (link.access, link.hardware)).cloned()
    };
    let vpn = main.as_ref().filter(|link| link.kind.is_none()).map(|link| link.name.clone());
    let access = main.as_ref().map(|link| link.access);
    let shown = main.filter(|link| link.kind.is_some()).or_else(carrier);
    match shown {
        Some(link) => Net {
            kind: link.kind.unwrap_or(Kind::None),
            name: link.name,
            access: access.unwrap_or(link.access),
            vpn,
            wifi,
        },
        None => Net { kind: Kind::None, name: String::new(), access: access.unwrap_or(Access::None), vpn, wifi },
    }
}

/// Nasłuch działa, dopóki żyje ta wartość.
pub struct Watch {
    status: Option<i64>,
    _wifi: Option<Ear>,
    _radio: Option<radio::Watch>,
}

pub fn watch(changed: impl Fn() + Clone + Send + Sync + 'static) -> Watch {
    let (_wifi, _radio) = (wifi::watch(changed.clone()), radio::watch(RadioKind::WiFi, changed.clone()));
    let handler = NetworkStatusChangedEventHandler::new(move |_| {
        changed();
        Ok(())
    });
    Watch { status: NetworkInformation::NetworkStatusChanged(&handler).ok(), _wifi, _radio }
}

impl Drop for Watch {
    fn drop(&mut self) {
        if let Some(token) = self.status {
            let _ = NetworkInformation::RemoveNetworkStatusChanged(token);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(kind: Option<Kind>, name: &str, access: Access) -> Link {
        Link { kind, hardware: !name.starts_with("vEthernet"), name: name.into(), access }
    }

    #[test]
    fn shows_carrier_of_vpn() {
        let tunnel = link(None, "Firma", Access::Internet);
        let all = vec![
            link(Some(Kind::Wired), "Wirtualna", Access::Local),
            tunnel.clone(),
            link(Some(Kind::Wifi), "Dom", Access::Internet),
            link(Some(Kind::Mobile), "Telefon", Access::None),
            link(Some(Kind::Wired), "vEthernet (WSL)", Access::Internet),
        ];
        let net = choose(Some(tunnel), all, None);
        assert_eq!((net.kind, net.name.as_str(), net.vpn.as_deref()), (Kind::Wifi, "Dom", Some("Firma")));
    }

    #[test]
    fn describes_missing_internet() {
        let local = link(Some(Kind::Wired), "Sieć", Access::Local);
        assert_eq!(choose(None, vec![local], None).access, Access::Local);
        let net = choose(None, Vec::new(), None);
        assert_eq!((net.kind, net.access), (Kind::None, Access::None));
    }
}
