//! Dymek z podpowiedzią przy pasku, półce i doku. Pierwszy wiersz jest nazwą, a kolejne szczegółami.

use crate::theme::{self, Theme};
use canvas::{
    color::black,
    curve::{over, PLAIN},
    geom::{Edges, Size},
    layout::measure,
    node::*,
    stage::{Cx, View},
    text::{Run, Words},
};

/// Tyle dookoła dymku zajmuje jego cień.
pub const ROOM: f32 = 22.0;
const WIDEST: f32 = 300.0;
/// Zaraz po poprzednim dymek nie pojawia się od nowa, tylko przeskakuje.
const FRESH: f64 = 500.0;

#[derive(Default)]
pub struct Bubble {
    text: String,
    number: usize,
    last: f64,
    fades: bool,
}

fn body(text: &str, theme: &Theme) -> Node<()> {
    let name = text.lines().next().unwrap_or("").encode_utf16().count() as u32;
    let words = canvas::node::text(text).font(12.0, 400).line(12.0 * 1.4).lines(0).runs(vec![Run { from: 0, len: name, weight: Some(600), ..Run::default() }]);
    row([words]).pad(Edges::sides(6.0, 10.0)).max_w(WIDEST).round(10.0).fill(theme.island).ink(theme.text).shadow(0.0, 4.0, 12.0, black(0.35))
}

/// Rozmiar okna na dymek z takim tekstem, razem z miejscem na cień.
pub fn size(text: &str, words: &Words) -> Size {
    let Size { w, h } = measure(&body(text.trim(), &theme::now()), None, words);
    Size { w: w.ceil() + 2.0 * ROOM, h: h.ceil() + 2.0 * ROOM }
}

impl Bubble {
    pub fn say(&mut self, text: &str, now: f64) {
        self.text = text.trim().to_owned();
        self.fades = self.last == 0.0 || now - self.last > FRESH;
        self.last = now;
        self.number += 1;
    }
}

impl View for Bubble {
    type Msg = ();
    fn view(&mut self, cx: &mut Cx) -> Node<()> {
        let theme = theme::now();
        let shown = if self.fades { cx.enter(("dymek", self.number), 0.0, 1.0, over(110.0, PLAIN)) } else { 1.0 };
        // Obwódka leży na zewnątrz dymku, jak cień o zerowym rozmyciu.
        let rim = blank().place(Place { l: Some(-1.0), t: Some(-1.0), r: Some(-1.0), b: Some(-1.0) }).round(11.0).edge(1.0, theme.edge);
        stack([body(&self.text, &theme).kid(rim).layer().id("dymek").opacity(shown)]).full()
    }
    fn update(&mut self, _: (), _: &mut Cx) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bubble_takes_as_much_as_it_says() {
        let words = Words::new().unwrap();
        let (short, long) = (size("Start", &words), size("Pogoda w Krakowie\nOdczuwalna 3°, wiatr 12 km/h, a potem przelotne opady śniegu i silniejszy wiatr od zachodu", &words));
        assert!(short.w < 110.0 && (short.h - (17.0 + 12.0 + 2.0 * ROOM)).abs() <= 1.0, "{short:?}");
        assert!(long.w <= WIDEST + 2.0 * ROOM && long.h > short.h + 30.0, "{long:?}");
    }
}
