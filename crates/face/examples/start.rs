//! Obrazki Startu, wyszukiwarki, wyboru aplikacji i Launchpada: `cargo run -p face --example start -- <folder> [nazwa…]`. Niczego
//! nie pokazuje na ekranie. Dane są zmyślone.

mod desk;

use canvas::{
    geom::{pt, Point, Size},
    gfx::Picture,
    stage::{Button, Key, Pointer, Stage, View},
};
use desk::Desk;
use face::{
    album,
    dock::Group,
    find::{App, File},
    launchpad::{self, Act, Launchpad, Slot},
    popup::{Popup, Seed},
    picker::Picker,
    search::Search,
    start::{self, Power, Start},
    theme,
};
use std::{cell::RefCell, rc::Rc};

fn app(name: &str, used: u32) -> App {
    App { name: name.into(), target: format!("C:\\{name}.exe"), used }
}

fn file(name: &str, place: &str) -> File {
    File { name: name.into(), target: format!("C:\\{name}"), place: place.into() }
}

/// Kafelek w jednym kolorze o zaokrąglonych rogach, jak w podglądach.
fn tile(r: u8, g: u8, b: u8) -> Picture {
    const SIDE: i32 = 128;
    let mut data = Vec::new();
    for y in 0..SIDE {
        for x in 0..SIDE {
            let (dx, dy) = ((32 - x).max(x - 95).max(0) as f32, (32 - y).max(y - 95).max(0) as f32);
            let a = (32.5 - dx.hypot(dy)).clamp(0.0, 1.0);
            data.extend([(b as f32 * a) as u8, (g as f32 * a) as u8, (r as f32 * a) as u8, (255.0 * a) as u8]);
        }
    }
    Picture::new(SIDE as u32, SIDE as u32, data)
}

/// Od otwarcia do `to` milisekund, klatka po klatce.
fn play<V: View>(stage: &mut Stage<V>, from: f64, to: f64) {
    let mut now = from;
    while now <= to {
        stage.frame(now);
        now += 10.0;
    }
}

fn open<V: Popup>(stage: &mut Stage<V>, seed: Option<Seed>, now: f64) {
    stage.focus(true, now);
    stage.view.frame().open(seed, &mut stage.cx);
    stage.view.opened(&mut stage.cx);
}

fn write<V: View>(stage: &mut Stage<V>, words: &str, now: f64) {
    stage.frame(now);
    stage.frame(now);
    stage.key(Key::Typed(words.into()), now);
}

fn seed() -> Seed {
    Seed { width: 458.0, height: 40.0, ..Seed::default() }
}

/// W stylu macOS nasze okna mają kolorowe guziki, a zaznaczenie kolor akcentu.
fn dress(desk: &Desk, style: &str, light: bool) {
    desk.style(style);
    let mut look = (*theme::look()).clone();
    if style == "macos" {
        look.explorer = "columns".into();
    }
    theme::set(look, light);
}

fn side(desk: &Desk) {
    let apps = || vec![app("Discord", 90), app("Przeglądarka", 80), app("Terminal", 70), app("Notatnik", 60), app("Kalkulator", 50), app("Aparat", 0), app("Mapy", 0), app("Zegar", 0)];
    for (style, light) in [("dockyard", false), ("macos", false), ("dockyard", true)] {
        dress(desk, style, light);
        let mut stage = desk.stage(Start::new(Rc::new(|_| {})), Size { w: 640.0, h: 720.0 }, 1.0);
        let view = &mut stage.view;
        view.apps(apps(), &mut stage.cx);
        view.recent(vec![file("umowa.pdf", "Dokumenty"), file("zdjęcie.png", "Obrazy")], &mut stage.cx);
        view.user("Ania".into(), None, &mut stage.cx);
        open(&mut stage, None, 0.0);
        let name = format!("start-{style}{}", if light { "-light" } else { "" });
        play(&mut stage, 0.0, 250.0);
        desk.save(&format!("{name}-way"), &stage);
        play(&mut stage, 260.0, 1400.0);
        desk.save(&name, &stage);
        stage.pointer(Pointer::Move(pt(300.0, 140.0)), 1400.0);
        stage.pointer(Pointer::Move(pt(301.0, 140.0)), 1400.0);
        play(&mut stage, 1400.0, 2300.0);
        desk.save(&format!("{name}-tile"), &stage);
        stage.press(start::power(Power::Shutdown), 2300.0);
        play(&mut stage, 2300.0, 2900.0);
        desk.save(&format!("{name}-power"), &stage);
        write(&mut stage, "not", 2900.0);
        play(&mut stage, 2900.0, 4000.0);
        desk.save(&format!("{name}-typed"), &stage);
    }
}

const NAMES: &str = "Aparat,Blender,Figma,Discord,Firefox,GIMP,Kalkulator,Kalendarz,Mapy,Notatnik,OBS Studio,Paint,Photos,Poczta,PowerShell,Slack,Spotify,Steam,Terminal,Visual Studio Code,VLC,Word,Wycinanie,Zdjęcia,Zegar";

fn grown(desk: &Desk) {
    desk.style("island");
    let mut stage = desk.stage(Start::new(Rc::new(|_| {})), Size { w: 676.0, h: 490.0 }, 1.0);
    let apps = NAMES.split(',').enumerate().map(|(i, name)| App { name: name.into(), target: format!("app-{i}"), used: if i % 2 == 1 { 900 - i as u32 * 20 } else { 0 } }).collect();
    let folder = |items: &[usize]| Slot::Folder { name: "Folder".into(), items: items.iter().map(|i| format!("app-{i}")).collect() };
    let view = &mut stage.view;
    view.apps(apps, &mut stage.cx);
    view.recent(["Umowa.docx", "Budżet 2027.xlsx", "plakat.png", "notatki.txt"].map(|name| file(name, "")).to_vec(), &mut stage.cx);
    view.user("Ania".into(), None, &mut stage.cx);
    view.groups([3, 19].map(|i| Group { target: format!("app-{i}"), name: String::new(), active: false }).to_vec(), &mut stage.cx);
    view.slots(vec![folder(&[17, 1, 20]), Slot::App { target: "app-2".into() }, folder(&[4, 5])], &mut stage.cx);
    open(&mut stage, Some(seed()), 0.0);
    play(&mut stage, 0.0, 130.0);
    desk.save("start-island-way", &stage);
    play(&mut stage, 140.0, 1400.0);
    desk.save("start-island", &stage);
    stage.press(start::power(Power::Shutdown), 1400.0);
    play(&mut stage, 1400.0, 2000.0);
    desk.save("start-island-power", &stage);
}

fn search(desk: &Desk) {
    for (style, light) in [("dockyard", false), ("macos", false), ("island", false), ("dockyard", true)] {
        dress(desk, style, light);
        let mut stage = desk.stage(Search::new(Rc::new(|_| {})), Size { w: 676.0, h: 640.0 }, 1.0);
        open(&mut stage, (style == "island").then(seed), 0.0);
        stage.view.apps(["Notatnik", "Notion", "Kalendarz"].map(|name| app(name, 0)).to_vec(), &mut stage.cx);
        let name = format!("search-{style}{}", if light { "-light" } else { "" });
        play(&mut stage, 0.0, 120.0);
        desk.save(&format!("{name}-way"), &stage);
        play(&mut stage, 130.0, 700.0);
        write(&mut stage, "not", 700.0);
        play(&mut stage, 700.0, 800.0);
        desk.save(&format!("{name}-grows"), &stage);
        play(&mut stage, 810.0, 1800.0);
        desk.save(&name, &stage);
    }
}

fn picker(desk: &Desk) {
    for (style, light) in [("dockyard", false), ("macos", false), ("island", false), ("dockyard", true)] {
        dress(desk, style, light);
        let mut stage = desk.stage(Picker::new(Rc::new(|_| {})), Size { w: 396.0, h: 500.0 }, 1.0);
        let apps: Vec<App> = NAMES.split(',').map(|name| app(name, 0)).collect();
        let items = [1, 3].map(|n| face::dock::Pin { name: apps[n].name.clone(), target: apps[n].target.clone(), also: Vec::new() }).to_vec();
        open(&mut stage, None, 0.0);
        stage.view.apps(Ok(apps), &mut stage.cx);
        stage.view.items(&items, &mut stage.cx);
        let name = format!("picker-{style}{}", if light { "-light" } else { "" });
        play(&mut stage, 0.0, 900.0);
        desk.save(&name, &stage);
        write(&mut stage, "brak", 900.0);
        play(&mut stage, 900.0, 1100.0);
        desk.save(&format!("{name}-none"), &stage);
    }
}

const WORDS: &str = "Aparat,Czat,Czytnik,Dokumenty,Dyski,Edytor kodu,Hasła,Kalendarz,Kalkulator,Kontenery,Kontroler,Łączność,Mapy,Muzyka,Narzędzie do wycinania i szkicowania,Notatki,Odtwarzacz,Pobieranie,Poczta,Przeglądarka,Rysunki,Terminal,Ustawienia,Wideo,Zdjęcia,Zdrowie";

/// Launchpad na udawanym komputerze, z odpowiedziami na wszystko, o co prosi.
struct Pad {
    stage: Stage<Launchpad>,
    asks: Rc<RefCell<Vec<Act>>>,
    names: Vec<String>,
    state: launchpad::State,
    now: f64,
}

impl Pad {
    fn open(desk: &Desk, w: f32, h: f32, state: launchpad::State) -> Pad {
        let names: Vec<String> = WORDS.split(',').map(str::to_owned).chain((1..=54).map(|n| format!("Program {n:02}"))).collect();
        let asks = Rc::new(RefCell::new(Vec::new()));
        let told = asks.clone();
        let mut stage = desk.stage(Launchpad::new(Rc::new(move |act| told.borrow_mut().push(act))), Size { w, h }, 1.0);
        open(&mut stage, None, 0.0);
        let mut pad = Pad { stage, asks, names, state, now: 0.0 };
        pad.wait(1000.0);
        pad
    }
    fn wait(&mut self, ms: f64) {
        let end = self.now + ms;
        while self.now < end {
            for act in self.asks.take() {
                let (view, cx) = (&mut self.stage.view, &mut self.stage.cx);
                match act {
                    Act::State => view.state(Ok(self.state.clone()), cx),
                    Act::Apps => view.apps(Ok(self.names.iter().map(|name| app(name, 0)).collect()), cx),
                    Act::Icon(target) => {
                        const TINTS: [(u8, u8, u8); 6] = [(0xf0, 0x7c, 0x48), (0x4c, 0x9e, 0xf4), (0x70, 0x7e, 0xf3), (0x2e, 0x36, 0x43), (0xec, 0x69, 0x99), (0x63, 0xc2, 0x8c)];
                        let (r, g, b) = TINTS[target.bytes().map(usize::from).sum::<usize>() % 6];
                        view.icon(target, Some(tile(r, g, b)), cx);
                    }
                    Act::Grid(grid) => view.grid_saved(Ok(grid), cx),
                    _ => {}
                }
            }
            self.stage.frame(self.now);
            self.now += 10.0;
        }
    }
    /// Środek ikony nad tą nazwą.
    fn at(&self, name: &str) -> Point {
        let r = self.stage.place_of(name).expect("nazwa na stronie");
        pt(r.center().x, r.y - 44.0)
    }
    fn hold(&mut self, from: Point, to: Point) {
        self.stage.pointer(Pointer::Move(from), self.now);
        self.stage.pointer(Pointer::Down(Button::Left, from), self.now);
        self.wait(20.0);
        self.stage.pointer(Pointer::Move(pt(from.x + 20.0, from.y)), self.now);
        self.wait(20.0);
        self.stage.pointer(Pointer::Move(to), self.now);
        self.wait(600.0);
    }
    fn click(&mut self, at: Point) {
        self.stage.pointer(Pointer::Move(at), self.now);
        self.stage.pointer(Pointer::Down(Button::Left, at), self.now);
        self.stage.pointer(Pointer::Up(Button::Left, at), self.now + 10.0);
        self.wait(700.0);
    }
    fn key(&mut self, code: u16) {
        self.stage.key(Key::Down(code, Default::default()), self.now);
        self.wait(400.0);
    }
}

fn pad(desk: &Desk) {
    let one = |name: &str| Slot::App { target: app(name, 0).target };
    let pack = |name: &str, items: &[&str]| Slot::Folder { name: name.into(), items: items.iter().map(|name| app(name, 0).target).collect() };
    let forty: Vec<&str> = WORDS.split(',').chain(["Program 01", "Program 02", "Program 03", "Program 04", "Program 05", "Program 06", "Program 07", "Program 08", "Program 09", "Program 10", "Program 11", "Program 12", "Program 13", "Program 14"]).collect();
    let state = launchpad::State { slots: vec![one("Notatki"), one("Poczta"), one("Muzyka"), pack("Folder", &["Wideo", "Mapy", "Zdjęcia", "Hasła"]), pack("Wszystko", &forty)], top: 32.0, bottom: 76.0, ..Default::default() };
    dress(desk, "macos", false);
    let mut pad = Pad::open(desk, 1280.0, 800.0, state.clone());
    desk.save("pad-grid", &pad.stage);
    pad.key(39);
    pad.key(39);
    desk.save("pad-picked", &pad.stage);
    pad.key(27);
    let (from, onto) = (pad.at("Notatki"), pad.at("Muzyka"));

    let mut pad = Pad::open(desk, 1280.0, 800.0, state.clone());
    let at = pad.at("Folder");
    pad.click(at);
    desk.save("pad-folder", &pad.stage);
    pad.key(27);
    let at = pad.at("Wszystko");
    pad.click(at);
    desk.save("pad-long", &pad.stage);
    pad.key(27);
    pad.click(pt(808.0, 90.0));
    desk.save("pad-tune", &pad.stage);
    write(&mut pad.stage, "prog", pad.now);
    pad.wait(300.0);
    desk.save("pad-search", &pad.stage);
    write(&mut pad.stage, "qq", pad.now);
    pad.wait(300.0);
    desk.save("pad-none", &pad.stage);

    let mut pad = Pad::open(desk, 1280.0, 800.0, state.clone());
    pad.hold(from, pt(onto.x + 8.0, onto.y + 6.0));
    desk.save("pad-onto", &pad.stage);
    pad.stage.pointer(Pointer::Move(pt(onto.x + 60.0, onto.y)), pad.now);
    pad.wait(600.0);
    desk.save("pad-drag", &pad.stage);

    dress(desk, "dockyard", true);
    let mut pad = Pad::open(desk, 1280.0, 800.0, launchpad::State { bottom: 0.0, left: 86.0, ..state });
    desk.save("pad-side-light", &pad.stage);
    pad.click(pt(851.0, 90.0));
    desk.save("pad-side-light-tune", &pad.stage);
}

fn main() {
    let desk = Desk::open();
    album::asks(|key| {
        let picture = match &key {
            album::Key::Icon(target) if target.starts_with("C:\\") => Some(tile(0x58, 0x65, 0xf2)),
            _ => None,
        };
        album::put(key, picture);
    });
    side(&desk);
    grown(&desk);
    search(&desk);
    picker(&desk);
    pad(&desk);
}
