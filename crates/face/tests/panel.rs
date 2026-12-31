//! Pasek w wielu układach, z szerokościami zmierzonymi na poprzedniej wersji, rysowanej przez przeglądarkę. Obrazki do obejrzenia: `SHOTS=.preview/native cargo test -p face --test panel`.

use canvas::{
    geom::{pt, Rect, Size},
    gfx::{Gfx, Picture},
    stage::{Button, Cx, Pointer, Stage},
};
use face::{
    album::{self, Key},
    look::Look,
    panel::{Act, Panel},
};
use serde_json::{json, Value};
use std::{cell::RefCell, rc::Rc};

#[path = "../examples/desk/wall.rs"]
mod wall;

/// 25 grudnia 2026, 13:34:20 w Warszawie.
fn clock() -> (i64, i64) {
    (1_798_202_060_000, 60)
}

fn style(name: &str) -> Value {
    serde_json::from_str(match name {
        "macos" => include_str!("../../../styles/macos.json"),
        "island" => include_str!("../../../styles/island.json"),
        _ => include_str!("../../../styles/dockyard.json"),
    })
    .unwrap()
}

/// Styl tak, jak oddaje go program: brakujące elementy stoją tam, gdzie w Dockyard.
fn made(name: &str, bar: Value, widths: Value) -> Value {
    let mut one = style(name);
    let merge = |to: &mut Value, from: Value| for (key, value) in from.as_object().into_iter().flatten() { to[key] = value.clone() };
    merge(&mut one["bar"], bar);
    merge(&mut one["widths"], widths);
    let usual = style("dockyard");
    let has = |one: &Value, piece: &Value| ["left", "center", "right"].iter().any(|side| one["bar"][side].as_array().unwrap().contains(piece));
    for side in ["left", "center", "right"] {
        for piece in usual["bar"][side].as_array().unwrap() {
            if piece != "desktop" && piece != "notices" && !has(&one, piece) {
                one["bar"][side].as_array_mut().unwrap().push(piece.clone());
            }
        }
    }
    if !has(&one, &json!("notices")) {
        for side in ["left", "center", "right"] {
            let list = one["bar"][side].as_array_mut().unwrap();
            if let Some(at) = list.iter().position(|piece| piece == "clock") {
                list.insert(at, json!("notices"));
            }
        }
    }
    one
}

fn plate(r: u8, g: u8, b: u8) -> Picture {
    let side = 64u32;
    let data = (0..side * side).flat_map(|i| {
        let (x, y) = ((i % side) as f32 - 31.5, (i / side) as f32 - 31.5);
        let out = (x.abs() - 16.0).max(0.0).hypot((y.abs() - 16.0).max(0.0));
        let cover = (16.5 - out).clamp(0.0, 1.0);
        let white = (14.5 - x.hypot(y)).clamp(0.0, 1.0) * 0.8;
        let one = |c: u8| ((c as f32 * (1.0 - white) + 255.0 * white) * cover) as u8;
        [one(b), one(g), one(r), (255.0 * cover) as u8]
    });
    Picture::new(side, side, data.collect())
}

type Told = Rc<RefCell<Vec<Act>>>;

/// Pasek z danymi na niby. `more` ma te same pola co w podglądach.
fn open(gfx: &Rc<Gfx>, width: f32, height: f32, style: Value, more: &Value, light: bool) -> (Stage<Panel>, Told) {
    let told = Told::default();
    let hear = told.clone();
    let mut panel = Panel::new(Rc::new(move |act| hear.borrow_mut().push(act)), "", clock);
    let mut parts = json!({ "weather": true, "music": true, "meters": true, "notices": true, "assistant": true, "preview": true, "limits": false, "openbot": false });
    for (key, value) in more["parts"].as_object().into_iter().flatten() {
        parts[key] = value.clone();
    }
    let count = more["apps"].as_u64().unwrap_or(6) as usize;
    let active = more["active"].as_i64().unwrap_or(1);
    let groups: Vec<_> = (0..count).map(|i| {
        album::put(Key::Icon(format!("app-{i}")), Some(plate(74, 143, 224)));
        let windows = if i % 3 == 2 { json!([{ "title": "Pierwsze" }, { "title": "Drugie" }]) } else { json!([{ "title": "Okno" }]) };
        let name = ["Notatki", "Visual Studio Code", "Poczta"][i % 3];
        json!({ "target": format!("app-{i}"), "name": name, "windows": windows, "active": i as i64 == active })
    }).collect();
    album::put(Key::Cover("c".into()), Some(plate(95, 179, 163)));
    panel.parts(serde_json::from_value(parts).unwrap());
    panel.groups(serde_json::from_value(json!(groups)).unwrap());
    panel.status(serde_json::from_value(json!({ "volume": 60, "muted": false, "network": "wifi", "battery": more["battery"], "charging": false })).unwrap());
    let sky = |key: &str, usual: Value| if more["sky"][key].is_null() { usual } else { more["sky"][key].clone() };
    panel.weather(Ok(serde_json::from_value(json!({
        "place": { "name": more["town"].as_str().unwrap_or("Przykładowo") }, "show_place": true, "options": { "unit": sky("unit", json!("celsius")), "beside": sky("beside", json!("text")) },
        "data": { "current": { "temperature_2m": if more["cold"] == true { -12.0 } else { 3.4 }, "apparent_temperature": 1.0, "weather_code": 2, "is_day": 1 },
            "daily": { "temperature_2m_min": [-3.0], "temperature_2m_max": [5.4], "precipitation_probability_max": [20.0] } }
    })).unwrap()));
    panel.music.set(serde_json::from_value(json!({ "starting": false, "track": { "id": "t", "title": "Nocny kurs przez całe miasto", "artist": "Zespół", "cover": "c", "playing": true, "position": 60000, "duration": 200000, "rate": 0,
        "can": { "play": true, "pause": true, "next": true, "previous": true } } })).unwrap(), 0.0);
    panel.music.loudness(Some(face::music::Loudness { player: "a".into(), level: 40, muted: false }));
    panel.github(serde_json::from_value(json!({ "on": true, "ready": true, "unread": 3, "arrived": [], "latest": { "id": "a:1", "kind": "merged", "repo": "acme/dockyard", "title": "Logowanie przez Google", "number": 41, "count": 1, "when": "2026-12-25T09:00:00Z", "avatar": "" } })).unwrap());
    let giga = 1u64 << 30;
    panel.meters.set(serde_json::from_value(json!({ "cpu": 16, "memory": { "used": 18 * giga, "total": 32 * giga }, "disks": [{ "letter": "C", "used": 500_000_000_000u64, "total": 1_000_000_000_000u64 }], "cpu_heat": more["heat"], "gpu": { "name": "Karta", "heat": 53 } })).unwrap());
    let notices = if more["notices"].is_null() { json!({ "fresh": 0, "total": 0, "number": false }) } else { more["notices"].clone() };
    panel.bell.set(serde_json::from_value(notices).unwrap());
    if !more["openbot"].is_null() {
        panel.agents(serde_json::from_value(more["openbot"].clone()).unwrap());
    }
    if !more["limits"].is_null() {
        panel.limit(serde_json::from_value(more["limits"].clone()).unwrap());
    }
    let mut cx = Cx::new(gfx.clone(), Size { w: width, h: height }, more["scale"].as_f64().unwrap_or(1.0) as f32);
    cx.wall = Some(wall::wall());
    cx.still = more["moving"] != true;
    if style["bar"]["edge"] == "bottom" {
        cx.at = pt(0.0, 1440.0 - height);
    }
    let look: Look = serde_json::from_value(json!({ "style": style, "docked": more["docked"] == true })).unwrap();
    panel.look(Rc::new(look), light, &mut cx);
    panel.shown(true);
    let mut stage = Stage::new(panel, cx);
    for at in [0.0, 1000.0, 2000.0] {
        stage.frame(at);
    }
    (stage, told)
}

fn save(name: &str, stage: &Stage<Panel>) {
    if let Ok(folder) = std::env::var("SHOTS") {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(folder);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(format!("n-{}.png", name.replace([' ', ','], "-"))), stage.shot().png()).unwrap();
    }
}

/// Nic na siebie nie wchodzi i nic nie wystaje.
fn trouble(isles: &[(String, Rect)], size: Size) -> Vec<String> {
    let mut list = Vec::new();
    for pair in isles.windows(2) {
        if pair[0].1.x + pair[0].1.w > pair[1].1.x + 0.6 {
            list.push(format!("{} wchodzi na {}", pair[0].0, pair[1].0));
        }
    }
    list.extend(isles.iter().filter(|(_, at)| at.x < -0.1 || at.x + at.w > size.w + 0.1).map(|(name, _)| format!("{name} wystaje")));
    list
}

#[test]
fn every_piece_is_as_wide_as_it_was_on_the_page() {
    let gfx = Rc::new(Gfx::new().unwrap());
    let shuffled = json!({ "left": ["clock", "github", "start", "apps"], "center": ["music", "status", "weather"], "right": ["search", "meters", "desktop", "assistant", "title", "tray"] });
    let apart = json!({ "left": ["search", "weather", "start", "clock"], "center": ["apps", "assistant"], "right": ["music", "tray", "github", "meters", "status", "desktop"] });
    let crowd = json!({ "left": ["start", "search", "assistant", "apps", "title", "weather", "music", "github", "meters", "tray", "status", "clock", "desktop"], "center": [], "right": [] });
    let right = json!({ "left": ["start", "search", "apps", "assistant"], "center": [], "right": ["weather", "music", "github", "meters", "status", "clock"] });
    let (wide, narrow) = (json!({ "weather": 360, "music": 480, "github": 480 }), json!({ "weather": 64, "music": 42, "github": 42 }));
    let no = Value::Null;
    let mac = "start:32 title:129 weather:208 music:220 github:260 meters:326 tray:24 search+assistant:66 status+notices+clock:211";
    let isle = "weather:222 music:232 github:300 start+search+assistant+apps:381 meters:314 tray+status+notices+clock+desktop:261";
    let cases: Vec<(&str, f32, f32, Value, Value, bool, &str)> = vec![
        ("dockyard 2560", 2560.0, 48.0, style("dockyard"), json!({}), false, isle),
        ("dockyard light 2560", 2560.0, 48.0, style("dockyard"), json!({}), true, isle),
        ("mac docked", 2560.0, 32.0, made("macos", no.clone(), no.clone()), json!({ "docked": true }), false, mac),
        ("mac docked light", 2560.0, 32.0, made("macos", no.clone(), no.clone()), json!({ "docked": true }), true, mac),
        ("mac loose", 2560.0, 32.0, made("macos", no.clone(), no.clone()), json!({}), false, "start:32 title:129 weather:208 music:220 github:260 apps:192 meters:326 tray:24 search+assistant:66 status+notices+clock:211"),
        ("mac docked 1366", 1366.0, 32.0, made("macos", no.clone(), no.clone()), json!({ "docked": true, "battery": 80 }), false, "start:32 title:129 weather:208 music:220 github:223 meters:155 tray:24 search+assistant:66 status+notices+clock:241"),
        ("mac loose 1366", 1366.0, 32.0, made("macos", no.clone(), no.clone()), json!({ "apps": 9 }), true, "start:32 title:129 weather:208 music:34 github:34 apps:288 meters:202 tray:24 search+assistant:66 status+notices+clock:211"),
        ("shuffled islands", 2560.0, 48.0, made("dockyard", shuffled.clone(), no.clone()), json!({}), false, "notices+clock:164 github:300 start+apps:301 music:232 status:72 weather:222 search:50 meters:314 desktop:12 assistant:50 title:137 tray:36"),
        ("shuffled islands 1366", 1366.0, 48.0, made("dockyard", shuffled.clone(), no.clone()), json!({}), true, "notices+clock:164 github:42 start+apps:301 music:42 status:72 weather:150 search:50 meters:155 desktop:12 assistant:50 title:137 tray:36"),
        ("shuffled strip 1366", 1366.0, 32.0, made("macos", shuffled, no.clone()), json!({}), false, "notices+clock:147 github:34 start+apps:226 music:218 status:62 weather:208 search:32 meters:155 desktop:10 assistant:32 title:129 tray:24"),
        ("separated islands", 1920.0, 48.0, made("dockyard", apart, no.clone()), json!({ "battery": 15 }), false, "search:50 weather:222 start:50 notices+clock:164 apps+assistant:301 music:232 tray:36 github:261 meters:118 status+desktop:111"),
        ("wide islands", 2560.0, 48.0, made("dockyard", no.clone(), wide.clone()), json!({}), false, "weather:360 music:480 github:214 start+search+assistant+apps:381 meters:314 tray+status+notices+clock+desktop:261"),
        ("wide in the right area", 2560.0, 48.0, made("dockyard", right, wide), json!({}), false, "start+search+apps+assistant:392 weather:360 music:480 github:480 meters:314 status+notices+clock+tray:252"),
        ("narrow islands", 2560.0, 48.0, made("dockyard", no.clone(), narrow.clone()), json!({ "cold": true }), true, "weather:64 music:42 github:42 start+search+assistant+apps:381 meters:314 tray+status+notices+clock+desktop:261"),
        ("narrow strip", 1366.0, 32.0, made("macos", no.clone(), narrow), json!({ "cold": true, "docked": true }), false, "start:32 title:129 weather:64 music:34 github:34 meters:326 tray:24 search+assistant:66 status+notices+clock:211"),
        ("low islands on top", 1920.0, 32.0, made("dockyard", json!({ "edge": "top", "height": 32 }), no.clone()), json!({ "battery": 60 }), false, "weather:204 music:232 github:300 start+search+assistant+apps:309 meters:326 tray+status+notices+clock+desktop:276"),
        ("lowest strip", 1920.0, 28.0, made("macos", json!({ "height": 28 }), no.clone()), json!({ "docked": true }), false, "start:32 title:129 weather:204 music:220 github:260 meters:326 tray:24 search+assistant:66 status+notices+clock:207"),
        ("lowest islands", 1920.0, 28.0, made("dockyard", json!({ "edge": "top", "height": 28 }), no.clone()), json!({}), true, "weather:200 music:232 github:300 start+search+assistant+apps:309 meters:318 tray+status+notices+clock+desktop:238"),
        ("high strip", 1920.0, 48.0, made("macos", json!({ "height": 48 }), no.clone()), json!({ "docked": true }), true, "start:40 title:129 weather:222 music:220 github:260 meters:314 tray:26 search+assistant:82 status+notices+clock:220"),
        ("medium strip", 1920.0, 42.0, made("macos", json!({ "height": 42 }), no.clone()), json!({}), false, "start:40 title:129 weather:222 music:220 github:193 apps:240 meters:314 tray:26 search+assistant:82 status+notices+clock:220"),
        ("strip at the bottom", 1920.0, 32.0, made("macos", json!({ "edge": "bottom", "height": 32 }), no.clone()), json!({}), false, "start:32 title:129 weather:208 music:220 github:239 apps:192 meters:326 tray:24 search+assistant:66 status+notices+clock:211"),
        ("everything on the left 1366", 1366.0, 48.0, made("dockyard", crowd.clone(), no.clone()), json!({ "apps": 12 }), false, "start+search+assistant+apps:621 title:137 weather:64 music:42 github:42 meters:118 tray+status+notices+clock+desktop:261"),
        ("everything on the left in a strip 1366", 1366.0, 32.0, made("macos", crowd, no.clone()), json!({ "apps": 12 }), true, "start+search+assistant+apps:486 title:129 weather:208 music:34 github:34 meters:155 tray+status+notices+clock+desktop:252"),
        ("too many programs 1366", 1366.0, 48.0, made("dockyard", no.clone(), no.clone()), json!({ "apps": 40 }), false, "start+search+assistant+apps:1061 tray+status+notices+clock+desktop:261"),
        ("new notifications", 2560.0, 48.0, made("dockyard", no.clone(), no.clone()), json!({ "notices": { "fresh": 3, "total": 7, "number": false } }), false, isle),
        ("counted notifications", 2560.0, 48.0, made("dockyard", no.clone(), no.clone()), json!({ "notices": { "fresh": 12, "total": 40, "number": true } }), true, "weather:222 music:232 github:300 start+search+assistant+apps:381 meters:314 tray+status+notices+clock+desktop:267"),
        ("counted notifications on the lowest strip", 1920.0, 28.0, made("macos", json!({ "height": 28 }), no.clone()), json!({ "docked": true, "notices": { "fresh": 340, "total": 400, "number": true } }), false, "start:32 title:129 weather:204 music:220 github:260 meters:326 tray:24 search+assistant:66 status+notices+clock:217"),
        ("no bell", 2560.0, 48.0, made("dockyard", no.clone(), no.clone()), json!({ "parts": { "notices": false } }), false, "weather:222 music:232 github:300 start+search+assistant+apps:381 meters:314 tray+status+clock+desktop:229"),
        ("almost nothing on", 1366.0, 32.0, made("macos", no.clone(), no.clone()), json!({ "docked": true, "active": -1, "parts": { "weather": false, "music": false, "meters": false, "assistant": false } }), false, "start:32 github:260 tray:24 search:32 status+notices+clock:211"),
    ];
    let mut wrong = Vec::new();
    for (name, width, height, style, more, light, expected) in cases {
        let (stage, _) = open(&gfx, width, height, style, &more, light);
        let isles = stage.view.isles(&stage.cx);
        let seen = isles.iter().map(|(name, at)| format!("{name}:{}", at.w)).collect::<Vec<_>>().join(" ");
        let split = |list: &str| list.split(' ').map(|one| one.split_once(':').map(|(name, width)| (name.to_owned(), width.parse::<f32>().unwrap())).unwrap()).collect::<Vec<_>>();
        let (was, is) = (split(expected), split(&seen));
        let mut bad = trouble(&isles, Size { w: width, h: height });
        // Przeglądarka mierzy litery o ułamek piksela inaczej.
        if was.len() != is.len() || was.iter().zip(&is).any(|(was, is)| was.0 != is.0 || (was.1 - is.1).abs() > 2.0) {
            bad.push(format!("było:  {expected}\n    jest:  {seen}"));
        }
        if !bad.is_empty() {
            wrong.push(format!("{name}\n    {}", bad.join("\n    ")));
        }
        save(name, &stage);
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// Puszcza czas, aż wszystko stanie.
fn settle(stage: &mut Stage<Panel>, now: &mut f64) {
    for _ in 0..90 {
        *now += 16.0;
        stage.frame(*now);
    }
}

fn island(gfx: &Rc<Gfx>, more: Value, light: bool) -> (Stage<Panel>, Told) {
    let usage = |session: f64, week: f64| json!({ "session": { "used": session, "resets": 1_798_209_560u64 }, "week": { "used": week, "resets": 1_798_547_660u64 }, "models": [], "hours": 5, "days": 7, "warning": 75, "critical": 90 });
    let source = |id: &str, usage: Value| json!({ "id": id, "kind": id, "on": true, "who": "ania@example.com", "usage": usage });
    let agent = |name: &str| json!({ "id": format!("id-{name}"), "name": name });
    let mut all = json!({ "docked": true, "apps": 0, "heat": 48, "scale": 2, "moving": true, "sky": { "beside": "nothing" }, "parts": { "limits": true, "openbot": true }, "notices": { "fresh": 2, "total": 5, "number": false },
        "openbot": { "installed": true, "running": true, "server": true, "agents": [agent("Ada"), agent("Listonosz"), agent("Kuba")] },
        "limits": { "sources": [source("claude", usage(41.0, 9.0)), source("codex", usage(12.0, 30.0))], "options": { "detail": "rings" }, "now": 1_798_202_060u64, "offset": 60 } });
    for (key, value) in more.as_object().into_iter().flatten() {
        all[key] = value.clone();
    }
    open(gfx, 1400.0, 490.0, style("island"), &all, light)
}

fn names(stage: &Stage<Panel>) -> String {
    stage.view.isles(&stage.cx).into_iter().map(|(name, _)| name.replace('+', " ")).collect::<Vec<_>>().join(" ")
}

#[test]
fn the_pill_opens_shrinks_and_steps_aside() {
    let gfx = Rc::new(Gfx::new().unwrap());
    for light in [false, true] {
        let scheme = if light { "light" } else { "dark" };
        let (mut stage, told) = island(&gfx, json!({}), light);
        let mut now = 2000.0;
        let shape = |told: &Told| told.borrow().iter().rev().find_map(|act| if let Act::Shape(shape, marks) = act { Some((shape.clone(), marks.clone())) } else { None }).expect("kształt");
        let pill = |stage: &Stage<Panel>| stage.cx.place("pill").unwrap();
        settle(&mut stage, &mut now);
        save(&format!("rest {scheme}"), &stage);
        assert_eq!(names(&stage), "clock music weather openbot limits");
        let rest = pill(&stage);
        let (first, marks) = shape(&told);
        assert!((rest.x + rest.w / 2.0 - 700.0).abs() < 0.6 && rest.y == 10.0 && rest.h == 40.0, "{rest:?}");
        assert!(first.width == rest.w && first.rest == rest.w && !first.flying && marks.cover.is_some() && marks.clock.is_some(), "{first:?} {marks:?}");
        let before: Vec<_> = stage.view.isles(&stage.cx);

        stage.pointer(Pointer::Move(pt(700.0, 30.0)), now);
        settle(&mut stage, &mut now);
        save(&format!("peek {scheme}"), &stage);
        assert_eq!(names(&stage), "start search assistant clock music weather openbot limits github meters tray notices status");
        let open = pill(&stage);
        let isles = stage.view.isles(&stage.cx);
        assert!(trouble(&isles, Size { w: 1400.0, h: 490.0 }).is_empty(), "{isles:?}");
        assert!(isles.iter().all(|(_, at)| at.x >= open.x && at.x + at.w <= open.x + open.w), "{open:?} {isles:?}");
        for (name, was) in &before {
            let is = isles.iter().find(|(other, _)| other == name).unwrap().1;
            assert!((is.x - was.x).abs() < 0.6, "{name} ucieka spod kursora: {was:?} {is:?}");
        }
        stage.pointer(Pointer::Leave, now);
        settle(&mut stage, &mut now);
        assert_eq!(pill(&stage), rest);

        stage.view.covered(true);
        settle(&mut stage, &mut now);
        save(&format!("mini {scheme}"), &stage);
        let mini = pill(&stage);
        assert_eq!((mini.w, mini.h, mini.y, names(&stage).as_str()), (92.0, 30.0, 5.0, ""));
        assert_eq!(shape(&told).0.rest, rest.w);

        stage.view.grown(Some(serde_json::from_value(json!({ "name": "music", "width": 430, "height": 300 })).unwrap()));
        settle(&mut stage, &mut now);
        assert!(pill(&stage).w <= 414.0 && names(&stage).is_empty());

        stage.view.covered(false);
        stage.view.grown(Some(serde_json::from_value(json!({ "name": "start", "width": 660, "height": 470 })).unwrap()));
        settle(&mut stage, &mut now);
        save(&format!("sunk {scheme}"), &stage);
        let sunk = pill(&stage);
        assert_eq!(sunk.y + sunk.h, 472.0);
        assert!(names(&stage).starts_with("clock music weather"), "{}", names(&stage));

        stage.view.grown(None);
        settle(&mut stage, &mut now);
        assert_eq!(pill(&stage), rest);
        stage.view.copied(Some(42.0));
        settle(&mut stage, &mut now);
        save(&format!("copy {scheme}"), &stage);
        assert!(pill(&stage).w > rest.w + 20.0);
    }
}

#[test]
fn clicks_reach_the_program() {
    let gfx = Rc::new(Gfx::new().unwrap());
    let (mut stage, told) = open(&gfx, 2560.0, 48.0, style("dockyard"), &json!({}), false);
    told.borrow_mut().clear();
    let mut now = 3000.0;
    for (id, name) in [("start", "start"), ("search", "search"), ("status", "quick"), ("clock", "calendar"), ("tray", "tray"), ("weather", "weather"), ("music", "music"), ("github", "github")] {
        now += 1000.0;
        assert!(stage.press(id, now), "{id}");
        stage.frame(now);
        let told = told.take();
        assert!(told.iter().any(|act| matches!(act, Act::Popup { name: seen, area, .. } if *seen == name && area.w > 20.0)), "{id}: {told:?}");
    }
    stage.press("assistant", now + 1000.0);
    assert!(told.take().contains(&Act::Assistant));
    let at = stage.cx.place("status").unwrap();
    stage.pointer(Pointer::Wheel(1.0, pt(at.x + 10.0, 24.0)), now + 2000.0);
    assert!(told.take().iter().any(|act| matches!(act, Act::Turn(by) if *by > 0)));
    // Kliknięcie prawym obok wszystkiego otwiera menu paska.
    stage.pointer(Pointer::Down(Button::Right, pt(900.0, 24.0)), now + 3000.0);
    stage.pointer(Pointer::Up(Button::Right, pt(900.0, 24.0)), now + 3010.0);
    assert!(told.take().contains(&Act::Menu));
}
