//! Obrazki Centrum Dockyard do README, po angielsku i po polsku, jasne i ciemne, dwa razy dokładniej niż na ekranie:
//! `cargo run -p face --example readme -- <folder>`. Tło jest jednolite, a rogi przezroczyste, bo leżą na stronie GitHuba.
//! W `docs/images` są zapisane jako WebP, kilka razy lżejsze od PNG. Niczego nie pokazuje na ekranie, a dane są zmyślone.

#[allow(dead_code)]
mod desk;

use canvas::{geom::Size, gfx::Picture, wall::{blurred, Wall}};
use desk::Desk;
use face::{
    album,
    center::{parts::Parts, style::{Kept, State, Style}, Window},
    dock::{Group, Pin},
    look::Look,
    music::Track,
    theme,
};
use std::{path::PathBuf, rc::Rc};
use words::Language;

const SIZE: Size = Size { w: 1180.0, h: 540.0 };
const SCALE: f32 = 2.0;
const CORNER: f32 = 14.0;
const TINTS: [(&str, u32); 5] = [("a", 0x4a8fe0), ("b", 0xf2b84b), ("c", 0x5fb3a3), ("d", 0xe8705a), ("e", 0x8a6cf0)];

/// Jednokolorowy obrazek z zaokrąglonymi rogami.
fn tile(hex: u32) -> Picture {
    rounded(Picture::new(128, 128, (0..128 * 128).flat_map(|_| [hex as u8, (hex >> 8) as u8, (hex >> 16) as u8, 255]).collect()), 32.0)
}

fn rounded(picture: Picture, corner: f32) -> Picture {
    let (w, h, mut data) = (picture.w, picture.h, picture.data.to_vec());
    for (at, dot) in data.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((at as u32 % w) as f32 + 0.5, (at as u32 / w) as f32 + 0.5);
        let out = |at: f32, side: f32| (corner - at).max(at - (side - corner)).max(0.0);
        let a = (corner + 0.5 - out(x, w as f32).hypot(out(y, h as f32))).clamp(0.0, 1.0);
        dot.iter_mut().for_each(|one| *one = (*one as f32 * a).round() as u8);
    }
    Picture::new(w, h, data)
}

/// Spokojna tapeta na podgląd pulpitu: morski w piaskowy.
fn wallpaper() -> Picture {
    const STOPS: [(f32, [f32; 3]); 3] = [(0.0, [29.0, 59.0, 70.0]), (0.55, [63.0, 127.0, 122.0]), (1.0, [224.0, 169.0, 90.0])];
    let (w, h) = (960u32, 540u32);
    let data = (0..w * h).flat_map(|at| {
        let far = ((at % w) as f32 / w as f32 + (at / w) as f32 / h as f32) / 2.0;
        let (from, to) = if far < STOPS[1].0 { (STOPS[0], STOPS[1]) } else { (STOPS[1], STOPS[2]) };
        let part = (far - from.0) / (to.0 - from.0);
        let one = |n: usize| (from.1[n] + (to.1[n] - from.1[n]) * part) as u8;
        [one(2), one(1), one(0), 255]
    });
    Picture::new(w, h, data.collect())
}

/// Styl z napisami takimi, jakie daje program (`spoken` w src/style.rs).
fn style(id: &str, english: bool) -> Style {
    let (text, name, about) = match id {
        "dockyard" => (include_str!("../../../styles/dockyard.json"), "Dockyard", "Bar at the bottom, shelf above it"),
        "macos" => (include_str!("../../../styles/macos.json"), "macOS", "Thin bar at the top, dock at the bottom"),
        _ => (include_str!("../../../styles/island.json"), "Island", "A pill at the top that grows into what you click"),
    };
    let mut style: Style = serde_json::from_str(text).expect("styl");
    if english {
        (style.name, style.about) = (name.into(), about.into());
    }
    style
}

fn main() {
    let desk = Desk::open();
    let folder = PathBuf::from(std::env::args().nth(1).expect("folder na obrazki"));
    for (name, color) in TINTS {
        album::put(album::Key::Icon(format!("{name}.exe")), Some(tile(color)));
    }
    for (language, light, name) in [(Language::En, false, "center-dark"), (Language::En, true, "center-light"), (Language::Pl, false, "center-dark-pl"), (Language::Pl, true, "center-light-pl")] {
        words::set(language);
        let english = language == Language::En;
        theme::set(Look { explorer: "tiles".into(), ..style("dockyard", english).look() }, light);
        let mut window = Window::new(Rc::new(|_| ()), || (1_767_032_820_000, 60));
        window.items(TINTS.map(|(name, _)| Pin { name: name.into(), target: format!("{name}.exe"), ..Pin::default() }).into());
        window.groups(TINTS[..3].iter().map(|(name, _)| Group { target: format!("{name}.exe"), name: (*name).into(), ..Group::default() }).collect::<Vec<_>>());
        window.weather(serde_json::from_str(r#"{ "place": { "name": "" }, "show_place": true, "options": { "unit": "celsius", "beside": "text" }, "data": { "current": { "temperature_2m": 3.4, "apparent_temperature": 1, "wind_speed_10m": 9, "relative_humidity_2m": 80, "weather_code": 3, "is_day": 1 }, "daily": {} } }"#).ok());
        window.music(Some(&Track { title: if english { "Night Drive" } else { "Nocny kurs" }.into(), ..Track::default() }));
        window.repo(Some("dockyard".into()));
        window.apart(true);
        window.parts(Parts::read(&serde_json::json!({ "limits": false, "openbot": false })));
        let mut stage = desk.stage(window, SIZE, SCALE);
        stage.cx.wall = Some(Rc::new(blurred(&wallpaper(), SIZE, false)));
        stage.focus(true, 0.0);
        stage.view.wake(&mut stage.cx);
        stage.view.backdrop(Some(wallpaper()));
        let styles = ["dockyard", "macos", "island"].map(|id| Kept { id: id.into(), own: false, style: style(id, english) }).into();
        stage.view.styles(Ok(State { style: style("dockyard", english), base: "dockyard".into(), styles, ..State::default() }), &mut stage.cx);
        for at in 0..40 {
            stage.frame(25.0 * at as f64);
        }
        // Kafelki stylów mają już tapetę u siebie, a szkło całego okna bierze ją dopiero przy malowaniu.
        let plain = if light { 0xf6f6f7 } else { 0x17181b };
        stage.cx.wall = Some(Rc::new(Wall { picture: Picture::new(4, 4, (0..16).flat_map(|_| [plain as u8, (plain >> 8) as u8, (plain >> 16) as u8, 255]).collect()), screen: SIZE }));
        std::fs::write(folder.join(format!("{name}.png")), rounded(stage.shot(), CORNER * SCALE).png()).expect("zapis obrazka");
        println!("{name}");
    }
}
