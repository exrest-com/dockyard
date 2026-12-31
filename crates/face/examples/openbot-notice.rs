//! Obrazki karteczek od agentów: `cargo run -p face --example openbot-notice -- <folder> [nazwa…]`. Niczego nie pokazuje na ekranie.

mod desk;

use canvas::{geom::{pt, Size}, stage::Pointer};
use desk::Desk;
use face::openbot::notice::{Kind, Note, Notice, ROOM, WIDE, WIDTH};
use std::rc::Rc;

fn main() {
    let desk = Desk::open();
    let note = |number: u32, name: &str, kind, text: Option<&str>| Note { id: format!("id-{name}"), name: Some(name.into()), kind, text: text.map(Into::into), number };
    let long = "Sprawdziłam wszystkie zgłoszenia z wczoraj. Dwa czekają na odpowiedź klienta, a jedno trzeba przekazać dalej, bo dotyczy faktury z listopada i nikt jeszcze się nim nie zajął.";
    let notes = vec![note(1, "Ada", Kind::Answer, Some(long)), note(2, "Bruno", Kind::NeedsPerson, None), note(3, "Celina", Kind::Finished, None)];
    for style in ["dockyard", "macos", "island"] {
        desk.style(style);
        let make = |notes: &[Note]| {
            let stage = |h: f32| {
                let mut notice = Notice::new(Rc::new(|_| {}));
                notice.set(notes.to_vec());
                desk.stage(notice, Size { w: if style == "island" { WIDE } else { WIDTH } + 2.0 * ROOM.w, h }, 2.0)
            };
            let mut whole = stage(500.0);
            whole.frame(0.0);
            stage(whole.cx.reach.unwrap().h)
        };
        let mut stage = make(&notes);
        stage.cx.motion.still = true;
        stage.frame(0.0);
        desk.save(&format!("{style}-all"), &stage);
        // Kursor nad krzyżykiem, a w wyspie nad polem odpowiedzi.
        let size = stage.cx.size;
        for (name, x, y) in [("cross", size.w - 30.0, 30.0), ("reply", 100.0, size.h - 45.0)] {
            stage.pointer(Pointer::Move(pt(x, y)), 1.0);
            stage.frame(1.0);
            desk.save(&format!("{style}-{name}"), &stage);
        }
        let mut stage = make(&notes[..1]);
        stage.frame(0.0);
        for at in [60.0, 120.0, 240.0] {
            stage.frame(at);
            desk.save(&format!("{style}-in-{at}"), &stage);
        }
        stage.frame(1000.0);
        stage.view.set(Vec::new());
        stage.frame(1000.0);
        for at in [60.0, 110.0] {
            stage.frame(1000.0 + at);
            desk.save(&format!("{style}-out-{at}"), &stage);
        }
    }
}
