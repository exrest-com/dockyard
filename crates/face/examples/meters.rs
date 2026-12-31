//! Obrazki zegarów na pasku: `cargo run -p face --example meters -- <folder> [nazwa…]`. Niczego nie pokazuje na ekranie.

mod desk;

use canvas::{
    geom::{Edges, Size},
    node::{row, Node},
    stage::{Cx, Pointer, View},
};
use desk::Desk;
use face::{
    look::{Bar, Glass},
    meters::{Card, Disk, Gauge, Load, Meters, Msg, Space},
    rail::Rail,
    theme,
};

struct Show {
    meters: Meters,
    rail: Rail,
    shape: usize,
}

impl View for Show {
    type Msg = Msg;
    fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
        row([self.meters.node(cx, &self.rail, self.shape)]).pad(Edges::all(10.0)).fill(theme::now().solid).ink(theme::now().text)
    }
    fn update(&mut self, message: Msg, cx: &mut Cx) {
        self.meters.update(message, cx);
    }
}

fn demo() -> Load {
    let disk = |letter: &str, used: u64, total: u64| Disk { letter: letter.into(), used: used << 30, total: total << 30 };
    Load {
        cpu: 37.0,
        memory: Space { used: 11 << 30, total: 32 << 30 },
        disks: vec![disk("C", 900, 1024), disk("D", 1, 2)],
        cpu_heat: Some(52.0),
        gpu: Some(Card { name: "Karta".into(), heat: 90.0 }),
    }
}

fn main() {
    let desk = Desk::open();
    desk.style("dockyard");
    for (height, look) in [(48.0, Glass::Islands), (32.0, Glass::Strip), (28.0, Glass::Islands)] {
        let rail = Rail::new(&Bar { height, look, ..Bar::default() });
        for (name, load) in [("usual", demo()), ("cool", Load { cpu_heat: None, gpu: None, ..demo() })] {
            for shape in 0..3 {
                let mut meters = Meters::default();
                meters.set(load.clone());
                let width = meters.widths(&Cx::new(desk.gfx.clone(), Size { w: 9.0, h: 9.0 }, 2.0), &rail)[shape];
                let mut stage = desk.stage(Show { meters, rail, shape }, Size { w: width.ceil() + 20.0, h: rail.widget() + 20.0 }, 2.0);
                stage.frame(0.0);
                stage.frame(700.0);
                desk.save(&format!("meters-{height}-{name}-{shape}"), &stage);
                if shape == 0 {
                    let place = stage.cx.place(Gauge::Memory.id()).expect("pamięć jest zawsze");
                    stage.pointer(Pointer::Move(place.center()), 1000.0);
                    stage.frame(1000.0);
                    stage.frame(1600.0);
                    desk.save(&format!("meters-{height}-{name}-over"), &stage);
                }
            }
        }
    }
}
