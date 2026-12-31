//! Pełny styl, taki jak w pliku i w `src/style.rs`: stąd wraca do programu, więc ma też pola, których sam wygląd nie potrzebuje.

use crate::look::{self, Edge, Glass, Life, Look, Piece, Side};
use canvas::color::Color;
use serde::{Deserialize, Serialize};
use words::pick;

/// Części paska w tej kolejności: lewa, środek i prawa.
pub const AREAS: usize = 3;

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Bar {
    pub edge: Edge,
    pub look: Glass,
    pub island: bool,
    pub height: f64,
    pub left: Vec<Piece>,
    pub center: Vec<Piece>,
    pub right: Vec<Piece>,
}

impl Bar {
    pub fn area(&self, at: usize) -> &Vec<Piece> {
        [&self.left, &self.center, &self.right][at]
    }
    pub fn area_mut(&mut self, at: usize) -> &mut Vec<Piece> {
        [&mut self.left, &mut self.center, &mut self.right][at]
    }
    pub fn all(&self) -> impl Iterator<Item = Piece> + '_ {
        self.left.iter().chain(&self.center).chain(&self.right).copied()
    }
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Widths {
    pub weather: Option<f64>,
    pub music: Option<f64>,
    pub github: Option<f64>,
    pub limits: Option<f64>,
    pub openbot: Option<f64>,
}

impl Widths {
    fn slot(&mut self, piece: Piece) -> Option<&mut Option<f64>> {
        Some(match piece {
            Piece::Weather => &mut self.weather,
            Piece::Music => &mut self.music,
            Piece::Github => &mut self.github,
            Piece::Limits => &mut self.limits,
            Piece::Openbot => &mut self.openbot,
            _ => return None,
        })
    }
    pub fn get(&self, piece: Piece) -> Option<f64> {
        self.clone().slot(piece).and_then(|slot| *slot)
    }
    pub fn set(&mut self, piece: Piece, width: Option<f64>) {
        if let Some(slot) = self.slot(piece) {
            *slot = width;
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Dock {
    pub apps: bool,
    pub side: Side,
    pub icon: f64,
    pub zoom: f64,
}

impl Default for Dock {
    fn default() -> Self {
        Dock { apps: false, side: Side::Bottom, icon: 32.0, zoom: 1.2 }
    }
}

/// Co otwiera klawisz Win i przycisk programów.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Launcher {
    #[default]
    Menu,
    Launchpad,
}

/// Wygląd okien.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Files {
    #[default]
    Tiles,
    Columns,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Paints {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tint: Option<String>,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Colors {
    pub dark: Paints,
    pub light: Paints,
}

impl Colors {
    pub fn of(&self, light: bool) -> &Paints {
        if light { &self.light } else { &self.dark }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    pub format: u32,
    pub name: String,
    pub author: String,
    pub about: String,
    pub bar: Bar,
    pub widths: Widths,
    pub dock: Dock,
    pub launcher: Option<Launcher>,
    pub files: Option<Files>,
    pub life: Life,
    pub glass: Option<f64>,
    pub corners: f64,
    pub colors: Colors,
}

impl Default for Style {
    fn default() -> Self {
        Style {
            format: 1, name: String::new(), author: String::new(), about: String::new(), bar: Bar { height: 48.0, ..Bar::default() }, widths: Widths::default(), dock: Dock::default(), launcher: None, files: None, life: Life::None,
            glass: None, corners: 12.0, colors: Colors::default(),
        }
    }
}

/// Jeden ze stylów do wyboru.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub id: String,
    /// Zapisany przez człowieka, więc da się go usunąć.
    pub own: bool,
    pub style: Style,
}

/// Plik, którego nie dało się wczytać.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Flaw {
    pub file: String,
    pub reason: String,
}

/// Odpowiedź każdego z poleceń `styles_*`.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct State {
    pub style: Style,
    /// Styl, z którego wyszły zmiany.
    pub base: String,
    pub changed: bool,
    pub docked: bool,
    pub styles: Vec<Kept>,
    pub broken: Vec<Flaw>,
}

/// Czego styl nie podaje, tak jak w `Theme`: akcent, nalot i krycie szkła.
const PLAIN: [(&str, &str, f64); 2] = [("#4fb0fe", "#141417", 76.0), ("#0f6fd0", "#fafafb", 80.0)];

/// Z czego są pasek i okienka.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Material {
    /// Zwykłe szkło bierze krycie i kolor ze stylu.
    Glass,
    Graphite,
    Black,
}

impl Material {
    pub const ALL: [Material; 3] = [Material::Glass, Material::Graphite, Material::Black];
    pub fn name(self, light: bool) -> &'static str {
        match (self, light) {
            (Material::Glass, _) => pick("Szkło", "Glass"),
            (Material::Graphite, false) => pick("Grafit", "Graphite"),
            (Material::Graphite, true) => pick("Perła", "Pearl"),
            (Material::Black, false) => pick("Czerń", "Black"),
            (Material::Black, true) => pick("Biel", "White"),
        }
    }
    /// Krycie i nalot na ciemne i na jasne okna.
    fn made_of(self) -> Option<(f64, [&'static str; 2])> {
        match self {
            Material::Glass => None,
            Material::Graphite => Some((94.0, ["#181a20", "#e6e9ee"])),
            Material::Black => Some((100.0, ["#000000", "#ffffff"])),
        }
    }
}

impl Style {
    /// To, co ze stylu widać; reszta to pola z `Look`, o których decyduje program.
    pub fn look(&self) -> Look {
        let small = |width: Option<f64>| width.map(|width| width as f32);
        let paints = |one: &Paints| look::Paints { accent: one.accent.clone(), tint: one.tint.clone() };
        let Bar { edge, look, island, height, left, center, right } = self.bar.clone();
        let Widths { weather, music, github, limits, openbot } = &self.widths;
        Look {
            style: look::Style {
                name: self.name.clone(),
                bar: look::Bar { edge, look, island, height: height as f32, left, center, right },
                widths: look::Widths { weather: small(*weather), music: small(*music), github: small(*github), limits: small(*limits), openbot: small(*openbot) },
                dock: look::Dock { apps: self.dock.apps, side: self.dock.side, icon: self.dock.icon as f32, zoom: self.dock.zoom as f32 },
                life: self.life,
                glass: small(self.glass),
                corners: self.corners as f32,
                colors: look::Colors { dark: paints(&self.colors.dark), light: paints(&self.colors.light) },
            },
            ..Look::default()
        }
    }

    pub fn accent(&self, light: bool) -> &str {
        self.colors.of(light).accent.as_deref().unwrap_or(PLAIN[light as usize].0)
    }
    pub fn glass(&self, light: bool) -> f64 {
        self.glass.unwrap_or(PLAIN[light as usize].2)
    }

    pub fn material(&self) -> Material {
        let tint = self.colors.dark.tint.as_deref();
        Material::ALL.into_iter().find(|one| one.made_of().is_some_and(|(_, [dark, _])| tint == Some(dark))).unwrap_or(Material::Glass)
    }

    /// Styl z innego materiału. Szkło wraca do tego, co ma `base`, czyli styl, z którego zmiany wyszły, o ile sam jest ze szkła.
    pub fn made(&self, material: Material, base: Option<&Style>) -> Style {
        let usual = base.filter(|base| base.material() == Material::Glass);
        let mut next = self.clone();
        let own = |light: bool| usual.and_then(|base| base.colors.of(light).tint.clone());
        (next.glass, next.colors.dark.tint, next.colors.light.tint) = match material.made_of() {
            Some((glass, [dark, light])) => (Some(glass), Some(dark.into()), Some(light.into())),
            None => (usual.and_then(|base| base.glass), own(false), own(true)),
        };
        next
    }

    pub fn tinted(&self, dark: &str, light: &str) -> Style {
        let mut next = self.clone();
        (next.colors.dark.accent, next.colors.light.accent) = (Some(dark.into()), Some(light.into()));
        next
    }

    pub fn sized(&self, piece: Piece, width: Option<f64>) -> Style {
        let mut next = self.clone();
        next.widths.set(piece, width);
        next
    }

    /// Styl bez elementu.
    pub fn without(&self, piece: Piece) -> Style {
        let mut next = self.clone();
        for area in 0..AREAS {
            next.bar.area_mut(area).retain(|other| *other != piece);
        }
        next
    }

    /// Styl z elementem przestawionym przed `next`, a bez niego na koniec części.
    pub fn put(&self, piece: Piece, area: usize, next: Option<Piece>) -> Style {
        let mut style = self.without(piece);
        let list = style.bar.area_mut(area);
        let at = next.and_then(|next| list.iter().position(|other| *other == next)).unwrap_or(list.len());
        list.insert(at, piece);
        style
    }

    /// Pasek przy tej krawędzi. Pigułka i dok żyją tylko z paskiem u góry.
    pub fn at_edge(&self, edge: Edge) -> Style {
        let mut next = self.clone();
        next.bar.edge = edge;
        if edge == Edge::Bottom {
            next.bar.island = false;
            return next.undocked();
        }
        next
    }

    /// Bez programów to zwykła półka nad paskiem, a ta stoi zawsze na dole.
    pub fn undocked(&self) -> Style {
        let mut next = self.clone();
        (next.dock.apps, next.dock.side) = (false, Side::Bottom);
        next
    }

    pub fn shaped(&self, shape: Shape) -> Style {
        let mut next = self.clone();
        next.bar.island = shape == Shape::Island;
        next.bar.look = if shape == Shape::Islands { Glass::Islands } else { Glass::Strip };
        if shape == Shape::Island {
            next.bar.edge = Edge::Top;
        }
        next
    }

    pub fn shape(&self) -> Shape {
        match (self.bar.island, self.bar.look) {
            (true, _) => Shape::Island,
            (_, Glass::Islands) => Shape::Islands,
            _ => Shape::Strip,
        }
    }
}

/// Nazwa żywego tła w pliku stylu.
pub fn living(life: Life) -> &'static str {
    match life {
        Life::None => "none",
        Life::Wave => "wave",
        Life::Aurora => "aurora",
        Life::Light => "light",
        Life::Weather => "weather",
    }
}

/// Kształt paska: osobne wyspy, jeden pas albo pigułka u góry.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    Islands,
    Strip,
    Island,
}

/// Ten sam kolor, ale czytelny na oknach drugiego motywu: przyciemnia się na jasnych i rozjaśnia na ciemnych.
pub fn readable(hex: &str, light: bool) -> String {
    let Some(color) = Color::parse(hex) else { return hex.into() };
    let mut parts = [color.r, color.g, color.b].map(|part| part * 255.0);
    let bright = |[r, g, b]: [f32; 3]| 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let goal = if light { 0.0 } else { 255.0 };
    for _ in 0..20 {
        if if light { bright(parts) <= 120.0 } else { bright(parts) >= 130.0 } {
            break;
        }
        parts = parts.map(|part| part + (goal - part) * 0.1);
    }
    let [r, g, b] = parts.map(|part| part.round() as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn built_in(name: &str) -> Style {
        let text = match name {
            "macos" => include_str!("../../../../styles/macos.json"),
            "island" => include_str!("../../../../styles/island.json"),
            _ => include_str!("../../../../styles/dockyard.json"),
        };
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn a_style_goes_back_to_the_program_as_it_came() {
        for name in ["dockyard", "macos", "island"] {
            let style = built_in(name);
            let text = serde_json::to_string(&style).unwrap();
            assert_eq!(serde_json::from_str::<Style>(&text).unwrap(), style);
            assert_eq!(style.look().style.bar.left, style.bar.left);
        }
        let text = serde_json::to_string(&built_in("macos")).unwrap();
        assert!(text.contains(r#""zoom":1.5"#) && text.contains(r#""look":"strip""#) && !text.contains("tint"), "{text}");
    }

    #[test]
    fn a_material_covers_the_glass_and_glass_comes_back_from_the_base() {
        let mac = built_in("macos");
        let black = mac.made(Material::Black, Some(&mac));
        assert_eq!((black.material(), black.glass, black.colors.light.tint.as_deref()), (Material::Black, Some(100.0), Some("#ffffff")));
        assert_eq!(black.made(Material::Glass, Some(&mac)), mac);
        assert_eq!(black.made(Material::Glass, Some(&black)).glass, None, "styl, który sam jest z innego materiału, nie ma czego oddać");
        assert_eq!((Material::Graphite.name(true), Material::Black.name(false)), (pick("Perła", "Pearl"), pick("Czerń", "Black")));
    }

    #[test]
    fn the_bottom_edge_takes_the_dock_and_the_pill_away() {
        let mut island = built_in("island");
        island.dock.side = Side::Left;
        let low = island.at_edge(Edge::Bottom);
        assert_eq!((low.bar.edge, low.bar.island, low.dock.apps, low.dock.side), (Edge::Bottom, false, false, Side::Bottom));
        let pill = built_in("dockyard").shaped(Shape::Island);
        assert_eq!((pill.bar.edge, pill.bar.look, pill.shape()), (Edge::Top, Glass::Strip, Shape::Island));
        assert_eq!(pill.shaped(Shape::Islands).shape(), Shape::Islands);
    }

    #[test]
    fn an_own_colour_is_readable_on_both_kinds_of_windows() {
        assert_eq!(readable("#4fb0fe", false), "#4fb0fe");
        let dark = Color::parse(&readable("#ffee00", true)).unwrap();
        assert!(!dark.is_bright(), "{dark:?}");
        let bright = Color::parse(&readable("#101010", false)).unwrap();
        assert!(bright.r > 0.5);
    }
}
