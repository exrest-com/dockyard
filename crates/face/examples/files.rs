//! Obrazki okna „Pliki” na zmyślonym dysku:
//! `cargo run -p face --example files -- .preview/files`. Dalsze słowa wybierają obrazki po początku nazwy.

mod desk;
#[path = "desk/disk.rs"]
mod disk;
use face::files;

use canvas::{
    color::{rgb, white},
    geom::Size,
    gfx::{Gfx, Picture},
    node::{icon, row, stack, text, Node, Pack},
    stage::{Button, Cx, Stage, View},
};
use desk::Desk;
use disk::{at, Disk, Page, CTRL, NONE};
use face::{keys, look::Look, theme};
use files::{Image, InColumns, InTiles, Options, Start};
use std::{collections::HashMap, rc::Rc};

/// Krajobraz: niebo w dwóch kolorach, słońce i dwa pasma wzgórz.
fn scene(which: usize) -> Picture {
    const ALL: [([u32; 4], u32, f32, f32); 6] = [
        ([0x7fb6e8, 0xfbd9b0, 0x5a7da3, 0x2f4a63], 0xfff3d6, 210.0, 74.0), ([0xf7a66b, 0xfbe0b8, 0xa35d5a, 0x4b2f45], 0xfff0c9, 110.0, 96.0), ([0xa9d8d0, 0xe9f3e4, 0x5f9b86, 0x2e5d52], 0xffffff, 250.0, 60.0),
        ([0x3c4a86, 0xd995a8, 0x57407a, 0x251f45], 0xffe9d2, 160.0, 88.0), ([0x8fd0f2, 0xdff3fb, 0x3f9ac0, 0xe8d3a4], 0xffffff, 80.0, 56.0), ([0xc7b3e8, 0xf8dbe6, 0x8a74b8, 0x4c4377], 0xffffff, 230.0, 90.0),
    ];
    const HILLS: [(f32, f32); 8] = [(0.0, 140.0), (60.0, 92.0), (104.0, 126.0), (156.0, 66.0), (226.0, 140.0), (262.0, 112.0), (320.0, 156.0), (321.0, 156.0)];
    let ([above, below, far, near], sun, sx, sy) = ALL[which % 6];
    let part = |color: u32, at: u32| ((color >> at) & 255) as f32;
    let (w, h) = (640u32, 440u32);
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (x, y) = (x as f32 / 2.0, y as f32 / 2.0);
            let hill = HILLS.windows(2).find(|two| x <= two[1].0).map_or(156.0, |two| two[0].1 + (two[1].1 - two[0].1) * (x - two[0].0) / (two[1].0 - two[0].0));
            let front = 166.0 - 9.0 * (x / 320.0 * std::f32::consts::TAU).sin();
            let solid = if y > front { Some(near) } else if y > hill { Some(far) } else { ((x - sx).hypot(y - sy) < 20.0).then_some(sun) };
            for at in [0, 8, 16] {
                data.push(solid.map_or_else(|| part(above, at) + (part(below, at) - part(above, at)) * y / 220.0, |color| part(color, at)) as u8);
            }
            data.push(255);
        }
    }
    Picture::new(w, h, data)
}

/// Kartka z końcówką nazwy, jak ikona programu.
struct Sheet(String);
impl View for Sheet {
    type Msg = ();
    fn update(&mut self, _: (), _: &mut Cx) {}
    fn view(&mut self, _: &mut Cx) -> Node<()> {
        const PAGE: &str = r##"<svg viewBox="0 0 48 60" fill="none"><path d="M5 7a5 5 0 0 1 5-5h20l13 13v38a5 5 0 0 1-5 5H10a5 5 0 0 1-5-5z" fill="#f4f5f7"/><path d="M30 2l13 13H34a4 4 0 0 1-4-4z" fill="#cfd4dc"/><path d="M12 22h20M12 28h24M12 34h17" stroke="#b9c0ca" stroke-width="2.200" stroke-linecap="round"/></svg>"##;
        let color = match self.0.as_str() {
            "pdf" => 0x5b6ee1,
            "xlsx" => 0x2f9e6e,
            "zip" => 0x8a7fb5,
            "docx" => 0x3f86d6,
            _ => 0x77808f,
        };
        let name: String = self.0.chars().take(3).collect::<String>().to_uppercase();
        stack([icon(PAGE, 96.0).ink(white(1.0)).size(96.0, 120.0).at(0.0, 0.0), row([text(name).font(17.2, 700).ink(white(1.0))]).pack(Pack::Center).at(0.0, 80.0).size(66.0, 26.0).round(8.0).fill(rgb(color))]).size(96.0, 120.0)
    }
}

fn paint(gfx: Rc<Gfx>) -> Box<dyn Fn(Image, &str, usize) -> Picture> {
    let scenes: Vec<Picture> = (0..6).map(scene).collect();
    let sheets = std::cell::RefCell::new(HashMap::<String, Picture>::new());
    Box::new(move |kind, end, pic| match kind {
        Image::Thumb => scenes[pic].clone(),
        Image::Icon => sheets.borrow_mut().entry(end.to_owned()).or_insert_with(|| {
            let mut stage = Stage::new(Sheet(if end.is_empty() { "plik".into() } else { end.to_owned() }), Cx::new(gfx.clone(), Size { w: 96.0, h: 120.0 }, 1.0));
            stage.frame(0.0);
            stage.shot()
        }).clone(),
    })
}

struct Book {
    desk: Desk,
}

#[derive(Clone, Copy)]
struct Shape {
    mac: bool,
    light: bool,
    w: f32,
    h: f32,
    drives: bool,
}
const TILES: Shape = Shape { mac: false, light: false, w: 1200.0, h: 726.0, drives: false };
const MAC: Shape = Shape { mac: true, ..TILES };

impl Book {
    fn wear(mac: bool, light: bool) {
        let text = if mac { include_str!("../../../styles/macos.json") } else { include_str!("../../../styles/dockyard.json") };
        theme::set(Look { style: serde_json::from_str(text).expect("styl"), docked: mac, explorer: if mac { "columns" } else { "tiles" }.into(), ..Look::default() }, light);
    }
    fn open(&self, shape: Shape, place: &str, select: Option<&str>, options: Options) -> Page {
        Self::wear(shape.mac, shape.light);
        let start = Start { place: Some(place.into()), select: select.map(|name| disk::join(place, name)), options, ..Start::default() };
        Page::new(Disk::new(start, shape.drives, paint(self.desk.gfx.clone())), |window| self.desk.stage(window, Size { w: shape.w, h: shape.h }, 1.0))
    }
    fn shot(&self, page: &mut Page, name: &str) {
        page.nap(800.0);
        self.desk.save(name, &page.stage);
    }
}

fn main() {
    let book = Book { desk: Desk::open() };
    let usual = Options::default;
    let mut t = book.open(TILES, &at("Pobrane"), Some("poranek.jpg"), usual());
    book.shot(&mut t, "f-tiles");
    t.go("computer:");
    book.shot(&mut t, "f-computer");
    t.go(&at("Zastrzeżone"));
    book.shot(&mut t, "f-closed");
    t.go(&at("Pobrane"));
    t.key(0x46, CTRL);
    t.write("gór");
    t.nap(450.0);
    book.shot(&mut t, "f-search");

    let mut c = book.open(TILES, &at("Pobrane"), None, usual());
    c.key(0x41, CTRL);
    book.shot(&mut c, "fc-many");
    c.key(keys::ESCAPE, NONE);
    let spot = |page: &Page, name: &str| page.item(name).center();
    let p = spot(&c, "umowa najmu.pdf");
    c.click(p);
    c.key(keys::DELETE, NONE);
    book.shot(&mut c, "fc-toast");
    c.go("bin:");
    let p = spot(&c, "umowa najmu.pdf");
    c.press(p, Button::Right, NONE, 1);
    book.shot(&mut c, "fc-bin");
    c.key(keys::ESCAPE, NONE);
    c.key(keys::DELETE, NONE);
    book.shot(&mut c, "fb-ask-tiles");
    c.key(keys::ESCAPE, NONE);
    c.go(&at("Pobrane"));
    let p = spot(&c, "poranek.jpg");
    c.click(p);
    c.key(keys::F2, NONE);
    book.shot(&mut c, "fc-name");
    c.key(keys::ESCAPE, NONE);
    c.press(p, Button::Right, NONE, 1);
    book.shot(&mut c, "fc-menu");
    c.key(keys::ESCAPE, NONE);
    c.press(canvas::geom::Point { x: 900.0, y: 700.0 }, Button::Right, NONE, 1);
    for _ in 0..3 {
        c.key(keys::DOWN, NONE);
    }
    c.key(keys::RIGHT, NONE);
    book.shot(&mut c, "fc-submenu");
    c.key(keys::ESCAPE, NONE);
    c.pull(p);
    let to = spot(&c, "Faktury");
    c.over(to, NONE);
    c.nap(300.0);
    book.desk.save("fm-over", &c.stage);
    c.release();

    let mut l = book.open(TILES, &at("Dokumenty"), Some("skrypt.js"), Options { tiles: InTiles::List, ..usual() });
    book.shot(&mut l, "fc-list");
    l.key(keys::SPACE, NONE);
    book.shot(&mut l, "fc-code");
    let holiday = at(r"Obrazy\Wakacje 2026");
    let mut v = book.open(TILES, &holiday, Some("zatoka.jpg"), usual());
    v.key(keys::SPACE, NONE);
    book.shot(&mut v, "fc-picture");
    v.key(keys::ESCAPE, NONE);
    let p = spot(&v, "bilety.pdf");
    v.click(p);
    v.key(keys::SPACE, NONE);
    book.shot(&mut v, "fc-plain");

    let mut m = book.open(MAC, &at("Obrazy"), None, usual());
    let p = spot(&m, "Wakacje 2026");
    m.click(p);
    let p = spot(&m, "zatoka.jpg");
    m.click(p);
    book.shot(&mut m, "fm-columns");
    for (name, columns) in [("fm-icons", InColumns::Icons), ("fm-list", InColumns::List), ("fm-gallery", InColumns::Gallery)] {
        let mut page = book.open(MAC, &holiday, Some("zatoka.jpg"), Options { columns, ..usual() });
        book.shot(&mut page, name);
    }
    m.key(0x46, CTRL);
    m.write("lot");
    book.shot(&mut m, "fm-search");
    for mac in [false, true] {
        let look = if mac { "columns" } else { "tiles" };
        let (folder, file) = if mac { (holiday.clone(), "zatoka.jpg") } else { (at("Pobrane"), "poranek.jpg") };
        let base = if mac { MAC } else { TILES };
        for light in [false, true] {
            let mut small = book.open(Shape { light, w: 760.0, h: 480.0, ..base }, &folder, Some(file), usual());
            book.shot(&mut small, &format!("fm-{look}-small-{}", if light { "light" } else { "dark" }));
        }
        let mut light = book.open(Shape { light: true, ..base }, &folder, Some(file), usual());
        book.shot(&mut light, &format!("fm-{look}-light"));
        let mut side = book.open(Shape { h: 760.0, drives: true, ..base }, &at("Pobrane"), None, usual());
        book.shot(&mut side, &format!("fs-{look}"));
        side.go("computer:");
        if mac {
            let p = side.role(words::pick("Ikony", "Icons")).center();
            side.click(p);
        }
        book.shot(&mut side, &format!("fs-computer-{look}"));
        let mut bin = book.open(base, &at("Pobrane"), None, usual());
        bin.disk.throw(&["poranek.jpg", "umowa najmu.pdf", "nocny szlak.jpg", "stary bilet.pdf", "raport 9.pdf"].map(|name| disk::join(&at("Pobrane"), name)));
        bin.go("bin:");
        let p = spot(&bin, "stary bilet.pdf");
        bin.click(p);
        book.shot(&mut bin, &format!("fb-{look}"));
        bin.key(keys::DELETE, NONE);
        book.shot(&mut bin, &format!("fb-ask-{look}"));
    }
}
