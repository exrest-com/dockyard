//! Obrazki Centrum Dockyard: `cargo run -p face --example center -- <folder> [nazwa…]`. Niczego nie pokazuje na ekranie. Dane są
//! zmyślone.

mod desk;

use canvas::{
    geom::{pt, Size},
    gfx::Picture,
    node::Id,
    stage::{Button, Pointer, Stage},
};
use desk::Desk;
use face::{
    album,
    center::{
        self, look, news::{News, Past}, pad::{Kept as Room, Pad}, parts::Parts, preview, program::{self, Edition},
        style::{Kept, State, Style},
        Chapter, Msg, Window,
    },
    dock::{Group, Pin},
    look::{Look, Piece},
    music::Track,
    theme,
};
use std::rc::Rc;

const STYLES: [(&str, &str); 3] = [("dockyard", include_str!("../../../styles/dockyard.json")), ("macos", include_str!("../../../styles/macos.json")), ("island", include_str!("../../../styles/island.json"))];

fn style(name: &str) -> Style {
    serde_json::from_str(STYLES.iter().find(|one| one.0 == name).expect("styl").1).expect("styl")
}

/// Ikona w jednym kolorze, jak w podglądach.
fn tile(hex: u32) -> Picture {
    const SIDE: i32 = 128;
    let part = |by: u32| (hex >> by & 255) as f32;
    let mut data = Vec::new();
    for y in 0..SIDE {
        for x in 0..SIDE {
            let (dx, dy) = ((32 - x).max(x - 95).max(0) as f32, (32 - y).max(y - 95).max(0) as f32);
            let a = (32.5 - dx.hypot(dy)).clamp(0.0, 1.0);
            data.extend([(part(0) * a) as u8, (part(8) * a) as u8, (part(16) * a) as u8, (255.0 * a) as u8]);
        }
    }
    Picture::new(SIDE as u32, SIDE as u32, data)
}

fn open(desk: &Desk, name: &str, size: Size, light: bool) -> Stage<Window> {
    let look = Look { docked: name != "dockyard", explorer: if name == "macos" { "columns".into() } else { "tiles".into() }, ..style(name).look() };
    theme::set(look, light);
    let mut window = Window::new(Rc::new(|_| ()), || (1_767_002_400_000, 60));
    window.items(["edge", "code", "term", "Pliki", "edge"].map(|name| Pin { name: name.into(), target: format!("{name}.exe"), ..Pin::default() }).into());
    window.groups([("code.exe", "Kod", true), ("Pliki", "Pliki", false), ("edge.exe", "Edge", false), ("term.exe", "Terminal", false)].map(|(target, name, active)| Group { target: target.into(), name: name.into(), active, ..Group::default() }).into());
    window.weather(serde_json::from_str(r#"{ "place": { "name": "Przykładowo" }, "show_place": true, "options": { "unit": "celsius", "beside": "text" }, "data": { "current": { "temperature_2m": 3.4, "apparent_temperature": 1, "wind_speed_10m": 9, "relative_humidity_2m": 80, "weather_code": 3, "is_day": 1 }, "daily": {} } }"#).ok());
    window.music(Some(&Track { title: "Przykładowy utwór".into(), ..Track::default() }));
    window.repo(Some("dockyard".into()));
    window.apart(true);
    window.parts(Parts::read(&serde_json::json!({ "fileskey": false, "limits": false, "openbot": false })));
    let mut stage = desk.stage(window, size, 1.0);
    stage.focus(true, 0.0);
    stage.view.wake(&mut stage.cx);
    stage.view.backdrop(Some(desk::wallpaper()));
    let styles = STYLES.map(|(id, _)| Kept { id: id.into(), own: false, style: style(id) }).into();
    stage.view.styles(Ok(State { style: style(name), base: name.into(), styles, ..State::default() }), &mut stage.cx);
    settle(&mut stage, 0.0);
    stage
}

fn settle(stage: &mut Stage<Window>, from: f64) {
    for at in 0..40 {
        stage.frame(from + 25.0 * at as f64);
    }
}

fn say(stage: &mut Stage<Window>, message: Msg, now: f64) {
    use canvas::stage::View;
    stage.view.update(message, &mut stage.cx);
    settle(stage, now);
}

fn main() {
    let desk = Desk::open();
    for (name, color) in [("edge", 0x2f9e8f), ("Pliki", 0xe0b04a), ("code", 0x3b82d0), ("term", 0x4a4f5a)] {
        for target in [format!("{name}.exe"), name.to_owned()] {
            album::put(album::Key::Icon(target), Some(tile(color)));
        }
    }
    let sizes = [(1180.0, 800.0), (760.0, 520.0), (1900.0, 1100.0)];
    for (name, light) in [("dockyard", false), ("macos", false), ("island", false), ("dockyard", true), ("macos", true)] {
        for (w, h) in sizes {
            let mut stage = open(&desk, name, Size { w, h }, light);
            let base = format!("{name}-{w}-{}", if light { "light" } else { "dark" });
            desk.save(&format!("{base}-styles"), &stage);
            say(&mut stage, Msg::Look(look::Msg::Face(look::Face::Colours)), 2000.0);
            desk.save(&format!("{base}-colours"), &stage);
            say(&mut stage, Msg::Look(look::Msg::Face(look::Face::Layout)), 4000.0);
            desk.save(&format!("{base}-layout"), &stage);
            stage.pointer(Pointer::Move(pt(w - 200.0, h - 60.0)), 5000.0);
            stage.pointer(Pointer::Wheel(-30.0, pt(w - 200.0, h - 60.0)), 5000.0);
            settle(&mut stage, 5000.0);
            desk.save(&format!("{base}-layout2"), &stage);
            say(&mut stage, Msg::Go(Chapter::Fans), 6500.0);
            desk.save(&format!("{base}-fans"), &stage);
            stage.view.program.edition(Some(Edition { version: "0.1.0".into(), checked: true, ..Edition::default() }));
            say(&mut stage, Msg::Go(Chapter::Program), 8000.0);
            desk.save(&format!("{base}-program"), &stage);
        }
    }

    let mut stage = open(&desk, "dockyard", Size { w: 1180.0, h: 800.0 }, false);
    let news = News { version: "0.2.0".into(), when: "2026-12-25T10:00:00Z".into(), notes: "- Wentylatory z własną krzywą\n- <b>pogrubienie</b> zostaje tekstem\n- Aktualizacje z Centrum".into(), older: vec![] };
    stage.view.program.told(Edition { version: "0.1.0".into(), available: Some(news), checked: true, trouble: Some("Dockyard nie może nic zmienić w swoim folderze. Przenieś go w inne miejsce i spróbuj jeszcze raz.".into()), ..Edition::default() });
    say(&mut stage, Msg::Go(Chapter::Program), 2000.0);
    say(&mut stage, Msg::Program(program::Msg::About), 4000.0);
    let past = |version: Option<&str>, notes: &str| Past { version: version.map(Into::into), notes: notes.into(), when: String::new() };
    stage.view.program.history(vec![past(None, "- Już w programie, a bez wydania"), past(Some("0.1.0"), "Pierwsze wydanie.\n\n- Pasek i półka\n- Długi punkt,\n  który ma drugi wiersz"), past(Some("0.0.9"), "- Próba")]);
    settle(&mut stage, 6000.0);
    desk.save("news", &stage);
    moments(&desk);
}

/// Wciska wskaźnik nad `from` i niesie to do `to`.
fn carry(stage: &mut Stage<Window>, from: Id, to: (f32, f32), now: f64) {
    let at = stage.cx.place(from).expect("jest na ekranie").center();
    stage.pointer(Pointer::Move(at), now);
    settle(stage, now);
    stage.pointer(Pointer::Down(Button::Left, at), now + 1000.0);
    for step in 1..=5 {
        let far = step as f32 / 5.0;
        stage.pointer(Pointer::Move(pt(at.x + to.0 * far, at.y + to.1 * far)), now + 1000.0 + 20.0 * step as f64);
    }
    settle(stage, now + 1200.0);
}

/// To, co widać tylko przez chwilę: element w ręce, pytania, listy i wybór koloru.
fn moments(desk: &Desk) {
    let size = Size { w: 1180.0, h: 800.0 };
    let chip = |piece: Piece| Id::from("element tablicy").of(piece as usize);
    for (name, light) in [("dockyard", false), ("macos", true)] {
        let fresh = || open(desk, name, size, light);
        let mut stage = fresh();
        carry(&mut stage, preview::bit(Piece::Weather), (230.0, if name == "macos" { 40.0 } else { -40.0 }), 2000.0);
        desk.save(&format!("{name}-drag"), &stage);
        let mut stage = fresh();
        carry(&mut stage, preview::bit(Piece::Music), (0.0, 0.0), 2000.0);
        desk.save(&format!("{name}-hover"), &stage);

        let mut stage = fresh();
        let mut state = State { style: style(name), base: "mój".into(), changed: true, ..State::default() };
        state.styles = STYLES.map(|(id, _)| Kept { id: id.into(), own: false, style: style(id) }).into();
        state.styles.push(Kept { id: "mój".into(), own: true, style: Style { name: "Mój pasek".into(), about: String::new(), author: String::new(), ..style("macos") } });
        stage.focus(true, 1500.0); // okno pyta o style
        stage.view.styles(Ok(state), &mut stage.cx);
        say(&mut stage, Msg::Look(look::Msg::Naming(true)), 2000.0);
        say(&mut stage, Msg::Look(look::Msg::Doubt(Some("mój".into()))), 4000.0);
        desk.save(&format!("{name}-asks"), &stage);

        let mut stage = fresh();
        say(&mut stage, Msg::Look(look::Msg::Face(look::Face::Colours)), 2000.0);
        stage.cx.focus("własny kolor");
        stage.press("własny kolor", 4000.0);
        settle(&mut stage, 4000.0);
        desk.save(&format!("{name}-hue"), &stage);

        let mut stage = fresh();
        say(&mut stage, Msg::Look(look::Msg::Face(look::Face::Layout)), 2000.0);
        stage.press(chip(Piece::Music), 4000.0);
        settle(&mut stage, 4000.0);
        desk.save(&format!("{name}-chosen"), &stage);
        carry(&mut stage, chip(Piece::Clock), (-320.0, 10.0), 6000.0);
        desk.save(&format!("{name}-board"), &stage);

        let mut stage = fresh();
        say(&mut stage, Msg::Go(Chapter::Program), 2000.0);
        stage.cx.focus("lista języków");
        stage.press("lista języków", 4000.0);
        settle(&mut stage, 4000.0);
        desk.save(&format!("{name}-language"), &stage);

        if name == "macos" {
            let mut stage = fresh();
            say(&mut stage, Msg::Look(look::Msg::Pick(look::Pick::Side, 1)), 2000.0);
            desk.save("macos-side", &stage);
        }
    }

    // Siatka Launchpada stoi w dziale Nakładki, więc tu jest sama.
    for light in [false, true] {
        theme::set(style("macos").look(), light);
        let mut grid = Grid::default();
        grid.pad.kept(Some(Room { top: 32.0, bottom: 76.0, ..Room::default() }), Size { w: 2560.0, h: 1440.0 });
        grid.desk.talk.style = style("macos");
        let mut stage = desk.stage(grid, Size { w: 800.0, h: 200.0 }, 1.0);
        for at in 0..20 {
            stage.frame(50.0 * at as f64);
        }
        desk.save(if light { "pad-light" } else { "pad-dark" }, &stage);
    }
}

#[derive(Default)]
struct Grid {
    pad: Pad,
    desk: center::desk::Desk,
}
impl canvas::stage::View for Grid {
    type Msg = center::pad::Msg;
    fn view(&mut self, cx: &mut canvas::stage::Cx) -> canvas::node::Node<Self::Msg> {
        let w = cx.size.w;
        self.pad.node(cx, &mut self.desk, w).fill(theme::now().solid).ink(theme::now().text)
    }
    fn update(&mut self, message: Self::Msg, cx: &mut canvas::stage::Cx) {
        self.pad.update(message, cx);
    }
}
