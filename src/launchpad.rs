//! Launchpad: wszystkie programy na całym ekranie, na stronach i w folderach. Jest w stylach w rodzaju macOS, w których
//! otwarte programy stoją w doku. To zwykłe okienko (`Popup::Launchpad`), tylko wielkości ekranu; dok zostaje nad nim.

use crate::{center::{self, Part}, config::{Config, Item, Store}, dock, taskbar::Taskbar, win::Screen, Reply};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager};
use windows::Win32::Foundation::RECT;

/// Tak Launchpad nazywa się na półce.
pub const TARGET: &str = "dockyard:launchpad";

pub fn item() -> Item {
    Item { name: "Launchpad".into(), target: TARGET.into() }
}

pub fn icon() -> Vec<u8> {
    include_bytes!("../icons/launchpad.png").to_vec()
}

/// Miejsce w siatce. Kolejność ustala człowiek, a programy, których w niej nie ma, strona dokłada na końcu.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Slot {
    App { target: String },
    Folder { name: String, items: Vec<String> },
}

/// Zły wpis znika sam i nie zabiera reszty układu ani innych ustawień.
pub fn slots_from_file<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<Slot>, D::Error> {
    let Value::Array(slots) = Value::deserialize(from)? else { return Ok(Vec::new()) };
    Ok(slots.into_iter().filter_map(|slot| serde_json::from_value(slot).ok()).collect())
}

/// Bez własnego paska człowiek ma zwykły pulpit Windows, więc Launchpad tam nie pasuje.
pub fn shown(config: &Config) -> bool {
    config.replace_taskbar && config.parts.launchpad && config.look.style().launchpad()
}

pub fn is_on(app: &AppHandle) -> bool {
    app.state::<Store>().peek(shown)
}

/// Które miejsce na ekranie zajmuje. Pasek na dole zostaje odsłonięty, a ten u góry nie, jak w macOS.
pub fn area(app: &AppHandle, screen: &Screen) -> RECT {
    if app.state::<Taskbar>().raised() {
        screen.monitor
    } else {
        RECT { bottom: screen.work.bottom, ..screen.monitor }
    }
}

#[derive(Serialize)]
pub struct State {
    slots: Vec<Slot>,
    /// Tyle pikseli CSS u góry i u dołu ma zostać wolnych. Na dole stoi dok.
    top: f64,
    bottom: f64,
}

#[tauri::command]
pub fn launchpad_state(app: AppHandle) -> State {
    let bottom = if center::is_on(&app, Part::Shelf) { dock::height(&app) } else { 0.0 };
    State { slots: app.state::<Store>().peek(|config| config.launchpad.clone()), top: 0.0, bottom }
}

#[tauri::command]
pub async fn launchpad_save(app: AppHandle, slots: Vec<Slot>) -> Reply<()> {
    app.state::<Store>().update(|config| config.launchpad = slots).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_broken_slot_does_not_take_the_others_with_it() {
        #[derive(Deserialize)]
        struct File(#[serde(deserialize_with = "slots_from_file")] Vec<Slot>);
        let read = |value: Value| serde_json::from_value::<File>(value).unwrap().0;
        let slots = read(json!([{ "target": "a" }, 7, { "name": "Gry" }, { "name": "Gry", "items": ["b", "c"] }]));
        assert_eq!(slots, [Slot::App { target: "a".into() }, Slot::Folder { name: "Gry".into(), items: vec!["b".into(), "c".into()] }]);
        assert_eq!(serde_json::to_value(&slots).unwrap(), json!([{ "target": "a" }, { "name": "Gry", "items": ["b", "c"] }]));
        assert!(read(json!("co?")).is_empty());
    }

    #[test]
    fn launchpad_needs_our_bar_its_switch_and_a_style_with_it() {
        let mut config = Config::default();
        assert!(!shown(&config)); // styl Dockyard ma menu Start
        let mut style = config.look.style().clone();
        style.launcher = Some(crate::style::Launcher::Launchpad);
        config.look = config.look.changed(style);
        assert!(shown(&config));
        assert!(!shown(&Config { replace_taskbar: false, ..config.clone() }));
        config.parts.launchpad = false;
        assert!(!shown(&config));
    }
}
