//! Obrazki wyspy asystenta, poświaty i kręgu: `cargo run -p face --example assistant-island -- <folder> [nazwa…]`.
//! Niczego nie pokazuje na ekranie. Sceny są zmyślone.

mod desk;

use canvas::{geom::Size, stage::{Stage, View}};
use desk::Desk;
use face::{assistant::{aura::{Aura, Glow}, event::Event, island::Island, touch::Touch}, theme};
use serde_json::{from_value, json, Value};
use std::rc::Rc;

fn run<V: View>(stage: &mut Stage<V>, now: &mut f64, ms: f64) {
    let end = *now + ms;
    while *now < end {
        stage.frame(*now);
        *now += 20.0;
    }
    stage.frame(*now);
}

fn main() {
    let desk = Desk::open();
    let scenes: Vec<Value> = serde_json::from_str(include_str!("assistant-island.json")).expect("sceny");
    for style in ["dockyard", "macos", "island"] {
        for light in [false, true] {
            desk.style(style);
            theme::set((*theme::look()).clone(), light);
            let name = |what: &str| format!("isle-{style}-{}-{what}", if light { "light" } else { "dark" });
            for scene in &scenes {
                let name = name(scene["name"].as_str().unwrap());
                if !desk.wants(&name) {
                    continue;
                }
                let mut stage = desk.stage(Island::new(Rc::new(|_| {})), Size { w: 356.0, h: 370.0 }, 1.0);
                let mut now = 0.0;
                run(&mut stage, &mut now, 20.0);
                for (at, event) in scene["events"].as_array().unwrap().iter().enumerate() {
                    stage.view.hear(from_value::<Event>(event.clone()).expect("zdarzenie"), &mut stage.cx);
                    run(&mut stage, &mut now, 60.0);
                    if at == 0 && scene["open"] == true {
                        stage.press("island-head", now);
                    }
                }
                run(&mut stage, &mut now, scene["wait"].as_f64().unwrap_or(900.0));
                desk.save(&name, &stage);
            }
            for (what, glow) in [("aura-speak", Glow::Speak), ("aura-work", Glow::Work)] {
                if desk.wants(&name(what)) {
                    let mut stage = desk.stage(Aura::new(Rc::new(|_| {})), Size { w: 1200.0, h: 240.0 }, 1.0);
                    let mut now = 0.0;
                    run(&mut stage, &mut now, 20.0);
                    stage.view.set(Some(glow), &mut stage.cx);
                    stage.view.hear(&from_value(json!({ "kind": "level", "level": if glow == Glow::Work { 0.0 } else { 0.5 } })).unwrap(), &mut stage.cx);
                    run(&mut stage, &mut now, 900.0);
                    desk.save(&name(what), &stage);
                }
            }
        }
    }
    desk.style("dockyard");
    for ms in [60.0, 160.0, 300.0] {
        let mut stage = desk.stage(Touch::new(Rc::new(|_| {})), Size { w: 72.0, h: 72.0 }, 1.0);
        let mut now = 0.0;
        run(&mut stage, &mut now, 20.0);
        stage.view.play(&mut stage.cx);
        run(&mut stage, &mut now, ms);
        desk.save(&format!("touch-{ms}"), &stage);
    }
}
