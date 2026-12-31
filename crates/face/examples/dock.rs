//! Obrazki półki i doku: `cargo run -p face --example dock -- <folder> [nazwa…]`. Niczego nie pokazuje na ekranie.

mod desk;

use canvas::{
    geom::{pt, Point, Size},
    gfx::Picture,
    stage::{Button, Drop, Pointer, Stage},
    wall::{blurred, Wall},
};
use desk::Desk;
use face::{
    dock::{Act, Bin, Dock, Group, Mode, Pin},
    look::{Look, Side, Style},
};
use std::{cell::RefCell, rc::Rc};

const FILES: &str = "dockyard:files";

struct Set {
    style: &'static str,
    side: Side,
    light: bool,
    pins: Vec<Pin>,
    open: Vec<Group>,
    bin: Option<bool>,
    size: (f32, f32),
    scale: f32,
    gleams: bool,
    grown: Option<(f32, f32)>,
}

fn pin(name: &str, target: &str) -> Pin {
    Pin { name: name.into(), target: target.into(), also: Vec::new() }
}

fn group(name: &str, target: &str, active: bool) -> Group {
    Group { target: target.into(), name: name.into(), active }
}

fn dock() -> Set {
    Set {
        style: "macos",
        side: Side::Bottom,
        light: false,
        pins: vec![pin("Browser", "C:\\browser.exe"), pin("Terminal", "C:\\term.exe"), pin("Calc", "C:\\calc.exe"), pin("Mail", "C:\\mail.exe")],
        open: vec![group("Browser", "C:\\browser.exe", true), group("Terminal", "C:\\term.exe", false), group("Game", "D:\\Game.exe", false), group("Music", "D:\\Music.exe", false)],
        bin: None,
        size: (1100.0, 200.0),
        scale: 1.0,
        gleams: true,
        grown: None,
    }
}

fn shelf() -> Set {
    let pins = ["Notatnik", "Kalkulator", "Przeglądarka", "Ustawienia", "Poczta"].iter().enumerate().map(|(i, name)| pin(name, &format!("C:\\app{i}.exe"))).collect();
    Set { style: "dockyard", pins, open: Vec::new(), size: (1000.0, 200.0), gleams: false, ..dock() }
}

fn binned(mut set: Set, full: bool) -> Set {
    set.pins.insert(2, pin("Separator", "dockyard:gap:1"));
    if set.style != "dockyard" {
        set.open.drain(..2);
    }
    Set { bin: Some(full), size: (1100.0, 200.0), gleams: false, ..set }
}

fn side(side: Side) -> Set {
    let mut set = Set { side, bin: Some(true), size: (416.0, 960.0), ..dock() };
    set.pins.insert(2, pin("Separator", "dockyard:gap:1"));
    set
}

/// Ikony na niby: kolorowe kafelki o różnych kształtach.
fn tile(n: usize) -> Picture {
    const SIDE: usize = 192;
    let inks = [[0x3a, 0x8d, 0xff], [0x2b, 0x2f, 0x3a], [0xff, 0x9f, 0x3d], [0x2e, 0xc4, 0x8d], [0xb0, 0x5c, 0xff], [0xff, 0x5c, 0x7a]];
    let [r, g, b] = inks[n % inks.len()];
    let mut data = Vec::with_capacity(SIDE * SIDE * 4);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let (u, v) = (x as f32 / SIDE as f32 * 2.0 - 1.0, y as f32 / SIDE as f32 * 2.0 - 1.0);
            let round = if n % 3 == 1 { u.hypot(v) } else { (u.abs().powi(5) + v.abs().powi(5)).powf(0.2) };
            let inside = ((0.94 - round) * SIDE as f32 / 2.0).clamp(0.0, 1.0);
            let mark = (((u.hypot(v) - 0.42).abs() - 0.09) * -(SIDE as f32) / 2.0).clamp(0.0, 1.0);
            let shade = 1.12 - 0.3 * (v + 1.0) / 2.0;
            let one = |ink: u8| ((ink as f32 * shade).min(255.0) * (1.0 - mark) + 245.0 * mark) as u8;
            data.extend([one(r), one(g), one(b), (inside * 255.0) as u8]);
        }
    }
    Picture::from_rgba(SIDE as u32, SIDE as u32, data)
}

/// Przejście kolorów po przekątnej.
fn wall(size: Size) -> Rc<Wall> {
    let (w, h) = (960usize, 540usize);
    let stops = [(0.0f32, [0x3b, 0x2a, 0x4a]), (0.5, [0x8a, 0x6b, 0x5a]), (1.0, [0xc9, 0xa5, 0x8c])];
    let mut data = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let t = (x * w + y * h) as f32 / (w * w + h * h) as f32;
            let (a, b) = if t < 0.5 { (stops[0], stops[1]) } else { (stops[1], stops[2]) };
            let k = (t - a.0) / 0.5;
            let one = |i: usize| (a.1[i] as f32 + (b.1[i] as f32 - a.1[i] as f32) * k) as u8;
            data.extend([one(2), one(1), one(0), 255]);
        }
    }
    Rc::new(blurred(&Picture::new(w as u32, h as u32, data), size, true))
}

struct Show {
    stage: Stage<Dock>,
    acts: Rc<RefCell<Vec<Act>>>,
    now: f64,
}

impl Set {
    fn look(&self) -> Look {
        let text = match self.style {
            "macos" => include_str!("../../../styles/macos.json"),
            "island" => include_str!("../../../styles/island.json"),
            _ => include_str!("../../../styles/dockyard.json"),
        };
        let mut style: Style = serde_json::from_str(text).expect("styl");
        style.dock.side = self.side;
        if let Some((icon, zoom)) = self.grown {
            (style.dock.icon, style.dock.zoom) = (icon, zoom);
        }
        Look { style, docked: self.style != "dockyard", explorer: if self.gleams { "columns".into() } else { String::new() }, ..Look::default() }
    }

    fn show(self, desk: &Desk) -> Show {
        let acts: Rc<RefCell<Vec<Act>>> = Rc::default();
        let heard = acts.clone();
        let look = self.look();
        let size = Size { w: self.size.0, h: self.size.1 };
        let mut stage = desk.stage(Dock::new(Rc::new(move |act| heard.borrow_mut().push(act))), size, self.scale);
        stage.cx.wall = Some(wall(size));
        let mut show = Show { stage, acts, now: 1000.0 };
        show.with(|dock, cx| {
            dock.look(Rc::new(look), self.light, cx);
            dock.bin(Bin { shown: self.bin.is_some(), full: self.bin == Some(true) }, cx);
            dock.items(self.pins, cx);
            dock.groups(self.open, cx);
            dock.mode(Mode::Open, true, cx);
        });
        show.run(600.0);
        show
    }
}

impl Show {
    fn with(&mut self, what: impl FnOnce(&mut Dock, &mut canvas::stage::Cx)) {
        self.stage.cx.motion.now = self.now;
        what(&mut self.stage.view, &mut self.stage.cx);
        self.stage.cx.redraw();
    }
    fn run(&mut self, ms: f64) {
        let end = self.now + ms;
        while self.now < end {
            self.now = (self.now + 1000.0 / 60.0).min(end);
            if self.stage.due().is_some_and(|due| due <= self.now) {
                self.stage.frame(self.now);
            }
        }
    }
    fn go(&mut self, x: f32, y: f32) {
        self.stage.pointer(Pointer::Move(pt(x, y)), self.now);
    }
    fn middle(&self, name: &str) -> Point {
        self.stage.roles().find(|(_, _, found, ..)| *found == name).unwrap_or_else(|| panic!("nie ma {name}")).4.center()
    }
    fn over(&mut self, name: &str) {
        let p = self.middle(name);
        self.go(p.x, p.y);
        self.run(700.0);
    }
    fn drag(&mut self, name: &str, to: Point) {
        let p = self.middle(name);
        self.go(p.x, p.y);
        self.stage.pointer(Pointer::Down(Button::Left, p), self.now);
        for i in 1..=30 {
            let k = i as f32 / 30.0;
            self.go(p.x + (to.x - p.x) * k, p.y + (to.y - p.y) * k);
            self.run(16.0);
        }
        self.run(400.0);
    }
    fn files(&mut self, x: f32, y: f32) {
        self.with(|dock, cx| {
            dock.files(&Drop::Over { at: pt(x, y), files: Rc::new(vec!["C:\\a.txt".into()]), mods: Default::default() }, cx);
        });
        self.run(400.0);
    }
    /// Daje obrazki wszystkim, o których półka zapytała.
    fn paint(&mut self) {
        let asked: Vec<String> = self.acts.borrow().iter().filter_map(|act| if let Act::Icon(target) = act { Some(target.clone()) } else { None }).collect();
        for (n, target) in asked.iter().enumerate() {
            let own = [(FILES, &include_bytes!("../../../icons/files.png")[..]), ("dockyard:music", include_bytes!("../../../icons/muzyka.png"))];
            let picture = own.iter().find(|(name, _)| name == target).and_then(|(_, bytes)| Picture::decode(bytes, 256)).unwrap_or_else(|| tile(n));
            self.with(|dock, cx| dock.icon(target, Some(picture), cx));
        }
        self.run(50.0);
    }
}

const REFUSAL: &str = "Na tym dysku nie ma Kosza, więc „a.txt” zniknęłoby na stałe. Nic nie zostało usunięte.";
const LONG: &str = "Na tym dysku nie ma Kosza, więc „zdjęcia z wakacji nad morzem.zip” zniknęłoby na stałe. Nic nie zostało usunięte.";

fn main() {
    let desk = Desk::open();
    let save = |name: &str, show: &Show| desk.save(name, &show.stage);

    /* ---- do porównania ze stroną ---- */
    for (light, tone) in [(false, "dark"), (true, "light")] {
        let mut show = Set { light, ..shelf() }.show(&desk);
        show.over("Kalkulator");
        save(&format!("dock-plain-{tone}"), &show);
        save(&format!("dock-states-{tone}"), &Set { light, ..dock() }.show(&desk));
    }
    let mut show = dock().show(&desk);
    show.over("Calc");
    save("dock-zoom-middle-dark", &show);
    let many = |count: usize| (0..count).map(|i| pin(&format!("Program {i}"), &format!("C:\\p{i}.exe"))).collect::<Vec<_>>();
    save("dock-forty-dark", &Set { pins: many(40), open: Vec::new(), size: (1920.0, 200.0), ..dock() }.show(&desk));

    for (name, set) in [("dock", dock as fn() -> Set), ("shelf", shelf)] {
        for (light, tone) in [(false, "dark"), (true, "light")] {
            save(&format!("dock-bin-{name}-{tone}"), &Set { light, ..binned(set(), false) }.show(&desk));
            save(&format!("dock-bin-{name}-full-{tone}"), &Set { light, ..binned(set(), true) }.show(&desk));
        }
        let mut show = binned(set(), true).show(&desk);
        let bin = show.middle(words::pick("Kosz", "Recycle Bin"));
        // Najpierw nad ikonami, więc półka jest już uniesiona.
        show.files(bin.x - 200.0, 160.0);
        show.files(show.middle(words::pick("Kosz", "Recycle Bin")).x, 160.0);
        save(&format!("dock-bin-{name}-files-dark"), &show);
        let mut show = binned(set(), true).show(&desk);
        show.with(|dock, cx| dock.problem(REFUSAL, cx));
        show.run(300.0);
        save(&format!("dock-bin-{name}-refused-dark"), &show);
        let mut show = binned(set(), true).show(&desk);
        show.drag(if name == "dock" { "Terminal" } else { "Kalkulator" }, pt(bin.x + 1.0, 160.0));
        save(&format!("dock-bin-{name}-icon-dark"), &show);
        save(&format!("dock-bin-{name}-empty-dark"), &Set { pins: Vec::new(), open: Vec::new(), ..binned(set(), false) }.show(&desk));
    }

    for (at, name) in [(Side::Left, "left"), (Side::Right, "right")] {
        save(&format!("dock-{name}-states-dark"), &side(at).show(&desk));
        let mut show = side(at).show(&desk);
        show.over("Mail");
        save(&format!("dock-{name}-zoom-dark"), &show);
        let mut show = side(at).show(&desk);
        show.with(|dock, cx| dock.problem(LONG, cx));
        show.run(300.0);
        save(&format!("dock-{name}-problem-dark"), &show);
        let mut show = side(at).show(&desk);
        let p = show.middle("Terminal");
        show.drag("Terminal", pt(p.x + if at == Side::Left { 120.0 } else { -120.0 }, p.y));
        save(&format!("dock-{name}-pulled-dark"), &show);
        let mut show = side(at).show(&desk);
        let (a, b) = (show.middle("Browser"), show.middle("Terminal"));
        show.files(a.x, (a.y + b.y) / 2.0);
        save(&format!("dock-{name}-file-dark"), &show);
        let long = vec![pin("Bardzo długa nazwa programu, która i tak się tu nie zmieści", "C:\\browser.exe"), pin("Calc", "C:\\calc.exe")];
        let mut show = Set { pins: long, open: Vec::new(), grown: Some((64.0, 2.0)), ..side(at) }.show(&desk);
        show.over("Bardzo długa nazwa programu, która i tak się tu nie zmieści");
        save(&format!("dock-{name}-large-dark"), &show);
    }
    save("dock-left-many-dark", &Set { pins: many(22), open: Vec::new(), ..side(Side::Left) }.show(&desk));
    save("dock-left-empty-light", &Set { pins: Vec::new(), open: Vec::new(), light: true, bin: Some(false), ..side(Side::Left) }.show(&desk));

    /* ---- z obrazkami, gęściej i w ruchu ---- */
    for style in ["dockyard", "macos", "island"] {
        for at in [Side::Bottom, Side::Left, Side::Right] {
            if style == "dockyard" && at != Side::Bottom {
                continue;
            }
            let set = || {
                let mut set = Set { style, scale: 2.0, gleams: style == "macos", ..if style == "dockyard" { binned(shelf(), true) } else { side(at) } };
                set.size = if at == Side::Bottom { (1100.0, 200.0) } else { (416.0, 960.0) };
                set.pins.insert(0, pin("Pliki", FILES));
                set
            };
            let name = |what: &str| format!("new-{style}-{}-{what}", format!("{at:?}").to_lowercase());
            let near = if style == "dockyard" { "Kalkulator" } else { "Terminal" };
            let fresh = || {
                let mut show = set().show(&desk);
                show.paint();
                show
            };
            let mut show = fresh();
            show.with(|dock, _| dock.copied(Some(60.0)));
            show.run(50.0);
            save(&name("rest"), &show);
            show.over(near);
            save(&name("zoom"), &show);
            let p = show.middle(near);
            show.go(5.0, 5.0);
            show.run(700.0);
            let (dx, dy) = at.deep(90.0);
            show.drag(near, pt(p.x + dx, p.y + dy));
            save(&name("pulled"), &show);

            // Lądowanie, klatka po klatce.
            let mut show = fresh();
            let mut pins = set().pins;
            pins.insert(3, pin("Nowy", "C:\\new.exe"));
            show.with(|dock, cx| dock.items(pins, cx));
            show.paint();
            for ms in [100.0, 130.0, 80.0, 120.0] {
                show.run(ms);
                save(&name(&format!("land-{}", show.now as u64 % 10000)), &show);
            }

            // Zmiana układu: zjazd i powrót.
            let mut show = fresh();
            let look = Look { shift: 1, ..set().look() };
            show.with(|dock, cx| dock.look(Rc::new(look), false, cx));
            show.run(120.0);
            save(&name("shift-out"), &show);
            show.with(|dock, _| dock.landed(1));
            show.run(300.0);
            save(&name("shift-in"), &show);
            let mut show = fresh();
            show.with(|dock, cx| dock.mode(Mode::Handle, false, cx));
            show.run(400.0);
            save(&name("handle"), &show);
        }
    }
}
