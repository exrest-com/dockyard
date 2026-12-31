//! Obrazki limitów na pasku: `cargo run -p face --example limits -- <folder> [nazwa…]`. Niczego nie pokazuje na ekranie.

mod desk;

use canvas::{
    geom::{Edges, Size},
    node::{row, Node},
    stage::{Cx, Pointer, View},
};
use desk::Desk;
use face::{
    limits::{isle, Data, Detail, Limits, Maker, Msg, Options, Source, Trouble, Usage, Window, SHAPES},
    look::{Bar, Glass},
    rail::Rail,
    theme,
};

struct Show {
    limits: Limits,
    rail: Rail,
    shape: usize,
}

impl View for Show {
    type Msg = Msg;
    fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
        row([self.limits.node(cx, &self.rail, self.shape)]).pad(Edges::all(10.0)).fill(theme::now().solid).ink(theme::now().text)
    }
    fn update(&mut self, message: Msg, cx: &mut Cx) {
        self.limits.update(message, cx);
    }
}

/// Konta na niby: spokojne, bliskie końca i takie, u którego brakuje programu.
fn demo(options: Options) -> Data {
    let now = 1_798_202_060;
    let window = |used, hours: u64| Some(Window { used: Some(used), resets: Some(now + hours * 3600) });
    let source = |id: &str, kind, who: Option<&str>, session, week| Source {
        id: id.into(), kind, on: true, chosen: true, who: who.map(str::to_owned), usage: Some(Usage { session, week, ..Usage::default() }), trouble: None, seen: None, busy: false,
    };
    let sources = vec![
        source("claude", Maker::Claude, Some("ania@example.com"), window(41.0, 2), window(9.0, 96)),
        source("codex", Maker::Codex, None, window(80.0, 1), window(96.0, 96)),
        Source { usage: None, trouble: Some(Trouble::Missing), ..source("gemini", Maker::Gemini, None, None, None) },
    ];
    Data { sources, options, offset: 60, now, ..Data::default() }
}

fn main() {
    let desk = Desk::open();
    desk.style("dockyard");
    let sets = [
        ("usual", Options::default()),
        ("all", Options { name: true, reset: true, brand: true, ..Options::default() }),
        ("numbers", Options { detail: Detail::Numbers, ..Options::default() }),
        ("together", Options { apart: false, ..Options::default() }),
    ];
    for (height, look) in [(48.0, Glass::Islands), (32.0, Glass::Strip)] {
        let rail = Rail::new(&Bar { height, look, ..Bar::default() });
        for (name, options) in sets {
            for shape in 0..SHAPES {
                let mut limits = Limits::default();
                limits.set(demo(options));
                let width = limits.widths(&Cx::new(desk.gfx.clone(), Size { w: 9.0, h: 9.0 }, 2.0), &rail)[shape];
                let mut stage = desk.stage(Show { limits, rail, shape }, Size { w: width.ceil() + 20.0, h: rail.widget() + 20.0 }, 2.0);
                stage.frame(0.0);
                desk.save(&format!("limits-{height}-{name}-{shape}"), &stage);
                if let Some(place) = stage.cx.place(isle(Some("claude"))).filter(|_| shape == 0) {
                    stage.pointer(Pointer::Move(place.center()), 1000.0);
                    stage.frame(1000.0);
                    stage.frame(1600.0);
                    desk.save(&format!("limits-{height}-{name}-over"), &stage);
                }
            }
        }
    }
}
