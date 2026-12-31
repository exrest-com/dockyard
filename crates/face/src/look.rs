//! Styl, tak jak ogłasza go program (zdarzenie `look`, w Ruście `src/look.rs` i `src/style.rs`).

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Edge {
    #[default]
    Bottom,
    Top,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Glass {
    /// Każda grupa ma własne szkło.
    #[default]
    Islands,
    /// Cały pasek to jeden pas.
    Strip,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    #[default]
    Bottom,
    Left,
    Right,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Life {
    #[default]
    None,
    Wave,
    Aurora,
    Light,
    Weather,
}

/// Element paska.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Piece {
    Start,
    Search,
    Assistant,
    Apps,
    Weather,
    Music,
    Github,
    Meters,
    Limits,
    Openbot,
    Notices,
    Tray,
    Status,
    Clock,
    Title,
    Desktop,
}

#[derive(Clone, PartialEq, Debug, Deserialize)]
#[serde(default)]
pub struct Bar {
    pub edge: Edge,
    pub look: Glass,
    pub island: bool,
    pub height: f32,
    pub left: Vec<Piece>,
    pub center: Vec<Piece>,
    pub right: Vec<Piece>,
}

impl Default for Bar {
    fn default() -> Self {
        Bar { edge: Edge::Bottom, look: Glass::Islands, island: false, height: 48.0, left: Vec::new(), center: Vec::new(), right: Vec::new() }
    }
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Widths {
    pub weather: Option<f32>,
    pub music: Option<f32>,
    pub github: Option<f32>,
    pub limits: Option<f32>,
    pub openbot: Option<f32>,
}

#[derive(Clone, PartialEq, Debug, Deserialize)]
#[serde(default)]
pub struct Dock {
    pub apps: bool,
    pub side: Side,
    pub icon: f32,
    pub zoom: f32,
}

impl Default for Dock {
    fn default() -> Self {
        Dock { apps: false, side: Side::Bottom, icon: 32.0, zoom: 1.2 }
    }
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Paints {
    pub accent: Option<String>,
    pub tint: Option<String>,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Colors {
    pub dark: Paints,
    pub light: Paints,
}

#[derive(Clone, PartialEq, Debug, Deserialize)]
#[serde(default)]
pub struct Style {
    pub name: String,
    pub bar: Bar,
    pub widths: Widths,
    pub dock: Dock,
    pub life: Life,
    /// Jak mocno szkło przykrywa tapetę, w procentach.
    pub glass: Option<f32>,
    pub corners: f32,
    pub colors: Colors,
}

impl Default for Style {
    fn default() -> Self {
        Style { name: String::new(), bar: Bar::default(), widths: Widths::default(), dock: Dock::default(), life: Life::None, glass: None, corners: 12.0, colors: Colors::default() }
    }
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Look {
    pub style: Style,
    /// Dok trzyma też otwarte programy.
    pub docked: bool,
    pub launchpad: bool,
    /// Wygląd okna Pliki; `columns` to też okna z kolorowymi guzikami.
    pub explorer: String,
    pub sign: serde_json::Value,
    pub agent: serde_json::Value,
    pub agent_picture: serde_json::Value,
    /// Numer zmiany układu, przy której pasek zjeżdża z ekranu; 0 to zmiana od razu.
    pub shift: u32,
}

impl Look {
    /// Bok ekranu, przy którym stoi dok; zwykła półka jest zawsze na dole.
    pub fn side(&self) -> Side {
        if self.docked { self.style.dock.side } else { Side::Bottom }
    }
    pub fn mac_windows(&self) -> bool {
        self.explorer == "columns"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_styles_are_read() {
        for (name, text) in [("dockyard", include_str!("../../../styles/dockyard.json")), ("macos", include_str!("../../../styles/macos.json")), ("island", include_str!("../../../styles/island.json"))] {
            let style: Style = serde_json::from_str(text).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(!style.bar.left.is_empty() && style.bar.right.contains(&Piece::Clock) || style.bar.center.contains(&Piece::Clock), "{name}");
        }
    }
}
