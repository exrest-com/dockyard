//! Launchpad na zmyślonych programach: strony, foldery, przeciąganie i siatka.

use super::*;
use crate::look::Look;
use canvas::{
    gfx::Gfx,
    stage::{Button, Cx, Mods, Pointer, Stage},
};
use std::{cell::RefCell, rc::Rc};

const WORDS: &str = "Aparat,Czat,Czytnik,Dokumenty,Dyski,Edytor kodu,Hasła,Kalendarz,Kalkulator,Kontenery,Kontroler,Łączność,Mapy,Muzyka,Narzędzie do wycinania i szkicowania,Notatki,Odtwarzacz,Pobieranie,Poczta,Przeglądarka,Rysunki,Terminal,Ustawienia,Wideo,Zdjęcia,Zdrowie";

fn names() -> Vec<String> {
    let mut all: Vec<String> = WORDS.split(',').map(str::to_owned).chain((1..=54).map(|n| format!("Program {n:02}"))).collect();
    all.sort_by_cached_key(|name| find::order(name));
    all
}
fn id(name: &str) -> String {
    format!("shell:AppsFolder\\{name}")
}
fn slot(name: &str) -> Slot {
    Slot::App { target: id(name) }
}
fn pack<'a>(name: &str, items: impl IntoIterator<Item = &'a str>) -> Slot {
    Slot::Folder { name: name.into(), items: items.into_iter().map(id).collect() }
}
fn apps(names: &[String]) -> Vec<App> {
    names.iter().map(|name| App { name: name.clone(), target: id(name), used: 0 }).collect()
}

/// Udawany program: pamięta układ i siatkę, a na pytania odpowiada w następnej klatce.
struct World {
    stage: Stage<Launchpad>,
    asks: Rc<RefCell<Vec<Act>>>,
    now: f64,
    state: State,
    list: Vec<App>,
    /// Polecenia od ostatniego pytania o nie, bez czytania i ikon.
    sent: Vec<Act>,
    grids: Vec<Grid>,
    icons: HashSet<String>,
    refuses: bool,
}

const DOCK: State = State { slots: Vec::new(), grid: Grid { icon: None, cols: None, rows: None }, top: 32.0, bottom: 76.0, left: 0.0, right: 0.0 };

fn open_with(w: f32, h: f32, state: State, list: Vec<App>) -> World {
    let mut look = Look { style: serde_json::from_str(include_str!("../../../../styles/macos.json")).unwrap(), ..Look::default() };
    look.style.life = crate::look::Life::None;
    theme::set(look, false);
    let asks = Rc::new(RefCell::new(Vec::new()));
    let told = asks.clone();
    let mut cx = Cx::new(Rc::new(Gfx::new().unwrap()), Size { w, h }, 1.0);
    cx.blink = 0.0;
    let stage = Stage::new(Launchpad::new(Rc::new(move |act| told.borrow_mut().push(act))), cx);
    let mut world = World { stage, asks, now: 0.0, state, list, sent: Vec::new(), grids: Vec::new(), icons: HashSet::new(), refuses: false };
    world.stage.focus(true, 0.0);
    world.open();
    world.wait(300.0);
    world
}
fn open(w: f32, h: f32, slots: Vec<Slot>) -> World {
    open_with(w, h, State { slots, ..DOCK }, apps(&names()))
}

impl World {
    fn open(&mut self) {
        self.stage.cx.motion.now = self.now;
        self.stage.view.frame().open(None, &mut self.stage.cx);
        self.stage.view.opened(&mut self.stage.cx);
    }
    fn close(&mut self) {
        self.stage.cx.motion.now = self.now;
        self.stage.view.frame().close(&mut self.stage.cx);
        self.stage.view.closed(&mut self.stage.cx);
    }
    fn answer(&mut self) {
        for act in self.asks.take() {
            let (view, cx) = (&mut self.stage.view, &mut self.stage.cx);
            match act {
                Act::State => view.state(Ok(self.state.clone()), cx),
                Act::Apps => view.apps(Ok(self.list.clone()), cx),
                Act::Icon(target) => {
                    view.icon(target.clone(), Some(Picture::new(2, 2, vec![255; 16])), cx);
                    self.icons.insert(target);
                }
                Act::Grid(grid) => {
                    self.grids.push(grid);
                    if self.refuses {
                        view.grid_saved(Err("Dysk jest pełny.".into()), cx);
                    } else {
                        self.state.grid = grid;
                        view.grid(grid, cx);
                        view.grid_saved(Ok(grid), cx);
                    }
                }
                act => {
                    if let Act::Save(slots) = &act {
                        self.state.slots = slots.clone();
                        view.saved(Ok(()), cx);
                    }
                    self.sent.push(act);
                }
            }
        }
    }
    fn wait(&mut self, ms: f64) {
        let end = self.now + ms;
        while self.now < end {
            self.answer();
            self.stage.frame(self.now);
            self.now += 10.0;
        }
        self.answer();
        self.stage.frame(self.now);
    }
    fn sent(&mut self) -> Vec<Act> {
        self.answer();
        std::mem::take(&mut self.sent)
    }
    fn saves(&mut self) -> usize {
        self.sent().iter().filter(|act| matches!(act, Act::Save(_))).count()
    }
    fn hover(&mut self, p: Point) {
        self.stage.pointer(Pointer::Move(p), self.now);
        self.stage.frame(self.now);
    }
    fn down(&mut self, p: Point) {
        self.hover(p);
        self.stage.pointer(Pointer::Down(Button::Left, p), self.now);
        self.stage.frame(self.now);
    }
    fn up(&mut self, p: Point) {
        self.stage.pointer(Pointer::Up(Button::Left, p), self.now);
        self.stage.frame(self.now);
    }
    fn click(&mut self, p: Point) {
        self.down(p);
        self.up(p);
        self.wait(20.0);
    }
    fn right(&mut self, p: Point) {
        self.hover(p);
        self.stage.pointer(Pointer::Down(Button::Right, p), self.now);
        self.stage.pointer(Pointer::Up(Button::Right, p), self.now);
        self.wait(60.0);
    }
    fn drag(&mut self, from: Point, to: Point) {
        for i in 1..=5 {
            let k = i as f32 / 5.0;
            self.stage.pointer(Pointer::Move(pt(from.x + (to.x - from.x) * k, from.y + (to.y - from.y) * k)), self.now);
            self.wait(10.0);
        }
    }
    fn grab(&mut self, from: Point, to: Point) {
        self.down(from);
        self.drag(from, to);
    }
    fn drop(&mut self, p: Point) {
        self.up(p);
        self.wait(420.0);
    }
    fn key(&mut self, code: u16) {
        self.stage.key(Stroke::Down(code, Mods::default()), self.now);
        self.stage.frame(self.now);
        self.stage.frame(self.now);
    }
    fn write(&mut self, words: &str) {
        for letter in words.chars() {
            self.stage.key(Stroke::Typed(letter.into()), self.now);
            self.wait(10.0);
        }
        self.wait(60.0);
    }
    /// Środek ikony o tej nazwie: w otwartym folderze, a gdy żaden nie jest otwarty, na stronie.
    fn at(&self, name: &str) -> Point {
        let view = &self.stage.view;
        let list = if view.folder.is_some() { view.contents() } else { view.listed().to_vec() };
        let one = list.iter().find(|one| self.name(one) == name).unwrap_or_else(|| panic!("nie ma „{name}”"));
        view.on_screen(&one.key()).unwrap()
    }
    fn name(&self, one: &Entry) -> String {
        match one {
            Entry::App(target) => self.stage.view.name(target),
            Entry::Folder { name, .. } => name.clone(),
        }
    }
    /// Nazwy na bieżącej stronie, po kolei.
    fn shown(&self) -> Vec<String> {
        let view = &self.stage.view;
        view.listed().iter().skip(view.page * view.shape.per).take(view.shape.per).map(|one| self.name(one)).collect()
    }
    fn picked(&self) -> Option<String> {
        let view = &self.stage.view;
        let current = view.current.as_ref()?;
        let list = if view.folder.is_some() { view.contents() } else { view.listed().to_vec() };
        list.iter().find(|one| one.is(current)).map(|one| self.name(one))
    }
    fn page(&self) -> usize {
        self.stage.view.page
    }
    fn says(&self, words: &str) -> bool {
        self.stage.said().any(|said| said.contains(words))
    }
    fn order(&self) -> Vec<String> {
        self.state.slots.iter().map(|slot| match slot {
            Slot::App { target } => target.rsplit('\\').next().unwrap().to_owned(),
            Slot::Folder { name, .. } => name.clone(),
        }).collect()
    }
    fn place(&self, id: impl Into<Id>) -> canvas::geom::Rect {
        self.stage.cx.place(id).expect("miejsce")
    }
}
fn beside(p: Point, by: f32) -> Point {
    pt(p.x + by, p.y)
}
fn opens(name: &str) -> Act {
    Act::Open(id(name))
}

fn walked() -> World {
    let some = ["Przeglądarka", "Poczta", "Czat", "Edytor kodu", "Muzyka", "Kalendarz", "Zdjęcia", "Kalkulator", "Mapy", "Aparat"].map(slot);
    let games = pack("Gry", ["Program 01", "Program 02", "Program 03", "Program 04", "Program 05", "Program 06", "Program 07"]);
    open(1920.0, 1080.0, some.into_iter().chain([games]).collect())
}

#[test]
fn pages_turn_with_the_wheel_the_touchpad_keys_dots_and_a_pull() {
    let mut w = walked();
    assert_eq!(w.icons.len(), 34 + 7 + 35, "czyta się tylko ikony z tej strony i następnej");
    assert_eq!(w.shown()[9..14], ["Aparat", "Gry", "Czytnik", "Dokumenty", "Dyski"]);
    assert!(w.sent().is_empty());
    let middle = pt(960.0, 540.0);
    for late in [0.0, 80.0, 16.0] {
        w.now += late;
        w.stage.pointer(Pointer::Wheel(-1.0, middle), w.now);
    }
    assert_eq!(w.page(), 1, "jeden ruch kółka to jedna strona");
    w.wait(600.0);
    for x in [-4.0, -22.0, -60.0, -48.0, -30.0, -17.0, -9.0, -4.0, -2.0, -1.0] {
        w.now += 16.0;
        w.stage.pointer(Pointer::Across(x / 100.0, middle), w.now);
    }
    w.wait(600.0);
    assert_eq!(w.page(), 0, "ruch na gładziku z długim końcem też");
    (0..3).for_each(|_| w.key(keys::PAGE_DOWN));
    assert_eq!(w.page(), 2);
    w.key(keys::PAGE_UP);
    w.wait(550.0);
    assert_eq!(w.page(), 1);
    let first = w.place(dot(0)).center();
    w.click(first);
    w.wait(550.0);
    assert!(w.page() == 0 && w.sent().is_empty());
    assert!(w.stage.cx.focused(SEARCH));

    w.grab(pt(1890.0, 700.0), pt(1500.0, 700.0));
    assert!(w.place(part_id(&Key::App(id("Przeglądarka")), 0)).center().x < 0.0, "strona idzie za wskaźnikiem");
    w.drop(pt(1500.0, 700.0));
    assert!(w.page() == 1 && w.sent().is_empty());
    w.grab(pt(30.0, 700.0), pt(420.0, 700.0));
    w.drop(pt(420.0, 700.0));
    assert_eq!(w.page(), 0);

    w.key(keys::RIGHT);
    assert_eq!(w.picked().unwrap(), "Przeglądarka");
    w.key(keys::DOWN);
    w.key(keys::DOWN);
    assert_eq!(w.picked(), Some(w.shown()[14].clone()));
    (0..7).for_each(|_| w.key(keys::RIGHT));
    assert_eq!((w.page(), w.picked()), (1, Some(w.shown()[14].clone())));
    w.key(keys::LEFT);
    assert_eq!((w.page(), w.picked()), (0, Some(w.shown()[20].clone())));
}

#[test]
fn searching_opening_menus_and_closing() {
    let mut w = walked();
    w.write("PROG");
    assert_eq!((w.shown().len(), w.stage.view.pages()), (35, 2), "także programy z folderów");
    assert_eq!(w.picked(), Some(w.shown()[0].clone()));
    w.key(keys::ESCAPE);
    assert!(w.stage.view.field.is_empty() && w.picked().is_none() && w.shown().len() == 35 && w.sent().is_empty());
    w.stage.cx.blur();
    w.write("lacz");
    assert_eq!(w.shown(), ["Łączność"]);
    w.key(keys::ENTER);
    assert_eq!(w.sent(), [opens("Łączność")]);
    w.write("qq");
    assert!(w.says("Nic nie znaleziono") && w.shown().is_empty());
    w.close();
    w.wait(150.0);
    w.open();
    w.wait(300.0);
    assert!(w.stage.view.field.is_empty() && w.page() == 0 && w.picked().is_none() && w.stage.cx.focused(SEARCH) && w.shown().len() == 35 && w.stage.view.shown == 1.0);

    let mail = w.at("Poczta");
    w.click(mail);
    w.click(mail);
    assert_eq!(w.sent(), [opens("Poczta")], "dwuklik otwiera raz");
    w.wait(420.0);
    w.right(mail);
    assert_eq!(w.sent(), [Act::Menu { name: "Poczta".into(), target: id("Poczta") }]);
    let chat = w.at("Czat");
    w.click(pt((mail.x + chat.x) / 2.0, mail.y));
    assert_eq!(w.sent(), [Act::Close], "kliknięcie między ikonami zamyka");
    w.key(keys::ESCAPE);
    assert_eq!(w.sent(), [Act::Close]);
    // Czytnik ekranu wciska ikonę bez wskaźnika.
    w.stage.press(part_id(&Key::App(id("Mapy")), 0), w.now + 1.0);
    assert_eq!(w.sent(), [opens("Mapy")]);
    w.stage.view.refused(&id("Mapy"), "brak pliku", &mut w.stage.cx);
    w.wait(100.0);
    assert!(w.says("Nie udało się otworzyć „Mapy”: brak pliku"));
    w.wait(4000.0);
    assert!(!w.says("Nie udało się"));
}

#[test]
fn at_rest_no_frame_is_asked_for() {
    let mut w = walked();
    w.wait(1000.0);
    assert_eq!(w.stage.due(), None);
    let edge = pt(1900.0, 500.0);
    w.hover(edge);
    w.wait(1000.0);
    assert_eq!(w.stage.due(), None);
}

const START: [&str; 8] = ["Mapy", "Czat", "Notatki", "Poczta", "Muzyka", "Wideo", "Zdjęcia", "Hasła"];

#[test]
fn icons_change_places() {
    let mut w = open(1280.0, 800.0, START.map(slot).to_vec());
    let side = w.stage.view.shape.icon;
    let (map, chat, right) = (w.at("Mapy"), w.at("Czat"), beside(w.at("Wideo"), side * 0.62));
    w.grab(map, right);
    w.wait(550.0);
    let ghost = w.place(part_id(&Key::App(id("Mapy")), 0)).center();
    assert!((w.place(part_id(&Key::App(id("Czat")), 0)).center().x - map.x).abs() < 2.0 && (ghost.x - right.x).abs() < 3.0 && w.sent().is_empty(), "sąsiedzi się rozsuwają, a nic się jeszcze nie zapisuje");
    w.drop(right);
    let moved = ["Czat", "Notatki", "Poczta", "Muzyka", "Wideo", "Mapy", "Zdjęcia", "Hasła"];
    assert_eq!(w.saves(), 1);
    let rest: Vec<String> = names().into_iter().filter(|name| !START.contains(&name.as_str())).collect();
    assert_eq!(w.order(), moved.iter().map(|name| name.to_string()).chain(rest).collect::<Vec<_>>());
    assert!(w.stage.view.carry.is_none() && w.stage.view.flight.is_none());

    w.grab(map, right);
    w.wait(400.0);
    w.key(keys::ESCAPE);
    w.stage.pointer(Pointer::Move(pt(500.0, 500.0)), w.now);
    w.drop(pt(500.0, 500.0));
    assert!(w.sent().is_empty() && w.shown()[..8] == moved, "Escape oddaje ikonę i nie zamyka");
    // To samo, gdy okno straci klawiaturę.
    w.grab(map, right);
    w.stage.focus(false, w.now);
    w.drop(right);
    w.stage.focus(true, w.now);
    assert!(w.sent().is_empty() && w.shown()[..8] == moved);

    // Prawy przycisk w trakcie też niczego nie zostawia w powietrzu.
    w.grab(map, right);
    w.right(right);
    w.drop(right);
    assert!(w.stage.view.carry.is_none() && w.saves() == 0 && w.shown()[..8] == moved && !w.stage.view.tuning());

    // Krawędź zmienia stronę, a ikona zostaje na drugiej.
    let edge = pt(1262.0, 400.0);
    w.grab(map, edge);
    w.wait(750.0);
    assert_eq!(w.page(), 1);
    let first = beside(chat, -side * 0.62);
    w.drag(edge, first);
    w.wait(600.0);
    w.drop(first);
    assert_eq!((w.order().iter().position(|name| name == "Czat"), w.saves()), (Some(28), 1));
}

#[test]
fn folders_are_made_named_arranged_and_fall_apart() {
    let mut w = open(1280.0, 800.0, moved_slots());
    let side = w.stage.view.shape.icon;
    let (map, video) = (w.at("Mapy"), w.at("Wideo"));
    w.grab(map, video);
    w.wait(300.0);
    assert_eq!(w.stage.view.carry.as_ref().unwrap().onto, Some(Key::App(id("Wideo"))));
    w.drop(video);
    assert_eq!((w.saves(), &w.state.slots[3]), (1, &pack("Folder", ["Wideo", "Mapy"])));
    assert_eq!(w.shown()[2..5], ["Muzyka", "Folder", "Zdjęcia"]);
    for name in ["Zdjęcia", "Hasła"] {
        let (from, to) = (w.at(name), w.at("Folder"));
        w.grab(from, to);
        w.drop(to);
    }
    assert_eq!((w.saves(), &w.state.slots[3]), (2, &pack("Folder", ["Wideo", "Mapy", "Zdjęcia", "Hasła"])));

    let at = w.at("Folder");
    w.click(at);
    w.click(at);
    w.wait(450.0);
    let panel = w.place("panel folderu");
    assert!((panel.center().x - 640.0).abs() < 1.0 && w.says("Hasła") && w.stage.view.title.text() == "Folder" && w.sent().is_empty(), "dwuklik niczego w folderze nie otwiera");
    // Tyle samo co na stronie.
    assert!((panel.x - 299.48).abs() < 1.0 && (panel.y - 349.6).abs() < 1.0 && (panel.w - 681.0).abs() < 1.0 && (panel.h - 188.5).abs() < 1.0, "{panel:?}");

    let title = w.place("nazwa").center();
    w.click(pt(title.x - 200.0, title.y));
    assert!(w.stage.cx.focused(TITLE));
    w.stage.view.title.choose_all();
    w.write("Media");
    w.key(keys::ENTER);
    assert_eq!((w.saves(), w.order()[3].as_str(), w.stage.cx.focused(SEARCH)), (1, "Media", true));
    let (from, to) = (w.at("Wideo"), beside(w.at("Zdjęcia"), side * 0.62));
    w.grab(from, to);
    w.wait(500.0);
    w.drop(to);
    assert_eq!((w.saves(), &w.state.slots[3]), (1, &pack("Media", ["Mapy", "Zdjęcia", "Wideo", "Hasła"])));

    w.key(keys::RIGHT);
    w.key(keys::RIGHT);
    assert_eq!(w.picked().unwrap(), "Zdjęcia");
    w.key(keys::ESCAPE);
    w.wait(300.0);
    assert!(w.stage.view.folder.is_none() && w.picked().unwrap() == "Media" && w.sent().is_empty());
    w.key(keys::ENTER);
    w.wait(420.0);
    assert_eq!(w.picked().unwrap(), "Mapy");
    w.click(pt(60.0, 700.0));
    w.wait(300.0);
    assert!(w.stage.view.folder.is_none() && w.sent().is_empty(), "kliknięcie obok zamyka tylko folder");

    let gap = beside(w.at("Notatki"), -side * 0.62);
    let away = |w: &mut World, name: &str| {
        let (at, out) = (w.at("Media"), pt(60.0, 690.0));
        w.click(at);
        w.wait(450.0);
        let from = w.at(name);
        w.grab(from, out);
        w.wait(400.0);
        w.drag(out, gap);
        w.wait(300.0);
        w.drop(gap);
    };
    away(&mut w, "Hasła");
    assert_eq!(w.saves(), 1);
    assert!(w.state.slots.contains(&pack("Media", ["Mapy", "Zdjęcia", "Wideo"])) && w.order().iter().position(|name| name == "Hasła").unwrap() < 3, "{:?}", &w.order()[..6]);
    away(&mut w, "Wideo");
    away(&mut w, "Zdjęcia");
    assert_eq!(w.saves(), 2);
    assert!(!w.state.slots.iter().any(|slot| matches!(slot, Slot::Folder { .. })) && w.state.slots.len() == 80, "folder z jedną ikoną się rozpada");

    // Szybkie upuszczenie obok, zanim folder zdąży się zamknąć.
    let (from, to) = (w.at("Poczta"), w.at("Muzyka"));
    w.grab(from, to);
    w.drop(to);
    assert_eq!(w.saves(), 1);
    let at = w.at("Folder");
    w.click(at);
    w.wait(450.0);
    let from = w.at("Poczta");
    w.grab(from, pt(60.0, 690.0));
    w.drop(pt(60.0, 690.0));
    assert!(w.saves() == 1 && w.state.slots.len() == 80 && !w.order().contains(&"Folder".into()));
}
fn moved_slots() -> Vec<Slot> {
    ["Notatki", "Poczta", "Muzyka", "Wideo", "Mapy", "Zdjęcia", "Hasła"].map(slot).to_vec()
}

fn option(rows: bool, count: u8) -> Id {
    (("siatka", rows as usize), count as usize).into()
}

#[test]
fn the_grid_is_set_with_the_pointer() {
    let mut w = open_with(1920.0, 1080.0, State { grid: Grid { icon: Some(64), cols: Some(5), rows: Some(3) }, ..DOCK }, apps(&names()));
    let shape = |w: &World| (w.stage.view.shape.cols, w.stage.view.shape.rows, w.stage.view.shape.icon);
    assert_eq!((shape(&w), w.grids.len()), ((5, 3, 64.0), 0));
    let adjust = w.place(ADJUST).center();
    w.click(adjust);
    w.wait(260.0);
    assert!(w.stage.view.tuning() && w.says("64 px") && w.says("Na stronie 5 × 3, ikony 64 px") && w.says("Przywróć automatyczne"));

    let bar = w.place("wielkość ikon");
    let (y, mut sizes) = (bar.center().y, HashSet::new());
    w.down(pt(bar.x + 20.0, y));
    for i in 1..=40 {
        w.stage.pointer(Pointer::Move(pt(bar.x + 20.0 + i as f32 * 4.0, y)), w.now);
        w.wait(10.0);
        sizes.insert(shape(&w).2 as i32);
    }
    w.up(pt(bar.x + 180.0, y));
    w.wait(520.0);
    let last = shape(&w).2;
    assert!(sizes.len() > 5 && w.grids.len() <= 3 && last > 70.0 && w.state.grid == Grid { icon: Some(last as u16), cols: Some(5), rows: Some(3) }, "{sizes:?} {:?}", w.grids);

    let (cols, rows) = (w.place(option(false, 12)).center(), w.place(option(true, 8)).center());
    w.click(cols);
    w.click(rows);
    w.wait(400.0);
    assert!(shape(&w).0 == 12 && shape(&w).2 < last && w.says("Zmieści się 12 × 8") && w.says(&format!("{last} px")));
    let reset = w.place("siatka od nowa").center();
    w.click(reset);
    w.wait(700.0);
    assert!(shape(&w).0 == 7 && shape(&w).1 == 5 && w.state.grid == Grid::default() && !w.says("Przywróć automatyczne") && w.sent().is_empty());
    assert!(w.stage.cx.focused("wielkość ikon"), "znikający przycisk oddaje klawiaturę suwakowi");

    w.key(keys::ESCAPE);
    w.wait(200.0);
    assert!(!w.stage.view.tuning() && w.stage.cx.focused(SEARCH) && w.sent().is_empty());
    let icon = w.at("Czat");
    w.click(adjust);
    w.click(icon);
    w.wait(200.0);
    assert!(!w.stage.view.tuning() && w.sent().is_empty(), "kliknięcie obok tylko zamyka panel, także na ikonie");
    w.right(pt(60.0, 700.0));
    w.wait(250.0);
    let at = w.place("dostrajanie");
    assert!((at.x - 60.0).abs() < 1.0 && (at.y - 700.0).abs() < 1.0 && w.sent().is_empty(), "{at:?}");
    w.click(pt(1880.0, 500.0));
    w.wait(200.0);
    w.right(icon);
    assert!(!w.stage.view.tuning() && w.sent().len() == 1);
    w.click(adjust);
    w.write("czat");
    assert!(!w.stage.view.tuning() && w.shown()[0] == "Czat" && w.stage.view.field.text() == "czat");
}

#[test]
fn the_grid_is_set_with_keys_alone() {
    let mut w = open(1920.0, 1080.0, Vec::new());
    let size = w.stage.view.shape.icon as u16;
    for code in [keys::TAB, keys::ENTER, keys::RIGHT, keys::TAB, keys::RIGHT, keys::TAB, keys::RIGHT, keys::RIGHT] {
        w.key(code);
        w.wait(30.0);
    }
    w.wait(600.0);
    assert_eq!(w.state.grid, Grid { icon: Some(size + 2), cols: Some(3), rows: Some(3) });
}

#[test]
fn a_grid_changed_elsewhere_keeps_the_page_and_a_refused_one_goes_back() {
    let mut w = open(1920.0, 1080.0, Vec::new());
    w.key(keys::PAGE_DOWN);
    w.wait(550.0);
    let kept = w.shown()[0].clone();
    for cols in [9, 4, 12, 3] {
        w.state.grid = Grid { icon: None, cols: Some(cols), rows: Some(3) };
        w.stage.view.grid(w.state.grid, &mut w.stage.cx);
        w.wait(40.0);
    }
    w.wait(600.0);
    assert!(w.shown().contains(&kept) && w.stage.view.shape.cols == 3 && w.grids.is_empty());
    w.refuses = true;
    let adjust = w.place(ADJUST).center();
    w.click(adjust);
    w.wait(250.0);
    let six = w.place(option(false, 6)).center();
    w.click(six);
    assert_eq!(w.stage.view.shape.cols, 6);
    w.wait(700.0);
    assert!(w.stage.view.shape.cols == 3 && w.says("Dysk jest pełny."));
    w.refuses = false;
    w.grids.clear();
    let rows = w.place(option(true, 5)).center();
    w.click(rows);
    w.close();
    w.answer();
    assert_eq!(w.grids.len(), 1, "zamknięcie od razu zapisuje to, co czekało");
}

#[test]
fn a_program_that_comes_back_stands_where_it_was() {
    let list = ["Mapy", "Poczta", "Czat", "Notatki", "Zdrowie", "Łączność"].map(String::from);
    let saved = vec![slot("Mapy"), slot("Dawny program"), pack("Praca", ["Poczta", "Dawny program", "Czat"]), pack("Puste", ["Znikły"]), pack("Para", ["Notatki", "Znikły"]), slot("Mapy")];
    let mut w = open_with(1280.0, 800.0, State { slots: saved.clone(), ..DOCK }, apps(&list));
    assert_eq!(w.shown(), ["Mapy", "Praca", "Notatki", "Łączność", "Zdrowie"]);
    assert!(w.sent().is_empty() && w.stage.view.pages() == 1 && w.stage.cx.place(dot(0)).is_none());
    let (from, to) = (w.at("Mapy"), beside(w.at("Notatki"), w.stage.view.shape.icon * 0.62));
    w.grab(from, to);
    w.wait(300.0);
    w.drop(to);
    assert_eq!(w.state.slots, [pack("Praca", ["Poczta", "Czat"]), slot("Notatki"), slot("Mapy"), slot("Dawny program"), pack("Puste", ["Znikły"]), slot("Łączność"), slot("Zdrowie")]);
    w.now += 61_000.0;
    w.list.extend(apps(&["Dawny program".into()]));
    w.open();
    w.wait(300.0);
    assert_eq!(w.shown(), ["Praca", "Notatki", "Mapy", "Dawny program", "Łączność", "Zdrowie"]);

    // Pusta lista nie znaczy, że programów nie ma.
    let mut w = open_with(1280.0, 800.0, State { slots: saved.clone(), ..DOCK }, Vec::new());
    assert!(w.says("Wczytuję programy…") && w.sent().is_empty() && w.state.slots == saved);
    w.list = apps(&list);
    w.wait(5100.0);
    assert_eq!(w.shown().len(), 5, "pyta jeszcze raz");
}

#[test]
fn a_long_folder_scrolls() {
    let names = names();
    let list: Vec<String> = names[..40].iter().cloned().chain(["Zdrowie".into()]).collect();
    let mut w = open_with(1280.0, 800.0, State { slots: vec![pack("Wszystko", names[..40].iter().map(String::as_str)), slot("Zdrowie")], ..DOCK }, apps(&list));
    let at = w.at("Wszystko");
    w.click(at);
    w.wait(450.0);
    let panel = w.place("panel folderu");
    assert!((panel.y - 185.8).abs() < 1.0 && (panel.h - 516.1).abs() < 1.0, "{panel:?}");
    w.stage.pointer(Pointer::Wheel(-50.0, pt(640.0, 450.0)), w.now);
    w.wait(400.0);
    let (last, to) = (w.at(&names[39]), beside(w.at(&names[36]), -w.stage.view.shape.icon * 0.62));
    assert!(panel.contains(last) && w.page() == 0);
    w.grab(last, to);
    w.wait(300.0);
    w.drop(to);
    let Slot::Folder { items, .. } = &w.state.slots[0] else { panic!() };
    assert_eq!(items[35..], [35, 39, 36, 37, 38].map(|n: usize| id(&names[n])));
    // Zainstalowany w tym czasie staje na końcu przy następnym otwarciu.
    w.now += 61_000.0;
    w.list.extend(apps(&["Świeży".into()]));
    w.open();
    w.wait(300.0);
    assert_eq!(w.shown(), ["Wszystko", "Zdrowie", "Świeży"]);
    // Strzałka w folderze przewija do zaznaczonej ikony.
    let at = w.at("Wszystko");
    w.click(at);
    w.wait(450.0);
    (0..8).for_each(|_| w.key(keys::DOWN));
    w.wait(300.0);
    assert!(w.stage.view.scroll.now > 0.0);
}

#[test]
fn everything_moves_over_for_a_dock_at_the_side() {
    for (left, right) in [(86.0, 0.0), (0.0, 86.0)] {
        let state = State { slots: vec![pack("Praca", ["Poczta", "Czat", "Mapy"])], bottom: 0.0, left, right, grid: Grid { icon: None, cols: Some(12), rows: Some(3) }, ..DOCK };
        let mut w = open_with(1280.0, 800.0, state, apps(&names()));
        let middle = (1280.0 + left - right) / 2.0;
        assert!((w.place("pole szukania").center().x - middle).abs() < 1.0);
        let count = w.stage.view.pages();
        assert!(((w.place(dot(0)).x + w.place(dot(count - 1)).right()) / 2.0 - middle).abs() < 1.0);
        let at = w.at("Praca");
        w.click(at);
        w.wait(450.0);
        assert!((w.place("panel folderu").center().x - middle).abs() < 1.0);
    }
}

/// Schowane okno ma jeden piksel. Po powrocie wszystko stoi tam, gdzie stało.
#[test]
fn a_put_away_window_keeps_its_places() {
    let mut w = walked();
    let before = w.stage.view.shape;
    w.stage.cx.size = Size { w: 1.0, h: 1.0 };
    w.wait(50.0);
    w.stage.view.grid(Grid { icon: Some(72), cols: Some(6), rows: Some(4) }, &mut w.stage.cx);
    w.wait(50.0);
    w.stage.cx.size = Size { w: 1920.0, h: 1080.0 };
    w.wait(50.0);
    let shape = w.stage.view.shape;
    assert!(before.cols == 7 && (shape.cols, shape.rows, shape.icon) == (6, 4, 72.0));
}

#[test]
fn a_name_that_was_being_typed_stays_when_the_window_closes() {
    let mut w = walked();
    let mut close = |words: &str, escape: bool| {
        let at = w.at("Gry");
        w.click(at);
        w.wait(450.0);
        let title = w.place("nazwa").center();
        w.click(title);
        w.stage.view.title.choose_all();
        w.write(words);
        if escape {
            w.key(keys::ESCAPE);
        }
        w.close(); // bez żadnej klatki po zamknięciu
        let kept = (w.saves(), w.order().iter().any(|name| name == words));
        w.now += 1000.0;
        w.open();
        w.wait(300.0);
        kept
    };
    assert_eq!(close("Zabawa", true), (0, false));
    assert_eq!(close("Granie", false), (1, true));
}
