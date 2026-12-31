//! Okno „Pliki”: jedno okno, dwa wyglądy. Tu jest rama, układ i klawiatura, a resztę robią części z folderu `files`.
//!
//! Okno samo niczego nie rusza na dysku: prosi o to program (`Act`), a odpowiedzi dostaje z numerem prośby albo ścieżką.

mod acts;
mod art;
mod ask;
mod code;
mod data;
mod drag;
mod go;
mod head;
mod info;
mod list;
mod menu;
mod rows;
mod side;
#[cfg(test)]
mod tests;
mod words;

pub use data::*;
pub use list::Roll;

use crate::{frame, keys, reel::Reel, theme, Tell};
use canvas::{
    field::{Field, Input, Told},
    geom::{rect, Rect, Size},
    node::{row, stack, Drag, Id, Node},
    stage::{Cx, Drop, Effect, Key, Mods, View},
};
use go::Goal;
use list::Way;
use ::words::pick;
use std::{cell::RefCell, collections::HashSet, rc::Rc};
use words::{is_special, plain, Clock, BIN};

/// Klawiaturę ma cała lista, a nie jej pozycje.
const LIST: &str = "files-list";
const NAMING: &str = "files-name";
const SEARCH: &str = "search";
const ADDRESS: &str = "address";

/// Co się zmieniło.
#[derive(Clone, Copy, PartialEq, Debug)]
enum What {
    Place,
    Look,
    List,
    Options,
    Places,
    Choice,
    Naming,
    Cut,
}

/// Jak widać listę.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Grid,
    Icons,
    List,
    Columns,
    Gallery,
}

/// Gdzie co stoi w oknie.
#[derive(Clone, Copy, Default, Debug)]
struct Room {
    head: Rect,
    side: Rect,
    main: Rect,
    /// Panel szczegółów, tylko w Dockyard i gdy jest na niego miejsce.
    info: Option<Rect>,
    /// Zdanie o wynikach szukania.
    notice: Option<Rect>,
    /// Pasek nad Koszem.
    binned: Option<Rect>,
    foot: Option<Rect>,
}

#[derive(Clone)]
pub enum Msg {
    Nothing,
    Frame(frame::Act),
    Back,
    Next,
    Up,
    Climb,
    Again(String),
    Path(Drag),
    Address(Input),
    Crumb(String, Option<String>),
    CrumbMenu(Crumb),
    Between(Vec<Crumb>),
    Search(Input),
    Seek,
    Clear,
    View(Mode),
    Sort,
    Order(Sort),
    Share,
    Restore,
    Erase,
    Empty,
    Visit(String),
    Fold(Group),
    SideRoll(Roll),
    InfoRoll(Roll),
    InfoOpen,
    InfoShare,
    InfoCopy,
    InfoTrash,
    Item(Rc<str>, Rc<Entry>, Drag),
    Click(Rc<str>, Rc<Entry>),
    Double(Rc<Entry>),
    Context(Rc<str>, Rc<Entry>),
    Name(Input),
    Blank(Rc<str>, Drag),
    BlankContext(Rc<str>),
    Roll(Rc<str>, Roll),
    Across(Drag),
    MenuOver(usize, usize),
    MenuClick(usize, usize),
    /// Przycisk „tak” albo klik obok pytania.
    Yes(bool),
    No,
    PeekClose,
    PeekOpen,
    Code(Roll),
    CodeDrag(Drag),
    Toast,
}

/// Powód, z którym coś się nie udało.
fn said(reason: String) -> String {
    if reason.is_empty() { pick("Nie udało się tego zrobić.", "That did not work.").into() } else { reason }
}

pub struct Window {
    tell: Tell<Act>,
    clock: Clock,
    /// Wygląd macOS zamiast kafelków Dockyard.
    mac: bool,
    path: String,
    /// Początek kolumn.
    root: String,
    options: Options,
    places: Rc<Places>,
    find: Option<go::Find>,
    choice: Choice,
    /// Rośnie z każdym wyborem, także tym, który zrobiło samo okno.
    choices: u64,
    /// Rośnie, gdy człowiek coś wybrał albo dokądś poszedł: praca, która skończy się później, ma mu wtedy nie przeszkadzać.
    hand: u64,
    sum: RefCell<Option<(List, u64, List)>>,
    nothing: List,
    road: go::Road,
    asked: u32,

    jobs: Vec<acts::Job>,
    toast: Option<acts::Toast>,
    naming: Option<acts::Naming>,
    field: Field,
    /// Trwa usuwanie albo przywracanie.
    binning: bool,
    cut: HashSet<String>,
    cuts: u64,

    panes: list::Panes,
    pull: Option<list::Pull>,
    /// Drugi klik w nazwę: ścieżka, `hand` z tamtej chwili i kiedy zacząć pisać.
    rename_at: Option<(String, u64, f64)>,
    /// Pokazać pozycję, na której stoi klawiatura.
    reveal: bool,
    /// Nowe miejsce albo wygląd, więc lista zaczyna od początku.
    fresh: bool,
    art: art::Art,

    search: Field,
    address: Field,
    editing: bool,
    /// Pierwsze litery nazwy i kiedy przyszła ostatnia.
    typed: (String, f64),
    /// Okruszki i miejsca z panelu, na które da się upuścić pliki.
    crumb_spots: Vec<(Id, String)>,
    side_spots: Vec<(Id, String)>,
    side_reel: Reel,
    info_reel: Reel,
    /// Czego dotyczą szczegóły; nowe zaczynają się od góry.
    told: (u64, String),
    size: Size,

    menu: Option<menu::Menu>,
    ask: Option<ask::Ask>,
    peek: Option<info::Peek>,
    target: Option<drag::Target>,
    carry: drag::Carry,
}

impl Window {
    pub fn new(tell: Tell<Act>) -> Self {
        let mut window = Window {
            tell, clock: Clock::new(), mac: false, path: String::new(), root: String::new(), options: Options::default(), places: Rc::default(), find: None, choice: Choice::default(), choices: 0, hand: 0,
            sum: RefCell::default(), nothing: List::default(), road: go::Road::default(), asked: 0, jobs: Vec::new(), toast: None, naming: None, field: Field::new().named(NAMING).most(255), binning: false, cut: HashSet::new(), cuts: 0,
            panes: list::Panes::default(), pull: None, rename_at: None, reveal: false, fresh: true, art: art::Art::default(), search: Field::new().named(SEARCH).most(300), address: Field::new().named(ADDRESS).most(2000), editing: false,
            typed: (String::new(), f64::MIN), crumb_spots: Vec::new(), side_spots: Vec::new(), side_reel: Reel::default(), info_reel: Reel::default(), told: (0, String::new()), size: Size::default(),
            menu: None, ask: None, peek: None, target: None, carry: drag::Carry::default(),
        };
        window.begin();
        window
    }
    /// Zegar programu: teraz, w milisekundach, i przesunięcie strefy w minutach w danej chwili.
    pub fn clock(mut self, now: fn() -> i64, offset: fn(i64) -> i64) -> Self {
        self.clock = Clock { now, offset };
        self
    }
    /// Napis na pasku zadań.
    pub fn caption(&self) -> String {
        let name = self.title();
        if self.path.is_empty() { pick("Pliki", "Files").into() } else { ::words::say!("{name} – Pliki", "{name} – Files") }
    }
    /// Otwarty folder.
    pub fn folder(&self) -> &str {
        &self.path
    }
    /// Pokazać folder, a w nim plik (`files-go`).
    pub fn go_to(&mut self, path: &str, select: Option<String>, cx: &mut Cx) {
        self.close_peek(cx);
        self.give_up(cx);
        self.go(path, Goal { select: select.map(|path| vec![path]), ..Goal::default() }, cx);
    }

    fn act(&self, act: Act) {
        (self.tell)(act);
    }

    /// Mówi reszcie okna, co się zmieniło.
    fn tell(&mut self, what: What, cx: &mut Cx) {
        match what {
            What::Place => {
                self.fresh = true;
                self.art.forgive();
            }
            What::Look => self.fresh = true,
            What::Choice if self.is_peeking() => self.show_peek(cx),
            _ => {}
        }
        if matches!(what, What::Place | What::Look | What::List | What::Options) && self.find.is_none() && !cx.focused(SEARCH) {
            self.search.set("");
        }
        cx.redraw();
    }

    /// Widok wybrany w ustawieniach.
    fn wanted_mode(&self) -> Mode {
        match (self.mac, self.options.tiles, self.options.columns) {
            (false, InTiles::Grid, _) => Mode::Grid,
            (false, InTiles::List, _) | (true, _, InColumns::List) => Mode::List,
            (true, _, InColumns::Icons) => Mode::Icons,
            (true, _, InColumns::Columns) => Mode::Columns,
            (true, _, InColumns::Gallery) => Mode::Gallery,
        }
    }
    /// Wyniki szukania są z różnych folderów, więc zamiast kolumn jest lista.
    fn mode(&self) -> Mode {
        match self.wanted_mode() {
            Mode::Columns if self.find.is_some() => Mode::List,
            mode => mode,
        }
    }
    fn set_view(&mut self, view: Mode, cx: &mut Cx) {
        let mac = self.mac;
        self.set_options(|options| match view {
            Mode::Grid => options.tiles = InTiles::Grid,
            Mode::List if !mac => options.tiles = InTiles::List,
            Mode::List => options.columns = InColumns::List,
            Mode::Icons => options.columns = InColumns::Icons,
            Mode::Columns => options.columns = InColumns::Columns,
            Mode::Gallery => options.columns = InColumns::Gallery,
        }, cx);
    }

    fn room(&self, cx: &Cx) -> Room {
        let Size { w, h } = cx.size;
        let small = w < 900.0;
        let bin = self.path == BIN && self.here().is_some_and(|place| !place.entries.is_empty()) && self.trouble(&self.path).is_none();
        let mut room = Room::default();
        let mut top;
        let bottom;
        if self.mac {
            let side = if small { 188.0 } else { 220.0 };
            room.side = rect(0.0, 0.0, side, h);
            room.head = rect(side, 0.0, w - side, 52.0);
            room.foot = Some(rect(side, h - 30.0, w - side, 30.0));
            (top, bottom) = (52.0, h - 30.0);
            room.main = rect(side, 0.0, w - side, 0.0);
        } else {
            let side = if small { 196.0 } else { 222.0 };
            room.head = rect(10.0, 10.0, w - 20.0, 44.0);
            (top, bottom) = (64.0, h - 10.0);
            room.side = rect(10.0, top, side, bottom - top);
            // Węziej panel szczegółów oddaje miejsce plikom.
            room.info = (self.options.side && w >= 980.0).then(|| rect(w - 260.0, top, 250.0, bottom - top));
            let left = 20.0 + side;
            room.main = rect(left, 0.0, room.info.map_or(w - 10.0, |info| info.x - 10.0) - left, 0.0);
        }
        let mut take = |high: f32| {
            let r = rect(room.main.x, top, room.main.w, high);
            top += high;
            r
        };
        room.notice = self.find.is_some().then(|| take(if self.mac { 30.0 } else { 32.0 }));
        room.binned = bin.then(|| take(if self.mac { 45.0 } else { 46.0 }));
        (room.main.y, room.main.h) = (top, (bottom - top).max(0.0));
        room
    }

    /// Kółko nad listą zamyka menu.
    fn scrolled(&mut self, cx: &mut Cx) {
        self.close_menu(cx);
    }

    /* ---- klawiatura ---- */

    /// Pisanie pierwszych liter; ta sama litera kilka razy przechodzi po kolejnych plikach.
    fn type_to(&mut self, letter: &str, cx: &mut Cx) {
        if cx.now - self.typed.1 >= 800.0 {
            self.typed.0.clear();
        }
        self.typed.0.push_str(letter);
        self.typed.1 = cx.now;
        let first = self.typed.0.chars().next();
        let same = self.typed.0.chars().all(|each| Some(each) == first);
        let wanted = plain(if same { letter } else { &self.typed.0 });
        let entries = self.entries();
        let at = entries.iter().position(|entry| Some(&entry.path) == self.choice.cursor.as_ref());
        let from = if same { at.map_or(0, |at| at + 1) } else { at.unwrap_or(0) };
        let found = (0..entries.len()).map(|i| &entries[(from + i) % entries.len()]).find(|entry| plain(&entry.name).starts_with(&wanted));
        if let Some(entry) = found {
            self.choose(vec![entry.path.clone()], cx);
            self.reveal = true;
        }
    }
    fn select_all(&mut self, cx: &mut Cx) {
        let (paths, cursor) = (self.entries().iter().map(|entry| entry.path.clone()).collect(), self.choice.cursor.clone());
        self.choose_at(paths, cursor.clone(), cursor, cx);
    }
    /// Zaznaczone, a gdy nic nie jest zaznaczone, sam folder.
    fn chosen_paths(&self) -> Vec<String> {
        let chosen = self.chosen();
        if chosen.is_empty() && !is_special(&self.path) { vec![self.path.clone()] } else { chosen.iter().map(|entry| entry.path.clone()).collect() }
    }

    fn with_ctrl(&mut self, code: u16, shift: bool, cx: &mut Cx) -> bool {
        match (code, shift) {
            (0x4E, true) => self.new_folder(cx),
            (0x43, true) => {
                let paths = self.chosen_paths();
                if !paths.is_empty() {
                    self.copy_path(&paths, cx);
                }
            }
            (_, true) => return false,
            (0x41, _) => self.select_all(cx),
            (0x43, _) => self.copy(&self.chosen(), false, cx),
            (0x58, _) => self.copy(&self.chosen(), true, cx),
            (0x56, _) => self.paste(&self.path.clone(), cx),
            (0x5A, _) => self.undo(cx),
            (0x45, _) => cx.focus(SEARCH),
            (0x4C, _) => self.edit(cx),
            (0x48, _) => self.toggle_hidden(cx),
            (0x57, _) => frame::obey(frame::Act::Close, cx),
            _ => return false,
        }
        true
    }
    fn with_alt(&mut self, code: u16, cx: &mut Cx) -> bool {
        match code {
            keys::LEFT => self.go_back(cx),
            keys::RIGHT => self.next(cx),
            keys::UP => self.up(cx),
            0x44 => self.edit(cx),
            keys::ENTER => {
                let paths = self.chosen_paths();
                if !paths.is_empty() {
                    self.act(Act::Properties(paths));
                }
            }
            0x50 if !self.mac => self.set_options(|options| options.side = !options.side, cx),
            _ => return false,
        }
        true
    }
    fn alone(&mut self, code: u16, button: bool, cx: &mut Cx) -> bool {
        match code {
            keys::ENTER | keys::SPACE if button => return false,
            keys::ENTER => self.open(&self.chosen(), cx),
            keys::SPACE => self.toggle_peek(cx),
            keys::DELETE => self.trash(&self.chosen(), cx),
            keys::F2 => self.start_naming(None, None, cx),
            keys::F4 => self.edit(cx),
            keys::BACK if self.find.is_some() || self.can_back() => self.go_back(cx),
            keys::BACK => self.up(cx),
            keys::ESCAPE if self.find.is_some() => self.end_find(cx),
            keys::ESCAPE => self.choose(Vec::new(), cx),
            _ => return false,
        }
        true
    }
    /// Klawisz w polu: tylko to, czego nie robi samo pole.
    fn in_field(&mut self, code: u16, cx: &mut Cx) -> bool {
        if code != keys::ESCAPE {
            return false;
        }
        if cx.focused(SEARCH) {
            self.end_find(cx);
        } else if cx.focused(NAMING) {
            self.end_naming(false, true, cx);
        } else {
            self.editing = false;
            cx.focus(LIST);
        }
        true
    }
    fn name_input(&mut self, input: Input, cx: &mut Cx) {
        match self.field.take(input, cx) {
            Told::Enter => self.end_naming(true, true, cx),
            Told::Blurred => self.end_naming(true, false, cx),
            _ => {}
        }
    }

    fn body(&mut self, room: &Room, theme: &theme::Theme, cx: &mut Cx) -> Node<Msg> {
        let paint = rows::Paint::new(theme);
        let mut kids = vec![self.side(room, theme, cx)];
        kids.push(self.lists(room, theme, cx));
        kids.extend(self.over_list(room, theme, cx));
        if let Some(info) = room.info {
            kids.push(self.side_info(info, theme, cx));
        }
        kids.extend(self.head(room, theme, &paint, cx));
        if let Some(foot) = room.foot {
            kids.extend(self.foot(foot, theme, &paint, cx));
        }
        stack(kids).over()
    }

    /// Zaznaczone jest co innego, więc szczegóły zaczynają się od góry.
    fn follow_choice(&mut self) {
        if self.told.0 != self.choices || self.told.1 != self.path {
            self.told = (self.choices, self.path.clone());
            self.info_reel.top();
        }
    }
}

fn is_mac() -> bool {
    theme::look().explorer == "columns"
}

impl View for Window {
    type Msg = Msg;

    fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
        let theme = theme::now();
        if self.mac != is_mac() {
            self.mac = is_mac();
            self.close_menu(cx);
            self.tell(What::Look, cx);
        }
        if self.size != cx.size {
            self.size = cx.size;
            self.close_menu(cx);
        }
        self.tick(cx);
        if let Some((path, hand, when)) = self.rename_at.take_if(|(_, hand, _)| *hand == self.hand) {
            if cx.now < when {
                let left = when - cx.now;
                cx.later(left);
                self.rename_at = Some((path, hand, when));
            } else if self.choice.set.contains(&path) {
                self.start_naming(Some(&path), None, cx);
            }
        }
        self.lasso_tick(cx);
        self.carry_tick(cx);
        let room = self.room(cx);
        self.arrange(&room, cx);
        self.follow_choice();
        let covered = self.is_asking() || self.is_peeking();
        let mut root = stack([frame::back(&theme)]);
        if self.path.is_empty() {
            root = root.kid(self.empty_frame(&room, &theme, cx));
        } else {
            root = root.kid(self.body(&room, &theme, cx).when(covered, |node| node.off()));
        }
        if let Some(peek) = self.peek_node(&theme, cx) {
            root = root.kid(peek);
        }
        if let Some(ask) = self.ask_node(&theme, cx) {
            root = root.kid(ask);
        }
        if let Some(toast) = self.toast_node(cx) {
            root = root.kid(toast);
        }
        if let Some(hint) = self.hint_node(&theme, cx) {
            root = root.kid(hint);
        }
        root = root.kids(self.menu_nodes(&theme, cx));
        for act in self.art.settle() {
            self.act(act);
        }
        root.ink(theme.text)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx) {
        match msg {
            Msg::Nothing => {}
            Msg::Frame(act) => frame::obey(act, cx),
            Msg::Back => self.go_back(cx),
            Msg::Next => self.next(cx),
            Msg::Up => self.up(cx),
            Msg::Climb => self.climb(cx),
            Msg::Again(path) => self.show(&path, cx),
            Msg::Path(drag) => self.path_drag(drag, cx),
            Msg::Address(input) => self.address_input(input, cx),
            // Klawiatura wraca na listę: okruszki w nowym folderze są już inne, a po zmianie widoku strzałki mają chodzić po plikach.
            Msg::Crumb(path, next) => {
                cx.focus(LIST);
                self.go(&path, Goal { select: next.map(|next| vec![next]), ..Goal::default() }, cx);
            }
            Msg::CrumbMenu(crumb) => self.crumb_menu(crumb, cx),
            Msg::Between(list) => self.between(list, cx),
            Msg::Search(input) => self.search_input(input, cx),
            Msg::Seek => cx.focus(SEARCH),
            Msg::Clear => self.end_find(cx),
            Msg::View(view) => {
                cx.focus(LIST);
                self.set_view(view, cx);
            }
            Msg::Sort => self.sort_menu(cx),
            Msg::Order(sort) => self.set_order(sort, None, cx),
            Msg::Share | Msg::InfoShare => self.share(&self.chosen(), cx),
            Msg::Restore => self.restore(&self.chosen(), cx),
            Msg::Erase => self.ask_erase(&self.chosen(), cx),
            Msg::Empty => self.empty(cx),
            Msg::Visit(path) => self.visit(&path, cx),
            Msg::Fold(group) => self.fold(group, cx),
            Msg::SideRoll(roll) => {
                self.scrolled(cx);
                self.side_reel.update(cx, "side".into(), roll);
            }
            Msg::InfoRoll(roll) => {
                self.scrolled(cx);
                self.info_reel.update(cx, "info-rows".into(), roll);
            }
            Msg::InfoOpen => self.open(&self.chosen(), cx),
            Msg::InfoCopy => self.copy(&self.chosen(), false, cx),
            Msg::InfoTrash => self.trash(&self.chosen(), cx),
            Msg::Item(view, entry, drag) => self.item_drag(&view, &entry, drag, cx),
            Msg::Click(view, entry) => {
                let name = cx.hovered(item(&view, &entry.path).of("name"));
                self.item_click(&view, &entry, name, cx);
            }
            Msg::Double(entry) => self.item_double(&entry, cx),
            Msg::Context(view, entry) => self.item_context(&view, &entry, cx),
            Msg::Name(input) => self.name_input(input, cx),
            Msg::Blank(view, drag) => self.blank_drag(&view, drag, cx),
            Msg::BlankContext(view) => self.blank_context(&view, cx),
            Msg::Roll(view, roll) => self.roll(&view, roll, cx),
            Msg::Across(drag) => self.across(drag, self.room(cx).main.w),
            Msg::MenuOver(depth, at) => self.menu_over(depth, at, cx),
            Msg::MenuClick(depth, at) => self.menu_click(depth, at, cx),
            Msg::Yes(yes) => self.answer(yes, cx),
            Msg::No => self.give_up(cx),
            Msg::PeekClose => self.close_peek(cx),
            Msg::PeekOpen => self.open_peeked(cx),
            Msg::Code(roll) => self.code_roll(roll, cx),
            Msg::CodeDrag(drag) => self.code_drag(drag, cx),
            Msg::Toast => self.toast_click(cx),
        }
        cx.redraw();
    }

    fn key(&mut self, key: Key, cx: &mut Cx) -> bool {
        if self.path.is_empty() {
            return false;
        }
        if self.is_menu() {
            self.menu_key(&key, cx);
            return true;
        }
        if self.is_asking() {
            return self.ask_key(&key, cx);
        }
        // Pole z nazwą wyjechało z listy albo jeszcze go nie ma, a klawisz przeznaczony dla niego nie może trafić w plik.
        if self.naming.is_some() && !cx.typing() {
            if matches!(key, Key::Down(keys::ESCAPE, _)) {
                self.end_naming(false, true, cx);
            } else if !cx.focused(NAMING) {
                self.end_naming(true, false, cx);
            }
            return true;
        }
        // Prawy Alt to dla Windows Ctrl i Alt naraz, a po polsku pisze się nim litery.
        let (code, mods) = match &key {
            Key::Down(code, mods) => (*code, *mods),
            Key::Typed(letter) => {
                if cx.typing() || self.is_peeking() || letter.trim().is_empty() || letter.chars().any(char::is_control) {
                    return false;
                }
                self.type_to(letter, cx);
                return true;
            }
        };
        let (ctrl, alt, shift) = (mods.ctrl && !mods.alt, mods.alt && !mods.ctrl, mods.shift);
        match code {
            keys::BROWSER_BACK | keys::BROWSER_FORWARD => {
                if code == keys::BROWSER_BACK { self.go_back(cx) } else { self.next(cx) }
                return true;
            }
            // Te działają na liście, w polach i nad podglądem.
            keys::F3 | 0x46 if !mods.alt && (code == keys::F3 || ctrl && !shift) => {
                if !cx.again {
                    self.close_peek(cx);
                    self.search.choose_all();
                    cx.focus(SEARCH);
                }
                return true;
            }
            keys::F5 | 0x52 if !mods.alt && (code == keys::F5 || ctrl) => {
                if !cx.again {
                    self.refresh(None, acts::After::Nothing, cx);
                }
                return true;
            }
            _ => {}
        }
        if cx.typing() {
            return self.in_field(code, cx);
        }
        // Przytrzymany klawisz robi swoje raz. Inaczej Delete usuwałby plik za plikiem.
        let way = match code {
            keys::LEFT => Some(Way::Left),
            keys::RIGHT => Some(Way::Right),
            keys::UP => Some(Way::Up),
            keys::DOWN => Some(Way::Down),
            keys::HOME => Some(Way::Home),
            keys::END => Some(Way::End),
            keys::PAGE_UP => Some(Way::PageUp),
            keys::PAGE_DOWN => Some(Way::PageDown),
            _ => None,
        };
        let moves = way.is_some_and(|way| !matches!(way, Way::Home | Way::End)) && !alt;
        let letter = (0x30..=0x5A).contains(&code) || code >= 0xBA || (0x60..=0x6F).contains(&code);
        if cx.again && !moves && !(letter && !ctrl && !alt) && code != keys::TAB {
            return true;
        }
        if self.is_peeking() {
            return self.peek_key(&key, cx);
        }
        let button = cx.focus_id().is_some_and(|id| id != Id::from(LIST));
        if button && !ctrl && !alt && matches!(way, Some(Way::Left | Way::Right)) && self.turn_view(if way == Some(Way::Left) { -1 } else { 1 }, cx) {
            return true;
        }
        let done = if ctrl { self.with_ctrl(code, shift, cx) } else if alt { self.with_alt(code, cx) } else { self.alone(code, button, cx) };
        if done {
            return true;
        }
        match (code, way) {
            (keys::MENU, _) => self.menu_by_key(cx),
            (keys::F10, _) if shift => self.menu_by_key(cx),
            (_, Some(way)) if !alt && !button => self.press(way, Mods { ctrl, shift, alt }, cx),
            _ => return false,
        }
        true
    }

    fn drop(&mut self, drop: &Drop, cx: &mut Cx) -> Effect {
        let effect = self.carried(drop, cx);
        cx.redraw();
        effect
    }

    /// Okno było pod innymi, a pendrive'ów program nie pilnuje.
    fn focus(&mut self, on: bool, cx: &mut Cx) {
        if !on {
            self.close_menu(cx);
        } else if !self.path.is_empty() {
            self.refresh(None, acts::After::Nothing, cx);
            self.read_places();
            self.check_cut();
        }
        cx.redraw();
    }
    fn focused(&mut self, id: Id, _: &mut Cx) {
        if self.side_spots.iter().any(|(spot, _)| *spot == id) || [Group::Places, Group::Drives, Group::Other].into_iter().any(|group| id == Id::from("group").of(group as usize)) {
            self.side_reel.show(id);
        }
    }
}

impl Window {
    /// Zanim program odpowie, stoi sama rama: okno da się przesunąć i zamknąć.
    fn empty_frame(&self, room: &Room, theme: &theme::Theme, cx: &mut Cx) -> Node<Msg> {
        let grip = canvas::node::blank().at(0.0, 0.0).size(cx.size.w, room.head.bottom()).grip();
        let buttons = if self.mac {
            frame::buttons(cx, "frame", true, (20.0, 10.0), Msg::Frame).at(14.0, 15.0)
        } else {
            row([frame::buttons(cx, "frame", false, (32.0, 10.0), Msg::Frame)]).h(44.0).pad(canvas::geom::Edges::sides(0.0, 6.0)).round(theme.radius).fill(theme.raised).shine(theme.shine).at(room.head.right() - 112.0, room.head.y)
        };
        stack([grip, buttons]).over()
    }
    fn open_peeked(&mut self, cx: &mut Cx) {
        let Some(entry) = self.peek.as_ref().map(info::Peek::entry) else { return };
        self.close_peek(cx);
        self.open(&[entry], cx);
    }
}
