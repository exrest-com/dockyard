//! Styl programu: gdzie stoi pasek, co na nim leży i jakie ma kolory. To same dane, bez skryptów i adresów,
//! więc styl od kogoś obcego nie może nic zrobić. Zanim trafi do widoków, zostaje sprowadzony do granic, w których
//! pasek nadal działa. Opis pliku dla autorów jest w docs/styles.md.

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::LazyLock,
};

/// Numer formatu pliku. Styl z wyższym jest dla nowszego programu.
const FORMAT: u32 = 1;
/// Większy plik na pewno nie jest stylem.
const LARGEST: u64 = 64 * 1024;
const MOST: usize = 200;

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Edge {
    #[default]
    Bottom,
    Top,
}

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    /// Każda grupa ma własne szkło.
    #[default]
    Islands,
    /// Cały pasek to jeden pas szkła.
    Strip,
}

/// Przy której krawędzi stoi dok.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    #[default]
    Bottom,
    Left,
    Right,
}

/// Żywe tło pod treścią: w pigułce i w tym, co z niej wyrasta, a bez niej na całym pasku.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Life {
    #[default]
    None,
    /// Idzie za muzyką.
    Wave,
    Aurora,
    Light,
    /// Prawdziwa pogoda za oknem.
    Weather,
}

/// Tła, którego ta wersja nie zna, po prostu nie ma; reszta stylu zostaje.
impl<'de> Deserialize<'de> for Life {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        Ok(match Value::deserialize(from)?.as_str() {
            Some("wave") => Life::Wave,
            Some("aurora") => Life::Aurora,
            Some("light") => Life::Light,
            Some("weather") => Life::Weather,
            _ => Life::None,
        })
    }
}

/// Co otwiera klawisz Win i przycisk programów.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Launcher {
    Menu,
    /// Siatka programów na całym ekranie.
    Launchpad,
}

/// Wygląd okna Pliki.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Files {
    /// Wyspy ze szkła i kafelki.
    Tiles,
    /// Panel boczny i kolumny, jak w macOS.
    Columns,
}

/// Element paska. Czy go widać, mówią przełączniki w centrum, a styl tylko, gdzie stoi.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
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
    /// Nazwa programu, w którym człowiek pracuje.
    Title,
    /// Wąski brzeg, który pokazuje pulpit.
    Desktop,
}

impl Piece {
    /// Bez tych dwóch pasek się obejdzie; reszta musi gdzieś stać, bo inaczej jej przełącznik nic by nie robił.
    fn optional(self) -> bool {
        matches!(self, Piece::Title | Piece::Desktop)
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Bar {
    pub edge: Edge,
    pub look: Look,
    /// Pas szkła zebrany w pigułkę na środku, tylko u góry. Widać w niej `center`, a `left` i `right` wysuwają się po najechaniu.
    /// Program sprzed tego pola pokaże zwykły pas.
    pub island: bool,
    pub height: f64,
    #[serde(deserialize_with = "known")]
    pub left: Vec<Piece>,
    #[serde(deserialize_with = "known")]
    pub center: Vec<Piece>,
    #[serde(deserialize_with = "known")]
    pub right: Vec<Piece>,
}

impl Default for Bar {
    fn default() -> Self {
        Self { edge: Edge::default(), look: Look::default(), island: false, height: 48.0, left: Vec::new(), center: Vec::new(), right: Vec::new() }
    }
}

/// Szerokości widgetów w pikselach CSS; bez wartości każdy dobiera ją sam.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Widths {
    pub weather: Option<f64>,
    pub music: Option<f64>,
    pub github: Option<f64>,
    pub limits: Option<f64>,
    pub openbot: Option<f64>,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Dock {
    /// Na dole stoją też otwarte programy.
    pub apps: bool,
    /// Liczy się tylko dla doku; zwykła półka stoi nad paskiem.
    pub side: Side,
    pub icon: f64,
    pub zoom: f64,
}

impl Default for Dock {
    fn default() -> Self {
        Self { apps: false, side: Side::Bottom, icon: 32.0, zoom: 1.2 }
    }
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Theme {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tint: Option<String>,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Colors {
    pub dark: Theme,
    pub light: Theme,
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
    /// Bez wartości w pliku ustala je `tidy`.
    pub launcher: Option<Launcher>,
    pub files: Option<Files>,
    pub life: Life,
    /// Jak mocno szkło przykrywa tapetę, w procentach.
    pub glass: Option<f64>,
    pub corners: f64,
    pub colors: Colors,
}

/// Czego styl nie podaje, jest takie jak w Dockyard.
impl Default for Style {
    fn default() -> Self {
        Self {
            format: FORMAT,
            name: String::new(),
            author: String::new(),
            about: String::new(),
            bar: Bar::default(),
            widths: Widths::default(),
            dock: Dock::default(),
            launcher: None,
            files: None,
            life: Life::None,
            glass: None,
            corners: 12.0,
            colors: Colors::default(),
        }
    }
}

/// Element, którego ta wersja nie zna, nie psuje całego stylu.
fn known<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<Piece>, D::Error> {
    let names = Vec::<Value>::deserialize(from)?;
    Ok(names.into_iter().filter_map(|name| serde_json::from_value(name).ok()).collect())
}

/// Style wbudowane w program, w kolejności, w jakiej pokazuje je centrum.
static BUILT_IN: LazyLock<[(&str, Style); 3]> = LazyLock::new(|| {
    let read = |text: &str| parse(text).expect("wbudowany styl");
    [("dockyard", read(include_str!("../styles/dockyard.json"))), ("macos", read(include_str!("../styles/macos.json"))), ("island", read(include_str!("../styles/island.json")))]
});

/// Styl, od którego program zaczyna i do którego wraca, gdy wybranego już nie ma.
pub const FIRST: &str = "dockyard";

/// Nazwa i opis wbudowanego stylu w języku programu; w pliku są po polsku.
fn spoken(id: &str, style: &Style) -> Style {
    let (name, about) = match id {
        "dockyard" => ("Dockyard", "Bar at the bottom, shelf above it"),
        "macos" => ("macOS", "Thin bar at the top, dock at the bottom"),
        _ => ("Island", "A pill at the top that grows into what you click"),
    };
    Style { name: words::pick(style.name.clone(), name.into()), about: words::pick(style.about.clone(), about.into()), ..style.clone() }
}

fn built_in(id: &str) -> Option<&'static Style> {
    BUILT_IN.iter().find(|(name, _)| *name == id).map(|(_, style)| style)
}

pub fn parse(text: &str) -> Result<Style, String> {
    let value: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| words::say!("Plik nie jest poprawnym JSON-em (wiersz {}).", "The file is not valid JSON (line {}).", e.line()))?;
    if !value.is_object() {
        return Err(words::pick("W pliku nie ma opisu stylu.", "The file has no style description.").into());
    }
    if value["format"].as_u64().is_some_and(|format| format > u64::from(FORMAT)) {
        return Err(words::pick("Styl jest dla nowszej wersji Dockyard.", "The style is for a newer version of Dockyard.").into());
    }
    // Komunikat biblioteki mówi, o które pole chodzi, choć po angielsku.
    let style: Style = serde_json::from_value(value).map_err(|e| words::say!("Nie da się odczytać jednej z wartości: {e}.", "One of the values cannot be read: {e}."))?;
    Ok(style.tidy())
}

/// Jedna linijka bez znaków sterujących i nie dłuższa, niż mieści się na ekranie.
fn line(text: &str, most: usize) -> String {
    let clean: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    clean.trim().chars().take(most).collect::<String>().trim_end().to_owned()
}

/// `#rgb` i `#rrggbb` jako `#rrggbb`. Nic innego nie trafi do arkusza stylów.
fn color(text: &str) -> Option<String> {
    let hex = text.trim().strip_prefix('#')?.to_ascii_lowercase();
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    match hex.len() {
        6 => Some(format!("#{hex}")),
        3 => Some(hex.chars().fold("#".to_owned(), |all, c| all + &format!("{c}{c}"))),
        _ => None,
    }
}

impl Style {
    /// Sprowadza każdą wartość do granic, w których pasek działa i niczego nie gubi.
    pub fn tidy(mut self) -> Self {
        let within = |value: f64, low: f64, high: f64| value.clamp(low, high).round();
        self.format = FORMAT;
        self.name = line(&self.name, 40);
        self.author = line(&self.author, 40);
        self.about = line(&self.about, 120);

        let bar = &mut self.bar;
        bar.island &= bar.edge == Edge::Top && bar.look == Look::Strip;
        bar.height = within(bar.height, 28.0, 48.0);
        let mut placed: Vec<Piece> = Vec::new();
        for area in [&mut bar.left, &mut bar.center, &mut bar.right] {
            area.retain(|piece| !placed.contains(piece) && { placed.push(*piece); true });
        }
        use Piece::*;
        // Brakujące stają tam, gdzie w Dockyard.
        for (area, usual) in [
            (&mut bar.left, &[Weather, Music, Github, Limits, Openbot][..]),
            (&mut bar.center, &[Start, Search, Assistant, Apps]),
            (&mut bar.right, &[Meters, Tray, Status, Clock]),
        ] {
            area.extend(usual.iter().filter(|piece| !piece.optional() && !placed.contains(piece)));
        }
        // Dzwonek należy do zegara i styl sprzed jego czasów ma go tam, gdzie zegar.
        if !placed.contains(&Notices) {
            for area in [&mut bar.left, &mut bar.center, &mut bar.right] {
                if let Some(clock) = area.iter().position(|piece| *piece == Clock) {
                    area.insert(clock, Notices);
                }
            }
        }

        // Muzyka i GitHub mają albo sam obrazek, albo tyle miejsca, żeby zmieścił się tekst.
        let wide = |width: f64| if width < 96.0 { 42.0 } else { within(width, 150.0, 480.0) };
        self.widths.weather = self.widths.weather.map(|width| within(width, 64.0, 360.0));
        self.widths.music = self.widths.music.map(wide);
        self.widths.github = self.widths.github.map(wide);
        // Limity mają jedno kółko albo tyle miejsca, żeby zmieściły się dwa, a OpenBot jedną twarz albo tyle, ile się zmieści.
        let some = |width: f64| if width < 86.0 { 42.0 } else { within(width, 130.0, 360.0) };
        self.widths.limits = self.widths.limits.map(some);
        self.widths.openbot = self.widths.openbot.map(|width| if width < 60.0 { 42.0 } else { within(width, 60.0, 900.0) });

        self.dock.apps &= self.bar.edge == Edge::Top;
        if !self.dock.apps {
            self.dock.side = Side::Bottom;
        }
        self.dock.icon = within(self.dock.icon, 24.0, 64.0);
        // Plik bez tych pól jest sprzed ich czasów. Dok z otwartymi programami to układ w rodzaju macOS.
        self.launcher.get_or_insert(if self.dock.apps { Launcher::Launchpad } else { Launcher::Menu });
        self.files.get_or_insert(if self.dock.apps { Files::Columns } else { Files::Tiles });
        self.dock.zoom = (self.dock.zoom.clamp(1.0, 2.0) * 100.0).round() / 100.0;
        self.glass = self.glass.map(|glass| within(glass, 0.0, 100.0));
        self.corners = within(self.corners, 0.0, 20.0);
        for theme in [&mut self.colors.dark, &mut self.colors.light] {
            theme.accent = theme.accent.as_deref().and_then(color);
            theme.tint = theme.tint.as_deref().and_then(color);
        }
        self
    }

    pub fn launchpad(&self) -> bool {
        self.launcher == Some(Launcher::Launchpad)
    }

    pub fn explorer(&self) -> Files {
        self.files.unwrap_or(Files::Tiles)
    }

    /// Czy to ten sam wygląd; podpis się nie liczy.
    fn looks_like(&self, other: &Style) -> bool {
        let bare = |style: &Style| Style { name: String::new(), author: String::new(), about: String::new(), ..style.clone() };
        bare(self) == bare(other)
    }

    /// W której części paska stoi ten element.
    pub fn holds(&self, piece: Piece) -> Option<Spot> {
        let bar = &self.bar;
        [(&bar.left, Spot::Left), (&bar.center, Spot::Center), (&bar.right, Spot::Right)]
            .into_iter()
            .find_map(|(area, spot)| area.contains(&piece).then_some(spot))
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Spot {
    Left,
    Center,
    Right,
}

/// Wybrany styl w ustawieniach.
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    /// Od którego stylu człowiek zaczął.
    base: String,
    /// Styl, gdy różni się od wbudowanego. Wbudowany czytamy z programu, żeby poprawki w nim docierały do wszystkich.
    style: Option<Style>,
}

impl Default for Choice {
    fn default() -> Self {
        Self { base: FIRST.into(), style: None }
    }
}

impl Choice {
    pub fn new(base: &str, style: Style) -> Self {
        let own = built_in(base).is_none_or(|built_in| !built_in.looks_like(&style));
        Self { base: base.into(), style: own.then_some(style) }
    }

    /// Ten sam początek, ale po zmianach.
    pub fn changed(&self, style: Style) -> Self {
        Self::new(&self.base, style.tidy())
    }

    pub fn style(&self) -> &Style {
        self.style.as_ref().or_else(|| built_in(&self.base)).unwrap_or(&BUILT_IN[0].1)
    }
}

/// Zepsuty styl w ustawieniach nie może zabrać ze sobą całej reszty.
pub fn choice_from_file<'de, D: Deserializer<'de>>(from: D) -> Result<Choice, D::Error> {
    let mut choice: Choice = serde_json::from_value(Value::deserialize(from)?).unwrap_or_default();
    choice.style = choice.style.map(Style::tidy);
    Ok(choice)
}

/// Styl do wyboru w centrum.
#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct Entry {
    pub id: String,
    /// Plik człowieka, więc da się go usunąć.
    pub own: bool,
    pub style: Style,
}

#[derive(PartialEq, Debug, Serialize)]
pub struct Broken {
    file: String,
    reason: String,
}

/// To, co widzi centrum.
#[derive(Serialize)]
pub struct State {
    style: Style,
    base: String,
    changed: bool,
    docked: bool,
    styles: Vec<Entry>,
    broken: Vec<Broken>,
}

/// Folder ze stylami człowieka: jeden plik JSON na styl.
pub struct Shelf(pub PathBuf);

impl Shelf {
    /// Pliki, które dało się odczytać, i te, których się nie dało, po nazwie.
    fn read(&self) -> (Vec<Entry>, Vec<Broken>) {
        let (mut good, mut broken) = (Vec::new(), Vec::new());
        let mut files: Vec<PathBuf> = fs::read_dir(&self.0).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
        files.retain(|path| path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")));
        files.sort_by_key(|path| path.file_name().map(|name| name.to_string_lossy().to_lowercase()));
        for path in files.into_iter().take(MOST) {
            let id = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            match load(&path) {
                // Taki sam identyfikator jak wbudowany zasłaniałby tamten.
                Ok(_) if built_in(&id).is_some() => broken.push(Broken { file: format!("{id}.json"), reason: words::pick("Tak nazywa się styl wbudowany. Zmień nazwę pliku.", "That is the name of a built-in style. Rename the file.").into() }),
                Ok(style) => good.push(Entry { own: true, style: Style { name: if style.name.is_empty() { line(&id, 40) } else { style.name.clone() }, ..style }, id }),
                Err(reason) => broken.push(Broken { file: path.file_name().unwrap_or_default().to_string_lossy().into_owned(), reason }),
            }
        }
        (good, broken)
    }

    fn all(&self) -> (Vec<Entry>, Vec<Broken>) {
        let (own, broken) = self.read();
        let built_in = BUILT_IN.iter().map(|(id, style)| Entry { id: (*id).into(), own: false, style: spoken(id, style) });
        (built_in.chain(own).collect(), broken)
    }

    pub fn state(&self, choice: &Choice, docked: bool) -> State {
        let (styles, broken) = self.all();
        let style = choice.style().clone();
        // Plik mógł zniknąć z folderu; wygląd zostaje, tylko nie ma już do czego wracać.
        let base = styles.iter().find(|entry| entry.id == choice.base).unwrap_or(&styles[0]);
        State { changed: !base.style.looks_like(&style), base: base.id.clone(), style, docked, styles, broken }
    }

    /// Styl o tym identyfikatorze, przeczytany na nowo z pliku.
    pub fn find(&self, id: &str) -> Result<Choice, String> {
        let (styles, _) = self.all();
        let entry = styles.into_iter().find(|entry| entry.id == id).ok_or(words::pick("Nie ma już takiego stylu.", "There is no such style any more."))?;
        Ok(Choice::new(id, entry.style))
    }

    /// Styl po nazwie albo identyfikatorze, bez zwracania uwagi na wielkość liter.
    pub fn named(&self, name: &str) -> Result<Choice, String> {
        let wanted = name.trim().to_lowercase();
        let (styles, _) = self.all();
        let hit = styles.iter().find(|entry| [&entry.id, &entry.style.name].iter().any(|known| known.to_lowercase() == wanted));
        match hit {
            Some(entry) => Ok(Choice::new(&entry.id, entry.style.clone())),
            None => Err(styles.iter().map(|entry| entry.style.name.as_str()).collect::<Vec<_>>().join(", ")),
        }
    }

    /// Zapisuje obecny wygląd jako styl człowieka. Ten sam tytuł nadpisuje tylko styl, z którego wyszedł, i to bez
    /// podpisu: podpisany mógł zrobić ktoś inny, a pod zmianami nie może zostać jego nazwisko. Wtedy powstaje kopia.
    pub fn save(&self, choice: &Choice, name: &str) -> Result<Choice, String> {
        let name = line(name, 40);
        if name.is_empty() {
            return Err(words::pick("Wpisz nazwę stylu.", "Type a name for the style.").into());
        }
        let (styles, _) = self.all();
        let stem = file_name(&name);
        let same = styles.iter().find(|entry| entry.own && entry.id == choice.base && entry.style.name == name && entry.style.author.is_empty());
        let (id, name, about) = match same {
            Some(entry) => (entry.id.clone(), name, entry.style.about.clone()),
            None => (1..)
                .map(|n| if n == 1 { (stem.clone(), name.clone()) } else { (format!("{stem} {n}"), format!("{} {n}", line(&name, 36))) })
                .find(|(id, _)| built_in(&id.to_lowercase()).is_none() && !self.0.join(format!("{id}.json")).exists())
                .map(|(id, name)| (id, name, String::new()))
                .unwrap_or_default(),
        };
        let style = Style { name, author: String::new(), about, ..choice.style().clone() };
        let write = || {
            fs::create_dir_all(&self.0)?;
            let (path, draft) = (self.0.join(format!("{id}.json")), self.0.join(format!("{id}.tmp")));
            fs::write(&draft, serde_json::to_vec_pretty(&style)?)?;
            fs::rename(draft, path)
        };
        write().map_err(|e: std::io::Error| words::say!("Nie udało się zapisać stylu: {e}", "The style could not be saved: {e}"))?;
        Ok(Choice::new(&id, style))
    }

    pub fn remove(&self, id: &str) -> Result<(), String> {
        let (own, _) = self.read();
        let entry = own.into_iter().find(|entry| entry.id == id).ok_or(words::pick("Tego stylu nie da się usunąć.", "This style cannot be removed."))?;
        fs::remove_file(self.0.join(format!("{}.json", entry.id))).map_err(|e| words::say!("Nie udało się usunąć stylu: {e}", "The style could not be removed: {e}"))
    }
}

fn load(path: &Path) -> Result<Style, String> {
    let size = fs::metadata(path).map_err(|e| words::say!("Nie da się otworzyć pliku: {e}", "The file cannot be opened: {e}"))?.len();
    if size > LARGEST {
        return Err(words::pick("Plik jest za duży na styl.", "The file is too large for a style.").into());
    }
    let bytes = fs::read(path).map_err(|e| words::say!("Nie da się otworzyć pliku: {e}", "The file cannot be opened: {e}"))?;
    parse(&String::from_utf8_lossy(&bytes))
}

/// Nazwa pliku, którą przyjmie Windows.
fn file_name(name: &str) -> String {
    let safe: String = name.chars().map(|c| if c.is_alphanumeric() || " -_".contains(c) { c } else { '-' }).collect();
    let safe = safe.trim().to_owned();
    let lower = safe.to_lowercase();
    // Nazwy urządzeń: COM1, LPT1 i tak dalej, także z cyfrą w górnym indeksie.
    let port = ["com", "lpt"].iter().filter_map(|port| lower.strip_prefix(port)).any(|rest| rest.chars().count() == 1 && rest.chars().all(char::is_numeric));
    let reserved = port || ["con", "prn", "aux", "nul"].contains(&lower.as_str());
    if reserved || !safe.contains(|c: char| c.is_alphanumeric()) { format!("styl {safe}").trim().to_owned() } else { safe }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shelf(name: &str) -> Shelf {
        let dir = std::env::temp_dir().join(format!("dockyard-style-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Shelf(dir)
    }

    fn pieces(style: &Style) -> Vec<Piece> {
        [&style.bar.left, &style.bar.center, &style.bar.right].into_iter().flatten().copied().collect()
    }

    /// Plik w `styles/` ma być dokładnie tym, co program z niego rozumie, bo autorzy biorą go za wzór.
    #[test]
    fn built_in_styles_need_no_tidying() {
        for (id, text) in [("dockyard", include_str!("../styles/dockyard.json")), ("macos", include_str!("../styles/macos.json")), ("island", include_str!("../styles/island.json"))] {
            let raw: Style = serde_json::from_str(text).unwrap();
            assert_eq!(&raw, built_in(id).unwrap(), "{id}");
        }
        let dockyard = built_in("dockyard").unwrap();
        assert!(dockyard.looks_like(&Style { bar: dockyard.bar.clone(), ..Style::default().tidy() }));
        assert_eq!(pieces(&Style::default().tidy()), pieces(dockyard).into_iter().filter(|p| *p != Piece::Desktop).collect::<Vec<_>>());
    }

    #[test]
    fn nothing_is_lost_or_doubled_whatever_the_file_says() {
        let style = parse(r#"{ "bar": { "edge": "top", "left": ["clock", "clock", "lodówka", 7], "center": ["clock", "title"], "right": ["apps"] } }"#).unwrap();
        assert_eq!(style.bar.left[..2], [Piece::Notices, Piece::Clock]);
        assert_eq!(style.bar.center[0], Piece::Title);
        let mut all = pieces(&style);
        assert_eq!(all.len(), 15); // czternaście stałych i `title`
        all.dedup();
        assert_eq!(all.iter().filter(|p| **p == Piece::Clock).count(), 1);
    }

    /// Styl sprzed widgetów z limitami, z OpenBotem i z powiadomieniami ma je tam, gdzie wbudowany, więc nie pokaże się jako zmieniony.
    #[test]
    fn style_from_before_a_widget_is_still_the_same_style() {
        for (id, style) in &BUILT_IN[..2] { // wyspa przyszła po wszystkich
            for new in [&["notices"][..], &["openbot", "notices"], &["limits", "openbot", "notices"]] {
                let older = json_without(style, new);
                assert!(!new.iter().any(|piece| older.contains(&format!("\"{piece}\""))));
                assert!(parse(&older).unwrap().looks_like(style), "{id} {new:?}");
            }
        }
        for (width, tidy) in [(1.0, 42.0), (59.0, 42.0), (60.0, 60.0), (300.4, 300.0), (9999.0, 900.0)] {
            let style = Style { widths: Widths { openbot: Some(width), ..Widths::default() }, ..Style::default() }.tidy();
            assert_eq!(style.widths.openbot, Some(tidy));
        }
        for (width, tidy) in [(1.0, 42.0), (85.0, 42.0), (90.0, 130.0), (200.4, 200.0), (999.0, 360.0)] {
            let style = Style { widths: Widths { limits: Some(width), ..Widths::default() }, ..Style::default() }.tidy();
            assert_eq!(style.widths.limits, Some(tidy));
        }
    }

    fn json_without(style: &Style, pieces: &[&str]) -> String {
        let mut file = serde_json::to_value(style).unwrap();
        for name in pieces {
            for area in ["left", "center", "right"] {
                file["bar"][area].as_array_mut().unwrap().retain(|piece| piece != name);
            }
            file["widths"].as_object_mut().unwrap().remove(*name);
        }
        file.to_string()
    }

    #[test]
    fn wild_values_come_back_within_limits() {
        let style = parse(
            r##"{ "bar": { "height": 900 }, "widths": { "weather": 1, "music": 60, "github": 9000, "limits": 90 }, "dock": { "apps": true, "icon": 1, "zoom": 99 },
                "glass": -5, "corners": 1e9, "name": "a\nb", "colors": { "dark": { "accent": "#ABC", "tint": "red; } body { display: none" }, "light": { "accent": "url(http://x)" } } }"##,
        )
        .unwrap();
        assert_eq!((style.bar.height, style.corners, style.glass), (48.0, 20.0, Some(0.0)));
        assert_eq!(style.widths, Widths { weather: Some(64.0), music: Some(42.0), github: Some(480.0), limits: Some(130.0), openbot: None });
        assert_eq!(style.dock, Dock { apps: false, side: Side::Bottom, icon: 24.0, zoom: 2.0 }); // z paskiem na dole programy są na nim
        assert_eq!(style.colors.dark, Theme { accent: Some("#aabbcc".into()), tint: None });
        assert_eq!((style.colors.light.accent, style.name.as_str()), (None, "a b"));
    }

    /// Bok dotyczy tylko doku; zwykła półka zawsze stoi nad paskiem.
    #[test]
    fn only_a_dock_stands_at_the_side() {
        let side = |text: &str| parse(text).map(|style| style.dock.side);
        for (name, wanted) in [("left", Side::Left), ("right", Side::Right), ("bottom", Side::Bottom)] {
            assert_eq!(side(&format!(r#"{{ "bar": {{ "edge": "top" }}, "dock": {{ "apps": true, "side": "{name}" }} }}"#)), Ok(wanted));
            assert_eq!(side(&format!(r#"{{ "bar": {{ "edge": "top" }}, "dock": {{ "side": "{name}" }} }}"#)), Ok(Side::Bottom));
            assert_eq!(side(&format!(r#"{{ "dock": {{ "apps": true, "side": "{name}" }} }}"#)), Ok(Side::Bottom)); // pasek na dole sam trzyma programy
        }
        assert_eq!(side(r#"{ "bar": { "edge": "top" }, "dock": { "apps": true } }"#), Ok(Side::Bottom)); // plik sprzed tego pola
        assert!(side(r#"{ "dock": { "side": "top" } }"#).is_err());
    }

    /// Pigułka jest odmianą pasa u góry, więc gdzie indziej jej nie ma. Tło z nowszego programu nie psuje stylu.
    #[test]
    fn a_pill_stands_only_at_the_top() {
        let island = |bar: &str| parse(&format!(r#"{{ "bar": {{ {bar}, "island": true }} }}"#)).unwrap().bar.island;
        assert!(island(r#""edge": "top", "look": "strip""#));
        assert!(!island(r#""edge": "bottom", "look": "strip""#) && !island(r#""edge": "top", "look": "islands""#));
        assert!(BUILT_IN.iter().map(|(id, style)| (*id, style.bar.island)).eq([("dockyard", false), ("macos", false), ("island", true)]));
        for (text, life) in [(r#""wave""#, Life::Wave), (r#""weather""#, Life::Weather), (r#""lawa""#, Life::None), ("7", Life::None)] {
            assert_eq!(parse(&format!(r#"{{ "life": {text} }}"#)).unwrap().life, life);
        }
        assert_eq!(parse("{}").unwrap().life, Life::None);
    }

    #[test]
    fn broken_files_are_named_and_do_not_hide_the_good_ones() {
        let shelf = shelf("broken");
        for (file, text) in [("dobry.json", r#"{ "author": "Ola" }"#), ("zepsuty.json", "{ nie"), ("nowszy.json", r#"{ "format": 9 }"#), ("macos.json", "{}"), ("typ.json", r#"{ "corners": "dużo" }"#), ("opis.txt", "x")] {
            fs::write(shelf.0.join(file), text).unwrap();
        }
        let state = shelf.state(&Choice::default(), false);
        let ids: Vec<_> = state.styles.iter().map(|entry| (entry.id.as_str(), entry.own)).collect();
        assert_eq!(ids, [("dockyard", false), ("macos", false), ("island", false), ("dobry", true)]);
        assert_eq!(state.styles[3].style.name, "dobry");
        let broken: Vec<_> = state.broken.iter().map(|broken| broken.file.as_str()).collect();
        assert_eq!(broken, ["macos.json", "nowszy.json", "typ.json", "zepsuty.json"]);
        assert!(!state.changed && state.base == "dockyard");
        let _ = fs::remove_dir_all(&shelf.0);
    }

    #[test]
    fn saving_makes_a_style_of_your_own_and_removing_keeps_the_look() {
        let shelf = shelf("save");
        let mut style = built_in("macos").unwrap().clone();
        style.corners = 3.0;
        let choice = Choice::new("macos", style);
        assert!(shelf.state(&choice, true).changed);

        let saved = shelf.save(&choice, "Mój: styl").unwrap();
        let state = shelf.state(&saved, true);
        assert_eq!((state.base.as_str(), state.changed), ("Mój- styl", false));
        assert_eq!((state.style.name.as_str(), state.style.author.as_str()), ("Mój: styl", ""));

        // Drugi zapis pod tą samą nazwą poprawia ten sam plik, a z innego stylu robi nowy.
        let better = Choice::new(&saved.base, Style { corners: 9.0, ..saved.style().clone() });
        assert_eq!(shelf.save(&better, "Mój: styl").unwrap().base, "Mój- styl");
        assert_eq!(shelf.save(&choice, "Mój: styl").unwrap().base, "Mój- styl 2");
        assert_eq!(shelf.save(&choice, "macOS").unwrap().base, "macOS 2");
        assert_eq!(shelf.find("Mój- styl").unwrap().style().corners, 9.0);
        assert!(shelf.save(&choice, "  ").is_err());

        // Podpisany plik od kogoś innego zostaje nietknięty.
        let signed = r#"{ "name": "Wieczór", "author": "Ola", "corners": 7 }"#;
        fs::write(shelf.0.join("Wieczór.json"), signed).unwrap();
        let theirs = shelf.find("Wieczór").unwrap();
        let copy = shelf.save(&theirs.changed(Style { corners: 2.0, ..theirs.style().clone() }), "Wieczór").unwrap();
        assert_eq!((copy.base.as_str(), copy.style().name.as_str(), copy.style().author.as_str()), ("Wieczór 2", "Wieczór 2", ""));
        assert_eq!(fs::read_to_string(shelf.0.join("Wieczór.json")).unwrap(), signed);

        shelf.remove("Mój- styl").unwrap();
        let state = shelf.state(&saved, true);
        assert_eq!((state.style.corners, state.base.as_str(), state.changed), (3.0, "dockyard", true));
        assert!(shelf.remove("macos").is_err() && shelf.remove(r"..\config").is_err() && shelf.find("nic").is_err());
        let _ = fs::remove_dir_all(&shelf.0);
    }

    #[test]
    fn untouched_built_in_style_is_not_copied_to_settings() {
        let choice = Choice::new("macos", built_in("macos").unwrap().clone());
        assert!(choice.style.is_none() && choice.style().bar.edge == Edge::Top);
        assert_eq!(Choice { base: "nie ma".into(), style: None }.style().name, "Dockyard");
    }

    /// Styl zapisany, zanim powstały te pola, ma się zachowywać jak ten, z którego go zrobiono.
    #[test]
    fn older_style_gets_launchpad_only_with_a_dock() {
        let read = |text: &str| serde_json::from_str::<Style>(text).unwrap().tidy();
        let dock = read(r#"{ "bar": { "edge": "top" }, "dock": { "apps": true } }"#);
        assert!(dock.launchpad() && dock.explorer() == Files::Columns);
        for plain in [r#"{}"#, r#"{ "bar": { "edge": "bottom" }, "dock": { "apps": true } }"#] {
            assert!(!read(plain).launchpad() && read(plain).explorer() == Files::Tiles);
        }
        let own = read(r#"{ "bar": { "edge": "top" }, "dock": { "apps": true }, "launcher": "menu", "files": "tiles" }"#);
        assert!(!own.launchpad() && own.explorer() == Files::Tiles);
    }

    #[test]
    fn windows_accepts_every_file_name() {
        for (name, file) in [("Mój styl", "Mój styl"), ("a/b\\c:d", "a-b-c-d"), ("..", "styl --"), ("NUL", "styl NUL"), ("com1", "styl com1"), ("LPT²", "styl LPT²"), ("com12", "com12"), ("💡", "styl -"), ("Noć", "Noć"), ("Żó", "Żó"), ("ąęć", "ąęć")] {
            assert_eq!(file_name(name), file);
        }
    }
}
