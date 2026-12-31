//! Obrazki podglądu okien: `cargo run -p face --example preview -- <folder>`. Nazwy i dane są zmyślone.

mod desk;

use canvas::{geom::{pt, Size}, stage::Pointer};
use desk::Desk;
use face::{preview::Preview, theme};
use serde_json::{json, Value};
use std::rc::Rc;

fn show(desk: &Desk, name: &str, size: (f32, f32), at: (f32, f32), hover: Option<(f32, f32)>, data: Value) {
    let mut stage = desk.stage(Preview::new(Rc::new(|_| {})), Size { w: size.0, h: size.1 }, 1.0);
    stage.cx.at = pt(at.0, at.1);
    stage.view.set(serde_json::from_value(data).unwrap(), &mut stage.cx);
    for now in 0..60 {
        if let Some(hover) = hover.filter(|_| now == 30) {
            stage.pointer(Pointer::Move(pt(hover.0, hover.1)), 480.0);
        }
        stage.frame(now as f64 * 16.0);
    }
    desk.save(name, &stage);
}

fn main() {
    let desk = Desk::open();
    let windows = |count: usize, first: f32| -> Value { (0..count).map(|id| json!({ "id": id + 1, "title": format!("Okno {}", id + 1), "active": id == 0, "width": 1600, "height": if id == 0 { first } else { 900.0 } })).collect() };
    for (edge, below, top) in [("bottom", false, 952.0), ("top", true, 32.0)] {
        for hover in [None, Some((730.0, if below { 60.0 } else { 290.0 }))] {
            let data = json!({ "seq": 1, "fresh": true, "target": "a", "name": "Notatnik", "windows": windows(2, 900.0), "center": 600, "left": 0, "top": top, "width": 1200, "height": 440, "below": below });
            show(&desk, &format!("popups-preview-{edge}{}", if hover.is_some() { "-over" } else { "" }), (1200.0, 440.0), (0.0, top), hover, data);
        }
    }
    let beside = |side: &str, left: f32, count, first| json!({ "seq": 1, "fresh": true, "target": "a1", "name": "Notatnik", "windows": windows(count, first), "center": 53, "left": left, "top": 32, "width": 372, "height": 1048, "below": false, "side": side, "middle": 500 });
    for (style, scheme) in [("macos", "dark"), ("macos", "light"), ("island", "dark")] {
        desk.style(style);
        theme::set((*theme::look()).clone(), scheme == "light");
        for (side, left) in [("left", 98.0), ("right", 1450.0)] {
            let name = if style == "macos" { "dock" } else { style };
            show(&desk, &format!("{name}-{side}-previews-{scheme}"), (372.0, 1048.0), (left, 32.0), None, beside(side, left, 2, 1500.0));
        }
        show(&desk, &format!("{style}-previews-list-{scheme}"), (372.0, 1048.0), (98.0, 32.0), Some((100.0, 420.0)), beside("left", 98.0, 12, 900.0));
    }
}
