//! To, co mówi program, z tymi samymi nazwami pól co w `src/files.rs` i `crates/files`, i to, czego się od niego chce.

use super::words::Order;
use canvas::node::Id;
use serde::{Deserialize, Deserializer, Serialize};
use std::{collections::HashSet, rc::Rc};

/// Plik albo folder na liście.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub name: String,
    pub path: String,
    pub folder: bool,
    pub size: Option<u64>,
    /// Milisekundy od 1970 roku.
    pub changed: Option<i64>,
    pub kind: String,
    pub hidden: bool,
    pub link: bool,
    /// Skąd pochodzi: w Koszu, w ostatnich i w wynikach szukania.
    pub place: Option<String>,
    /// Miejsce nazwy w kolejności. Okno liczy je samo, raz, gdy dostaje listę.
    #[serde(skip)]
    pub order: Order,
}

pub type List = Rc<Vec<Rc<Entry>>>;

/// Każda pozycja jest jedna, choćby stała na kilku listach w różnej kolejności.
fn shared<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<Rc<Entry>>, D::Error> {
    Ok(Vec::<Entry>::deserialize(from)?.into_iter().map(Rc::new).collect())
}
/// Liczy kolejność nazw.
pub(super) fn ready(entries: &mut [Rc<Entry>]) {
    for entry in entries {
        let order = Order::new(&entry.name);
        Rc::make_mut(entry).order = order;
    }
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Crumb {
    pub name: String,
    pub path: String,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Listing {
    pub path: String,
    pub name: String,
    pub crumbs: Vec<Crumb>,
    pub up: Option<String>,
    #[serde(deserialize_with = "shared")]
    pub entries: Vec<Rc<Entry>>,
    pub free: Option<u64>,
    pub total: Option<u64>,
    pub writable: bool,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Place {
    pub id: String,
    pub name: String,
    pub path: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DriveKind {
    #[default]
    Fixed,
    Removable,
    Network,
    Disc,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Drive {
    pub name: String,
    pub path: String,
    pub kind: DriveKind,
    pub portable: bool,
    pub free: Option<u64>,
    pub total: Option<u64>,
    /// Program jeszcze czeka na odpowiedź dysku.
    pub asked: bool,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Places {
    pub favorites: Vec<Place>,
    pub drives: Vec<Drive>,
    /// Ile rzeczy jest w Koszu, o ile program to wie.
    pub binned: Option<u64>,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Info {
    pub name: String,
    pub path: String,
    pub kind: String,
    pub size: Option<u64>,
    pub created: Option<i64>,
    pub changed: Option<i64>,
    pub dimensions: Option<(u32, u32)>,
    pub duration: Option<f64>,
    pub items: Option<u32>,
    pub target: Option<String>,
}

/// Początek pliku tekstowego.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Text {
    pub text: String,
    /// To nie wszystko.
    pub cut: bool,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Clip {
    pub paths: Vec<String>,
    pub cut: bool,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Done {
    pub made: Vec<String>,
    /// Co da się cofnąć, słowami.
    pub undo: Option<String>,
    /// Przerwane w połowie.
    pub stopped: bool,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Erased {
    pub gone: usize,
    pub stopped: bool,
}

/// Zdarzenie `files-found`: kolejna część wyników szukania.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Found {
    pub turn: u32,
    #[serde(deserialize_with = "shared")]
    pub entries: Vec<Rc<Entry>>,
    pub done: bool,
    pub all: bool,
}

/// Zdarzenie `files-drive`: dysk, który odpowiedział później. Bez `drive` to czytnik, w którym nic nie ma.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Heard {
    pub path: String,
    pub drive: Option<Drive>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InTiles {
    #[default]
    Grid,
    List,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InColumns {
    Icons,
    List,
    #[default]
    Columns,
    Gallery,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    #[default]
    Name,
    Changed,
    Kind,
    Size,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Group {
    Places,
    Drives,
    Other,
}

/// To, co człowiek ustawił w oknie; program pamięta to między otwarciami.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub tiles: InTiles,
    pub columns: InColumns,
    pub sort: Sort,
    pub down: bool,
    pub hidden: bool,
    /// Panel szczegółów w wyglądzie Dockyard.
    pub side: bool,
    pub folded: Vec<Group>,
}

impl Default for Options {
    fn default() -> Self {
        Options { tiles: InTiles::Grid, columns: InColumns::Columns, sort: Sort::Name, down: false, hidden: false, side: true, folded: Vec::new() }
    }
}

/// Odpowiedź na `Act::Start`.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Start {
    pub place: Option<String>,
    pub select: Option<String>,
    pub options: Options,
    pub places: Places,
}

/// Zmiana na dysku, czyli `act` w `files_act`.
#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(tag = "what", rename_all = "lowercase")]
pub enum Change {
    Copy { paths: Vec<String>, to: String },
    Move { paths: Vec<String>, to: String },
    Delete { paths: Vec<String> },
    Rename { path: String, name: String },
    Folder { at: String, name: Option<String> },
    Restore { paths: Vec<String> },
    Undo,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Image {
    Thumb,
    Icon,
}

/// O co okno prosi program: każda prośba to jedno dotychczasowe polecenie. `turn` i `key` wracają z odpowiedzią.
/// Przyciski okna i Ctrl+W idą przez `Order`, a „na cały ekran” okno samo widzi w `Cx::full`.
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// Początek: ustawienia, miejsca i folder, od którego zacząć (`files_start`). Odpowiedź: `started`.
    Start,
    /// Zapamiętać ustawienia (`files_options`).
    Options(Options),
    /// Panel boczny od nowa (`files_places`). Odpowiedź: `places`.
    Places { turn: u32 },
    /// Zawartość folderu (`files_list`). Odpowiedź: `listed`.
    List { turn: u32, path: String },
    /// Szczegóły pliku (`files_info`). Odpowiedź: `facts`.
    Info { key: String, path: String },
    /// Początek tekstu do podglądu (`files_text`). Odpowiedź: `text`.
    Text { turn: u32, path: String },
    /// Miniatura albo ikona, najwyżej `size` pikseli w boku (`files_image`). Odpowiedź: `picture`.
    Image { key: String, path: String, size: u32, kind: Image },
    /// Szukanie; puste kończy poprzednie (`files_find`). Wyniki: `found`, a błąd: `find_failed`.
    Find { turn: u32, path: String, query: String, hidden: bool },
    /// Tych folderów pilnować (`files_watch`). Zmiany: `disk_changed`.
    Watch(Vec<String>),
    /// Zmiana na dysku (`files_act`). Odpowiedź: `changed`.
    Change { turn: u32, change: Change },
    /// Usunąć z Kosza na zawsze, już po pytaniu (`files_erase`). Odpowiedź: `erased`.
    Erase { turn: u32, paths: Vec<String> },
    /// Opróżnić Kosz; pyta o to Windows (`files_empty`). Odpowiedź: `emptied`.
    Empty { turn: u32 },
    /// Pliki do schowka (`files_copy`). Odpowiedź: `copied`.
    Copy { turn: u32, paths: Vec<String>, cut: bool },
    /// Co jest w schowku (`files_clipboard`). Odpowiedź: `clipboard`.
    Clipboard { turn: u32 },
    /// Zacząć przeciąganie w Windows (`files_drag`). Na koniec: `dragged`.
    Drag(Vec<String>),
    /// Otworzyć w programie (`files_run`). Odpowiedź: `ran`.
    Run { turn: u32, path: String },
    /// Wybór programu do pliku (`files_with`). Błąd: `failed`.
    With(String),
    /// Udostępnić (`files_share`). Błąd: `failed`.
    Share(Vec<String>),
    /// Właściwości z Windows (`files_properties`). Błąd: `failed`.
    Properties(Vec<String>),
    /// Pokazać w Eksploratorze Windows (`files_reveal`). Błąd: `failed`.
    Reveal(String),
    /// Dodać do półki albo z niej zdjąć (`files_pin`). Odpowiedź: `pinned`.
    Pin { turn: u32, path: String, name: String },
    /// Czy leży na półce (`files_pinned`). Odpowiedź: `is_pinned`.
    Pinned { path: String },
}

/// Zaznaczenie w folderze.
#[derive(Clone, PartialEq, Debug, Default)]
pub(super) struct Choice {
    pub set: HashSet<String>,
    /// Tu jest klawiatura.
    pub cursor: Option<String>,
    /// Stąd liczy się Shift.
    pub anchor: Option<String>,
}

pub(super) fn item(view: &str, path: &str) -> Id {
    Id::from("item").of(view).of(path)
}
