//! Zachowanie półki i doku na widoku bez okna i z zegarem na niby.

use super::*;
use canvas::{
    gfx::Gfx,
    scene::Sheet,
    stage::{Button, Pointer, Stage},
};
use std::cell::RefCell;

const DOCKYARD: &str = include_str!("../../../../styles/dockyard.json");
const MACOS: &str = include_str!("../../../../styles/macos.json");
const ISLAND: &str = include_str!("../../../../styles/island.json");
const STEP: f64 = 1000.0 / 60.0;

fn pin(name: &str, target: &str, also: &[&str]) -> Pin {
    Pin { name: name.into(), target: target.into(), also: also.iter().map(|a| a.to_string()).collect() }
}

fn gap(n: usize) -> Pin {
    pin("Separator", &format!("dockyard:gap:{n}"), &[])
}

fn group(name: &str, target: &str, active: bool) -> Group {
    Group { target: target.into(), name: name.into(), active }
}

/// Dwa przypięte programy działają (jeden jest w użyciu), dwa są zamknięte.
fn pins() -> Vec<Pin> {
    vec![pin("Browser", "C:\\browser.exe", &["c:\\browser.exe"]), pin("Terminal", "C:\\term.exe", &["c:\\ter\\wt.exe"]), pin("Calc", "C:\\calc.exe", &[]), pin("Mail", "C:\\mail.exe", &[])]
}

fn open() -> Vec<Group> {
    vec![group("Browser", "C:\\browser.exe", true), group("Terminal", "C:\\ter\\WT.exe", false), group("Game", "D:\\Game.exe", false), group("Music", "D:\\Music.exe", false)]
}

/// Dzisiejsza półka: pięć skrótów.
fn plain() -> Vec<Pin> {
    ["Notatnik", "Kalkulator", "Przeglądarka", "Ustawienia", "Poczta"].iter().enumerate().map(|(i, name)| pin(name, &format!("C:\\app{i}.exe"), &[])).collect()
}

fn targets(pins: &[Pin]) -> Vec<String> {
    pins.iter().map(|pin| pin.target.clone()).collect()
}

fn style(text: &str, side: Side) -> Look {
    let mut style: crate::look::Style = serde_json::from_str(text).unwrap();
    style.dock.side = side;
    Look { style, docked: text != DOCKYARD, ..Look::default() }
}

struct Rig {
    stage: Stage<Dock>,
    acts: Rc<RefCell<Vec<Act>>>,
    now: f64,
}

#[derive(Clone)]
struct Set {
    look: Look,
    pins: Vec<Pin>,
    open: Vec<Group>,
    bin: Bin,
    size: (f32, f32),
}

fn dock() -> Set {
    Set { look: style(MACOS, Side::Bottom), pins: pins(), open: open(), bin: Bin::default(), size: (1100.0, 200.0) }
}

fn shelf() -> Set {
    Set { look: style(DOCKYARD, Side::Bottom), pins: plain(), open: Vec::new(), bin: Bin::default(), size: (1000.0, 200.0) }
}

/// Dok z boku, w oknie, jakie robi dla niego `src/dock.rs`.
fn side(side: Side) -> Set {
    let mut all = pins();
    all.insert(2, gap(1));
    Set { look: style(MACOS, side), pins: all, open: open(), bin: Bin { shown: true, full: true }, size: (416.0, 960.0) }
}

impl Set {
    fn rig(self) -> Rig {
        let acts: Rc<RefCell<Vec<Act>>> = Rc::default();
        let heard = acts.clone();
        let view = Dock::new(Rc::new(move |act| heard.borrow_mut().push(act)));
        let mut rig = Rig { stage: Stage::new(view, Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: self.size.0, h: self.size.1 }, 1.0)), acts, now: 0.0 };
        rig.with(|dock, cx| {
            dock.screen(Size { w: 1920.0, h: 1080.0 }, cx);
            dock.look(Rc::new(self.look), false, cx);
            dock.bin(self.bin, cx);
            dock.items(self.pins, cx);
            dock.groups(self.open, cx);
            dock.mode(Mode::Open, true, cx);
        });
        rig.run(500.0);
        rig
    }
}

impl Rig {
    fn with<T>(&mut self, what: impl FnOnce(&mut Dock, &mut Cx) -> T) -> T {
        self.stage.cx.motion.now = self.now;
        let value = what(&mut self.stage.view, &mut self.stage.cx);
        self.stage.cx.redraw();
        value
    }
    /// Klatki co 1/60 sekundy, ale tylko te, o które półka prosi.
    fn run(&mut self, ms: f64) {
        let end = self.now + ms;
        while self.now < end {
            self.now = (self.now + STEP).min(end);
            if self.stage.due().is_some_and(|due| due <= self.now) {
                self.stage.frame(self.now);
            }
        }
    }
    fn point(&mut self, what: Pointer) {
        self.stage.pointer(what, self.now);
    }
    fn go(&mut self, x: f32, y: f32) {
        self.point(Pointer::Move(pt(x, y)));
    }
    fn away(&mut self) {
        self.go(5.0, 5.0);
        self.with(|dock, cx| dock.mode(Mode::Open, false, cx));
        self.run(500.0);
    }
    fn index(&self, target: &str) -> usize {
        self.stage.view.list.iter().position(|cell| cell.target == target).unwrap_or_else(|| panic!("nie ma {target}"))
    }
    /// Gdzie pozycję teraz widać.
    fn place(&self, target: &str) -> Rect {
        let cell = &self.stage.view.list[self.index(target)];
        self.stage.view.area(cell.id, self.now).unwrap()
    }
    fn middle(&self, target: &str) -> Point {
        self.place(target).center()
    }
    /// Ikony, po kolei.
    fn icons(&self) -> Vec<Rect> {
        self.stage.view.list.iter().filter(|cell| cell.is_app()).map(|cell| self.stage.view.area(cell.id, self.now).unwrap()).collect()
    }
    /// Wszystko, co stoi na liście, po kolei.
    fn row(&self) -> Vec<String> {
        let view = &self.stage.view;
        view.list.iter().filter(|cell| view.seen(cell) && cell.long > 0.0).map(|cell| match cell.kind {
            Kind::Divider | Kind::Edge => "line".into(),
            Kind::Slot => "slot".into(),
            _ => cell.target.clone(),
        }).collect()
    }
    fn rects(&self) -> Vec<Rect> {
        let view = &self.stage.view;
        view.list.iter().filter(|cell| view.seen(cell) && cell.long > 0.0).map(|cell| view.area(cell.id, self.now).unwrap()).collect()
    }
    fn said(&self) -> &str {
        let label = &self.stage.view.label;
        if label.shown { &label.words } else { "" }
    }
    fn tap(&mut self, target: &str, button: Button) {
        let p = self.middle(target);
        self.go(p.x, p.y);
        self.run(400.0);
        let p = self.middle(target);
        self.point(Pointer::Down(button, p));
        self.point(Pointer::Up(button, p));
        self.run(200.0);
    }
    fn press(&mut self, target: &str) -> Point {
        let p = self.middle(target);
        self.go(p.x, p.y);
        self.point(Pointer::Down(Button::Left, p));
        p
    }
    /// Chwyta w spoczynku i przechodzi przez punkty małymi krokami. Oddaje, ile razy zmieniła się po drodze kolejność.
    fn drag(&mut self, target: &str, points: &[Point], release: bool) -> usize {
        let mut now = self.press(target);
        let order = |rig: &Rig| rig.stage.view.list.iter().map(|cell| cell.id).collect::<Vec<_>>();
        let (mut before, mut turns) = (order(self), 0);
        for to in points {
            let steps = (((to.x - now.x).hypot(to.y - now.y) / 6.0).round() as usize).max(4);
            for i in 1..=steps {
                let k = i as f32 / steps as f32;
                self.go(now.x + (to.x - now.x) * k, now.y + (to.y - now.y) * k);
                self.run(STEP);
                let after = order(self);
                turns += (after != before) as usize;
                before = after;
            }
            now = *to;
        }
        self.run(230.0);
        if release {
            self.let_go(now);
        }
        turns
    }
    fn let_go(&mut self, p: Point) {
        self.point(Pointer::Up(Button::Left, p));
        self.run(350.0);
    }
    fn files(&mut self, x: f32, y: f32) {
        self.with(|dock, cx| dock.files(&Drop::Over { at: pt(x, y), files: Rc::new(vec!["C:\\a.txt".into()]), mods: Default::default() }, cx));
    }
    fn leave(&mut self) {
        self.with(|dock, cx| dock.files(&Drop::Leave, cx));
    }
    fn drop(&mut self, x: f32, y: f32) {
        self.with(|dock, cx| dock.files(&Drop::Done { at: pt(x, y), files: Rc::new(vec!["C:\\a.txt".into()]), mods: Default::default() }, cx));
        if let Some(Act::Add { .. }) = self.last() {
            self.with(|dock, cx| dock.added(Ok(Vec::new()), cx));
        }
    }
    /// Pliki przeciągnięte przez półkę małymi krokami. Oddaje, ile razy Kosz się wychylił albo odpuścił.
    fn sweep(&mut self, from: Point, to: Point) -> usize {
        let mut turns = 0;
        for i in 0..=60 {
            let (k, was) = (i as f32 / 60.0, self.stage.view.hold.feeding);
            self.files(from.x + (to.x - from.x) * k, from.y + (to.y - from.y) * k);
            turns += (self.stage.view.hold.feeding != was) as usize;
            self.run(STEP);
        }
        self.run(300.0);
        turns
    }
    fn last(&self) -> Option<Act> {
        self.acts.borrow().iter().rev().find(|act| !matches!(act, Act::Icon(_) | Act::Size(_))).cloned()
    }
    fn count(&self, what: impl Fn(&Act) -> bool) -> usize {
        self.acts.borrow().iter().filter(|act| what(act)).count()
    }
    fn trashed(&self) -> usize {
        self.count(|act| matches!(act, Act::Trash(_)))
    }
    fn size(&self) -> Size {
        self.acts.borrow().iter().rev().find_map(|act| if let Act::Size(size) = act { Some(*size) } else { None }).unwrap()
    }
    fn order(&self) -> Vec<String> {
        self.acts.borrow().iter().rev().find_map(|act| match act {
            Act::Order(order) | Act::Pin { order, .. } => Some(order.clone()),
            _ => None,
        }).unwrap()
    }
    fn glass(&self) -> Rect {
        self.stage.view.glass()
    }
    /// Najwyższe krycie i przesunięcie warstwy z całą półką.
    fn seen(&self) -> Option<&Sheet> {
        self.stage.root.kids.iter().find(|sheet| sheet.id == "półka".into())
    }
}

fn near(a: f32, b: f32, by: f32) -> bool {
    (a - b).abs() <= by
}

/* ---- zwykła półka i stany doku ---- */

#[test]
fn todays_shelf_stands_where_it_always_did() {
    let mut rig = shelf().rig();
    let icons = rig.icons();
    assert_eq!(icons.iter().map(|r| r.x).collect::<Vec<_>>(), [381.0, 429.0, 477.0, 525.0, 573.0]);
    assert!(icons.iter().all(|r| r.y == 140.0 && r.w == 46.0 && r.h == 46.0));
    assert_eq!(rig.size(), Size { w: 250.0, h: 58.0 });
    rig.with(|dock, cx| dock.groups(open(), cx));
    rig.run(300.0);
    assert_eq!((rig.icons().len(), rig.row().contains(&"line".to_string())), (5, false), "otwarte programy są tylko w doku");
    assert_eq!(rig.stage.due(), None);
}

#[test]
fn the_dock_shows_what_is_pinned_and_what_is_open() {
    let rig = dock().rig();
    let state: Vec<(Kind, String, Option<bool>)> = rig.stage.view.list.iter().filter(|cell| cell.is_app()).map(|cell| (cell.kind, cell.name.clone(), cell.group.as_ref().map(|g| g.active))).collect();
    let want = [(Kind::Pin, "Browser", Some(true)), (Kind::Pin, "Terminal", Some(false)), (Kind::Pin, "Calc", None), (Kind::Pin, "Mail", None), (Kind::Run, "Game", Some(false)), (Kind::Run, "Music", Some(false))];
    assert_eq!(state, want.map(|(kind, name, active)| (kind, name.to_string(), active)));
    assert_eq!(rig.row()[4], "line");
    assert_eq!(rig.stage.roles().map(|(_, _, name, ..)| name.to_string()).collect::<Vec<_>>(), ["Browser", "Terminal", "Calc", "Mail", "Game", "Music"]);
    assert_eq!(rig.stage.due(), None, "w spoczynku nic się nie rysuje");
}

#[test]
fn the_divider_goes_with_the_last_open_program() {
    let mut rig = dock().rig();
    rig.with(|dock, cx| dock.groups(Vec::new(), cx));
    rig.run(300.0);
    assert_eq!(rig.row(), targets(&pins()));
}

#[test]
fn a_program_that_updates_itself_still_belongs_to_its_shortcut() {
    let chat = pin("Chat", "C:\\Desktop\\Chat.lnk", &["c:\\apps\\chat\\chat.exe", "c:\\apps\\chat\\*\\chat.exe"]);
    for (target, ours) in [
        ("C:\\Apps\\Chat\\Chat.exe", true), ("C:\\Apps\\Chat\\app-1.2.3\\Chat.exe", true), ("C:\\Apps\\Chat\\old\\Chat.exe", false),
        ("C:\\Apps\\Chat\\app-1.2.3\\Update.exe", false), ("C:\\Apps\\Chat\\app-1.2.3\\x\\Chat.exe", false),
    ] {
        assert_eq!(stands(&chat, &group("Chat", target, false)), ours, "{target}");
    }
}

#[test]
fn clicks_and_menus_ask_for_the_right_thing() {
    let mut rig = dock().rig();
    rig.tap("C:\\browser.exe", Button::Left);
    let area = rig.place("C:\\browser.exe");
    assert!(matches!(rig.last(), Some(Act::Click { target, area: at }) if target == "C:\\browser.exe" && near(at.x, area.x, 1.0) && at.w > 58.0), "{:?}", rig.last());
    rig.tap("C:\\calc.exe", Button::Left);
    assert_eq!(rig.last(), Some(Act::Launch("C:\\calc.exe".into())));
    rig.tap("C:\\browser.exe", Button::Right);
    assert_eq!(rig.last(), Some(Act::AppMenu { target: "C:\\browser.exe".into(), item: Some("C:\\browser.exe".into()) }));
    rig.tap("C:\\calc.exe", Button::Right);
    assert_eq!(rig.last(), Some(Act::Menu(Some("C:\\calc.exe".into()))));
    rig.tap("D:\\Game.exe", Button::Right);
    assert_eq!(rig.last(), Some(Act::AppMenu { target: "D:\\Game.exe".into(), item: None }));
    rig.tap("D:\\Music.exe", Button::Left);
    assert!(matches!(rig.last(), Some(Act::Click { target, .. }) if target == "D:\\Music.exe"));
    let p = rig.middle("C:\\term.exe");
    rig.go(p.x, p.y);
    assert!(matches!(rig.last(), Some(Act::Hover { target, .. }) if target == "C:\\ter\\WT.exe"), "{:?}", rig.last());
    rig.point(Pointer::Down(Button::Right, pt(20.0, 20.0)));
    rig.point(Pointer::Up(Button::Right, pt(20.0, 20.0)));
    assert_eq!(rig.last(), Some(Act::Menu(None)));
}

#[test]
fn a_small_twitch_is_still_a_click() {
    let mut rig = shelf().rig();
    let p = rig.press("C:\\app1.exe");
    rig.go(p.x + 6.0, p.y);
    rig.run(50.0);
    rig.let_go(pt(p.x + 6.0, p.y));
    assert_eq!(rig.acts.borrow().iter().filter(|act| **act == Act::Launch("C:\\app1.exe".into())).count(), 1);
    rig.with(|dock, cx| dock.refused("C:\\app1.exe", "brak pliku", cx));
    rig.run(200.0);
    assert_eq!(rig.said(), "Nie udało się otworzyć „Kalkulator”: brak pliku");
    rig.run(5000.0);
    assert_eq!(rig.said(), "", "po pięciu sekundach znika");
}

/* ---- obrazki ---- */

#[test]
fn a_picture_is_asked_for_again_and_a_letter_stands_in() {
    let mut set = shelf();
    set.pins.truncate(1);
    let mut rig = set.rig();
    let asked = |rig: &Rig| rig.count(|act| *act == Act::Icon("C:\\app0.exe".into()));
    let settle = |rig: &mut Rig| rig.with(|dock, cx| dock.icon("C:\\app0.exe", None, cx));
    assert_eq!((asked(&rig), rig.stage.said().collect::<Vec<_>>()), (1, vec!["N"]));
    for (wait, times) in [(710.0, 2), (3010.0, 3), (9000.0, 3)] {
        settle(&mut rig);
        rig.run(wait);
        assert_eq!(asked(&rig), times);
    }
    let picture = Picture::new(2, 2, vec![255; 16]);
    rig.with(|dock, cx| dock.icon("C:\\app0.exe", Some(picture), cx));
    rig.run(20.0);
    assert_eq!(rig.stage.said().count(), 0, "obrazek zastępuje literę");
    rig.with(|dock, cx| dock.items(Vec::new(), cx));
    rig.with(|dock, cx| dock.items(vec![pin("Inny", "C:\\app0.exe", &[])], cx));
    assert_eq!(asked(&rig), 4, "po zdjęciu zapomina się obrazek");
}

/* ---- powiększanie ---- */

#[test]
fn the_dock_grows_under_the_pointer() {
    let mut rig = dock().rig();
    let rest = rig.icons();
    let glass = rig.glass();
    for index in [0, 2, 5] {
        let p = rest[index].center();
        rig.go(p.x, p.y);
        rig.run(600.0);
        let icons = rig.icons();
        let peak = (0..icons.len()).max_by(|a, b| icons[*a].w.total_cmp(&icons[*b].w)).unwrap();
        assert!(peak == index && icons[index].w > rest[index].w * 1.3, "{index}: {icons:?}");
        assert!(icons.windows(2).all(|pair| pair[1].x >= pair[0].right() - 0.1), "{icons:?}");
        assert!(icons[0].x >= glass.x - 90.0 && icons[5].right() <= glass.right() + 90.0 && icons[0].x >= rig.glass().x);
        assert!(near(icons[index].bottom(), rest[index].bottom(), 0.01), "rośnie w górę od krawędzi");
        assert_eq!(rig.stage.due(), None);
    }
    assert_eq!(rig.said(), "Music");
    let label = rig.stage.place_of("Music").unwrap();
    assert!(near(label.bottom(), rig.icons()[5].y - 6.0, 1.0) && near(label.center().x, rig.icons()[5].center().x, 1.0));
    rig.with(|dock, cx| dock.mode(Mode::Open, false, cx));
    rig.run(600.0);
    assert_eq!((rig.icons(), rig.stage.due()), (rest, None));
}

/// Wszystkie warstwy z tym, co mają namalowane.
fn painted(sheet: &Sheet, all: &mut HashMap<Id, (f32, Vec<canvas::gfx::Cmd>)>) {
    // Samo przycięcie i przesunięcie niczego nie maluje.
    if !canvas::gfx::extent(&sheet.cmds).is_empty() {
        assert!(all.insert(sheet.id, (sheet.sharp, sheet.cmds.clone())).is_none(), "dwie warstwy o tej samej nazwie");
    }
    sheet.kids.iter().for_each(|kid| painted(kid, all));
}

#[test]
fn magnifying_paints_nothing_again() {
    for look in [style(MACOS, Side::Bottom), style(MACOS, Side::Left), style(ISLAND, Side::Bottom)] {
        let mut rig = Set { look: look.clone(), size: if look.side().upright() { (416.0, 960.0) } else { (1100.0, 200.0) }, bin: Bin { shown: true, full: true }, ..dock() }.rig();
        let targets: Vec<String> = rig.stage.view.list.iter().filter(|cell| cell.is_app()).map(|cell| cell.target.clone()).collect();
        for target in targets {
            rig.with(|dock, cx| dock.icon(&target, Some(Picture::new(2, 2, vec![255; 16])), cx));
        }
        let p = rig.middle("C:\\term.exe");
        rig.go(p.x, p.y);
        rig.run(STEP);
        let snap = |rig: &Rig| {
            let mut all = HashMap::new();
            painted(&rig.stage.root, &mut all);
            all
        };
        let first = snap(&rig);
        assert!(first[&Id::from((rig.stage.view.list[rig.index("C:\\calc.exe")].id, "obrazek"))].0 >= look.style.dock.zoom, "od pierwszej klatki tak dokładny, jak będzie największy");
        let (mut frames, end) = (0, rig.middle("D:\\Music.exe"));
        for i in 0..60 {
            let k = i as f32 / 59.0;
            rig.go(p.x + (end.x - p.x) * k, p.y + (end.y - p.y) * k);
            rig.run(STEP);
            frames += 1;
            for (id, (sharp, cmds)) in snap(&rig) {
                let Some((was, before)) = first.get(&id) else { continue }; // podpis zmienia słowa
                assert!(id == "podpis".into() || (sharp, &cmds) == (*was, before), "klatka {frames}: {id:?}");
            }
        }
    }
}

#[test]
fn turned_off_animations_leave_the_dock_flat() {
    let mut rig = dock().rig();
    rig.stage.cx.motion.still = true;
    let rest = rig.icons();
    rig.go(rest[2].center().x, rest[2].center().y);
    rig.run(300.0);
    assert_eq!((rig.icons(), rig.said()), (rest, "Calc"));
}

#[test]
fn many_programs_fit_in_one_row() {
    let many = |count: usize| (0..count).map(|i| pin(&format!("Program {i}"), &format!("C:\\p{i}.exe"), &[])).collect::<Vec<_>>();
    let rig = Set { pins: many(40), open: Vec::new(), size: (1920.0, 200.0), ..dock() }.rig();
    let icons = rig.icons();
    assert!(icons.len() == 40 && icons.iter().all(|r| r.y == icons[0].y && r.w >= 38.0), "{:?}", icons[0]);
    assert!(rig.glass().w <= 1920.0 - 180.0 && rig.stage.view.icon >= 24.0);

    let mut crowd = many(36);
    crowd.insert(10, gap(1));
    crowd.insert(20, gap(2));
    let bin = Bin { shown: true, full: false };
    let rig = Set { pins: crowd, open: Vec::new(), bin, size: (1920.0, 200.0), ..dock() }.rig();
    assert!(rig.glass().w <= 1920.0 - 180.0 && rig.icons().iter().all(|r| r.y == rig.icons()[0].y));

    // Zwykła półka się zawija, a ikony nad Koszem nie są Koszem.
    let mut rig = Set { pins: many(40), bin, size: (1920.0, 200.0), ..shelf() }.rig();
    let bin = rig.place(BIN);
    assert!(bin.y > rig.icons()[0].y && rig.glass().w <= 1600.0 + 14.0);
    rig.files(bin.x + 20.0, bin.y - 30.0);
    assert!(!rig.stage.view.hold.feeding);
    rig.files(bin.x + 20.0, bin.y + 20.0);
    assert!(rig.stage.view.hold.feeding);
}

/* ---- kolejność ---- */

#[test]
fn pinned_programs_change_places() {
    let mut rig = dock().rig();
    let (from, over) = (rig.press("C:\\browser.exe"), rig.middle("C:\\calc.exe"));
    for i in 1..=16 {
        rig.go(from.x + (over.x - from.x) * i as f32 / 16.0, from.y);
        rig.run(STEP);
    }
    // Okno zmienia stan w połowie przeciągania: ikony zostają tam, gdzie je przesunięto.
    rig.with(|dock, cx| dock.groups(open()[..3].to_vec(), cx));
    rig.run(200.0);
    let held = rig.place("C:\\browser.exe");
    assert!(near(held.center().x, over.x, 0.1), "{held:?}");
    rig.let_go(over);
    assert_eq!(rig.order(), ["C:\\term.exe", "C:\\calc.exe", "C:\\browser.exe", "C:\\mail.exe"]);
    assert_eq!(rig.row()[..4], rig.order()[..]);
    assert_eq!(rig.icons().len(), 5, "po puszczeniu widać też zmianę okien");
}

#[test]
fn an_open_program_dropped_among_the_pinned_is_pinned() {
    let mut rig = dock().rig();
    let to = rig.middle("C:\\mail.exe");
    rig.drag("D:\\Game.exe", &[pt(to.x - 4.0, to.y)], true);
    let item = Item { name: "Game".into(), target: "D:\\Game.exe".into() };
    let order = ["C:\\browser.exe", "C:\\term.exe", "C:\\calc.exe", "D:\\Game.exe", "C:\\mail.exe"].map(String::from).to_vec();
    assert_eq!(rig.last(), Some(Act::Pin { item, order }));
    // Puszczony u siebie wraca i niczego nie zmienia.
    let (p, count) = (rig.middle("D:\\Music.exe"), rig.acts.borrow().len());
    rig.drag("D:\\Music.exe", &[pt(p.x + 30.0, p.y)], true);
    assert_eq!(rig.acts.borrow().iter().skip(count).filter(|act| !matches!(act, Act::Hover { .. })).count(), 0);
}

#[test]
fn a_held_icon_follows_the_pointer_and_lies_on_top() {
    let mut rig = shelf().rig();
    rig.with(|dock, cx| dock.icon("C:\\app0.exe", Some(Picture::new(2, 2, vec![255; 16])), cx));
    let p = rig.middle("C:\\app0.exe");
    rig.drag("C:\\app0.exe", &[pt(p.x + 10.0, p.y - 12.0)], false);
    let sheets = &rig.seen().unwrap().kids;
    let (cell, icon) = (sheets.last().unwrap(), Id::from((rig.stage.view.list[0].id, "obrazek")));
    let held = &cell.kids[0];
    assert_eq!((cell.id, held.id), (rig.stage.view.list[0].id, icon));
    let at = held.mat.then(&cell.mat).apply(pt(16.0, 16.0));
    assert!(near(at.x, p.x + 10.0, 0.01) && near(at.y, p.y - 12.0, 0.01), "{at:?}");
    assert_eq!(held.cmds.len(), 2, "cień i obrazek");
    rig.let_go(pt(p.x + 10.0, p.y - 12.0));
    rig.run(300.0);
    assert_eq!((rig.stage.due(), rig.icons()[0].x), (None, 381.0));
}

#[test]
fn a_lost_pointer_puts_the_icon_back() {
    let mut rig = shelf().rig();
    let p = rig.middle("C:\\app0.exe");
    rig.drag("C:\\app0.exe", &[pt(p.x, p.y - 80.0)], false);
    rig.point(Pointer::Lost);
    rig.run(600.0);
    assert_eq!(rig.row(), targets(&plain()));
    assert_eq!(rig.count(|act| matches!(act, Act::Unpin(_))), 0);
}

/* ---- separatory i Kosz, w obu wyglądach ---- */

fn both() -> [(bool, Set, Vec<Pin>); 2] {
    [(true, Set { open: open()[2..].to_vec(), ..dock() }, pins()), (false, shelf(), plain())].map(|(docked, set, five)| {
        let mut items = five.clone();
        items.insert(2, gap(1));
        (docked, Set { pins: items, bin: Bin { shown: true, full: false }, size: (1100.0, 200.0), ..set }, five)
    })
}

#[test]
fn the_bin_stands_last_and_can_be_hidden() {
    for (docked, set, five) in both() {
        let mut rig = Set { pins: five.clone(), bin: Bin { shown: false, full: true }, ..set.clone() }.rig();
        let old = rig.icons();
        rig.with(|dock, cx| dock.bin(Bin { shown: true, full: false }, cx));
        rig.run(300.0);
        assert_eq!(rig.row()[rig.row().len() - 2..], ["line", BIN]);
        rig.with(|dock, cx| dock.bin(Bin::default(), cx));
        rig.run(300.0);
        assert_eq!(rig.icons(), old);

        let rig = set.clone().rig();
        let tail: &[&str] = if docked { &["line", "D:\\Game.exe", "D:\\Music.exe", "line", BIN] } else { &["line", BIN] };
        let want: Vec<String> = targets(&set.pins).into_iter().chain(tail.iter().map(|s| s.to_string())).collect();
        assert_eq!(rig.row(), want);
        assert_eq!(rig.count(|act| matches!(act, Act::Icon(target) if target == BIN || is_gap(target))), 0, "Kosz i separatory rysujemy sami");
        assert_eq!(rig.place(&gap(1).target).w, 9.0);
    }
}

#[test]
fn papers_show_when_something_is_in_the_bin() {
    let mut rig = both()[0].1.clone().rig();
    let layers = |rig: &Rig| rig.stage.root.count();
    let empty = layers(&rig);
    rig.with(|dock, cx| dock.bin(Bin { shown: true, full: true }, cx));
    rig.run(450.0);
    assert_eq!((layers(&rig), rig.stage.due()), (empty + 1, None));
}

#[test]
fn the_bin_and_separators_answer_in_their_own_way() {
    for (_, set, five) in both() {
        let mut rig = set.rig();
        for (target, name) in [(five[0].target.as_str(), five[0].name.as_str()), (BIN, "Kosz")] {
            let p = rig.middle(target);
            rig.go(p.x, p.y);
            rig.run(300.0);
            assert_eq!(rig.said(), name);
        }
        rig.tap(BIN, Button::Left);
        assert_eq!((rig.last(), rig.said()), (Some(Act::Launch(BIN.into())), "Kosz"));
        rig.tap(BIN, Button::Right);
        assert_eq!(rig.last(), Some(Act::BinMenu));
        rig.away();
        let line = gap(1).target;
        rig.tap(&line, Button::Left);
        assert_eq!((rig.last(), rig.said()), (Some(Act::BinMenu), ""), "kliknięcie w separator nic nie robi");
        rig.tap(&line, Button::Right);
        assert_eq!(rig.last(), Some(Act::Menu(Some(line))));
    }
}

#[test]
fn magnified_icons_never_touch_a_line() {
    let mut rig = both()[0].1.clone().rig();
    let list = rig.glass();
    let (mut worst, mut off, mut most) = (f32::MAX, 0.0f32, 0.0f32);
    let mut x = list.x + 14.0;
    while x < list.right() - 6.0 {
        rig.go(x, 165.0);
        rig.run(400.0);
        let all = rig.rects();
        let gaps: Vec<f32> = all.windows(2).map(|pair| pair[1].x - pair[0].right()).collect();
        worst = gaps.iter().fold(worst, |a, b| a.min(*b));
        for i in (1..all.len() - 1).filter(|i| all[*i].w == LINE) {
            off = off.max((gaps[i - 1] - gaps[i]).abs());
        }
        most = most.max(all.last().unwrap().w);
        x += 21.0;
    }
    assert!(worst > 1.9 && off < 0.01 && most > 58.0 * 1.3, "{worst} {off} {most}");
}

#[test]
fn separators_and_icons_change_places_once() {
    for (docked, set, five) in both() {
        let mut rig = set.rig();
        let line = gap(1).target;
        let to = rig.middle(&five[3].target);
        let turns = rig.drag(&line, &[pt(to.x + 6.0, 160.0)], true);
        let want = |order: [usize; 5]| -> Vec<String> {
            let mut all: Vec<String> = order.iter().map(|i| if *i == 9 { line.clone() } else { five[*i].target.clone() }).collect();
            all.extend(five.iter().skip(4).map(|pin| pin.target.clone()));
            all
        };
        assert_eq!((rig.order(), turns), (want([0, 1, 2, 3, 9]), 2), "dok: {docked}");
        let to = rig.middle(&line);
        let turns = rig.drag(&five[3].target, &[pt(to.x + 2.0, 160.0)], true);
        assert_eq!((rig.order(), turns), (want([0, 1, 2, 9, 3]), 1), "dok: {docked}");
    }
}

#[test]
fn things_are_pulled_off_the_shelf() {
    for (_, set, five) in both() {
        let mut rig = set.clone().rig();
        let line = gap(1).target;
        let x = rig.middle(&line).x;
        rig.drag(&line, &[pt(x, 80.0)], false);
        assert_eq!(rig.said(), "Puść, żeby usunąć separator");
        rig.let_go(pt(x, 80.0));
        assert_eq!(rig.last(), Some(Act::Unpin(Item { name: "Separator".into(), target: line.clone() })));
        assert_eq!((rig.said(), rig.row().contains(&line)), ("", false));

        // Program odmawia, więc wraca na miejsce.
        rig.with(|dock, cx| dock.kept(&line, "Nie da się teraz zapisać.", cx));
        rig.run(400.0);
        assert_eq!((rig.said(), rig.row().contains(&line)), ("Nie da się teraz zapisać.", true));

        // Nad Koszem ikona też tylko schodzi z półki.
        let bin = rig.middle(BIN);
        rig.drag(&five[1].target, &[pt(bin.x, 160.0)], false);
        for i in 0..8 {
            rig.go(bin.x + (i % 2) as f32, 160.0);
            rig.run(STEP);
            assert!(rig.stage.view.drag.as_ref().unwrap().binned && rig.stage.view.list[rig.index(&five[1].target)].leaving);
        }
        assert_eq!(rig.said(), "Puść, żeby zdjąć z półki");
        rig.let_go(pt(bin.x, 160.0));
        assert_eq!(rig.last(), Some(Act::Unpin(Item { name: five[1].name.clone(), target: five[1].target.clone() })));
        assert_eq!(rig.trashed() + rig.count(|act| matches!(act, Act::Launch(_))), 0);
    }
}

/* ---- pliki ---- */

#[test]
fn a_file_gets_its_space_and_keeps_it() {
    let mut rig = dock().rig();
    let p = rig.middle("C:\\term.exe");
    rig.files(p.x - 10.0, 160.0);
    rig.run(250.0);
    let row = rig.row();
    assert_eq!(row[..3], ["C:\\browser.exe", "slot", "C:\\term.exe"]);
    assert!(rig.glass().h > 73.0, "półka unosi się na spotkanie");
    rig.with(|dock, cx| dock.groups(open()[..2].to_vec(), cx));
    rig.with(|dock, cx| dock.groups(open(), cx));
    rig.run(50.0);
    assert_eq!(rig.row(), row);
    rig.leave();
    rig.run(500.0);
    assert!(!rig.row().contains(&"slot".to_string()) && rig.stage.due().is_none());
}

#[test]
fn the_bin_takes_over_once_and_gives_back_once() {
    for (docked, set, five) in both() {
        let items = set.pins.clone();
        let mut rig = set.rig();
        let (left, right) = (rig.middle(&five[0].target), rig.middle(BIN));
        assert!(rig.sweep(left, right) <= 1);
        // Miejsce na plik odsunęło Kosz w prawo, więc ręka idzie jeszcze trochę.
        let there = rig.middle(BIN);
        let brink = pt(there.x - 18.0, there.y);
        rig.sweep(right, brink);
        let taken = rig.place(BIN);
        assert!(brink.x > taken.x && brink.x < taken.right(), "dok: {docked}: Kosz zostaje pod ręką");
        rig.sweep(brink, there);
        assert_eq!((rig.said(), rig.row().contains(&"slot".to_string())), ("Przenieś do Kosza", false));
        assert_eq!(rig.sweep(there, left), 1);
        assert_eq!((rig.said(), rig.row().contains(&"slot".to_string())), ("", true));

        let x = rig.middle(&items[3].target).x - 40.0;
        rig.files(x, 160.0);
        rig.drop(x, 160.0);
        rig.run(350.0);
        assert!(matches!(rig.last(), Some(Act::Add { index: 2..=3, .. })), "{:?}", rig.last());

        rig.files(right.x, 160.0);
        rig.drop(right.x, 160.0);
        rig.run(300.0);
        assert_eq!((rig.last(), rig.said()), (Some(Act::Trash(vec!["C:\\a.txt".into()])), ""));
        // Daleko obok półki ani wysoko nad nią to nigdy nie jest Kosz.
        let glass = rig.glass();
        let mut outside = vec![(glass.right() + 60.0, 160.0), (right.x, glass.y - 100.0), (right.x, glass.y - 40.0)];
        if !docked {
            outside.push((right.x, glass.bottom() + 25.0));
        }
        for (x, y) in outside {
            rig.files(x, y);
            rig.files(x, y);
            rig.drop(x, y);
            rig.run(600.0);
            assert_eq!(rig.trashed(), 1, "dok: {docked}: {x} {y}");
        }
        rig.files(right.x, glass.bottom() - 4.0);
        assert!(rig.stage.view.hold.feeding, "liczy się cała wysokość półki");
        rig.leave();
        rig.run(400.0);

        // Po przeciąganiu z naszego okna wszystko przychodzi naraz, także z ikoną po drodze.
        for still in [false, true] {
            rig.stage.cx.motion.still = still;
            let (from, by, to) = (rig.middle(&five[0].target), rig.middle(&five[1].target), rig.middle(BIN));
            let before = rig.trashed();
            [from, by, to].iter().for_each(|p| rig.files(p.x, 160.0));
            rig.drop(to.x, 160.0);
            rig.run(500.0);
            assert_eq!(rig.trashed(), before + 1, "dok: {docked}, bez ruchu: {still}");
        }
    }
}

#[test]
fn a_refusal_is_shown_whole_and_gives_way_to_the_next_files() {
    const REFUSAL: &str = "Na tym dysku nie ma Kosza, więc „a.txt” zniknęłoby na stałe. Nic nie zostało usunięte.";
    for (_, set, five) in both() {
        let mut rig = set.rig();
        let bin = rig.middle(BIN);
        rig.with(|dock, cx| dock.taken(Err(REFUSAL.into()), cx));
        rig.run(200.0);
        let label = rig.stage.place_of(REFUSAL).unwrap();
        assert!(label.y >= 0.0 && label.h <= 92.0 && label.w <= 400.0 && near(label.bottom(), rig.glass().y - 6.0, 1.0), "{label:?}");
        let p = rig.middle(&five[0].target);
        rig.go(p.x, p.y);
        assert_eq!(rig.said(), REFUSAL, "nazwa ikony go nie zastępuje");
        rig.files(bin.x, 160.0);
        assert_eq!(rig.said(), "Przenieś do Kosza");
        rig.leave();
        rig.run(400.0);
        assert_eq!(rig.said(), "");
        assert!(!rig.stage.view.hold.feeding && !rig.stage.view.hold.dropping && !rig.row().contains(&"slot".to_string()));

        let undo = |stopped, skipped| Taken { undo: Some("Przeniesiono do Kosza: 1".into()), stopped, skipped };
        for (done, words) in [(undo(false, false), ""), (undo(true, true), "Przeniesiono do Kosza: 1"), (undo(true, false), "Przeniesiono do Kosza: 1. Reszta została pominięta.")] {
            rig.with(|dock, cx| dock.taken(Ok(done), cx));
            assert_eq!(rig.said(), words);
        }
    }
}

#[test]
fn an_empty_shelf_invites() {
    const HINT: &str = "Przeciągnij tu skrót z pulpitu";
    for (docked, set, _) in both() {
        let mut rig = Set { pins: Vec::new(), open: Vec::new(), ..set.clone() }.rig();
        let (hint, bin) = (rig.stage.place_of(HINT).unwrap(), rig.place(BIN));
        assert!(hint.w > 100.0 && hint.right() < bin.x, "dok: {docked}");
        rig.files(bin.center().x, 160.0);
        rig.run(300.0);
        assert_eq!((rig.said(), rig.stage.view.plan().cells[rig.index(BIN)].x), ("Przenieś do Kosza", bin.x), "stoi w miejscu");
        rig.files(bin.x - 60.0, 160.0);
        assert_eq!(rig.said(), "");
        rig.drop(bin.x - 60.0, 160.0);
        assert_eq!(rig.last(), Some(Act::Add { paths: vec!["C:\\a.txt".into()], index: 0 }));

        // Bez Kosza ustępuje miejsca plikowi, a kliknięta pokazuje wybór programów.
        let mut rig = Set { pins: Vec::new(), open: Vec::new(), bin: Bin::default(), ..set }.rig();
        let p = rig.stage.place_of(HINT).unwrap().center();
        rig.go(p.x, p.y);
        rig.run(100.0);
        rig.point(Pointer::Down(Button::Left, p));
        rig.point(Pointer::Up(Button::Left, p));
        assert_eq!(rig.last(), Some(Act::Picker));
        rig.files(p.x, 160.0);
        rig.run(300.0);
        assert_eq!((rig.stage.place_of(HINT), rig.row()), (None, vec!["slot".to_string()]));
    }
}

#[test]
fn a_new_shortcut_lands_in_the_space_made_for_it() {
    let mut rig = shelf().rig();
    let x = rig.middle("C:\\app2.exe").x - 10.0;
    rig.files(x, 160.0);
    rig.run(300.0);
    rig.with(|dock, cx| dock.files(&Drop::Done { at: pt(x, 160.0), files: Rc::new(vec!["C:\\a.txt".into()]), mods: Default::default() }, cx));
    let mut next = plain();
    next.insert(2, pin("a", "C:\\a.txt", &[]));
    rig.with(|dock, cx| dock.items(next.clone(), cx));
    rig.with(|dock, cx| dock.added(Ok(vec!["C:\\app0.exe".into()]), cx));
    rig.run(STEP);
    assert_eq!(rig.row(), targets(&next));
    let list = &rig.stage.view.list;
    assert!(list[2].land.is_some() && list[0].hop.is_some() && list[1].ripple.is_some() && rig.stage.view.caught.is_some());
    rig.run(330.0);
    assert!(rig.seen().unwrap().mat != Mat::ID, "półka ugina się pod nią");
    rig.run(1000.0);
    assert_eq!((rig.stage.due(), rig.seen().unwrap().mat), (None, Mat::ID));
}

#[test]
fn copying_shows_under_files_only_in_the_island() {
    for (look, shown) in [(style(ISLAND, Side::Bottom), true), (style(MACOS, Side::Bottom), false)] {
        let mut rig = Set { look, pins: vec![pin("Pliki", FILES, &[])], ..dock() }.rig();
        rig.with(|dock, _| dock.copied(Some(40.0)));
        rig.run(20.0);
        assert_eq!(rig.stage.view.progress(&rig.stage.view.list[0]), shown.then_some(0.4));
        rig.with(|dock, _| dock.copied(None));
        assert_eq!(rig.stage.view.progress(&rig.stage.view.list[0]), None);
    }
}

/* ---- dok z boku ---- */

/// Jak daleko od krawędzi ekranu coś się zaczyna i kończy.
fn depth(at: Side, r: &Rect) -> (f32, f32) {
    if at == Side::Left { (r.x, r.right()) } else { (416.0 - r.right(), 416.0 - r.x) }
}

#[test]
fn a_side_dock_is_a_column_that_grows_into_the_screen() {
    for at in [Side::Left, Side::Right] {
        let mut rig = side(at).rig();
        let (rest, glass) = (rig.icons(), rig.glass());
        assert!(rest.iter().all(|r| r.x == rest[0].x && r.w == 58.0 && r.h == 58.0) && rest.windows(2).all(|p| p[1].y >= p[0].bottom() + 2.0));
        assert!(depth(at, &glass).0 == 8.0 && glass.w == 70.0 && near(glass.center().y, 480.0, 0.01), "{glass:?}");
        assert_eq!(rig.size(), Size { w: 70.0, h: glass.h });
        assert_eq!(rig.row(), ["C:\\browser.exe", "C:\\term.exe", "dockyard:gap:1", "C:\\calc.exe", "C:\\mail.exe", "line", "D:\\Game.exe", "D:\\Music.exe", "line", BIN]);
        for index in [0, 3, 6] {
            let p = rest[index].center();
            rig.go(p.x, p.y);
            rig.run(500.0);
            let (icons, all) = (rig.icons(), rig.rects());
            assert!(icons[index].w > 58.0 * 1.3 && icons.iter().enumerate().all(|(i, r)| i == index || r.w < icons[index].w));
            assert!(near(depth(at, &icons[index]).0, depth(at, &rest[index]).0, 0.01));
            assert!(all.windows(2).all(|p| p[1].y >= p[0].bottom() - 0.1) && icons[0].y >= 0.0 && icons[6].bottom() <= 960.0);
            let label = rig.stage.place_of(rig.said()).unwrap();
            assert!(depth(at, &label).0 >= depth(at, &icons[index]).1 + 5.0 && depth(at, &label).1 <= 416.0 && near(label.center().y, icons[index].center().y, 1.5), "{label:?}");
        }
        rig.away();
        assert_eq!(rig.icons(), rest);
        rig.with(|dock, cx| dock.mode(Mode::Handle, false, cx));
        rig.run(300.0);
        assert!(rig.seen().is_none() && rig.stage.root.kids.len() == 1, "został sam uchwyt");
    }
}

#[test]
fn things_move_along_a_side_dock_too() {
    for at in [Side::Left, Side::Right] {
        let mut rig = side(at).rig();
        let (line, x, inward) = (gap(1).target, rig.glass().center().x, at.inward().0);
        let y = |rig: &Rig, target: &str| rig.middle(target).y;
        let to = y(&rig, "C:\\calc.exe") + 4.0;
        rig.drag("C:\\browser.exe", &[pt(x, to)], true);
        assert_eq!(rig.order(), ["C:\\term.exe", &line, "C:\\calc.exe", "C:\\browser.exe", "C:\\mail.exe"]);
        let to = y(&rig, "C:\\term.exe") - 6.0;
        rig.drag(&line, &[pt(x, to)], true);
        assert_eq!(rig.order(), [&line, "C:\\term.exe", "C:\\calc.exe", "C:\\browser.exe", "C:\\mail.exe"]);
        let to = y(&rig, "C:\\mail.exe");
        rig.drag("D:\\Game.exe", &[pt(x, to)], true);
        assert!(matches!(rig.last(), Some(Act::Pin { item, .. }) if item.target == "D:\\Game.exe"));
        let to = pt(x + inward * 120.0, y(&rig, "C:\\term.exe"));
        rig.drag("C:\\term.exe", &[to], false);
        assert_eq!(rig.said(), "Puść, żeby zdjąć z półki");
        rig.let_go(to);
        assert!(matches!(rig.last(), Some(Act::Unpin(item)) if item.target == "C:\\term.exe"));
        rig.with(|dock, cx| dock.items(pins(), cx));
        rig.run(1000.0);

        let (first, second, bin) = (y(&rig, "C:\\browser.exe"), y(&rig, "C:\\term.exe"), y(&rig, BIN));
        rig.files(x, (first + second) / 2.0);
        rig.run(350.0);
        assert_eq!(rig.row()[1], "slot");
        let hole = rig.rects()[1];
        assert!(hole.h > 60.0 && hole.w <= 62.0, "{hole:?}");
        rig.files(x, bin);
        rig.run(300.0);
        let bin = y(&rig, BIN);
        rig.files(x, bin);
        rig.run(300.0);
        assert_eq!((rig.said(), rig.row().contains(&"slot".to_string())), ("Przenieś do Kosza", false));
        for (deep, eaten) in [(130.0, false), (100.0, false), (40.0, true), (2.0, true)] {
            let (x, bin, before) = (if at == Side::Left { deep } else { 416.0 - deep }, y(&rig, BIN), rig.trashed());
            rig.files(x, bin);
            rig.drop(x, bin);
            rig.run(400.0);
            assert_eq!(rig.trashed() > before, eaten, "{deep}");
        }
        rig.files(x, first - 20.0);
        rig.drop(x, first - 20.0);
        assert!(matches!(rig.last(), Some(Act::Add { index: 0, .. })));

        const LONG: &str = "Na tym dysku nie ma Kosza, więc „zdjęcia z wakacji nad morzem.zip” zniknęłoby na stałe. Nic nie zostało usunięte.";
        rig.with(|dock, cx| dock.problem(LONG, cx));
        rig.run(400.0);
        let (label, glass) = (rig.stage.place_of(LONG).unwrap(), rig.glass());
        assert!(depth(at, &label).0 > depth(at, &glass).1 && depth(at, &label).1 <= 416.0 && label.h <= 160.0, "{label:?}");
    }
}

#[test]
fn a_long_label_gives_way_to_the_largest_icon() {
    for at in [Side::Left, Side::Right] {
        let mut look = style(MACOS, at);
        (look.style.dock.icon, look.style.dock.zoom) = (64.0, 2.0);
        const NAME: &str = "Bardzo długa nazwa programu, która i tak się tu nie zmieści";
        let mut rig = Set { look, pins: vec![pin(NAME, "C:\\browser.exe", &[]), pins()[2].clone()], open: Vec::new(), ..side(at) }.rig();
        let p = rig.middle("C:\\browser.exe");
        rig.go(p.x, p.y);
        rig.run(500.0);
        let (icon, label) = (rig.place("C:\\browser.exe"), rig.stage.place_of(NAME).unwrap());
        assert!(icon.w > 130.0 && depth(at, &label).0 >= depth(at, &icon).1 + 5.0 && depth(at, &label).1 <= 416.0, "{icon:?} {label:?}");
        assert_eq!(rig.stage.view.largest(1.5), 192);
    }
}

#[test]
fn a_full_and_an_empty_side_dock() {
    let many = (0..22).map(|i| pin(&format!("Program {i}"), &format!("C:\\p{i}.exe"), &[])).collect();
    let rig = Set { pins: many, open: Vec::new(), ..side(Side::Left) }.rig();
    let icons = rig.icons();
    assert!(icons.len() == 23 && icons.iter().all(|r| r.x == icons[0].x && r.w >= 30.0) && rig.glass().h <= 1080.0 - 180.0);
    let rig = Set { pins: Vec::new(), open: Vec::new(), ..side(Side::Left) }.rig();
    let hint = rig.stage.place_of("Przeciągnij tu skrót z pulpitu").unwrap();
    assert!(rig.glass().w == 70.0 && hint.h > 100.0 && hint.w <= 60.0 && hint.bottom() < rig.place(BIN).y, "{hint:?}");
}

/* ---- zmiana układu ---- */

#[test]
fn the_dock_goes_from_edge_to_edge() {
    let mut rig = Set { size: (1100.0, 960.0), bin: Bin::default(), ..side(Side::Bottom) }.rig();
    let start = rig.glass();
    let far = |rig: &Rig, at: Side| {
        let r = rig.glass();
        match at {
            Side::Bottom => 960.0 - r.bottom(),
            Side::Left => r.x,
            Side::Right => 1100.0 - r.right(),
        }
    };
    let path = [Side::Bottom, Side::Left, Side::Right, Side::Bottom];
    for (number, pair) in (1..).zip(path.windows(2)) {
        let (from, to) = (pair[0], pair[1]);
        rig.with(|dock, cx| dock.look(Rc::new(Look { shift: number, ..style(MACOS, to) }), false, cx));
        rig.run(150.0);
        assert!(rig.stage.view.side == from && far(&rig, from) < 0.0, "zjeżdża przez starą krawędź");
        rig.run(200.0);
        assert!(rig.stage.view.side == to && far(&rig, to) < -60.0 && rig.seen().is_none() && rig.stage.view.shift.waits(), "czeka za nową");
        rig.with(|dock, _| dock.landed(number));
        rig.run(170.0);
        assert!(rig.seen().is_some() && rig.stage.view.shift.arrives().is_some());
        rig.run(1300.0);
        assert!(far(&rig, to) == 8.0 && rig.stage.due().is_none() && rig.seen().unwrap().opacity == 1.0);
        let size = rig.size();
        assert!((size.h > size.w) == to.upright() && size.w.min(size.h) == 70.0, "{size:?}");
    }
    assert_eq!(rig.glass(), start);
}

#[test]
fn a_second_change_and_a_missing_answer() {
    let mut rig = dock().rig();
    let look = |rig: &mut Rig, text: &str, shift: u32| {
        let look = Look { shift, ..style(text, Side::Bottom) };
        rig.with(|dock, cx| dock.look(Rc::new(look), false, cx));
    };
    // Druga w trakcie zjeżdżania zastępuje pierwszą i to na nią się czeka.
    look(&mut rig, DOCKYARD, 1);
    rig.run(60.0);
    look(&mut rig, MACOS, 2);
    rig.run(200.0);
    rig.with(|dock, _| dock.landed(1));
    rig.run(300.0);
    assert!(rig.stage.view.shift.waits() && rig.stage.view.docked);
    // Trzecia, gdy nic nie widać, układa się od razu.
    look(&mut rig, DOCKYARD, 3);
    assert!(!rig.stage.view.docked);
    rig.with(|dock, _| dock.landed(3));
    rig.run(200.0);
    assert!(rig.stage.view.shift.arrives().is_some());
    rig.run(1500.0);
    // Bez odpowiedzi programu półka i tak wraca.
    look(&mut rig, MACOS, 4);
    rig.run(1000.0);
    assert!(rig.seen().is_none());
    rig.run(1400.0);
    assert!(rig.seen().is_some() && rig.stage.view.docked && rig.stage.due().is_none());
    // Zmiana bez numeru jest natychmiastowa.
    look(&mut rig, DOCKYARD, 0);
    assert!(!rig.stage.view.docked && !rig.stage.view.shift.away());
    // Schowane okno nie ma klatek, więc niczego nie odkłada.
    rig.with(|dock, cx| dock.mode(Mode::Hidden, false, cx));
    look(&mut rig, MACOS, 5);
    assert!(rig.stage.view.docked && !rig.stage.view.shift.away() && rig.size().h == 70.0);
}

#[test]
fn hiding_takes_the_shelf_off_and_sleeps() {
    let mut rig = shelf().rig();
    rig.with(|dock, cx| dock.mode(Mode::Hidden, false, cx));
    rig.run(300.0);
    assert!(rig.stage.root.kids.is_empty() && rig.stage.due().is_none());
}
