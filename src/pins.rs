//! Pozycje na półce i to, które otwarte programy każda z nich oznacza. Skrót z pulpitu i okno tego samego programu
//! mają różne adresy, a w doku mają być jedną ikoną.

use crate::{config::{Config, Item, Store}, shell::{Com, APPS_FOLDER}};
use serde::Serialize;
use std::{collections::HashMap, ffi::c_void, sync::Mutex, thread};
use tauri::{AppHandle, Emitter, Manager};
use windows::{
    core::{HSTRING, PWSTR},
    Win32::{
        Storage::EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_Link_Arguments, PKEY_Link_TargetParsingPath},
        System::Com::CoTaskMemFree,
        UI::Shell::{IShellItem2, SHCreateItemFromParsingName},
    },
};

#[derive(Clone, Serialize)]
pub struct Pin {
    #[serde(flatten)]
    item: Item,
    /// Małymi literami adresy grup, które ta pozycja zastępuje.
    also: Vec<String>,
}

/// Już ustalone: adres pozycji → adresy grup.
#[derive(Default)]
pub struct Pins(Mutex<HashMap<String, Vec<String>>>);

/// Lista na półkę. Czego jeszcze nie wiadomo, ustala się w tle i dociera następnym zdarzeniem.
pub fn list(app: &AppHandle) -> Vec<Pin> {
    let items = app.state::<Store>().peek(|config| config.items.clone());
    let pins = app.state::<Pins>();
    let mut known = pins.0.lock().unwrap();
    let new: Vec<String> = items.iter().map(|item| item.target.clone()).filter(|target| !known.contains_key(target)).collect();
    known.extend(new.iter().map(|target| (target.clone(), Vec::new())));
    if !new.is_empty() {
        let app = app.clone();
        thread::spawn(move || learn(app, new));
    }
    items.into_iter().map(|item| Pin { also: known.get(&item.target).cloned().unwrap_or_default(), item }).collect()
}

fn learn(app: AppHandle, targets: Vec<String>) {
    let _com = Com::new();
    let found: Vec<_> = targets.into_iter().map(|target| (groups_of(&target), target)).filter(|(also, _)| !also.is_empty()).collect();
    if !found.is_empty() {
        app.state::<Pins>().0.lock().unwrap().extend(found.into_iter().map(|(also, target)| (target, also)));
        let _ = app.emit("items", list(&app));
    }
}

pub fn publish(app: &AppHandle, config: Config) {
    let kept = |target: &String| config.items.iter().any(|item| item.target == *target);
    app.state::<Pins>().0.lock().unwrap().retain(|target, _| kept(target)); // pod tą ścieżką może się pojawić co innego
    let _ = app.emit("items", list(app));
}

/// Pozycja, pod którą stoi ta grupa okien.
pub fn standing_for(app: &AppHandle, group: &str) -> Option<Item> {
    let wanted = group.to_lowercase();
    list(app).into_iter().find(|pin| pin.item.target.to_lowercase() == wanted || pin.also.contains(&wanted)).map(|pin| pin.item)
}

/// Program, do którego prowadzi skrót albo wpis z menu Start: jego plik i identyfikator. Skrót z argumentami otwiera
/// coś konkretnego, na przykład folder w Eksploratorze, więc sam plik programu to za mało, żeby stał za każdym jego oknem.
fn groups_of(target: &str) -> Vec<String> {
    if target.starts_with(r"\\") {
        return Vec::new(); // dysk sieciowy, który nie odpowiada, zatrzymałby resztę
    }
    let read = || unsafe {
        let item: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(target), None).ok()?;
        let aimed = item.GetString(&PKEY_Link_Arguments).ok().map(take).is_some_and(|arguments| !arguments.trim().is_empty());
        let path = item.GetString(&PKEY_Link_TargetParsingPath).ok().map(take).filter(|_| !aimed);
        let id = item.GetString(&PKEY_AppUserModel_ID).ok().map(take).filter(|id| !id.is_empty());
        Some([path, id.map(|id| format!("{APPS_FOLDER}\\{id}"))])
    };
    let own = target.to_lowercase();
    let found = read().into_iter().flatten().flatten().map(|group| group.to_lowercase());
    found.filter(|group| !group.is_empty() && *group != own).collect()
}

fn take(raw: PWSTR) -> String {
    unsafe {
        let text = String::from_utf16_lossy(raw.as_wide());
        CoTaskMemFree(Some(raw.0 as *const c_void));
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Na skrótach z tego komputera, więc tylko na żądanie.
    #[test]
    #[ignore]
    fn shortcuts_lead_to_their_programs() {
        let _com = Com::new();
        let home = std::env::var("USERPROFILE").unwrap();
        let other = std::env::var("SHORTCUTS").ok(); // folder z własnymi skrótami do sprawdzenia
        for folder in [format!("{home}\\Desktop"), "C:\\Users\\Public\\Desktop".into()].into_iter().chain(other) {
            for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                println!("{:?} -> {:?}", entry.file_name(), groups_of(&entry.path().to_string_lossy()));
            }
        }
        for app in crate::shell::list_apps().unwrap().iter().take(25) {
            println!("{} | {} -> {:?}", app.name, app.target, groups_of(&app.target));
        }
    }
}
