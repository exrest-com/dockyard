//! Dział Wentylatory: o co pyta i o co prosi (`face::center::fans`). Sprzętem steruje `crate::fans`.

use super::{away, say};
use crate::{
    bars::to,
    fans::{self, View},
    github, load, Reply,
};
use face::center::{
    fans::{Act, Order, Rule, Said},
    Act as Wish, Said as News,
};
use tauri::{async_runtime::spawn, AppHandle};

fn answer(app: &AppHandle, said: Said) {
    say(app, News::Fans(said));
}

/// Stan z numerem pytania. Dopóki okno nie dostanie odpowiedzi, nie zapyta znowu, więc każde pytanie jakąś ma.
fn state(app: &AppHandle, turn: u32, now: Reply<View>) {
    answer(app, Said::State(turn, now.and_then(|now| to(&now).ok_or_else(String::new))));
}

async fn obey(app: AppHandle, order: Order) -> Reply<View> {
    match order {
        Order::Switch(on) => fans::fans_switch(app, on).await,
        Order::Remove => fans::fans_remove(app).await,
        Order::Machine(on) => fans::fans_machine(app, on).await,
        Order::Socket { fan, on } => fans::fans_socket(app, fan, on).await,
        Order::Spin { fan } => fans::fans_spin(app, fan).await,
        Order::Pump { fan, on } => fans::fans_pump(app, fan, on).await,
        Order::Rule(Rule { fan, points, sensors }) => fans::fans_rule(app, fan, points.map(::fans::Curve), sensors).await,
    }
}

pub fn take(app: &AppHandle, act: Act) {
    let own = app.clone();
    match act {
        Act::Load => drop(spawn(async move {
            let now = load::load_state(own.clone()).await;
            answer(&own, Said::Load(now.ok().and_then(|now| to(&now))));
        })),
        Act::State(turn) => drop(spawn(async move {
            let now = fans::fans_state(own.clone()).await;
            state(&own, turn, now);
        })),
        Act::Order(turn, order) => drop(spawn(async move {
            let now = obey(own.clone(), order).await;
            state(&own, turn, now);
        })),
        Act::Driver => away(app, Wish::Fans(act), |app| github::github_open(app, "https://pawnio.eu/".into())),
    }
}

/// Karta i płyta na niby. Próba nie pyta sprzętu, a polecenia niczego nie zmieniają.
#[cfg(test)]
pub fn pretend(app: &AppHandle, act: Act) { // bez tłumaczenia od tego miejsca
    use serde_json::json;
    let curve = [(30, 20), (50, 30), (60, 46), (70, 68), (80, 92), (88, 100)];
    let card = |at: u32| json!({ "id": format!("nvidia/0/fan{at}"), "name": format!("Wentylator {at}"), "device": "Karta", "min": 30, "max": 100, "rest": true, "speed": 41, "rpm": 1200 + at * 60, "hands": "manual", "driven": "curve", "wish": 41, "curve": curve, "sensors": ["nvidia/0/core"] });
    let socket = |name: &str, rpm: u32, on: bool| json!({ "id": format!("board/x/{name}"), "name": name, "pump": name == "Pompka", "min": 30, "max": 100, "can": true, "manual": on, "on": on, "speed": 38, "rpm": rpm, "curve": curve, "sensors": ["cpu/package"] });
    match act {
        Act::Load => answer(app, Said::Load(to(&json!({ "cpu_heat": 55, "gpu": { "name": "Karta", "heat": 57, "fan": 1200 } })))),
        Act::State(turn) | Act::Order(turn, _) => answer(app, Said::State(turn, to(&json!({
            "on": true, "status": "works", "installed": true, "sensors": [{ "id": "nvidia/0/core", "name": "Karta graficzna", "heat": 57 }], "fans": [card(1), card(2)],
            "machine": { "on": true, "status": "works", "sensors": [{ "id": "cpu/package", "name": "Procesor", "heat": 55 }], "fans": [socket("Obudowa 1", 732, true), socket("Pompka", 0, false)] },
        })).ok_or_else(String::new))),
        Act::Driver => {}
    }
}
// bez tłumaczenia do tego miejsca
