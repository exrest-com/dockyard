//! Launchpad: wszystkie programy na całym ekranie, na stronach i w folderach. Jest w stylach w rodzaju macOS, w których
//! otwarte programy stoją w doku. To zwykłe okienko (`Popup::Launchpad`), tylko wielkości ekranu; dok zostaje nad nim.

use crate::{center::{self, Part}, config::{Config, Item, Store}, dock::{self, Insets}, taskbar::Taskbar, win::Screen, Reply};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::sync::Mutex;
use crate::events::Emitter;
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

/// Miejsce w siatce. Kolejność ustala człowiek, a programy, których w niej nie ma, widok dokłada na końcu.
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

/// Siatka i wielkość ikon. `None` to „automatycznie”: widok układa wtedy wielkość ekranu.
#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(from = "Value")]
pub struct Grid {
    /// W pikselach logicznych. Widok zmniejsza ikony, które nie zmieściłyby się w siatce.
    icon: Option<u16>,
    cols: Option<u8>,
    rows: Option<u8>,
}

/// Każda liczba, z pliku i od widoku, przechodzi przez te granice, a to, co liczbą nie jest, znaczy „automatycznie”.
/// Granice zna też `face::launchpad::grid`.
impl From<Value> for Grid {
    fn from(from: Value) -> Self {
        let within = |name: &str, low: f64, high: f64| from[name].as_f64().map(|value| value.round().clamp(low, high));
        Self {
            icon: within("icon", 48.0, 128.0).map(|icon| icon as u16),
            cols: within("cols", 3.0, 12.0).map(|cols| cols as u8),
            rows: within("rows", 2.0, 8.0).map(|rows| rows as u8),
        }
    }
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

/// Siatka i miejsce, w którym ma się zmieścić. Centrum rysuje z tego podgląd.
#[derive(Serialize)]
pub struct Room {
    grid: Grid,
    /// Tyle pikseli CSS przy krawędziach ma zostać wolnych. Przy jednej z nich stoi dok.
    top: f64,
    #[serde(flatten)]
    dock: Insets,
}

#[derive(Serialize)]
pub struct State {
    slots: Vec<Slot>,
    #[serde(flatten)]
    room: Room,
}

pub fn launchpad_state(app: AppHandle) -> State {
    State { slots: app.state::<Store>().peek(|config| config.launchpad.clone()), room: launchpad_grid_kept(app) }
}

pub fn launchpad_grid_kept(app: AppHandle) -> Room {
    let dock = if center::is_on(&app, Part::Shelf) { dock::insets(&app) } else { Insets::default() };
    Room { grid: app.state::<Store>().peek(|config| config.launchpad_grid), top: 0.0, dock }
}

/// Zapisuje siatkę i rozsyła ją, żeby Launchpad i centrum pokazywały to samo.
pub async fn launchpad_grid(app: AppHandle, grid: Grid) -> Reply<Grid> {
    static TURN: Mutex<()> = Mutex::new(()); // jako ostatnia ma się rozejść ta, która została zapisana
    let _turn = TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    app.state::<Store>().update(|config| config.launchpad_grid = grid)?;
    let _ = app.emit("launchpad-grid", grid);
    Ok(grid)
}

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
    fn a_grid_always_stays_within_limits() {
        let read = |value: Value| serde_json::from_value::<Grid>(value).unwrap();
        let grid = |icon, cols, rows| Grid { icon, cols, rows };
        assert_eq!(read(json!({ "icon": 64, "cols": 9, "rows": 4 })), grid(Some(64), Some(9), Some(4)));
        assert_eq!(read(json!({ "icon": 9000, "cols": -1, "rows": 1.6 })), grid(Some(128), Some(3), Some(2)));
        assert_eq!(read(json!({ "icon": 0, "cols": 1e300, "rows": 99 })), grid(Some(48), Some(12), Some(8)));
        assert_eq!(read(json!({ "icon": null, "rows": 3 })), grid(None, None, Some(3)));
        assert_eq!(read(json!({ "icon": "duże", "cols": 5, "rows": [2] })), grid(None, Some(5), None)); // zły wpis nie zabiera reszty
        for broken in [json!(7), json!("co?"), json!([1, 2]), json!(null)] {
            assert_eq!(read(broken), Grid::default());
        }
    }

    #[test]
    fn a_grid_survives_a_restart_and_does_not_harm_other_settings() {
        let read = |value: Value| serde_json::from_value::<Config>(value).unwrap();
        assert_eq!(read(json!({})).launchpad_grid, Grid::default());
        let config = read(json!({ "always_visible": true, "launchpad": [{ "target": "a" }], "launchpad_grid": "co?" }));
        assert!(config.always_visible && config.launchpad.len() == 1 && config.launchpad_grid == Grid::default());
        let grid = Grid { icon: Some(72), cols: None, rows: Some(4) };
        let saved = serde_json::to_value(Config { launchpad_grid: grid, ..Config::default() }).unwrap();
        assert_eq!(saved["launchpad_grid"], json!({ "icon": 72, "cols": null, "rows": 4 }));
        assert_eq!(read(saved).launchpad_grid, grid);
    }

    #[test]
    fn our_window_reads_the_layout_and_gives_it_back() {
        let slots = vec![Slot::App { target: "a".into() }, Slot::Folder { name: "Gry".into(), items: vec!["b".into()] }];
        let grid = Grid { icon: Some(72), cols: None, rows: Some(4) };
        let state = State { slots: slots.clone(), room: Room { grid, top: 1.0, dock: Insets { bottom: 76.0, left: 2.0, right: 3.0 } } };
        let read = crate::bars::to::<face::launchpad::State>(&state).unwrap();
        assert_eq!((read.top, read.bottom, read.left, read.right), (1.0, 76.0, 2.0, 3.0));
        assert_eq!(crate::bars::to::<Vec<Slot>>(&read.slots), Some(slots));
        assert_eq!(crate::bars::to::<Grid>(&read.grid), Some(grid));
    }

    /// Te nazwy czyta widok.
    #[test]
    fn the_page_gets_the_grid_next_to_the_slots() {
        let room = Room { grid: Grid { cols: Some(6), ..Grid::default() }, top: 0.0, dock: Insets { bottom: 76.0, ..Insets::default() } };
        let state = serde_json::to_value(State { slots: Vec::new(), room }).unwrap();
        assert_eq!(state, json!({ "slots": [], "grid": { "icon": null, "cols": 6, "rows": null }, "top": 0.0, "bottom": 76.0, "left": 0.0, "right": 0.0 }));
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
