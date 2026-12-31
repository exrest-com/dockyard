//! Rama dużego okna: `cargo run -p face --example frame -- <folder>`.

mod desk;

use canvas::{geom::{pt, Edges, Size}, node::{row, stack, text, Node}, stage::{Cx, Pointer, View}};
use face::{frame, theme};

struct Window(bool);

impl View for Window {
    type Msg = frame::Act;
    fn view(&mut self, cx: &mut Cx) -> Node<frame::Act> {
        let theme = theme::now();
        let buttons = frame::buttons(cx, "frame", self.0, (34.0, 17.0), |act| act);
        let bar = row([buttons, text("Pliki").font(15.0, 600)]).gap(14.0).pad(Edges::all(12.0)).size(cx.size.w, 58.0).at(0.0, 0.0).grip();
        stack([frame::back(&theme), bar]).full().ink(theme.text)
    }
    fn update(&mut self, act: frame::Act, cx: &mut Cx) {
        frame::obey(act, cx);
    }
}

fn main() {
    let desk = desk::Desk::open();
    for (style, mac) in [("dockyard", false), ("macos", true)] {
        desk.style(style);
        let mut stage = desk.stage(Window(mac), Size { w: 320.0, h: 120.0 }, 3.0);
        stage.frame(0.0);
        desk.save(&format!("{style}-idle"), &stage);
        stage.focus(true, 10.0);
        stage.pointer(Pointer::Move(pt(if mac { 24.0 } else { 100.0 }, 29.0)), 10.0);
        for (name, at) in [("moving", 200.0), ("hover", 1000.0)] {
            for step in 0..=20 {
                stage.frame(10.0 + at * step as f64 / 20.0);
            }
            desk.save(&format!("{style}-{name}"), &stage);
        }
        stage.cx.full = true;
        stage.frame(3000.0);
        desk.save(&format!("{style}-full"), &stage);
    }
}
