//! Działy Centrum bez wyglądu i programu: `cargo run -p face --example center-rest -- <folder> [nazwy]`. Nazwa to dział, jasność, styl i numer kafelka.

mod desk;

use canvas::geom::Size;
use canvas::stage::Stage;
use face::{album::{self, Key}, center::{assistant::Said as A, parts::Parts, style::State, connections::Said as C, fans::Said as F, widgets::Said as W, Chapter, Said, Window}, look::Look, theme};
use serde_json::{from_value, json};
use std::rc::Rc;

const WINTER: &str = r#"{"place":{"name":"Przykładowo","region":"mazowieckie, Polska","latitude":52,"longitude":21,"auto":false},"show_place":true,"options":{"unit":"celsius","beside":"text","details":true,"hours":true,"days":true},
 "data":{"current":{"temperature_2m":3,"apparent_temperature":1,"weather_code":3,"is_day":1,"wind_speed_10m":10,"relative_humidity_2m":80},"hourly":{"time":[],"weather_code":[],"is_day":[],"temperature_2m":[]},
 "daily":{"time":["2026-12-25"],"weather_code":[3],"temperature_2m_min":[-3],"temperature_2m_max":[5],"precipitation_probability_max":[20]}}}"#;

fn tell(window: &mut Stage<Window>, base: &str) {
    let style = |name: &str| -> serde_json::Value { serde_json::from_str(match name { "macos" => include_str!("../../../styles/macos.json"), "island" => include_str!("../../../styles/island.json"), _ => include_str!("../../../styles/dockyard.json") }).expect("styl") };
    let state: State = serde_json::from_value(serde_json::json!({ "style": style(base), "base": base, "docked": base != "dockyard" })).expect("stan");
    let (view, cx) = (&mut window.view, &mut window.cx);
    view.styles(Ok(state), cx);
    view.parts(Parts::read(&serde_json::json!({ "bar": true, "limits": true, "openbot": true, "winkey": true, "assistant": true })));
    view.weather(serde_json::from_str(WINTER).ok());
    view.gauges([true; 3]);
    view.repo(Some("panel".into()));
}

/// To, co program odpowiada działowi Widgety.
fn widgets(window: &mut Stage<Window>) {
    let account = |id: &str, kind: &str, who: Option<&str>, used: Option<(u32, u32)>| json!({
        "id": id, "kind": kind, "on": true, "chosen": false, "who": who, "trouble": if used.is_none() { Some("missing") } else { None }, "usage": used.map(|(session, week)| json!({ "session": { "used": session }, "week": { "used": week } })),
    });
    let agent = |name: &str| json!({ "id": format!("id-{name}"), "name": name });
    let program = |id: &str| json!({ "id": id, "there": id != "gemini", "can": id != "aeri", "newer": if id == "openbot" { Some("0.97.0") } else { None } });
    let said = [
        W::Place(0, from_value(json!({ "place": "Przykładowo", "region": "mazowieckie, Polska", "show_place": true })).ok()),
        W::Forecast(1, serde_json::from_str(WINTER).map_err(|trouble| trouble.to_string())),
        W::Music(0, from_value(json!({ "places": [{ "id": "aeri", "name": "Aeri" }, { "id": "edge", "name": "Microsoft Edge" }, { "id": "own", "name": "Osobne okno" }], "place": "aeri", "others": false })).ok()),
        W::Programs(0, ["claude", "codex", "gemini", "openbot", "aeri"].map(|id| from_value(program(id)).expect("program")).into()),
        W::Limits(0, from_value(json!({ "sources": [account("claude", "claude", Some("ania@example.com"), Some((22, 52))), account("claude-1", "claude", Some("praca@example.com"), Some((41, 9))), account("codex", "codex", Some("ania@example.com"), Some((5, 80))), account("gemini", "gemini", None, None)] })).ok()),
        W::Server(1, Ok(None)),
        W::Bot(0, from_value(json!({ "installed": true, "running": true, "scripts": true, "agents": (["Ada", "Borys", "Celina", "Darek"].map(agent)) })).ok()),
        W::Folder(0, Some((None, vec![]))),
        W::Notes(0, Some(true)),
        W::Bell(0, Some(false)),
        W::Gauges(0, from_value(json!({ "cpu": true, "memory": true, "disk": true, "cpu_heat": true, "gpu_heat": true })).ok()),
    ];
    for one in said {
        window.view.hear(Said::Widgets(one), &mut window.cx);
    }
}

fn connections(window: &mut Stage<Window>, calendars: serde_json::Value, google: serde_json::Value) {
    let said = [
        C::Calendars(0, from_value(json!({ "calendars": calendars, "most": 8, "google": google })).ok()),
        C::Server(None),
        C::Bot(from_value(json!({ "installed": true })).ok()),
        C::Github(from_value(json!({ "on": true, "ready": true })).ok()),
        C::Limits(from_value(json!({ "sources": [{ "id": "claude", "kind": "claude", "on": true, "who": "ania@example.com" }, { "id": "claude-1", "kind": "claude", "on": true, "who": "praca@example.com" }, { "id": "codex", "kind": "codex", "on": true, "who": "ania@example.com" }] })).ok()),
        C::Music(from_value(json!({ "places": [{ "id": "aeri", "name": "Aeri" }], "place": "aeri" })).ok()),
    ];
    for one in said {
        window.view.hear(Said::Connections(one), &mut window.cx);
    }
}

/// Karta i płyta z odczytem.
fn fans(steered: bool, board: bool) -> serde_json::Value {
    let usual = json!([[30, 20], [50, 30], [60, 46], [70, 68], [80, 92], [88, 100]]);
    let card = |at: u32| json!({ "id": format!("nvidia/0/fan{at}"), "name": format!("Wentylator {}", at + 1), "device": "NVIDIA GeForce RTX 5070", "min": 30, "max": 100, "rest": true, "speed": 41, "rpm": 1200 + at * 60, "hands": if steered { "manual" } else { "auto" },
        "driven": if steered { Some("curve") } else { None }, "wish": if steered { Some(46) } else { None }, "curve": usual, "sensors": ["nvidia/0/core"] });
    let socket = |(at, (name, rpm)): (usize, (&str, u32))| { let pump = name == "Pompka"; json!({ "id": format!("board/nct6687d/fan{at}"), "name": name, "pump": pump, "speed": if rpm > 0 { 35 } else { 40 }, "rpm": rpm, "can": true, "min": if pump { 60 } else if rpm > 0 { 30 } else { 40 }, "max": 100,
        "manual": false, "on": false, "curve": usual, "sensors": ["cpu/package"] }) };
    let heats = [("cpu/package", "Procesor", 55), ("board/nct6687d/heat0", "Procesor według płyty", 55), ("board/nct6687d/heat1", "Płyta główna", 50), ("board/nct6687d/heat2", "Sekcja zasilania", 49), ("board/nct6687d/heat3", "Chipset", 58), ("board/nct6687d/heat4", "Gniazdo procesora", 41), ("board/nct6687d/heat5", "Gniazdo PCIe", 55)];
    let sockets = [("Wentylator procesora", 842), ("Pompka", 0), ("Obudowa 1", 732), ("Obudowa 2", 0), ("Obudowa 3", 0), ("Obudowa 4", 0), ("Obudowa 5", 648), ("Obudowa 6", 0)];
    let machine = if board { json!({ "on": true, "status": "works", "sensors": (heats.map(|(id, name, heat)| json!({ "id": id, "name": name, "heat": heat }))), "fans": (sockets.into_iter().enumerate().map(socket).collect::<Vec<_>>()) }) } else { json!({}) };
    json!({ "on": steered, "status": if steered { "works" } else { "off" }, "installed": steered || board, "sensors": [{ "id": "nvidia/0/core", "name": "Karta graficzna", "heat": 60 }], "fans": [card(0), card(1)], "machine": machine })
}

/// Konta, głos i aplikacje asystenta.
fn assistant(window: &mut Stage<Window>) {
    let said = [
        A::Accounts(1, from_value(json!([
            { "name": "", "email": "ktos@example.com", "organization": "Przykładowa firma", "plan": "max", "logged_in": true, "current": true },
            { "name": "2", "email": "drugie.konto@example.com", "organization": null, "plan": null, "logged_in": true, "current": false },
            { "name": "3", "email": null, "organization": null, "plan": null, "logged_in": false, "current": false },
        ])).map_err(|trouble| trouble.to_string())),
        A::Options(1, from_value(json!({ "model": "sonnet", "ask_first": true, "trust_basic": true, "allow_others": false })).ok()),
        A::Links(1, from_value(json!([{ "app": "code", "name": "Claude Code", "installed": true, "connected": true }, { "app": "desktop", "name": "Aplikacja Claude", "installed": true, "connected": false }])).map_err(|trouble| trouble.to_string())),
        A::Speech(1, from_value(speech("openai", true, json!(null))).map_err(|trouble| trouble.to_string())),
        A::Apps(1, Vec::new()),
    ];
    for one in said {
        window.view.hear(Said::Assistant(one), &mut window.cx);
    }
}

fn speech(engine: &str, installed: bool, loading: serde_json::Value) -> serde_json::Value {
    json!({
        "options": { "wake": installed, "phrase": "Hej asystencie", "voice": "", "rate": 1.0, "read": false, "engine": engine, "live_voice": "marin" }, "installed": installed,
        "package": { "name": "parakeet", "source": "huggingface.co", "download": 487_000_000, "disk": 1_240_000_000 }, "voices": [{ "name": "Microsoft Paulina", "language": "pl-PL" }, { "name": "Microsoft David", "language": "en-US" }],
        "live": { "ready": true, "problem": null, "login": null, "voices": ["marin", "cedar"] }, "loading": loading, "problem": null,
    })
}

/// Kolorowe kółko zamiast czyjejś ikony.
fn dot(color: [u8; 4]) -> canvas::gfx::Picture {
    canvas::gfx::Picture::new(64, 64, (0..64 * 64).flat_map(|i| if ((i % 64) as f32 - 31.5).hypot((i / 64) as f32 - 31.5) < 31.0 { color } else { [0; 4] }).collect())
}

fn main() {
    let desk = desk::Desk::open();
    let english = std::env::args().any(|arg| arg.contains("-en")) || std::env::var("PREVIEW_LANG").is_ok_and(|code| code == "en");
    words::set(if english { words::Language::En } else { words::Language::Pl });
    let only: Vec<String> = std::env::args().skip(2).collect();
    for (chapter, name, tabs) in [(Chapter::Overlays, "overlays", 8), (Chapter::Widgets, "widgets", 7), (Chapter::Connections, "connections", 5), (Chapter::Fans, "fans", 1), (Chapter::Assistant, "assistant", 1)] {
        for (light, base) in [(false, "dockyard"), (true, "dockyard"), (false, "macos"), (true, "macos"), (false, "island")] {
            let scheme = if light { "light" } else { "dark" };
            let tag = format!("c2-{name}-{scheme}-{base}{}", if english { "-en" } else { "" });
            if !only.is_empty() && !only.iter().any(|one| one.starts_with(&tag) || tag.starts_with(one.as_str())) {
                continue;
            }
            desk.style(base);
            let look = Look { explorer: if base == "macos" { "columns" } else { "tiles" }.into(), ..(*theme::look()).clone() };
            theme::set(look, light);
            let mut stage = desk.stage(Window::new(Rc::new(|_| {}), || (1_767_026_580_000, 60)), Size { w: 1180.0, h: if chapter == Chapter::Fans && !light && base == "dockyard" { 800.0 } else { 1100.0 } }, 1.0);
            stage.focus(true, 0.0);
            tell(&mut stage, base);
            stage.view.wake(&mut stage.cx);
            stage.frame(0.0);
            let there = stage.roles().find(|(_, role, said, ..)| matches!(role, canvas::node::Role::Item(_)) && **said == *chapter.name()).and_then(|(id, ..)| id).expect("dział");
            stage.press(there, 10.0);
            if chapter == Chapter::Widgets {
                widgets(&mut stage);
            }
            if chapter == Chapter::Connections {
                connections(&mut stage, json!([]), json!({}));
            }
            let load = json!({ "gpu": { "name": "NVIDIA GeForce RTX 5070", "heat": 60, "fan": 0 } });
            if chapter == Chapter::Fans {
                stage.view.hear(Said::Fans(F::Load(from_value(load.clone()).ok())), &mut stage.cx);
                stage.view.hear(Said::Fans(F::State(1, Ok(from_value(fans(true, true)).expect("stan")))), &mut stage.cx);
            }
            if chapter == Chapter::Assistant {
                stage.frame(15.0);
                assistant(&mut stage);
            }
            stage.frame(20.0);
            stage.frame(600.0);
            let mut now = 700.0;
            for at in 0..tabs {
                let tiles: Vec<_> = stage.roles().filter(|(_, role, ..)| matches!(role, canvas::node::Role::Tab(_))).filter_map(|(id, ..)| id).collect();
                if tabs > 1 {
                    let Some(tile) = tiles.get(at) else { break };
                    stage.press(*tile, now);
                }
                for _ in 0..20 {
                    now += 60.0;
                    stage.frame(now);
                }
                desk.save(&if tabs > 1 { format!("{tag}-{at}") } else { tag.clone() }, &stage);
            }
            if chapter == Chapter::Fans {
                for (name, end) in [("Obudowa 1", "-header"), ("Wentylator 1", "-card")] {
                    let tile = stage.roles().find(|(_, role, said, ..)| *said == name && *role == canvas::node::Role::Button).and_then(|(id, ..)| id).expect("kafelek");
                    stage.press(tile, now);
                    stage.cx.blur();
                    for _ in 0..20 {
                        now += 10.0;
                        stage.frame(now);
                    }
                    now += 400.0;
                    stage.frame(now);
                    desk.save(&format!("{tag}{end}"), &stage);
                    stage.key(canvas::stage::Key::Down(0x1b, Default::default()), now);
                    now += 400.0;
                    stage.frame(now);
                }
            }
            if chapter == Chapter::Assistant {
                let mut hear = |all: Vec<A>, end: &str, down: f32| {
                    for one in all {
                        stage.view.hear(Said::Assistant(one), &mut stage.cx);
                    }
                    if down != 0.0 {
                        stage.pointer(canvas::stage::Pointer::Move(canvas::geom::pt(700.0, 700.0)), now);
                        stage.pointer(canvas::stage::Pointer::Wheel(down, canvas::geom::pt(700.0, 700.0)), now);
                        stage.pointer(canvas::stage::Pointer::Leave, now);
                    }
                    for _ in 0..20 {
                        now += 60.0;
                        stage.frame(now);
                    }
                    desk.save(&format!("{tag}{end}"), &stage);
                };
                let gone = json!([{ "app": "code", "name": "Claude Code", "installed": false, "detail": "Nie znaleziono." }, { "app": "desktop", "name": "Aplikacja Claude", "installed": true, "connected": true }]);
                let login = json!({ "on": true, "link": "https://example.com/zmyslony" });
                let load = json!({ "stage": "downloading", "done": 50, "total": 100 });
                hear(vec![A::Login(0, from_value(login).expect("logowanie")), A::Speech(1, Ok(from_value(speech("openai", false, load)).expect("głos"))), A::Over], "-course", 0.0);
                let look = Look { agent: "own".into(), agent_picture: json!({ "stamp": 1, "app": "" }), ..(*theme::look()).clone() };
                theme::set(look, light);
                album::put(Key::Own("agent own 1".into()), Some(dot([160, 180, 90, 255])));
                let apps = [("OpenBot", [150, 110, 40, 255]), ("Claude", [90, 190, 150, 255])].map(|(name, color)| json!({ "name": name, "target": name, "icon": (face::cutout::address(&dot(color))) }));
                hear(vec![
                    A::Login(0, Default::default()), A::Apps(1, from_value(json!(apps)).expect("programy")), A::Links(1, Ok(from_value(gone).expect("aplikacje"))), A::Speech(2, Ok(from_value(speech("local", true, json!(null))).expect("głos"))),
                    A::Programs(from_value(json!([{ "id": "claude", "there": false, "can": false, "trouble": "Nie ma internetu." }])).expect("instalowanie")), A::Left(from_value(json!({ "trouble": "Nie udało się podłączyć", "failure": "Mikrofon nie działa" })).expect("notatka")),
                ], "-own", 0.0);
                hear(vec![A::Accounts(2, Ok(from_value(json!([
                    { "name": "", "email": "bardzo.dlugi.adres.konta.asystenta@przykladowa-organizacja.example.com", "organization": "Przykładowa organizacja o długiej nazwie", "plan": "enterprise", "logged_in": true, "current": true },
                    { "name": "2", "email": "drugi.bardzo.dlugi.adres@przykladowa-organizacja.example.com", "plan": null, "logged_in": true, "current": false },
                ])).expect("konta")))], "-end", -2000.0);
            }
            if chapter == Chapter::Connections {
                let tile = stage.roles().find(|(_, role, ..)| matches!(role, canvas::node::Role::Tab(_))).and_then(|(id, ..)| id).expect("kafelek");
                stage.press(tile, now);
                connections(&mut stage, json!([
                    { "id": 1, "name": "Praca", "color": "teal", "on": true, "host": "calendar.google.com", "seen": 1_767_026_520 },
                    { "id": 2, "name": "Rodzina i dom, wspólny kalendarz na cały rok", "color": "amber", "on": false, "host": "outlook.live.com", "seen": 1_767_026_520 },
                    { "id": 3, "name": "Główny kalendarz", "color": "green", "on": true, "host": "Google", "seen": 1_767_006_520, "trouble": "Google wylogował Dockyard. Zaloguj się jeszcze raz" },
                ]), json!({ "ready": true, "account": "out" }));
                now += 500.0;
                stage.frame(now - 400.0);
                stage.frame(now);
                let pen = stage.roles().find(|(_, _, said, ..)| said.ends_with(": Praca") && !matches!(said.chars().next(), Some('P' | 'S'))).and_then(|(id, ..)| id).expect("ołówek");
                stage.press(pen, now);
                for _ in 0..20 {
                    now += 60.0;
                    stage.frame(now);
                }
                desk.save(&format!("{tag}-list"), &stage);
                connections(&mut stage, json!([]), json!({ "ready": true, "step": "browser" }));
                for _ in 0..20 {
                    now += 60.0;
                    stage.frame(now);
                }
                desk.save(&format!("{tag}-sign"), &stage);
            }
        }
    }
}
