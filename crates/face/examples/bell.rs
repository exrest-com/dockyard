//! Obrazki dzwonka: `cargo run -p face --example bell -- <folder> [nazwa…]`. Niczego nie pokazuje na ekranie.

mod desk;

use canvas::{
    geom::{Edges, Size},
    node::{row, Node},
    stage::{Cx, Pointer, View},
};
use desk::Desk;
use face::{
    bell::{Bell, Msg, Sign, ID},
    look::{Bar, Glass},
    rail::Rail,
    theme,
};

struct Show {
    bell: Bell,
    rail: Rail,
}

impl View for Show {
    type Msg = Msg;
    fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
        let theme = theme::now();
        row([self.bell.node(cx, &self.rail)]).pad(Edges::all(10.0)).fill(theme.solid).ink(theme.text)
    }
    fn update(&mut self, message: Msg, cx: &mut Cx) {
        self.bell.update(message, cx);
    }
}

fn main() {
    let desk = Desk::open();
    desk.style("dockyard");
    for (height, look) in [(48.0, Glass::Islands), (32.0, Glass::Strip)] {
        let rail = Rail::new(&Bar { height, look, ..Bar::default() });
        for (name, fresh, number) in [("none", 0, false), ("dot", 2, false), ("one", 1, true), ("many", 340, true)] {
            let mut bell = Bell::default();
            bell.set(Sign { fresh, total: fresh, number });
            let mut stage = desk.stage(Show { bell, rail }, Size { w: 58.0, h: rail.cell + 20.0 }, 2.0);
            stage.frame(0.0);
            stage.frame(600.0);
            desk.save(&format!("bell-{height}-{name}"), &stage);
            // W połowie drugiego wychylenia: serce odstaje od dzwonka.
            let place = stage.cx.place(ID).expect("dzwonek");
            stage.pointer(Pointer::Move(place.center()), 1000.0);
            stage.frame(1000.0);
            stage.frame(1315.0);
            desk.save(&format!("bell-{height}-{name}-rings"), &stage);
        }
    }
}
