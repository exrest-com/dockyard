//! Obrazki okienek muzyki, limitów i Centrum sterowania: `cargo run -p face --example media -- <folder> [music|limits|quick]`.
//! Dane są zmyślone.

mod desk;

use canvas::{geom::Size, gfx::Picture, node::Id, stage::{Key, Mods, Pointer, Stage}, geom::pt};
use desk::Desk;
use face::{
    album::{self, Key as Page},
    keys,
    limits::card as limits,
    music::card::{self as music, Act},
    popup::{Marks, Popup, Seed},
    quick,
    theme,
};
use serde_json::{json, Value};
use std::rc::Rc;

/// Styl, jasny albo ciemny, i okno Pliki, od którego zależy wygląd Centrum.
fn dress(desk: &Desk, style: &str, light: bool) {
    desk.style(style);
    let mut look = (*theme::look()).clone();
    if style == "macos" {
        look.explorer = "columns".into();
    }
    theme::set(look, light);
}

fn run<V: Popup>(stage: &mut Stage<V>, from: f64, to: f64) {
    let mut now = from;
    while now <= to {
        stage.frame(now);
        now += 16.0;
    }
    stage.frame(to);
}

fn open<V: Popup>(desk: &Desk, view: V, size: (f32, f32)) -> Stage<V> {
    let mut stage = desk.stage(view, Size { w: size.0, h: size.1 }, 1.0);
    stage.view.frame().open(None, &mut stage.cx);
    stage.view.opened(&mut stage.cx);
    stage
}

fn cover(name: &str, back: [u8; 3], front: [u8; 3]) {
    let side = 588u32;
    let data = (0..side * side).flat_map(|i| {
        let (x, y) = ((i % side) as f32 + 0.5, (i / side) as f32 + 0.5);
        let far = ((x - 294.0).hypot(y - 294.0) - 196.0 + 0.5).clamp(0.0, 1.0);
        let mix = |k: usize| (front[k] as f32 * (1.0 - far) + back[k] as f32 * far) as u8;
        [mix(2), mix(1), mix(0), 255]
    }).collect();
    album::put(Page::Cover(name.into()), Some(Picture::new(side, side, data)));
}

/* ---- muzyka ---- */

fn track(title: &str, artist: &str, cover: &str) -> Value {
    json!({ "id": "ytm-rs.exe", "title": title, "artist": artist, "album": "Płyta", "source": "aeri", "playing": true, "position": 61000, "duration": 215000, "rate": 1,
        "can": { "play": true, "pause": true, "next": true, "previous": true, "seek": true }, "cover": cover })
}

fn modes(shuffle: Value, repeat: Value, remote: Value, can: bool) -> Option<music::Modes> {
    serde_json::from_value(json!({ "id": "ytm-rs.exe", "can": { "shuffle": can, "repeat": can }, "shuffle": shuffle, "repeat": repeat, "remote": remote })).unwrap()
}

fn player(desk: &Desk, track: Value, size: (f32, f32)) -> Stage<music::Card> {
    let mut stage = open(desk, music::Card::new(Rc::new(|_| {})), size);
    stage.view.set(serde_json::from_value(json!({ "player": true, "track": track })).unwrap(), 0.0);
    stage.view.loudness(serde_json::from_value(json!({ "player": "ytm-rs.exe", "level": 40, "muted": false })).unwrap(), 0.0);
    stage
}

fn draw_music(desk: &Desk) {
    const WINDOW: (f32, f32) = (336.0, 660.0);
    cover("c1", [0x4a, 0x7f, 0x86], [0xe0, 0xb3, 0x6a]);
    cover("white", [255, 255, 255], [0xf1, 0xf1, 0xee]);
    let long = || track("Bardzo długi tytuł przykładowego utworu, który nie mieści się w okienku", "Zespół o wyjątkowo długiej nazwie i jego goście", "c1");
    for (style, edge) in [("dockyard", "bottom"), ("macos", "top")] {
        for (light, scheme) in [(false, "dark"), (true, "light")] {
            dress(desk, style, light);
            let mut stage = player(desk, long(), WINDOW);
            stage.view.modes(modes(json!(true), json!("all"), json!("ready"), true));
            run(&mut stage, 0.0, 900.0);
            desk.save(&format!("music-on-{scheme}-{edge}"), &stage);
            stage.view.modes(modes(json!(false), json!("one"), json!("ready"), true));
            run(&mut stage, 900.0, 1500.0);
            desk.save(&format!("music-one-{scheme}-{edge}"), &stage);
            stage.view.modes(modes(json!(null), json!(null), json!("off"), false));
            run(&mut stage, 1500.0, 1600.0);
            desk.save(&format!("music-off-{scheme}-{edge}"), &stage);
            let act = Act::Press { id: "ytm-rs.exe".into(), press: "pause" };
            stage.view.answered(&act, Err("Odtwarzacz nie odpowiada. Sprawdź, czy nadal działa, i spróbuj jeszcze raz.".into()), 1600.0);
            run(&mut stage, 1600.0, 2100.0);
            desk.save(&format!("music-worst-{scheme}-{edge}"), &stage);
        }
    }
    dress(desk, "dockyard", false);
    let usual = || track("Przykładowy utwór", "Ktoś", "c1");
    let mut stage = player(desk, usual(), WINDOW);
    stage.view.loudness(None, 0.0);
    run(&mut stage, 0.0, 900.0);
    desk.save("music-bare", &stage);
    stage.view.modes(modes(json!(null), json!(null), json!("strange"), false));
    run(&mut stage, 900.0, 1200.0);
    desk.save("music-strange", &stage);
    let mut stage = player(desk, usual(), WINDOW);
    stage.view.loudness(serde_json::from_value(json!({ "player": "ytm-rs.exe", "level": 40, "muted": true })).unwrap(), 0.0);
    stage.view.modes(modes(json!(true), json!("one"), json!("ready"), true));
    run(&mut stage, 0.0, 900.0);
    desk.save("music-muted", &stage);

    dress(desk, "dockyard", true);
    let mut stage = player(desk, track("Przykładowy utwór", "Ktoś", "white"), WINDOW);
    stage.view.modes(modes(json!(true), json!("all"), json!("ready"), true));
    run(&mut stage, 0.0, 900.0);
    stage.pointer(Pointer::Wheel(1.0, pt(150.0, 250.0)), 900.0);
    stage.view.loudness(serde_json::from_value(json!({ "player": "ytm-rs.exe", "level": 48, "muted": false })).unwrap(), 900.0);
    run(&mut stage, 900.0, 1400.0);
    desk.save("music-wheel-white", &stage);

    // Bez utworu: puść muzykę, uruchamiam i kłopot z otwarciem.
    dress(desk, "dockyard", false);
    let mut stage = open(desk, music::Card::new(Rc::new(|_| {})), WINDOW);
    run(&mut stage, 0.0, 900.0);
    desk.save("music-idle", &stage);
    stage.view.set(serde_json::from_value(json!({ "starting": true, "track": null })).unwrap(), 900.0);
    run(&mut stage, 900.0, 1300.0);
    desk.save("music-starting", &stage);
    stage.view.set(serde_json::from_value(json!({ "track": null })).unwrap(), 1300.0);
    stage.view.answered(&Act::Play, Err("Nie udało się otworzyć Aeri.".into()), 1300.0);
    run(&mut stage, 1300.0, 1700.0);
    stage.key(Key::Down(keys::TAB, Mods::default()), 1700.0);
    stage.key(Key::Down(keys::TAB, Mods::default()), 1700.0);
    run(&mut stage, 1700.0, 1800.0);
    desk.save("music-fault", &stage);

    // Wyspa: okładka leci z pigułki.
    for (light, scheme) in [(false, "dark"), (true, "light")] {
        dress(desk, "island", light);
        let mut stage = player(desk, usual(), (446.0, 440.0));
        stage.view.modes(modes(json!(true), json!("all"), json!("ready"), true));
        let seed = Seed { width: 500.0, height: 40.0, top: 0.0, aside: 0.0, rest: 300.0, marks: Marks { cover: Some([-160.0, 14.0, 32.0, 32.0]), clock: None } };
        stage.view.frame().open(Some(seed), &mut stage.cx);
        for at in [0.0, 60.0, 140.0, 260.0, 1000.0] {
            run(&mut stage, (at - 60.0f64).max(0.0), at);
            desk.save(&format!("music-island-{scheme}-{at}"), &stage);
        }
    }
}

/* ---- limity ---- */

/// Środa, 23 grudnia 2026, kwadrans po dziewiątej w Polsce.
const NOW: u64 = 1798013700;

fn at(day: u64, hour: u64, minute: u64) -> u64 {
    NOW + (day - 23) * 86400 + hour * 3600 + minute * 60 - 9 * 3600 - 15 * 60
}

fn usage(session: Value, week: u64, more: Value) -> Value {
    let mut all = json!({ "plan": "Max", "session": { "used": session, "resets": at(23, 11, 20) }, "week": { "used": week, "resets": at(26, 4, 0) }, "models": [], "hours": 5, "days": 7, "warning": 75, "critical": 90 });
    all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    all
}

fn account(id: &str, more: Value) -> Value {
    let mut all = json!({ "id": id, "kind": id.split('-').next(), "on": true, "chosen": false, "who": null, "usage": null, "trouble": null, "seen": null, "busy": false });
    all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    all
}

/// Jedno konto Claude i dwa programy, których nie ma.
fn alone(more: Value) -> Value {
    let mut claude = json!({ "who": "ania@example.com" });
    claude.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    json!([account("claude", claude), account("codex", json!({ "trouble": "missing" })), account("gemini", json!({ "trouble": "missing" }))])
}

fn programs(id: &str, more: Value) -> Vec<face::install::Program> {
    let all: Vec<Value> = ["claude", "codex", "gemini", "openbot", "aeri"].iter().map(|one| {
        let mut all = json!({ "id": one, "there": true, "can": true });
        if *one == id {
            all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        }
        all
    }).collect();
    serde_json::from_value(json!(all)).unwrap()
}

fn draw_limits(desk: &Desk) {
    let show = |name: &str, sources: Value, programs: Vec<face::install::Program>, more: &dyn Fn(&mut Stage<limits::Card>)| {
        let mut stage = open(desk, limits::Card::new(Rc::new(|_| {})), (356.0, 580.0));
        stage.view.programs(programs, 0.0);
        stage.view.set(serde_json::from_value(json!({ "sources": sources, "now": NOW, "offset": 60 })).unwrap(), 0.0);
        run(&mut stage, 0.0, 600.0);
        more(&mut stage);
        desk.save(&format!("limits-{name}"), &stage);
    };
    let still = |_: &mut Stage<limits::Card>| {};
    let there = || programs("", json!({}));
    let gone = || programs("claude", json!({ "there": false, "can": false }));
    let several = |unclear: bool| {
        let second = if unclear { json!({ "who": "praca@example.com", "trouble": "unclear" }) } else { json!({ "who": "praca@example.com", "usage": usage(json!(12), 9, json!({ "plan": "Team" })), "seen": NOW - 900 }) };
        json!([account("claude", json!({ "who": "ania@example.com", "usage": usage(json!(41), 78, json!({})), "seen": NOW - 20 })), account("claude-1", second),
            account("codex", json!({ "who": "ania@example.com", "seen": NOW, "usage": usage(json!(2), 6, json!({ "plan": "Free", "session": null, "days": 30, "models": [{ "name": "Mini", "used": 3, "resets": at(26, 4, 0) }] })) })), account("gemini", json!({ "trouble": "signedOut" }))])
    };
    for (name, style, light) in [("dark", "dockyard", false), ("light", "dockyard", true), ("mac-dark", "macos", false), ("mac-light", "macos", true)] {
        dress(desk, style, light);
        let models = json!({ "models": [{ "name": "Fable", "used": 96, "resets": at(26, 4, 0) }] });
        show(name, alone(json!({ "usage": usage(json!(41), 78, models), "seen": NOW - 20 })), there(), &still);
    }
    for (name, style, light) in [("dark", "dockyard", false), ("mac-light", "macos", true)] {
        dress(desk, style, light);
        show(&format!("many-{name}"), several(false), there(), &still);
        show(&format!("many-{name}-end"), several(false), there(), &|stage| {
            stage.pointer(Pointer::Wheel(-9.0, pt(150.0, 300.0)), 600.0);
            run(stage, 600.0, 1000.0);
        });
    }
    for trouble in ["signedOut", "noLimits", "offline", "silent", "unclear"] {
        dress(desk, if ["signedOut", "unclear"].contains(&trouble) { "macos" } else { "dockyard" }, trouble == "noLimits");
        show(trouble, alone(json!({ "trouble": trouble })), there(), &still);
    }
    dress(desk, "dockyard", false);
    show("part", alone(json!({ "usage": usage(json!(1), 9, json!({ "session": null, "plan": null })), "seen": at(23, 9, 2) })), there(), &still);
    show("missing", alone(json!({ "trouble": "missing", "who": null })), gone(), &still);
    show("first", alone(json!({ "busy": true })), there(), &still);
    show("old", alone(json!({ "usage": usage(json!(41), 9, json!({})), "seen": NOW - 900, "trouble": "offline" })), there(), &still);
    let models: Vec<Value> = (0..6).map(|i| json!({ "name": format!("Bardzo długa nazwa modelu numer {i} i jeszcze trochę"), "used": i * 20, "resets": at(26, 4, 0) })).collect();
    show("many", alone(json!({ "usage": usage(json!(41), 9, json!({ "models": models })), "seen": NOW })), there(), &still);
    let going = json!({ "there": true, "newer": "9.0", "busy": true, "stage": "downloading", "share": 0.2, "done": 59, "all": 231 });
    show("install-update", several(true), programs("claude", going), &still);
    show("install-asks", json!([account("codex", json!({ "trouble": "missing" }))]), programs("codex", json!({ "there": false, "can": false, "busy": true, "stage": "installing" })), &still);
    for (name, style, light) in [("dark", "dockyard", false), ("light", "macos", true)] {
        dress(desk, style, light);
        for (stage, more) in [("waiting", json!({ "stage": "waiting" })), ("downloading", json!({ "stage": "downloading", "share": 0.25, "done": 12, "all": 48 })), ("checking", json!({ "stage": "checking" })), ("installing", json!({ "stage": "installing" })), ("finishing", json!({ "stage": "finishing" })),
            ("failed", json!({ "busy": false, "trouble": "Nie udało się pobrać programu. Sprawdź internet i spróbuj jeszcze raz." })), ("done", json!({ "busy": false, "there": true, "can": true, "left": 60000, "ended": { "what": "installed", "version": "2.1.356" } }))] {
            let mut all = json!({ "there": false, "can": false, "busy": true });
            all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            show(&format!("install-{stage}-{name}"), alone(json!({ "trouble": "missing", "who": null })), programs("claude", all.clone()), &still);
            if stage == "done" {
                show(&format!("install-numbers-{name}"), alone(json!({ "usage": usage(json!(41), 9, json!({})), "seen": NOW })), programs("claude", all), &still);
            }
        }
    }
}

/* ---- centrum sterowania ---- */

fn sound() -> Value {
    json!({ "output": { "level": 62, "muted": false }, "input": { "level": 80, "muted": false },
        "outputs": [{ "id": "a", "name": "Głośniki", "adapter": "Realtek", "current": true }, { "id": "b", "name": "Słuchawki bezprzewodowe", "adapter": "USB Audio", "current": false }],
        "inputs": [{ "id": "m", "name": "Mikrofon", "adapter": "USB Audio", "current": true }],
        "apps": [{ "id": "x", "name": "Discord", "target": "x", "level": 70, "muted": false }, { "id": "y", "name": "Przeglądarka", "target": "x", "level": 100, "muted": false }, { "id": "z", "name": "Dźwięki systemowe", "target": "x", "level": 40, "muted": true }] })
}

fn near(name: &str, signal: u8, connected: bool, known: bool) -> Value {
    json!({ "name": name, "signal": signal, "secured": true, "connected": connected, "known": known })
}

/// Ten sam obiekt z podmienionymi polami.
fn with(mut base: Value, more: Value) -> Value {
    more.as_object().unwrap().iter().for_each(|(key, value)| base[key] = value.clone());
    base
}

fn draw_quick(desk: &Desk) {
    // Zastępcza ikona programu.
    let side = 32u32;
    let data = (0..side * side).flat_map(|i| {
        let (x, y) = ((i % side) as f32 + 0.5 - 16.0, (i / side) as f32 + 0.5 - 16.0);
        let far = (x.abs() - 8.0).max(0.0).hypot((y.abs() - 8.0).max(0.0)) - 8.0;
        let a = (0.5 - far).clamp(0.0, 1.0);
        [(242.0 * a) as u8, (101.0 * a) as u8, (88.0 * a) as u8, (255.0 * a) as u8]
    }).collect();
    album::put(Page::Icon("x".into()), Some(Picture::new(side, side, data)));

    let home = || json!({ "kind": "wifi", "name": "Dom", "access": "internet", "vpn": null, "wifi": { "on": true, "blocked": false, "networks": [near("Dom", 90, true, true), near("Biuro", 60, false, true), near("Sąsiad", 25, false, false)] } });
    let wired = json!({ "kind": "wired", "name": "Sieć 2", "access": "internet", "vpn": null, "wifi": { "on": false, "blocked": false, "networks": [] } });
    let screen = |id: &str, name: &str, level: u8| json!({ "id": id, "name": name, "level": level });
    let full = json!({ "sound": sound(), "network": home(), "bluetooth": { "on": true, "devices": [{ "name": "Słuchawki", "connected": true }, { "name": "Myszka", "connected": false }] }, "screens": [screen("1", "Monitor główny", 70)], "battery": null });
    let volume = |level: u8, muted: bool| json!({ "level": level, "muted": muted });
    for (look, style) in [("tiles", "dockyard"), ("mac", "macos")] {
        let show = |name: &str, state: &Value, light: bool, height: f32, press: Option<&str>| {
            dress(desk, style, light);
            let mut stage = open(desk, quick::Quick::new(Rc::new(|_| {})), (376.0, height));
            stage.view.set(serde_json::from_value(state.clone()).unwrap(), 0.0);
            run(&mut stage, 0.0, 600.0);
            if let Some(id) = press {
                let id = id.strip_suffix(".open").map_or(Id::from(id), |tile| Id::from(tile).of("open"));
                assert!(stage.press(id, 600.0), "{name}");
                run(&mut stage, 616.0, 1200.0);
            }
            desk.save(&format!("quick-{look}{name}"), &stage);
        };
        show("", &full, false, 780.0, None);
        show("-muted", &with(full.clone(), json!({ "sound": with(sound(), json!({ "output": volume(62, true), "input": volume(80, true) })) })), false, 780.0, None);
        for (page, id) in [("-wifi", "wifi.open"), ("-bluetooth", "bluetooth.open"), ("-talk", "talk.open"), ("-mixer", "mixer"), ("-sound", if look == "mac" { "round" } else { "to" })] {
            show(page, &full, false, 780.0, Some(id));
        }
        show("-wired", &with(full.clone(), json!({ "network": wired, "screens": [screen("1", "Monitor główny", 70), screen("2", "Drugi monitor", 35)], "sound": with(sound(), json!({ "output": volume(0, false) })) })), false, 780.0, None);
        show("-bare", &json!({ "sound": with(sound(), json!({ "input": null, "inputs": [], "apps": [] })), "network": with(wired.clone(), json!({ "wifi": null })), "bluetooth": null, "screens": [], "battery": { "level": 64, "charging": false, "minutes": 150 } }), false, 780.0, None);
        let vpn = with(full.clone(), json!({ "network": with(home(), json!({ "access": "none", "vpn": "Praca" })), "sound": with(sound(), json!({ "output": volume(100, false) })), "battery": { "level": 80, "charging": true, "minutes": null } }));
        show("-light", &vpn, true, 780.0, None);
        show("-light-wifi", &vpn, true, 780.0, Some("wifi.open"));
        show("-empty", &json!({}), false, 780.0, None);
        let mut many = full.clone();
        many["network"]["wifi"]["networks"] = (0..24).map(|i| near(&format!("Sieć {i}"), 50, false, true)).collect();
        show("-low", &many, false, 420.0, Some("wifi.open"));
    }

    // Wyspa.
    let near_pill = with(full.clone(), json!({ "network": with(wired, json!({ "name": "Sieć" })) }));
    for (light, scheme) in [(false, "dark"), (true, "light")] {
        dress(desk, "island", light);
        let mut stage = open(desk, quick::Quick::new(Rc::new(|_| {})), (416.0, 660.0));
        stage.view.set(serde_json::from_value(near_pill.clone()).unwrap(), 0.0);
        run(&mut stage, 0.0, 600.0);
        desk.save(&format!("quick-island-{scheme}"), &stage);
    }

    // Po angielsku, w połowie drogi na stronę, z błędem, obwódką klawiatury i zmianą w toku.
    words::set(words::Language::En);
    for (look, style) in [("tiles", "dockyard"), ("mac", "macos")] {
        dress(desk, style, false);
        let mut stage = open(desk, quick::Quick::new(Rc::new(|_| {})), (376.0, 780.0));
        stage.view.set(serde_json::from_value(full.clone()).unwrap(), 0.0);
        run(&mut stage, 0.0, 600.0);
        stage.press(Id::from("bluetooth").of("knob"), 600.0);
        stage.view.answered(&quick::Act::Change(quick::Change::Join { name: String::new() }), Err("Windows could not connect to this network. Check the password in the Windows settings and try again.".into()), 600.0);
        stage.key(Key::Down(keys::TAB, Mods::default()), 600.0);
        stage.pointer(Pointer::Move(stage.cx.place("windows").unwrap().center()), 600.0);
        run(&mut stage, 600.0, 1450.0);
        desk.save(&format!("quick-{look}-en"), &stage);
        stage.press(Id::from("wifi").of("open"), 1450.0);
        run(&mut stage, 1450.0, 1530.0);
        desk.save(&format!("quick-{look}-en-way"), &stage);
        stage.view.network(serde_json::from_value(json!({ "kind": "none", "wifi": { "on": true, "blocked": true, "networks": [] } })).unwrap());
        run(&mut stage, 1530.0, 2100.0);
        desk.save(&format!("quick-{look}-en-blocked"), &stage);
    }
    words::set(words::Language::Pl);
}

fn main() {
    let desk = Desk::open();
    let only = std::env::args().nth(2);
    let wants = |name: &str| only.as_deref().is_none_or(|only| only == name);
    if wants("music") {
        draw_music(&desk);
    }
    if wants("limits") {
        draw_limits(&desk);
    }
    if wants("quick") {
        draw_quick(&desk);
    }
}
