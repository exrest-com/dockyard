//! Obrazki podpowiedzi: `cargo run -p face --example gallery -- <folder> [nazwa…]`. Do oglądania i do porównania z poprzednią wersją.
//! Niczego nie pokazuje na ekranie.

mod desk;

use desk::Desk;
use face::tip;

fn main() {
    let desk = Desk::open();
    desk.style("dockyard");
    let words = "Pogoda w Krakowie\nOdczuwalna 3°, wiatr 12 km/h, a po południu przelotne opady śniegu";
    let mut bubble = tip::Bubble::default();
    bubble.say(words, 1000.0);
    let mut stage = desk.stage(bubble, tip::size(words, &desk.gfx.words), 2.0);
    stage.frame(1000.0);
    stage.frame(1200.0);
    desk.save("tip", &stage);
}
