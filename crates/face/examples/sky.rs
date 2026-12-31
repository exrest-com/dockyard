//! Obrazki pogody w rozmiarach z paska i w dużym, dzień i noc, kilka chwil ruchu: `cargo run -p face --example sky -- <folder> [nazwa…]`.
//! Liczba w nazwie to milisekundy od pojawienia się; `sky-still` to obrazek bez ruchu. Niczego nie pokazuje na ekranie.

mod desk;

use canvas::{
    color::rgb,
    geom::Size,
    node::{stack, Node},
    stage::{Cx, View},
};
use desk::Desk;
use face::sky;

/// Po jednym kodzie z każdego rodzaju nieba i kilka z siłą opadu.
const CODES: [i64; 15] = [0, 1, 2, 3, 45, 48, 51, 61, 63, 65, 71, 75, 80, 85, 95];
const SIZES: [f32; 3] = [22.0, 24.0, 96.0];
const GAP: f32 = 12.0;

struct Skies {
    moving: bool,
}

impl View for Skies {
    type Msg = ();
    fn view(&mut self, cx: &mut Cx) -> Node<()> {
        let mut all = Vec::new();
        let mut y = GAP;
        for (row, (size, day)) in SIZES.iter().flat_map(|&size| [(size, true), (size, false)]).enumerate() {
            for (index, &code) in CODES.iter().enumerate() {
                all.push(sky::sky(cx, ("sky", row * 100 + index), code, day, size, self.moving).at(GAP + index as f32 * (size + GAP), y));
            }
            y += size + GAP;
        }
        stack(all).full().fill(rgb(0x10141c))
    }
    fn update(&mut self, _: (), _: &mut Cx) {}
}

fn main() {
    let desk = Desk::open();
    desk.style("dockyard");
    let size = Size { w: 1632.0, h: 368.0 };
    let mut stage = desk.stage(Skies { moving: true }, size, 1.0);
    stage.frame(1000.0);
    for since in [700.0, 2600.0, 6100.0] {
        stage.frame(1000.0 + since);
        desk.save(&format!("sky-{since}"), &stage);
    }
    let mut still = desk.stage(Skies { moving: false }, size, 1.0);
    still.frame(1000.0);
    desk.save("sky-still", &still);
}
