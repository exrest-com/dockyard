use super::*;
use crate::{find, look::Look, popup::Seed};
use canvas::{
    geom::Size,
    gfx::Gfx,
    stage::{Button, Mods, Pointer, Stage},
};
use std::{cell::RefCell, rc::Rc};

struct Play {
    stage: Stage<Start>,
    asked: Rc<RefCell<Vec<Act>>>,
    now: f64,
}

fn app(name: &str, used: u32) -> App {
    App { name: name.into(), target: format!("C:\\{name}.exe"), used }
}
fn file(name: &str) -> File {
    File { name: name.into(), target: format!("C:\\{name}"), place: "Dokumenty".into() }
}
fn eight() -> Vec<App> {
    vec![app("Discord", 90), app("Przeglądarka", 80), app("Terminal", 70), app("Notatnik", 60), app("Kalkulator", 50), app("Aparat", 0), app("Mapy", 0), app("Zegar", 0)]
}

impl Play {
    fn new(island: bool) -> Self {
        let text = if island { include_str!("../../../../styles/island.json") } else { include_str!("../../../../styles/dockyard.json") };
        let mut look = Look { style: serde_json::from_str(text).unwrap(), ..Look::default() };
        look.style.life = crate::look::Life::None; // żywe tło rusza się zawsze
        theme::set(look, false);
        crate::album::asks(|key| crate::album::put(key, None));
        let asked = Rc::new(RefCell::new(Vec::new()));
        let list = asked.clone();
        let size = if island { Size { w: 676.0, h: 490.0 } } else { Size { w: 796.0, h: 680.0 } };
        let stage = Stage::new(Start::new(Rc::new(move |act| list.borrow_mut().push(act))), Cx::new(Rc::new(Gfx::new().unwrap()), size, 1.0));
        Play { stage, asked, now: 0.0 }
    }
    fn open(&mut self) -> &mut Self {
        self.stage.cx.motion.now = self.now;
        self.stage.focus(true, self.now);
        let seed = self.stage.view.island.then(Seed::default);
        self.stage.view.frame().open(seed, &mut self.stage.cx);
        self.stage.view.opened(&mut self.stage.cx);
        self
    }
    fn tell(&mut self, apps: Vec<App>, files: Vec<File>) -> &mut Self {
        self.stage.view.apps(apps, &mut self.stage.cx);
        self.stage.view.recent(files, &mut self.stage.cx);
        self
    }
    fn go(&mut self, ms: f64) -> &mut Self {
        let end = self.now + ms;
        while self.now < end {
            self.stage.frame(self.now);
            self.now += 10.0;
        }
        self
    }
    fn press(&mut self, code: u16) -> &mut Self {
        self.stage.key(Key::Down(code, Mods::default()), self.now);
        self.go(30.0)
    }
    fn write(&mut self, words: &str) -> &mut Self {
        self.stage.key(Key::Typed(words.into()), self.now);
        self.go(30.0)
    }
    fn spot(&self, words: &str) -> Point {
        self.stage.place_of(words).unwrap_or_else(|| panic!("nie widać „{words}”: {:?}", self.stage.said().collect::<Vec<_>>())).center()
    }
    fn hit(&mut self, p: Point) -> &mut Self {
        for what in [Pointer::Move(p), Pointer::Down(Button::Left, p), Pointer::Up(Button::Left, p)] {
            self.stage.pointer(what, self.now);
            self.stage.frame(self.now);
        }
        self.go(20.0)
    }
    fn tiles(&self) -> String {
        let list = &self.stage.view.list;
        list.items().take(self.stage.view.often(12).len()).map(|item| item.name.as_str()).collect::<Vec<_>>().join(",")
    }
    fn current(&self) -> &str {
        self.stage.view.list.current().map_or("", |item| item.name.as_str())
    }
    fn taken(&self) -> Vec<Act> {
        self.asked.take()
    }
}

#[test]
fn opening_asks_for_what_may_have_changed_and_then_rests() {
    let mut play = Play::new(false);
    play.open().tell(eight(), vec![file("umowa.pdf")]).go(5000.0);
    assert_eq!(play.taken(), [Act::Find(find::Act::Apps), Act::Find(find::Act::Assistants), Act::Recent, Act::User]);
    assert_eq!(play.tiles(), "Discord,Przeglądarka,Terminal,Notatnik,Kalkulator");
    play.stage.cx.blink = 0.0; // sam kursor mruga
    play.go(1000.0);
    assert_eq!(play.stage.due(), None);
    // Druga lista programów w tej samej minucie nie jest potrzebna.
    play.open().go(20.0);
    assert!(!play.taken().contains(&Act::Find(find::Act::Apps)));
    play.now += 61_000.0;
    play.open().go(20.0);
    assert!(play.taken().contains(&Act::Find(find::Act::Apps)));
}

/// Kafelki wchodzą raz po otwarciu, a to, co dojdzie później, nie zaczyna ich ruchu od nowa.
#[test]
fn news_do_not_bring_the_tiles_in_again() {
    let mut play = Play::new(false);
    play.open().tell(eight(), vec![file("umowa.pdf")]).go(400.0);
    let seen = |play: &Play| play.stage.place_of("Discord").unwrap();
    let before = seen(&play);
    play.tell(eight(), vec![file("nowy.txt"), file("umowa.pdf")]).go(10.0);
    assert!((seen(&play).y - before.y).abs() < 1.0, "ruch leci dalej");
    play.go(1000.0);
    let mut changed = eight();
    (changed[2].used, changed[6].used) = (999, 65);
    play.tell(changed.clone(), vec![file("umowa.pdf")]).go(20.0);
    assert_eq!(play.tiles(), "Terminal,Discord,Przeglądarka,Mapy,Notatnik,Kalkulator");
    changed.remove(0);
    play.tell(changed, vec![file("umowa.pdf")]).go(20.0);
    assert_eq!(play.tiles(), "Terminal,Przeglądarka,Mapy,Notatnik,Kalkulator");
}

#[test]
fn typing_finds_a_program_and_escape_brings_the_tiles_back() {
    let mut play = Play::new(false);
    play.open().tell(eight(), Vec::new()).go(1200.0);
    play.write("zeg");
    assert_eq!(play.current(), "Zegar");
    assert!(play.stage.place_of("Często używane").is_none());
    play.taken();
    play.go(150.0);
    assert_eq!(play.taken(), [Act::Find(find::Act::Files("zeg".into()))]);
    play.stage.view.files("zeg", vec![file("zegarek.txt")], &mut play.stage.cx);
    play.go(20.0);
    assert!(play.stage.place_of("zegarek.txt").is_some() && play.current() == "Zegar");
    play.press(find::keys::ENTER);
    assert_eq!(play.taken(), [Act::Find(find::Act::Open("C:\\Zegar.exe".into()))]);
    play.press(find::keys::ESCAPE);
    assert!(play.stage.view.field.is_empty() && play.stage.place_of("Często używane").is_some());
    assert!(play.taken().is_empty());
    play.press(find::keys::ESCAPE);
    assert_eq!(play.taken(), [Act::Find(find::Act::Close)]);
}

#[test]
fn arrows_go_to_the_nearest_tile() {
    let mut play = Play::new(false);
    play.open().tell(eight(), vec![file("a.txt"), file("b.txt")]).go(1200.0);
    let mut way = Vec::new();
    for code in [find::keys::DOWN, find::keys::RIGHT, find::keys::DOWN, find::keys::RIGHT, find::keys::DOWN, find::keys::DOWN, find::keys::UP] {
        play.press(code);
        way.push(play.current().to_owned());
    }
    assert_eq!(way, ["Discord", "Przeglądarka", "a.txt", "b.txt", "Aparat", "Discord", "Aparat"]);
    // Lista jedzie za zaznaczeniem.
    for _ in 0..12 {
        play.press(find::keys::DOWN);
    }
    assert_eq!(play.current(), "Zegar");
    assert!(play.stage.place_of("Zegar").is_some());
}

#[test]
fn clicks_open_and_the_right_button_asks_for_a_menu() {
    let mut play = Play::new(false);
    play.open().tell(eight(), Vec::new()).go(1200.0);
    play.taken();
    let tile = play.spot("Discord");
    play.hit(tile);
    let link = play.spot("Dockyard");
    play.hit(link);
    assert_eq!(play.taken(), [Act::Find(find::Act::Open("C:\\Discord.exe".into())), Act::Find(find::Act::Open("dockyard:center".into()))]);
    play.stage.pointer(Pointer::Move(tile), play.now);
    play.stage.frame(play.now);
    play.stage.pointer(Pointer::Down(Button::Right, tile), play.now);
    play.stage.pointer(Pointer::Up(Button::Right, tile), play.now);
    assert_eq!(play.taken(), [Act::Find(find::Act::Menu { name: "Discord".into(), target: "C:\\Discord.exe".into() })]);
}

#[test]
fn turning_off_needs_a_second_click_after_a_while() {
    let mut play = Play::new(false);
    play.open().tell(eight(), Vec::new()).go(1200.0);
    play.taken();
    let at = |play: &Play, power| play.stage.cx.place(side::power_id(power)).unwrap().center();
    let off = at(&play, Power::Shutdown);
    play.hit(off).go(200.0);
    assert!(play.taken().is_empty() && play.stage.place_of("Wyłączyć komputer? Kliknij jeszcze raz.").is_some());
    play.hit(off).go(500.0);
    assert!(play.taken().is_empty(), "dwuklik to za mało");
    play.go(300.0).hit(off);
    assert_eq!(play.taken(), [Act::Power(Power::Shutdown)]);
    // Kto odejdzie od guzika, tego pytanie nie dotyczy.
    play.hit(off).go(900.0);
    let lock = at(&play, Power::Lock);
    play.hit(lock).hit(off);
    assert_eq!(play.taken(), [Act::Power(Power::Lock)]);
}

#[test]
fn letters_lead_to_their_programs() {
    let mut play = Play::new(false);
    let many = (0..400).map(|n| app(&format!("{}rogram {n}", (b'A' + (n % 26) as u8) as char), 0)).collect();
    play.open().tell(many, Vec::new()).go(1200.0);
    let last = play.stage.cx.place(("litera", "Z")).unwrap().center();
    play.hit(last).go(800.0);
    assert!(play.stage.place_of("Zrogram 25").is_some());
    let kids = play.stage.roles().filter(|one| matches!(one.1, Role::Item(_))).count();
    assert!(kids < 40, "w drzewie jest tylko to, co widać: {kids}");
    play.write("x").go(50.0);
    assert!(play.stage.cx.place(("litera", "Z")).is_none());
}

#[test]
fn the_island_has_folders_and_marks_open_programs() {
    let mut play = Play::new(true);
    play.open().tell(eight(), vec![file("a.txt")]);
    let folder = |names: &[&str]| Slot::Folder { name: "Folder".into(), items: names.iter().map(|name| format!("C:\\{name}.exe")).collect() };
    play.stage.view.slots(vec![folder(&["Zegar", "Mapy"]), folder(&["Aparat", "Discord", "Brak"]), folder(&["Brak", "Terminal"])], &mut play.stage.cx);
    play.stage.view.groups(vec![Group { target: "c:\\MAPY.exe".into(), name: String::new(), active: false }], &mut play.stage.cx);
    play.go(1200.0);
    assert_eq!(play.taken(), [Act::Find(find::Act::Apps), Act::Find(find::Act::Assistants), Act::Recent, Act::Groups, Act::Launchpad, Act::User]);
    let folders: Vec<bool> = play.stage.view.list.items().filter(|item| item.name == "Folder").map(|item| item.runs).collect();
    assert_eq!(folders, [true, false], "grupa z jednym programem to nie grupa");
    let at = play.spot("Folder");
    play.hit(at).go(800.0);
    let names = |play: &Play| play.stage.view.list.items().map(|item| item.name.clone()).collect::<Vec<_>>().join("+");
    assert_eq!(names(&play), "Zegar+Mapy");
    let back = play.spot("Folder");
    play.hit(back).go(200.0);
    assert!(play.stage.place_of("Często używane").is_some() && play.taken().is_empty());
}

#[test]
fn the_question_stands_above_the_pill() {
    let mut play = Play::new(true);
    play.open().tell(eight(), Vec::new()).go(1200.0);
    let off = play.stage.cx.place(side::power_id(Power::Shutdown)).unwrap().center();
    assert!(play.stage.cx.place(side::power_id(Power::Lock)).is_none());
    play.hit(off).go(400.0);
    assert!(play.stage.cx.place(side::power_id(Power::Lock)).is_some(), "pozostałe wysunęły się nad nim");
    let ask = play.stage.place_of("Wyłączyć komputer? Kliknij jeszcze raz.").unwrap();
    assert!(ask.bottom() <= 490.0 - 10.0 - 48.0, "{ask:?}");
}
