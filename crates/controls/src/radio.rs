//! Włączanie i wyłączanie Wi-Fi i Bluetooth tak, jak robią to ustawienia Windows.

use crate::Reply;
use windows::{
    core::Result,
    Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState},
    Foundation::TypedEventHandler,
};

const NOT_CHANGED: &str = "Windows nie zmienił tego ustawienia. Spróbuj jeszcze raz.";
const NOT_ALLOWED: &str = "Windows nie pozwala programom włączać i wyłączać Wi-Fi ani Bluetooth. \
     Zezwól na to w Ustawieniach: Prywatność i zabezpieczenia, Sygnały radiowe.";

pub fn find(kind: RadioKind) -> Option<Radio> {
    let find = || -> Result<Option<Radio>> {
        let radios = Radio::GetRadiosAsync()?.get()?;
        Ok(radios.into_iter().find(|radio| radio.Kind().is_ok_and(|k| k == kind)))
    };
    find().ok().flatten()
}

pub fn is_on(radio: &Radio) -> bool {
    radio.State().is_ok_and(|state| state == RadioState::On)
}

pub fn switch(kind: RadioKind, on: bool) -> Reply<()> {
    let radio = find(kind).ok_or("Nie znaleziono tego urządzenia. Mogło zostać odłączone.")?;
    if radio.State().is_ok_and(|state| state == RadioState::Disabled) {
        return Err("To urządzenie jest wyłączone w systemie. Włącz je w Menedżerze urządzeń.".into());
    }
    let change = || {
        let access = Radio::RequestAccessAsync()?.get()?;
        if access != RadioAccessStatus::Allowed {
            return Ok(access);
        }
        radio.SetStateAsync(if on { RadioState::On } else { RadioState::Off })?.get()
    };
    match change().map_err(crate::explain(NOT_CHANGED))? {
        RadioAccessStatus::Allowed => Ok(()),
        RadioAccessStatus::DeniedByUser | RadioAccessStatus::DeniedBySystem => Err(NOT_ALLOWED.into()),
        _ => Err(NOT_CHANGED.into()),
    }
}

/// Nasłuch włączania i wyłączania; działa, dopóki żyje ta wartość.
pub struct Watch(Radio, i64);

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.0.RemoveStateChanged(self.1);
    }
}

pub fn watch(kind: RadioKind, changed: impl Fn() + Send + 'static) -> Option<Watch> {
    let radio = find(kind)?;
    let handler = TypedEventHandler::new(move |_, _| {
        changed();
        Ok(())
    });
    let token = radio.StateChanged(&handler).ok()?;
    Some(Watch(radio, token))
}
