//! Półka i dok z ikonami programów: przypięte skróty, w doku także otwarte programy, a na końcu Kosz. To całe okno, więc `Dock` jest
//! widokiem, a o wszystko, czego sam nie umie, prosi przez `Tell<Act>`.
//!
//! Okno ma stały rozmiar (`src/dock.rs`): półka stoi 8 px od swojej krawędzi, a reszta to miejsce na podpis i na powiększone ikony.
//! Kolejność ikon jest listą `Cell`, a ich miejsca liczą się z niej od nowa za każdym razem (`Dock::plan`), więc zdarzenia, które
//! przychodzą kilka naraz, zanim powstanie klatka, widzą zawsze aktualny układ. Ruch jest tylko dodatkiem do tych miejsc.
//!
//! Program podaje stan metodami: `look`, `items`, `groups`, `bin`, `mode`, `screen`, `icon`, `files`, `copied`, `landed`, `problem`,
//! a na prośby odpowiada przez `added`, `taken`, `refused` i `kept`.

mod drag;
mod files;
mod label;
mod paint;
mod pose;
mod rim;
mod shift;
#[cfg(test)]
mod tests;
pub(crate) mod trash;
mod zoom;

use crate::{
    look::{Look, Side},
    theme::Theme,
    Tell,
};
use canvas::{
    curve::{over, Curve, Move, EASE},
    geom::{pt, Mat, Point, Rect, Size},
    gfx::Picture,
    node::{Drag as Pulled, Id, Node},
    stage::{Cx, Drop, Effect, View},
    text::Text,
};
use pose::{Play, KEPT};
use serde::Deserialize;
use std::{collections::HashMap, rc::Rc};
use words::pick;

/* ---- to, co mówi program ---- */

/// Skrót na półce albo separator (`src/pins.rs`).
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
pub struct Pin {
    pub name: String,
    pub target: String,
    /// Adresy programów, które ta pozycja zastępuje, małymi literami.
    #[serde(default)]
    pub also: Vec<String>,
}

/// Otwarty program (`src/taskbar.rs`).
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
pub struct Group {
    pub target: String,
    pub name: String,
    #[serde(default)]
    pub active: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Deserialize)]
pub struct Bin {
    /// Czy stoi na półce.
    pub shown: bool,
    /// Czy coś w nim leży.
    pub full: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Open,
    /// Został sam uchwyt przy krawędzi.
    Handle,
    #[default]
    Hidden,
}

/// Odpowiedź na `Act::Trash`.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Taken {
    /// Co się udało, słowami do pokazania.
    pub undo: Option<String>,
    pub stopped: bool,
    pub skipped: bool,
}

/// Pozycja, którą się przypina albo zdejmuje.
#[derive(Clone, PartialEq, Debug)]
pub struct Item {
    pub name: String,
    pub target: String,
}

/// O co półka prosi program. W komentarzach polecenie, które to zastępuje.
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// Rozmiar półki w spoczynku, bez powiększenia i bez miejsca na plik; z niego program liczy okno, zajęte miejsce i pola, które
    /// łapią wskaźnik i pliki (`set_layout`).
    Size(Size),
    /// Brakuje obrazka; odpowiedzią jest `Dock::icon` (`icon`). Przyda się największy, jaki będzie widać: `Dock::largest`.
    Icon(String),
    /// Otwiera skrót albo Kosz (`launch`). Gdy się nie uda, `Dock::refused`.
    Launch(String),
    /// Przełącza otwarty program (`click_app`). `area` to miejsce ikony w oknie.
    Click { target: String, area: Rect },
    /// Wskaźnik wszedł na otwarty program, można pokazać podgląd okien (`hover_app`).
    Hover { target: String, area: Rect },
    /// Menu skrótu, separatora albo samej półki (`show_menu`).
    Menu(Option<String>),
    /// Menu otwartego programu; `item` to jego skrót, gdy jest przypięty (`app_menu`).
    AppMenu { target: String, item: Option<String> },
    /// Menu Kosza (`trash_menu`).
    BinMenu,
    /// Okno wyboru programów, z podpowiedzi na pustej półce (`open_popup` z nazwą `picker`).
    Picker,
    /// Pliki upuszczone między ikony (`add_paths`). Odpowiedzią jest `Dock::added`.
    Add { paths: Vec<String>, index: usize },
    /// Pliki upuszczone na Kosz (`trash_take`). Odpowiedzią jest `Dock::taken`.
    Trash(Vec<String>),
    /// Zdejmuje pozycję z półki (`toggle_app`). Gdy się nie uda, `Dock::kept`.
    Unpin(Item),
    /// Przypina otwarty program i ustawia go na miejscu (`toggle_app`, a po nim `reorder`). Gdy się nie uda, `Dock::problem`.
    Pin { item: Item, order: Vec<String> },
    /// Nowa kolejność skrótów i separatorów (`reorder`). Gdy się nie uda, `Dock::problem`.
    Order(Vec<String>),
}

const FILES: &str = "dockyard:files";
const BIN: &str = "shell:RecycleBinFolder";
const HINT_ID: &str = "podpowiedź";

/// Separator to pozycja na liście skrótów, tyle że bez programu.
fn is_gap(target: &str) -> bool {
    target.starts_with("dockyard:gap:")
}

/// Czy skrót z półki stoi za tym otwartym programem. `\*\` w adresie to dowolny folder z numerem wersji (`src/pins.rs`).
pub fn stands(pin: &Pin, group: &Group) -> bool {
    let target = group.target.to_lowercase();
    let fits = |address: &str| {
        let Some((folder, file)) = address.split_once("\\*\\") else { return address == target };
        let between = || target.strip_prefix(folder)?.strip_prefix('\\')?.strip_suffix(file)?.strip_suffix('\\');
        between().is_some_and(|name| !name.contains('\\') && name.as_bytes().windows(3).any(|w| w[0].is_ascii_digit() && w[1] == b'.' && w[2].is_ascii_digit()))
    };
    fits(&pin.target.to_lowercase()) || pin.also.iter().any(|address| fits(address))
}

/* ---- wymiary ---- */

const EDGE: f32 = 8.0; // odstęp od paska albo od krawędzi ekranu; ten sam jest w src/dock.rs
const ENDS: f32 = 90.0; // margines okna na obu końcach półki (src/dock.rs)
const FRAME: f32 = 6.0; // obwódka i odstęp od ikon
const GAP: f32 = 2.0; // odstęp między ikonami
const CELL: f32 = 14.0; // o tyle miejsce ikony jest większe od niej
const LINE: f32 = 9.0; // kreska z marginesami; tyle samo zajmuje separator
const RULE: f32 = 28.0; // długość kreski
const HINT: f32 = 16.0; // odstęp napisu na pustej półce od jego końców

const AT_ONCE: Move = over(0.0, Curve::Linear);
/// Sąsiedzi suwają się na nowe miejsca, a puszczona ikona wraca na swoje.
const SLIDE: Move = over(220.0, Curve::Bezier(0.2, 0.8, 0.2, 1.0));

/* ---- co stoi na półce ---- */

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Pin,
    Gap,
    /// Kreska między skrótami a otwartymi programami.
    Divider,
    /// Otwarty program, który nie jest przypięty.
    Run,
    /// Kreska przed Koszem.
    Edge,
    Bin,
    /// Miejsce na plik, który ktoś trzyma nad półką.
    Slot,
}

struct Cell {
    id: Id,
    kind: Kind,
    target: String,
    name: String,
    group: Option<Group>,
    /// Długość wzdłuż półki, jaka była w ostatniej klatce.
    long: f32,
    /// Powiększenie w doku.
    size: f32,
    /// Skąd ikona jedzie na swoje miejsce i od kiedy.
    from: Option<(Point, f64)>,
    /// Fala po lądowaniu sąsiada: od kiedy i jak daleko on jest.
    ripple: Option<(f64, f32)>,
    hop: Option<f64>,
    gulp: Option<f64>,
    land: Option<f64>,
    /// Od kiedy się kołysze.
    jiggle: Option<f64>,
    /// Opóźnienie, z jakim wyrasta po zmianie układu.
    late: f32,
    /// Przeciągana: przesunięcie od swojego miejsca do wskaźnika.
    hand: Option<Point>,
    /// Jej cień, w kształcie obrazka.
    shade: Option<Picture>,
    /// Puszczona zniknie z półki.
    leaving: bool,
    /// Znika, bo ją zdjęto.
    puff: Option<f64>,
    /// Jak wraca na miejsce po przeciąganiu.
    back: Option<Move>,
    born: f64,
    /// Miejsce na plik jest otwarte albo właśnie się zamyka, od tej chwili.
    shut: Option<f64>,
}

impl Cell {
    fn new(id: Id, kind: Kind, target: &str, long: f32, now: f64) -> Self {
        Cell {
            id, kind, target: target.into(), name: String::new(), group: None, long, size: 1.0, from: None, ripple: None, hop: None, gulp: None, land: None, jiggle: None, late: 0.0, hand: None, shade: None, leaving: false,
            puff: None, back: None, born: now, shut: None,
        }
    }
    /// Ma ikonę, którą się klika.
    fn is_app(&self) -> bool {
        matches!(self.kind, Kind::Pin | Kind::Run | Kind::Bin)
    }
    /// Liczy się w kolejności skrótów.
    fn is_pinned(&self) -> bool {
        matches!(self.kind, Kind::Pin | Kind::Gap)
    }
}

/// Obrazek programu albo to, kiedy znów o niego zapytać.
#[derive(Default)]
struct Art {
    picture: Option<Picture>,
    tries: usize,
    again: Option<f64>,
}

/// Miejsca wszystkiego na półce, w oknie, bez ruchu i bez uniesienia.
struct Plan {
    shelf: Rect,
    list: Rect,
    /// Tak długie jak lista; to, czego nie widać, ma zerowy rozmiar.
    cells: Vec<Rect>,
    hint: Option<Rect>,
    rows: usize,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Press(Id),
    Pull(Id, Pulled),
    Menu(Option<Id>),
    Enter(Id),
    Leave(Id),
    Hint(Pulled),
    OpenPicker,
}

pub struct Dock {
    tell: Tell<Act>,
    look: Option<Rc<Look>>,
    theme: Rc<Theme>,
    light: bool,
    side: Side,
    docked: bool,
    shift: shift::Shift,

    pins: Vec<Pin>,
    open: Vec<Group>,
    bin: Bin,
    loaded: bool,
    mode: Mode,
    copied: Option<f32>,
    screen: Size,
    window: Size,
    art: HashMap<String, Art>,

    list: Vec<Cell>,
    /// Kreska między skrótami a programami jest widoczna.
    divided: bool,
    icon: f32,
    said: Option<Size>,
    hint_long: f32,

    /// Ikona pod wskaźnikiem.
    near: Option<Id>,
    /// Wskaźnik wzdłuż listy; nic, gdy niczego nie powiększamy.
    cursor: Option<f32>,
    /// Kiedy ikony ostatnio urosły o krok.
    chase: Option<f64>,
    /// Dodatkowe miejsce na obu końcach, bo powiększone ikony wychodzą poza listę.
    extra: f32,
    /// Odsunięcia z ostatniej klatki, po kolei jak na liście: wzdłuż półki.
    pushed: Vec<f32>,
    /// Ruch całej półki: uniesienie, ugięcie, chowanie.
    lift: Mat,
    caught: Option<f64>,

    drag: Option<drag::Drag>,
    hold: files::Hold,
    label: label::Label,
    trash: Rc<trash::Art>,
}

impl Dock {
    pub fn new(tell: Tell<Act>) -> Self {
        let look = Look::default();
        Dock {
            tell, theme: Rc::new(Theme::new(&look, false)), look: None, light: false, side: Side::Bottom, docked: false, shift: Default::default(),
            pins: Vec::new(), open: Vec::new(), bin: Bin::default(), loaded: false, mode: Mode::default(), copied: None, screen: Size { w: 1920.0, h: 1080.0 }, window: Size::default(), art: HashMap::new(),
            list: vec![Cell::new("kreska".into(), Kind::Divider, "", LINE, 0.0)], divided: false, icon: 32.0, said: None, hint_long: 0.0,
            near: None, cursor: None, chase: None, extra: 0.0, pushed: Vec::new(), lift: Mat::ID, caught: None,
            drag: None, hold: Default::default(), label: Default::default(), trash: Default::default(),
        }
    }

    fn tell(&self, act: Act) {
        (self.tell)(act);
    }

    fn style(&self) -> Rc<Look> {
        self.look.clone().unwrap_or_default()
    }

    /* ---- co mówi program ---- */

    /// Skróty po kolei (zdarzenie `items`). Program podaje je także na początku.
    pub fn items(&mut self, next: Vec<Pin>, cx: &mut Cx) {
        let first = !std::mem::replace(&mut self.loaded, true);
        let had = |target: &str| self.pins.iter().any(|pin| pin.target == target);
        let fresh: Vec<String> = next.iter().filter(|pin| !first && !had(&pin.target) && !is_gap(&pin.target)).map(|pin| pin.target.clone()).collect();
        // Pod tą samą ścieżką może się później pojawić inny skrót.
        let gone: Vec<String> = self.pins.iter().filter(|pin| !next.iter().any(|item| item.target == pin.target)).map(|pin| pin.target.clone()).collect();
        gone.iter().for_each(|target| drop(self.art.remove(target)));
        self.pins = next;
        self.arrange(&fresh, cx);
        if first {
            self.list.iter_mut().for_each(|cell| cell.land = None); // pierwsze wczytanie odbywa się bez ruchu
        }
    }

    /// Otwarte programy (zdarzenie `groups`).
    pub fn groups(&mut self, next: Vec<Group>, cx: &mut Cx) {
        let changed = self.open != next;
        self.open = next;
        // W trakcie przeciągania ikony wróciłyby na stare miejsca; odświeży je puszczenie.
        if self.docked && changed && !self.drag.as_ref().is_some_and(|drag| drag.moved) {
            self.arrange(&[], cx);
        }
    }

    /// Stan Kosza (`trash` i `trash_state`).
    pub fn bin(&mut self, next: Bin, cx: &mut Cx) {
        let moves = next.shown != self.bin.shown;
        self.bin = next;
        if moves && self.loaded {
            self.arrange(&[], cx);
        }
    }

    /// Czy półkę widać i czy wskaźnik jest nad nią (zdarzenie `dock`). Bez wskaźnika okno przepuszcza kliknięcia, więc samo nie dowie
    /// się, że go już nie ma.
    pub fn mode(&mut self, mode: Mode, over: bool, cx: &mut Cx) {
        self.mode = mode;
        if mode == Mode::Hidden {
            self.finish_shift(cx); // schowane okno nie ma klatek, a rozmiar półki ma być znany od razu
        }
        if !over {
            self.away();
        }
    }

    /// Miejsce na ekranie bez zajętych krawędzi (`screen.availWidth` i `availHeight` na stronie); zależy od niego, ile ikon się zmieści.
    pub fn screen(&mut self, screen: Size, cx: &mut Cx) {
        if self.screen != screen {
            self.screen = screen;
            self.arrange(&[], cx);
        }
    }

    /// Obrazek dla adresu z `Act::Icon` albo nic, gdy się nie udało. Wtedy półka sama zapyta jeszcze dwa razy.
    pub fn icon(&mut self, target: &str, picture: Option<Picture>, cx: &mut Cx) {
        let Some(art) = self.art.get_mut(target) else { return };
        art.again = None;
        if picture.is_some() {
            art.picture = picture;
        } else if art.picture.is_none() {
            art.tries += 1;
            art.again = [700.0, 3000.0].get(art.tries - 1).map(|wait| cx.now + wait);
        }
    }

    /// Bok obrazka, przy którym powiększona ikona jest jeszcze ostra.
    pub fn largest(&self, scale: f32) -> u32 {
        let dock = &self.style().style.dock;
        (dock.icon * dock.zoom.max(1.2) * scale).ceil() as u32
    }

    /// Postęp pracy na plikach w procentach albo nic, gdy żadna nie trwa (`files-progress`).
    pub fn copied(&mut self, percent: Option<f32>) {
        self.copied = percent;
    }

    /// Kłopot do pokazania nad półką (zdarzenie `problem` i odmowy).
    pub fn problem(&mut self, text: impl Into<String>, cx: &mut Cx) {
        self.label.complain(text.into(), cx.now);
    }

    /// Nie udało się otworzyć skrótu z `Act::Launch`.
    pub fn refused(&mut self, target: &str, reason: &str, cx: &mut Cx) {
        let name = self.list.iter().find(|cell| cell.target == target && cell.is_app()).map_or(target, |cell| &cell.name).to_owned();
        self.problem(words::say!("Nie udało się otworzyć „{name}”: {reason}", "Could not open “{name}”: {reason}"), cx);
    }

    /* ---- układ ---- */

    fn at(&self, id: Id) -> Option<usize> {
        self.list.iter().position(|cell| cell.id == id)
    }

    fn cell(&mut self, id: Id) -> Option<&mut Cell> {
        self.list.iter_mut().find(|cell| cell.id == id)
    }

    /// Nic nie jest przypięte ani otwarte, więc półka podpowiada, co z nią zrobić.
    fn is_empty(&self) -> bool {
        self.pins.iter().all(|pin| is_gap(&pin.target)) && !self.list.iter().any(|cell| cell.kind == Kind::Run)
    }

    /// Obok Kosza podpowiedź zostaje na miejscu także podczas przeciągania, żeby Kosz nie uciekał spod ręki.
    fn has_hint(&self) -> bool {
        self.is_empty() && (self.bin.shown || !self.hold.dropping)
    }

    fn hint_words() -> &'static str {
        pick("Przeciągnij tu skrót z pulpitu", "Drag a shortcut here from the desktop")
    }

    /// Długość, do której dąży pozycja.
    fn goal(&self, cell: &Cell) -> f32 {
        match cell.kind {
            Kind::Divider | Kind::Edge => LINE,
            Kind::Slot => if cell.shut.is_some() { 0.0 } else { self.icon + CELL + 8.0 },
            _ if cell.leaving => 0.0,
            Kind::Gap => LINE,
            _ => self.icon + CELL,
        }
    }

    fn seen(&self, cell: &Cell) -> bool {
        cell.kind != Kind::Divider || self.divided
    }

    /// Miejsca teraz.
    fn plan(&self) -> Plan {
        self.measure(self.extra, |cell| self.seen(cell).then_some(cell.long))
    }

    /// Rozkłada pozycje; `long` mówi, ile która zajmuje, a `None` pomija ją.
    fn measure(&self, extra: f32, long: impl Fn(&Cell) -> Option<f32>) -> Plan {
        let (side, thick) = (self.side, self.icon + CELL);
        let longs: Vec<Option<f32>> = self.list.iter().map(long).collect();
        let whole = |wide: &[Option<f32>]| wide.iter().flatten().sum::<f32>() + GAP * (wide.iter().flatten().count().max(1) - 1) as f32;
        // Sama kreska bez ikon nie ma czego oddzielać.
        let any = self.list.iter().zip(&longs).any(|(cell, long)| long.is_some() && !matches!(cell.kind, Kind::Divider | Kind::Edge));
        // Długa półka zawija się do następnego rzędu, a dok się kurczy (`fit`).
        let most = if self.docked { f32::INFINITY } else { self.screen.w - 320.0 };
        let items = if any { whole(&longs).min(most) } else { 0.0 };
        let mut spots = Vec::with_capacity(longs.len());
        let (mut at, mut row) = (0.0f32, 0usize);
        for long in &longs {
            let Some(long) = long.filter(|_| any) else {
                spots.push(None);
                continue;
            };
            if at > 0.0 && at + long > items + 0.01 {
                (at, row) = (0.0, row + 1);
            }
            spots.push(Some((at, long, row)));
            at += long + GAP;
        }
        let rows = row + 1;
        let deep = thick * rows as f32 + GAP * row as f32;
        let hint = self.has_hint().then_some(self.hint_long);
        let between = if any && hint.is_some() { GAP } else { 0.0 };
        let length = items + hint.unwrap_or(0.0) + between + 2.0 * (FRAME + extra);
        let depth = deep + 2.0 * FRAME;
        let Size { w, h } = self.window;
        let (start, cross) = match side {
            Side::Bottom => (w / 2.0 - length / 2.0, h - EDGE - depth),
            Side::Left => (h / 2.0 - length / 2.0, EDGE),
            Side::Right => (h / 2.0 - length / 2.0, w - EDGE - depth),
        };
        let inner = start + FRAME + extra;
        // Podpowiedź stoi za separatorami, ale przed Koszem.
        let (list, hint_at) = if self.bin.shown { (inner + hint.unwrap_or(0.0) + between, inner) } else { (inner, inner + items + between) };
        Plan {
            shelf: side.lay((start, length), (cross, depth)),
            list: side.lay((list, items), (cross + FRAME, deep)),
            cells: spots.into_iter().map(|spot| spot.map_or(Rect::default(), |(at, long, row)| side.lay((list + at, long), (cross + FRAME + row as f32 * (thick + GAP), thick)))).collect(),
            hint: hint.map(|long| side.lay((hint_at, long), (cross + FRAME + (deep - thick) / 2.0, thick))),
            rows,
        }
    }

    /// W doku ikony nie zawijają się do drugiego rzędu, tylko się kurczą, aż wszystkie zmieszczą się na ekranie, ale do pewnej granicy.
    fn fit(&mut self) {
        self.icon = self.style().style.dock.icon;
        let gaps = self.pins.iter().filter(|pin| is_gap(&pin.target)).count();
        let bin = self.bin.shown as usize;
        let count = self.list.iter().filter(|cell| cell.is_app()).count();
        if self.docked && count > 0 {
            let lines = LINE + 11.0 * (gaps + bin) as f32; // kreska z marginesami, a przy kolejnych także odstęp od sąsiada
            let whole = if self.side.upright() { self.screen.h } else { self.screen.w };
            let room = whole - 2.0 * ENDS - 20.0 - lines;
            let fitting = ((room - GAP * (count - 1) as f32) / count as f32).floor() - CELL;
            let least = if self.side.upright() { 16.0 } else { 24.0 }; // w pionie jest mniej miejsca
            self.icon = self.icon.min(fitting).max(least);
        }
    }

    /// Mówi programowi, jak duża jest półka w spoczynku. Liczy się to, dokąd dąży układ, a nie to, co jest w drodze.
    fn report(&mut self, again: bool) {
        if !self.loaded {
            return;
        }
        let Rect { w, h, .. } = self.measure(0.0, |cell| (self.seen(cell) && cell.kind != Kind::Slot).then(|| self.goal(cell))).shelf;
        let size = Size { w: w.round(), h: h.round() };
        if again || self.said != Some(size) {
            self.said = Some(size);
            self.tell(Act::Size(size));
        }
    }

    /// Prosi o obrazek, o ile go jeszcze nie ma i nikt o niego nie pytał.
    fn want(&mut self, target: &str) {
        if !self.art.contains_key(target) {
            self.art.insert(target.into(), Art::default());
            self.tell(Act::Icon(target.into()));
        }
    }

    /// Skróty, kreska, a po niej otwarte programy, które nie są przypięte. Na końcu, za swoją kreską, Kosz.
    fn arrange(&mut self, fresh: &[String], cx: &mut Cx) {
        self.window = cx.size;
        self.hint_long = cx.width(&Text { words: Self::hint_words().into(), ..Text::default() }).ceil() + 2.0 * HINT;
        let now = cx.now;
        let before = self.spots(now);
        // Nowa ikona zajmuje dokładnie to miejsce, które zrobiła dla niej luka.
        if let Some(slot) = self.hold.slot.filter(|_| !fresh.is_empty()) {
            self.hold.slot = None;
            self.list.retain(|cell| cell.id != slot);
        }
        let mut order: Vec<(Kind, String, String, Option<Group>)> = Vec::new();
        for pin in &self.pins {
            let gap = is_gap(&pin.target);
            let group = if self.docked && !gap { self.open.iter().find(|group| stands(pin, group)).cloned() } else { None };
            order.push((if gap { Kind::Gap } else { Kind::Pin }, pin.target.clone(), pin.name.clone(), group));
        }
        let pinned = order.len();
        order.push((Kind::Divider, String::new(), String::new(), None));
        if self.docked {
            let loose = self.open.iter().filter(|group| !self.pins.iter().any(|pin| stands(pin, group)));
            order.extend(loose.map(|group| (Kind::Run, group.target.clone(), group.name.clone(), Some(group.clone()))));
        }
        self.divided = pinned > 0 && order.len() > pinned + 1;
        if self.bin.shown {
            order.push((Kind::Edge, String::new(), String::new(), None));
            order.push((Kind::Bin, BIN.into(), pick("Kosz", "Recycle Bin").into(), None));
        }
        let name = |kind: Kind, target: &str| -> Id {
            match kind {
                Kind::Divider => "kreska".into(),
                Kind::Edge => "kreska przed Koszem".into(),
                Kind::Run => ("program", target).into(),
                _ => ("skrót", target).into(),
            }
        };
        let kept: Vec<Id> = order.iter().map(|(kind, target, ..)| name(*kind, target)).collect();
        self.list.retain(|cell| cell.kind == Kind::Slot || kept.contains(&cell.id));
        let mut at = 0;
        for ((kind, target, words, group), id) in order.into_iter().zip(kept) {
            while self.list.get(at).is_some_and(|cell| cell.kind == Kind::Slot) {
                at += 1; // miejsce na plik zostaje tam, gdzie jest
            }
            if self.list.get(at).is_none_or(|cell| cell.id != id) {
                let cell = match self.at(id) {
                    Some(old) => self.list.remove(old), // dalej na liście, bo wcześniejsze są już ustawione
                    None => {
                        let mut cell = Cell::new(id, kind, &target, 0.0, now);
                        cell.long = self.goal(&cell);
                        if kind == Kind::Gap {
                            cell.land = Some(now);
                        }
                        if matches!(kind, Kind::Pin | Kind::Run) {
                            self.want(&target);
                        }
                        cell
                    }
                };
                self.list.insert(at, cell);
            }
            let cell = &mut self.list[at];
            (cell.name, cell.group) = (words, group);
            at += 1;
        }
        if self.near.is_some_and(|near| self.at(near).is_none()) {
            self.set_near(None);
        }
        if self.drag.as_ref().is_some_and(|drag| self.at(drag.id).is_none()) {
            self.drag = None;
        }
        self.glide(before, cx);
        for target in fresh {
            if let Some(cell) = self.list.iter_mut().find(|cell| cell.kind == Kind::Pin && cell.target == *target) {
                cell.land = Some(now);
            }
        }
        if let Some(first) = fresh.first() {
            self.caught = Some(now);
            self.ripple(first, now);
        }
        self.fit();
        self.report(false);
    }

    /// Miejsca, z których ikony ruszą, gdy układ się zmieni. W doku liczą się od początku listy i w spoczynku, a na zwykłej półce od
    /// brzegu okna, bo ona rośnie na obie strony.
    fn spots(&self, now: f64) -> Vec<(Id, Point)> {
        let plan = self.plan();
        let from = if self.docked { pt(plan.list.x, plan.list.y) } else { pt(0.0, 0.0) };
        self.list.iter().zip(&plan.cells).filter(|(cell, _)| self.seen(cell)).map(|(cell, r)| {
            let (x, y) = if self.docked { (0.0, 0.0) } else { slid(cell, now) };
            (cell.id, pt(r.x - from.x + x, r.y - from.y + y))
        }).collect()
    }

    /// Ikony przesuwają się z poprzednich miejsc na nowe, zamiast przeskoczyć.
    fn glide(&mut self, before: Vec<(Id, Point)>, cx: &Cx) {
        if cx.still {
            return;
        }
        let after = self.spots(f64::INFINITY);
        let held = self.drag.as_ref().map(|drag| drag.id);
        for cell in &mut self.list {
            let find = |spots: &[(Id, Point)]| spots.iter().find(|(id, _)| *id == cell.id).map(|(_, p)| *p);
            let (Some(old), Some(new)) = (find(&before), find(&after)) else { continue };
            let (dx, dy) = (old.x - new.x, old.y - new.y);
            // Przeciągana ikona idzie za wskaźnikiem.
            if Some(cell.id) != held && (dx.abs() > 0.01 || dy.abs() > 0.01) {
                cell.from = Some((pt(dx, dy), cx.now));
            }
        }
    }

    /// Sąsiedzi podskakują od miejsca lądowania na boki, jak fala po wrzuceniu kamienia.
    fn ripple(&mut self, from: &str, now: f64) {
        let start = self.list.iter().filter(|cell| cell.is_app()).position(|cell| cell.kind == Kind::Pin && cell.target == from);
        let Some(start) = start else { return };
        for (i, cell) in self.list.iter_mut().filter(|cell| cell.is_app()).enumerate() {
            let far = i.abs_diff(start);
            if (1..=5).contains(&far) {
                cell.ripple = Some((now, far as f32));
            }
        }
    }

    /* ---- gdzie co widać ---- */

    /// Prostokąt pozycji na ekranie, tak jak ją teraz widać.
    fn area(&self, id: Id, now: f64) -> Option<Rect> {
        let at = self.at(id)?;
        let r = self.plan().cells[at];
        Some(self.turned(at, &r, now).bounds(&r))
    }

    /// Szkło na ekranie, tak jak je teraz widać.
    fn glass(&self) -> Rect {
        self.lift.bounds(&self.plan().shelf)
    }

    /* ---- wskaźnik ---- */

    fn set_near(&mut self, near: Option<Id>) {
        if self.near == near {
            return;
        }
        self.near = near;
        if self.label.is_problem() {
            return;
        }
        match near.and_then(|id| self.at(id)) {
            Some(at) => self.label.say(self.list[at].name.clone(), Some(self.list[at].id)),
            None => self.label.hide(),
        }
    }

    /// Wskaźnika nie ma już nad półką.
    fn away(&mut self) {
        self.set_near(None);
        self.cursor = None;
    }

    fn enter(&mut self, id: Id, cx: &Cx) {
        if self.drag.is_some() {
            return; // reszta półki nie wie, że coś nad nią przechodzi
        }
        let Some(at) = self.at(id) else { return };
        // Rosnący dok może podsunąć ikonę pod nieruchomy wskaźnik.
        if self.cursor.is_some() && self.list[at].is_app() {
            self.set_near(Some(id));
        }
        if let (Some(target), Some(area)) = (self.list[at].group.as_ref().map(|group| group.target.clone()), self.area(id, cx.now)) {
            self.tell(Act::Hover { target, area });
        }
    }

    /// Kliknięcie: otwarty program przełącza się, a nieotwarty rusza ze skrótu.
    fn activate(&mut self, id: Id, cx: &Cx) {
        let area = self.area(id, cx.now);
        let Some(cell) = self.cell(id) else { return };
        let act = match (&cell.group, area) {
            (Some(group), Some(area)) => Act::Click { target: group.target.clone(), area },
            _ => {
                cell.hop = Some(cx.now);
                Act::Launch(cell.target.clone())
            }
        };
        self.tell(act);
    }

    fn menu(&mut self, id: Option<Id>) {
        let act = match id.and_then(|id| self.at(id)).map(|at| &self.list[at]) {
            None => Act::Menu(None),
            Some(cell) if cell.kind == Kind::Bin => Act::BinMenu,
            Some(Cell { group: Some(group), kind, target, .. }) => Act::AppMenu { target: group.target.clone(), item: (*kind == Kind::Pin).then(|| target.clone()) },
            Some(cell) => Act::Menu(Some(cell.target.clone())),
        };
        self.tell(act);
    }
}

/// Ile zostało drogi na nowe miejsce.
fn slid(cell: &Cell, now: f64) -> (f32, f32) {
    match cell.from {
        Some((far, start)) if now - start < SLIDE.ms as f64 => {
            let left = 1.0 - SLIDE.curve.at(((now - start) / SLIDE.ms as f64) as f32);
            (far.x * left, far.y * left)
        }
        _ => (0.0, 0.0),
    }
}

/// Czy na coś przyszła już pora; jeśli nie, budzi widok w odpowiedniej chwili.
fn due(cx: &mut Cx, at: f64) -> bool {
    if cx.now + 0.01 < at {
        let wait = at - cx.now;
        cx.later(wait);
    }
    cx.now + 0.01 >= at
}

impl View for Dock {
    type Msg = Msg;

    fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
        self.window = cx.size;
        self.keep_time(cx);
        self.stretch(cx);
        self.magnify(cx);
        self.paint(cx)
    }

    fn update(&mut self, message: Msg, cx: &mut Cx) {
        match message {
            Msg::Press(id) => self.activate(id, cx),
            Msg::Pull(id, how) => self.pull(id, how, cx),
            Msg::Menu(id) => self.menu(id),
            Msg::Enter(id) => self.enter(id, cx),
            Msg::Leave(id) => {
                if self.cursor.is_some() && self.near == Some(id) {
                    self.set_near(None);
                }
            }
            Msg::Hint(_) => {}
            Msg::OpenPicker => self.tell(Act::Picker),
        }
    }

    fn moved(&mut self, at: Option<Point>, cx: &mut Cx) -> bool {
        if self.drag.is_some() {
            return true; // ikona idzie za wskaźnikiem
        }
        let Some(p) = at else {
            self.away();
            return true;
        };
        let near = self.list.iter().find(|cell| cell.is_app() && cx.hovered(cell.id)).map(|cell| cell.id);
        self.set_near(near);
        // Liczymy od początku listy w spoczynku: powiększenie rozpycha półkę po równo, więc on się nie rusza.
        let cursor = (self.docked && !cx.still).then(|| self.side.along(p) - self.side.span(&self.plan().list).0);
        let moves = self.cursor != cursor;
        self.cursor = cursor;
        moves
    }

    fn drop(&mut self, drop: &Drop, cx: &mut Cx) -> Effect {
        self.files(drop, cx)
    }
}

impl Dock {
    /// Wszystko, na co przyszła pora.
    fn keep_time(&mut self, cx: &mut Cx) {
        self.step_shift(cx);
        self.wait_for_files(cx);
        if self.drag.as_ref().is_some_and(|drag| !cx.held(drag.id)) {
            self.release(false, cx); // puszczenie nie dotarło, na przykład półki już nie było na ekranie
        }
        let mut ask = Vec::new();
        for (target, art) in &mut self.art {
            if art.again.is_some_and(|at| due(cx, at)) {
                art.again = None;
                ask.push(target.clone());
            }
        }
        ask.into_iter().for_each(|target| self.tell(Act::Icon(target)));
        let mut gone = Vec::new();
        for cell in &mut self.list {
            if cell.puff.is_some_and(|start| due(cx, start + if cx.still { 0.0 } else { drag::PUFF })) && cell.hand.is_some() {
                cell.hand = None; // już zniknęła, więc teraz znika z listy
                gone.push(Item { name: cell.name.clone(), target: cell.target.clone() });
            }
            for start in [&mut cell.hop, &mut cell.gulp, &mut cell.land] {
                if start.is_some_and(|start| due(cx, start + KEPT)) {
                    *start = None;
                }
            }
        }
        gone.into_iter().for_each(|item| self.tell(Act::Unpin(item)));
    }

    /// Długości, które są w drodze: zamykająca się luka, miejsce na plik, zmiana wielkości ikon.
    fn stretch(&mut self, cx: &mut Cx) {
        let frozen = self.shift.waits();
        for at in 0..self.list.len() {
            let cell = &self.list[at];
            let (goal, slot) = (self.goal(cell), cell.kind == Kind::Slot);
            let how = if frozen { AT_ONCE } else { over(if slot { 200.0 } else { 180.0 }, EASE) };
            let first = if slot { 0.0 } else { goal };
            self.list[at].long = cx.enter((cell.id, "długość"), first, goal, how);
        }
    }

    /// Krok powiększania.
    fn magnify(&mut self, cx: &mut Cx) {
        self.pushed = vec![0.0; self.list.len()];
        if !self.docked {
            (self.cursor, self.chase, self.extra) = (None, None, 0.0);
            self.list.iter_mut().for_each(|cell| cell.size = 1.0);
            return;
        }
        if self.cursor.is_none() && self.list.iter().all(|cell| cell.size == 1.0) {
            (self.chase, self.extra) = (None, 0.0);
            return;
        }
        let plan = self.plan();
        let begin = self.side.span(&plan.list).0;
        let apps: Vec<usize> = (0..self.list.len()).filter(|at| self.list[*at].is_app()).collect();
        let rest: Vec<zoom::Spot> = apps.iter().map(|at| self.side.span(&plan.cells[*at])).map(|(start, long)| zoom::Spot { start: start - begin, long }).collect();
        let goals = zoom::goals(&rest, self.cursor, self.style().style.dock.zoom);
        let pull = if cx.still { 1.0 } else { zoom::pull(self.chase.map(|last| cx.now - last)) };
        let mut moves = false;
        for (at, goal) in apps.iter().zip(&goals) {
            let cell = &mut self.list[*at];
            cell.size = zoom::near(cell.size, *goal, pull);
            moves |= cell.size != *goal;
        }
        self.chase = moves.then_some(cx.now);
        if moves {
            cx.soon();
        }
        let sizes: Vec<f32> = apps.iter().map(|at| self.list[*at].size).collect();
        let row = zoom::part(&rest, &sizes);
        self.extra = row.grown / 2.0;
        // Odstępy między ikonami nie rosną, więc kreska jedzie razem z tym, w którym stoi. Za ostatnią ikoną idzie jej koniec.
        let mut next = apps.len();
        for at in (0..self.list.len()).rev() {
            if next > 0 && apps[next - 1] == at {
                next -= 1;
                self.pushed[at] = row.shift[next];
            } else if self.list[at].kind != Kind::Slot {
                self.pushed[at] = row.push[next];
            }
        }
    }

    /// Co ikona teraz robi i od kiedy.
    fn playing(&mut self, at: usize, now: f64) -> Option<(Play, f64)> {
        let (near, arrives) = (self.near, self.shift.arrives());
        let cell = &mut self.list[at];
        if !cell.is_app() {
            return None;
        }
        let other = arrives.map(|start| (Play::Arrive(cell.late), start)).or(cell.land.map(|start| (Play::Land, start))).or(cell.gulp.map(|start| (Play::Gulp, start))).or(cell.hop.map(|start| (Play::Hop, start)));
        // Kto przestał robić co innego, a wskaźnik wciąż nad nim jest, kołysze się od nowa.
        cell.jiggle = if other.is_none() && near == Some(cell.id) { cell.jiggle.or(Some(now)) } else { None };
        other.or(cell.jiggle.map(|start| (Play::Jiggle, start)))
    }
}
