//! Menu pod prawym przyciskiem i pod przyciskiem kolejności. Pozycja pamięta, czego dotyczy, z chwili otwarcia.

use super::{
    acts::After,
    art::sign,
    data::*,
    go::Goal,
    words::*,
    Mode, Msg, Window, LIST,
};
use crate::{keys, theme::Theme};
use canvas::{
    color::black,
    curve::{over, EASE},
    geom::{Edges, Mat, Point},
    layout::measure,
    node::{blank, column, row, text, Id, Node, Pack, Ring, Role},
    stage::{Cx, Key},
};
use std::rc::Rc;
use words::pick;

/// Co robi pozycja menu.
#[derive(Clone, PartialEq, Debug)]
pub enum Do {
    Open(Vec<Rc<Entry>>),
    /// Dokąd i od czego zaczynają się kolumny.
    Go(String, Option<String>),
    Restore(Vec<Rc<Entry>>),
    Erase(Vec<Rc<Entry>>),
    Trash(Vec<Rc<Entry>>),
    Share(Vec<Rc<Entry>>),
    Copy(Vec<Rc<Entry>>, bool),
    CopyPath(Vec<String>),
    Properties(Vec<String>),
    Paste(String),
    Rename(String),
    With(String),
    ShowPlace(String),
    Reveal(String),
    Pin(Crumb, bool),
    Empty,
    NewFolder,
    Undo,
    SelectAll,
    Refresh,
    View(Mode),
    SortBy(Sort),
    Down(bool),
    Hidden,
    Side,
}

#[derive(Clone)]
pub(super) struct Item {
    pub text: String,
    hint: &'static str,
    pub off: bool,
    /// Pozycja z ptaszkiem.
    on: Option<bool>,
    sub: Vec<Option<Item>>,
    run: Do,
}

impl Item {
    pub fn new(text: impl Into<String>, run: Do) -> Self {
        Item { text: text.into(), hint: "", off: false, on: None, sub: Vec::new(), run }
    }
    fn hint(self, hint: &'static str) -> Self {
        Item { hint, ..self }
    }
    fn off(self, off: bool) -> Self {
        Item { off, ..self }
    }
    fn on(self, on: bool) -> Self {
        Item { on: Some(on), ..self }
    }
}

struct Level {
    items: Vec<Option<Item>>,
    x: f32,
    y: f32,
    /// Podmenu bez miejsca z prawej otwiera się w lewo od tego miejsca.
    flip: Option<f32>,
    at: Option<usize>,
}

/// Otwarte menu; najgłębsze jest ostatnie.
pub(super) struct Menu {
    levels: Vec<Level>,
    from: Option<Id>,
    /// Które to już menu; nowe rozwija się od początku.
    turn: u32,
}

#[cfg(test)]
impl Menu {
    /// Napisy w najgłębszym otwartym menu.
    pub(super) fn words(&self) -> Vec<String> {
        self.levels.last().into_iter().flat_map(|level| level.items.iter().flatten()).map(|item| item.text.clone()).collect()
    }
    pub(super) fn depth(&self) -> usize {
        self.levels.len()
    }
}

fn level_id(depth: usize) -> Id {
    Id::from("menu").of(depth)
}

/// Następna pozycja, którą da się wybrać.
fn step(items: &[Option<Item>], from: isize, by: isize) -> Option<usize> {
    let all = items.len() as isize;
    (1..=all).map(|i| (from + by * i).rem_euclid(all) as usize).find(|at| items[*at].as_ref().is_some_and(|item| !item.off))
}

impl Window {
    pub(super) fn is_menu(&self) -> bool {
        self.menu.is_some()
    }
    pub(super) fn close_menu(&mut self, cx: &mut Cx) {
        let Some(menu) = self.menu.take() else { return };
        if let (true, Some(from)) = (self.in_menu(menu.levels.len(), &menu, cx), menu.from) {
            cx.focus(from);
        }
        cx.redraw();
    }
    fn in_menu(&self, depth: usize, menu: &Menu, cx: &Cx) -> bool {
        let Some(id) = cx.focus_id() else { return false };
        (0..depth).any(|depth| id == level_id(depth) || (0..menu.levels[depth].items.len()).any(|at| id == level_id(depth).of(at)))
    }

    pub(super) fn show_menu(&mut self, items: Vec<Option<Item>>, x: f32, y: f32, cx: &mut Cx) {
        let from = match self.menu.take() {
            Some(menu) => menu.from,
            None => cx.focus_id(),
        };
        // Kreska stoi tylko między pozycjami.
        let mut list: Vec<Option<Item>> = Vec::new();
        for item in items {
            if item.is_some() || list.last().is_some_and(Option::is_some) {
                list.push(item);
            }
        }
        if list.last().is_some_and(Option::is_none) {
            list.pop();
        }
        for item in list.iter().flatten() {
            match &item.run {
                // Czy to już leży na półce, wie program, więc pozycja zmienia się chwilę później.
                Do::Pin(thing, true) => self.act(Act::Pinned { path: thing.path.clone() }),
                Do::Paste(_) => self.ask_paste(),
                _ => {}
            }
        }
        let turn = self.number();
        self.menu = Some(Menu { levels: vec![Level { items: list, x, y, flip: None, at: None }], from, turn });
        cx.focus_unseen(level_id(0));
    }
    /// Odpowiedź na `Act::Pinned`.
    pub fn is_pinned(&mut self, path: &str, yes: bool, cx: &mut Cx) {
        let items = self.menu.iter_mut().flat_map(|menu| &mut menu.levels[0].items).flatten();
        for item in items {
            if let Do::Pin(thing, on @ true) = &mut item.run {
                if yes && thing.path == path {
                    *on = false;
                    item.text = pick("Zdejmij z półki", "Take off the shelf").into();
                }
            }
        }
        cx.redraw();
    }
    pub(super) fn no_paste(&mut self, cx: &mut Cx) {
        self.menu.iter_mut().flat_map(|menu| &mut menu.levels[0].items).flatten().filter(|item| matches!(item.run, Do::Paste(_))).for_each(|item| item.off = true);
        cx.redraw();
    }

    fn unfold(&mut self, depth: usize, at: usize, enter: bool, cx: &mut Cx) {
        let Some(menu) = &mut self.menu else { return };
        menu.levels.truncate(depth + 1);
        let sub = menu.levels[depth].items[at].as_ref().map(|item| item.sub.clone()).unwrap_or_default();
        if sub.is_empty() {
            return;
        }
        let Some(r) = cx.place(level_id(depth).of(at)) else { return };
        let first = enter.then(|| step(&sub, -1, 1)).flatten();
        menu.levels.push(Level { items: sub, x: r.right() - 4.0, y: r.y - 6.0, flip: Some(r.x + 4.0), at: first });
        cx.redraw();
    }
    pub(super) fn menu_over(&mut self, depth: usize, at: usize, cx: &mut Cx) {
        let Some(level) = self.menu.as_mut().and_then(|menu| menu.levels.get_mut(depth)) else { return };
        if level.items.get(at).is_some_and(|item| item.as_ref().is_some_and(|item| !item.off)) {
            level.at = Some(at);
            self.unfold(depth, at, false, cx);
        }
    }
    pub(super) fn menu_click(&mut self, depth: usize, at: usize, cx: &mut Cx) {
        let Some(item) = self.menu.as_ref().and_then(|menu| menu.levels.get(depth)?.items.get(at)?.clone()).filter(|item| !item.off) else { return };
        if !item.sub.is_empty() {
            return self.unfold(depth, at, true, cx);
        }
        self.close_menu(cx);
        self.run(item.run, cx);
    }

    /// Otwarte menu bierze wszystkie klawisze.
    pub(super) fn menu_key(&mut self, key: &Key, cx: &mut Cx) {
        let Some(menu) = &mut self.menu else { return };
        let depth = menu.levels.len() - 1;
        // Podmenu pokazane przez wskaźnik nie ma jeszcze klawiatury.
        let deep = if menu.levels[depth].at.is_none() && depth > 0 { depth - 1 } else { depth };
        let level = &mut menu.levels[deep];
        let to = |at: Option<usize>, by: isize| step(&level.items, at.map_or(if by > 0 { -1 } else { 0 }, |at| at as isize), by);
        match key {
            Key::Down(keys::DOWN, _) => level.at = to(level.at, 1),
            Key::Down(keys::UP, _) => level.at = to(level.at, -1),
            Key::Down(keys::HOME, _) => level.at = to(None, 1),
            Key::Down(keys::END, _) => level.at = to(None, -1),
            Key::Down(keys::RIGHT, _) => {
                if let Some(at) = level.at {
                    self.unfold(deep, at, true, cx);
                }
                return cx.redraw();
            }
            Key::Down(keys::LEFT, _) if deep > 0 => menu.levels.truncate(deep),
            Key::Down(keys::ESCAPE | keys::TAB, _) => return self.close_menu(cx),
            Key::Down(keys::ENTER | keys::SPACE, _) => {
                if let (Some(at), false) = (level.at, cx.again) {
                    self.menu_click(deep, at, cx);
                }
                return;
            }
            Key::Typed(letter) if letter.trim() != "" => {
                let letter = letter.to_lowercase();
                let all: Vec<usize> = level.items.iter().enumerate().filter(|(_, item)| item.as_ref().is_some_and(|item| !item.off && item.text.to_lowercase().starts_with(&letter))).map(|(at, _)| at).collect();
                if let Some(first) = all.first() {
                    level.at = Some(all.iter().copied().find(|at| level.at.is_some_and(|now| *at > now)).unwrap_or(*first));
                }
            }
            _ => return,
        }
        let deep = deep.min(menu.levels.len() - 1);
        if !matches!(key, Key::Down(keys::LEFT, _)) {
            menu.levels.truncate(deep + 1);
        }
        cx.redraw();
    }

    pub(super) fn menu_nodes(&mut self, theme: &Theme, cx: &mut Cx) -> Vec<Node<Msg>> {
        let Some(menu) = &self.menu else { return Vec::new() };
        // Klik obok zabrał klawiaturę.
        if !self.in_menu(menu.levels.len(), menu, cx) {
            self.menu = None;
            return Vec::new();
        }
        if !cx.focused(level_id(0)) {
            cx.focus_unseen(level_id(0));
        }
        let size = cx.size;
        menu.levels.iter().enumerate().map(|(depth, level)| {
            let id = level_id(depth);
            let ticks = level.items.iter().flatten().any(|item| item.on.is_some());
            let list = column(level.items.iter().enumerate().map(|(at, item)| {
                let Some(item) = item else { return blank().h(1.0).fill(theme.line).margin(Edges::sides(5.0, 10.0)) };
                let on = level.at == Some(at) && !item.off;
                let faint = if on { theme.on_accent } else { theme.muted };
                let tick = ticks.then(|| row([]).when(item.on == Some(true), |node| node.kid(sign("tick", 16.0).stroke(2.0))).pack(Pack::Center).w(14.0));
                let line = row([]).with(tick, |node, tick| node.kid(tick)).kid(row([text(item.text.as_str())]).grow(1.0)).when(!item.hint.is_empty(), |node| node.kid(text(item.hint).font(12.0, 400).ink(faint).margin(Edges::css(0.0, 0.0, 0.0, 18.0))))
                    .when(!item.sub.is_empty(), |node| node.kid(sign("next", 13.0).ink(faint))).gap(10.0).h(32.0).pad(Edges::sides(0.0, 10.0)).round(9.0).id(id.of(at)).ring(Ring::Off);
                match item.off {
                    true => line.opacity(0.4),
                    false => line.when(on, |node| node.fill(theme.accent).ink(theme.on_accent)).enter(Msg::MenuOver(depth, at)).click(Msg::MenuClick(depth, at)).skip()
                        .role(item.on.map_or(Role::Button, Role::Switch), item.text.as_str()),
                }
            })).pad(Edges::all(6.0)).min_w(216.0);
            let own = measure(&list, None, cx.words());
            let (w, h) = (own.w.ceil(), own.h.ceil());
            let left = if level.x + w > size.w - 6.0 { level.flip.unwrap_or(level.x) - w } else { level.x };
            let (x, y) = (left.min(size.w - w - 6.0).max(6.0), level.y.min(size.h - h - 6.0).max(6.0));
            // Niewidoczne menu nie dostałoby klawiatury.
            let come = cx.enter(id.of(menu.turn as usize).of(level.items.iter().flatten().next().map_or("", |item| item.text.as_str())), 0.0, 1.0, over(130.0, EASE));
            let scale = 0.97 + 0.03 * come;
            list.id(id).at(x, y).size(w, h).round(14.0).glass(theme.tint, theme.solid).shine(theme.shine).shadow(0.0, 12.0, 34.0, black(0.34)).shadow(0.0, 2.0, 8.0, black(0.22))
                .drag(|_| Msg::Nothing).role(Role::Item(false), pick("Menu", "Menu")).ring(Ring::Off).skip().layer().opacity(come.max(0.01)).mat(Mat::scale(scale, scale))
        }).collect()
    }

    /* ---- co w nim jest ---- */

    /// Widoki do wyboru w tym wyglądzie.
    pub(super) fn ways(&self) -> Vec<(Mode, &'static str)> {
        let list = (Mode::List, pick("Lista", "List"));
        if self.mac { vec![(Mode::Icons, pick("Ikony", "Icons")), list, (Mode::Columns, pick("Kolumny", "Columns")), (Mode::Gallery, pick("Galeria", "Gallery"))] } else { vec![(Mode::Grid, pick("Siatka", "Grid")), list] }
    }

    fn sort_items(&self) -> Vec<Option<Item>> {
        let (sort, down) = self.order_of(&self.path);
        let mut items: Vec<Option<Item>> = [(Sort::Name, pick("Nazwa", "Name")), (Sort::Changed, pick("Data", "Date")), (Sort::Kind, pick("Rodzaj", "Type")), (Sort::Size, pick("Rozmiar", "Size"))]
            .into_iter().map(|(by, name)| Some(Item::new(name, Do::SortBy(by)).on(sort == Some(by)))).collect();
        items.extend([
            None,
            Some(Item::new(pick("Rosnąco", "Ascending"), Do::Down(false)).on(sort.is_some() && !down).off(sort.is_none())),
            Some(Item::new(pick("Malejąco", "Descending"), Do::Down(true)).on(sort.is_some() && down).off(sort.is_none())),
            None,
            Some(Item::new(pick("Ukryte pliki", "Hidden files"), Do::Hidden).hint("Ctrl+H").on(self.options.hidden)),
        ]);
        if !self.mac {
            items.push(Some(Item::new(pick("Panel szczegółów", "Details panel"), Do::Side).hint("Alt+P").on(self.options.side)));
        }
        items
    }

    fn for_entries(&self, entries: &[Rc<Entry>]) -> Vec<Option<Item>> {
        let (first, alone, all) = (&entries[0], entries.len() == 1, entries.to_vec());
        let paths: Vec<String> = entries.iter().map(|entry| entry.path.clone()).collect();
        let properties = Item::new(pick("Właściwości", "Properties"), Do::Properties(paths.clone())).hint("Alt+Enter");
        if self.path == BIN {
            return vec![Some(Item::new(pick("Przywróć", "Restore"), Do::Restore(all.clone()))), Some(Item::new(pick("Usuń na zawsze…", "Delete permanently…"), Do::Erase(all)).hint("Delete")), None, Some(properties)];
        }
        let open = Item::new(pick("Otwórz", "Open"), Do::Open(all.clone())).hint("Enter");
        let copy_path = Item::new(pick("Kopiuj ścieżkę", "Copy path"), Do::CopyPath(paths));
        let pin = pin_item(&first.name, &first.path);
        let reveal = Item::new(pick("Pokaż w Eksploratorze Windows", "Show in File Explorer"), Do::Reveal(first.path.clone()));
        let mut items = vec![Some(open)];
        let mut add = |yes: bool, item: Option<Item>| {
            if yes {
                items.push(item);
            }
        };
        if self.is_drives() {
            add(true, None);
            add(true, Some(copy_path));
            add(alone, Some(pin));
            add(true, Some(reveal));
        } else {
            add(alone && !first.folder, Some(Item::new(pick("Otwórz za pomocą…", "Open with…"), Do::With(first.path.clone()))));
            add(alone && first.place.as_ref().is_some_and(|place| !place.is_empty()), Some(Item::new(pick("Pokaż w folderze", "Show in folder"), Do::ShowPlace(first.path.clone()))));
            add(true, None);
            add(true, Some(Item::new(pick("Wytnij", "Cut"), Do::Copy(all.clone(), true)).hint("Ctrl+X")));
            add(true, Some(Item::new(pick("Kopiuj", "Copy"), Do::Copy(all.clone(), false)).hint("Ctrl+C")));
            add(alone && first.folder, Some(paste_item(&first.path)));
            add(true, Some(copy_path));
            add(true, None);
            add(alone, Some(Item::new(pick("Zmień nazwę", "Rename"), Do::Rename(first.path.clone())).hint("F2")));
            add(alone, Some(pin));
            add(entries.iter().any(|entry| !entry.folder), Some(Item::new(pick("Udostępnij…", "Share…"), Do::Share(all.clone()))));
            add(true, Some(Item::new(pick("Do kosza", "Move to Recycle Bin"), Do::Trash(all)).hint("Delete")));
            add(true, None);
            add(alone, Some(reveal));
        }
        if self.is_drives() {
            items.push(None);
        }
        items.push(Some(properties));
        items
    }

    fn for_place(&self) -> Vec<Option<Item>> {
        let place = self.here();
        let real = place.filter(|_| !is_special(&self.path));
        let mut views: Vec<Option<Item>> = self.ways().into_iter().map(|(view, name)| Some(Item::new(name, Do::View(view)).on(self.wanted_mode() == view))).collect();
        views.push(None);
        views.extend(self.sort_items());
        let mut items = Vec::new();
        if self.path == BIN {
            items.extend([Some(Item::new(pick("Opróżnij Kosz…", "Empty Recycle Bin…"), Do::Empty).off(place.is_none_or(|place| place.entries.is_empty()))), None]);
        }
        if self.can_put() {
            items.extend([Some(Item::new(pick("Nowy folder", "New folder"), Do::NewFolder).hint("Ctrl+Shift+N")), Some(paste_item(&self.path))]);
        }
        items.extend([
            Some(Item::new(pick("Cofnij", "Undo"), Do::Undo).hint("Ctrl+Z")),
            None,
            Some(Item { sub: views, ..Item::new(pick("Widok i sortowanie", "View and sorting"), Do::Refresh) }),
            Some(Item::new(pick("Zaznacz wszystko", "Select all"), Do::SelectAll).hint("Ctrl+A").off(self.entries().is_empty())),
            Some(Item::new(pick("Odśwież", "Refresh"), Do::Refresh).hint("F5")),
            None,
        ]);
        if let Some(place) = real {
            items.extend([
                Some(Item::new(pick("Kopiuj ścieżkę", "Copy path"), Do::CopyPath(vec![self.path.clone()]))),
                Some(pin_item(&place.name, &place.path)),
                Some(Item::new(pick("Pokaż w Eksploratorze Windows", "Show in File Explorer"), Do::Reveal(self.path.clone()))),
                Some(Item::new(pick("Właściwości", "Properties"), Do::Properties(vec![self.path.clone()]))),
            ]);
        }
        items
    }

    /// Miejsce z panelu bocznego albo okruszek.
    pub(super) fn crumb_menu(&mut self, crumb: Crumb, cx: &mut Cx) {
        let mut items = vec![Some(Item::new(pick("Otwórz", "Open"), Do::Go(crumb.path.clone(), Some(crumb.path.clone()))))];
        if !is_special(&crumb.path) {
            items.extend([
                Some(pin_item(&crumb.name, &crumb.path)),
                Some(Item::new(pick("Pokaż w Eksploratorze Windows", "Show in File Explorer"), Do::Reveal(crumb.path.clone()))),
                None,
                Some(Item::new(pick("Właściwości", "Properties"), Do::Properties(vec![crumb.path]))),
            ]);
        }
        let at = cx.pointer.unwrap_or_default();
        self.show_menu(items, at.x, at.y, cx);
    }
    pub(super) fn sort_menu(&mut self, cx: &mut Cx) {
        let Some(r) = cx.place("sort") else { return };
        self.show_menu(self.sort_items(), r.x, r.bottom() + 8.0, cx);
    }
    /// Dla zaznaczonych, a gdy nic nie jest zaznaczone, dla folderu.
    pub(super) fn menu_at(&mut self, at: Point, cx: &mut Cx) {
        let entries = self.chosen();
        let items = if entries.is_empty() { self.for_place() } else { self.for_entries(&entries) };
        self.show_menu(items, at.x, at.y, cx);
    }
    /// Klawisz menu albo Shift+F10: przy pozycji, na której stoi klawiatura.
    pub(super) fn menu_by_key(&mut self, cx: &mut Cx) {
        let node = self.choice.cursor.as_ref().and_then(|cursor| cx.place(item(&self.path, cursor)));
        let Some(r) = node.or(cx.place("main")) else { return };
        self.menu_at(Point { x: r.x + (r.w / 2.0).min(40.0), y: r.y + (r.h / 2.0).min(40.0) }, cx);
    }

    pub(super) fn run(&mut self, what: Do, cx: &mut Cx) {
        match what {
            Do::Open(entries) => self.open(&entries, cx),
            Do::Go(path, root) => self.go(&path, Goal { root, ..Goal::default() }, cx),
            Do::Restore(entries) => self.restore(&entries, cx),
            Do::Erase(entries) => self.ask_erase(&entries, cx),
            Do::Trash(entries) => self.trash(&entries, cx),
            Do::Share(entries) => self.share(&entries, cx),
            Do::Copy(entries, cut) => self.copy(&entries, cut, cx),
            Do::CopyPath(paths) => self.copy_path(&paths, cx),
            Do::Properties(paths) => self.act(Act::Properties(paths)),
            Do::Paste(to) => self.paste(&to, cx),
            Do::Rename(path) => self.start_naming(Some(&path), None, cx),
            Do::With(path) => self.act(Act::With(path)),
            Do::ShowPlace(path) => self.show_place(&path, cx),
            Do::Reveal(path) => self.act(Act::Reveal(path)),
            Do::Pin(thing, on) => self.pin(thing.path, thing.name, on),
            Do::Empty => self.empty(cx),
            Do::NewFolder => self.new_folder(cx),
            Do::Undo => self.undo(cx),
            Do::SelectAll => self.select_all(cx),
            Do::Refresh => self.refresh(None, After::Nothing, cx),
            Do::View(view) => self.set_view(view, cx),
            Do::SortBy(sort) => {
                if self.order_of(&self.path).0 != Some(sort) {
                    self.set_order(sort, None, cx);
                }
            }
            Do::Down(down) => {
                if let Some(sort) = self.order_of(&self.path).0 {
                    self.set_order(sort, Some(down), cx);
                }
            }
            Do::Hidden => self.toggle_hidden(cx),
            Do::Side => self.set_options(|options| options.side = !options.side, cx),
        }
        if cx.focus_id().is_none() {
            cx.focus(LIST);
        }
    }
}

fn pin_item(name: &str, path: &str) -> Item {
    Item::new(pick("Dodaj do półki", "Add to shelf"), Do::Pin(Crumb { name: name.into(), path: path.into() }, true))
}
fn paste_item(to: &str) -> Item {
    Item::new(pick("Wklej", "Paste"), Do::Paste(to.into())).hint("Ctrl+V")
}
