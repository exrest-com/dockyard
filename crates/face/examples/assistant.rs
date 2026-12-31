//! Obrazki okna asystenta: `cargo run -p face --example assistant -- <folder> [nazwa…]`. Niczego nie pokazuje na ekranie.
//! Sceny są zmyślone i leżą w `assistant.json`.

mod desk;

use canvas::geom::Size;
use desk::Desk;
use face::{assistant::{event::{Event, State}, Assistant}, popup::Popup, theme};
use serde_json::{from_value, json, Value};
use std::rc::Rc;

fn main() {
    let desk = Desk::open();
    let scenes: Vec<Value> = serde_json::from_str(include_str!("assistant.json")).expect("sceny");
    for style in ["dockyard", "macos", "island"] {
        for light in [false, true] {
            desk.style(style);
            theme::set((*theme::look()).clone(), light);
            for scene in &scenes {
                let name = format!("{style}-{}-{}", if light { "light" } else { "dark" }, scene["name"].as_str().unwrap());
                if !desk.wants(&name) {
                    continue;
                }
                let mut stage = desk.stage(Assistant::new(Rc::new(|_| {})), Size { w: 416.0, h: 740.0 }, 1.0);
                let voice = |phase: &str| json!({ "kind": "voice", "phase": phase, "phrase": "hej pizza", "problem": scene["unheard"], "mic": true, "engine": "local" });
                stage.focus(true, 0.0);
                stage.view.load(from_value::<State>(json!({ "messages": [], "busy": false, "shown": true, "ask": null, "ready": true, "problem": scene["problem"], "voice": voice("off") })).unwrap(), &mut stage.cx);
                stage.view.frame().open(None, &mut stage.cx);
                stage.view.opened(&mut stage.cx);
                let mut now = 0.0;
                let mut run = |stage: &mut canvas::stage::Stage<Assistant>, ms: f64| {
                    let end = now + ms;
                    while now < end {
                        stage.frame(now);
                        now += 20.0;
                    }
                };
                run(&mut stage, 400.0);
                let mut hear = |stage: &mut canvas::stage::Stage<Assistant>, event: Value| {
                    stage.view.hear(from_value::<Event>(event).expect("zdarzenie"), &mut stage.cx);
                    run(stage, 60.0);
                };
                for event in scene["events"].as_array().unwrap() {
                    hear(&mut stage, event.clone());
                }
                if scene["voice"].is_string() || scene["unheard"].is_string() {
                    hear(&mut stage, voice(scene["voice"].as_str().unwrap_or("off")));
                }
                if scene["level"].is_number() {
                    hear(&mut stage, json!({ "kind": "level", "level": scene["level"] }));
                }
                run(&mut stage, scene["wait"].as_f64().unwrap_or(900.0));
                desk.save(&name, &stage);
            }
        }
    }
}
