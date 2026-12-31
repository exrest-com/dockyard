//! Podpis nad ikoną, a przy doku z boku obok niej. Ten sam dymek mówi o kłopocie; wtedy stoi nad całą półką i na chwilę nie ustępuje.

use super::{due, Dock};
use crate::look::Side;
use canvas::{
    curve::{over, PLAIN},
    geom::{rect, Edges, Rect},
    layout::measure,
    node::{text, Id, Node},
    stage::Cx,
};

/// Tyle widać kłopot.
const PATIENCE: f64 = 5000.0;
const WIDEST: f32 = 300.0;
/// Odstęp od ikony albo od półki i od brzegu okna.
const AWAY: f32 = 6.0;
const RIM: f32 = 2.0;

#[derive(Default)]
pub struct Label {
    pub words: String,
    /// Ikona, nad którą stoi; bez niej cała półka.
    over: Option<Id>,
    pub shown: bool,
    /// To kłopot, do tej chwili.
    until: Option<f64>,
    spot: Rect,
}

impl Label {
    pub fn is_problem(&self) -> bool {
        self.until.is_some()
    }
    /// Podpis, który nie ustępuje kłopotowi.
    pub fn say(&mut self, words: impl Into<String>, over: Option<Id>) {
        (self.words, self.over, self.shown, self.until) = (words.into(), over, true, None);
    }
    pub fn hide(&mut self) {
        self.shown &= self.is_problem();
    }
    pub fn complain(&mut self, words: String, now: f64) {
        (self.words, self.over, self.shown, self.until) = (words, None, true, Some(now + PATIENCE));
    }
}

/// Podpis bez szkła. Odstępy są o obwódkę większe niż w arkuszu, bo tam zajmuje ona miejsce.
fn body<M>(words: &str, widest: f32, lines: Option<u32>) -> Node<M> {
    let body = text(words).pad(Edges::sides(6.0, 11.0)).max_w(widest);
    match lines {
        Some(most) => body.lines(most),
        None => body,
    }
}

impl Dock {
    /// Podpis razem z jego miejscem i kryciem.
    pub(super) fn place_label<M>(&mut self, cx: &mut Cx) -> Option<(Node<M>, Rect, f32)> {
        if self.label.until.is_some_and(|at| due(cx, at)) {
            (self.label.until, self.label.shown) = (None, false);
        }
        let hidden = self.shift.away();
        let seen = cx.on("podpis", self.label.shown && !hidden, over(100.0, PLAIN));
        if seen <= 0.0 || hidden {
            return None;
        }
        let (w, h) = (cx.size.w, cx.size.h);
        let problem = self.label.is_problem();
        let near = self.label.over.and_then(|id| self.area(id, cx.now));
        let anchor = near.unwrap_or_else(|| self.glass());
        // Największe ikony zabierają podpisowi obok doku trochę miejsca.
        let room = match self.side {
            Side::Bottom => f32::INFINITY,
            Side::Left => (w - anchor.right() - 8.0).round(),
            Side::Right => (anchor.x - 8.0).round(),
        };
        let widest = if problem && self.side == Side::Bottom { 400.0 } else { WIDEST }.min(room);
        // Kłopot bywa dłuższy niż nazwa, a ważne jest też to, co na końcu.
        let lines = problem.then_some(if self.side == Side::Bottom { 4 } else { 8 });
        let node = body(&self.label.words, widest, lines);
        let size = measure(&node, Some(widest), cx.words());
        // Zawinięty tekst zajmuje całą dozwoloną szerokość, jak w arkuszu.
        let long = if size.h > 40.0 { widest } else { size.w.ceil().min(widest) };
        let tall = size.h;
        // Gasnący podpis zostaje tam, gdzie był.
        if self.label.shown || self.label.spot.w == 0.0 {
            let (x, y) = match self.side {
                Side::Bottom => {
                    let middle = anchor.center().x.min(w - long / 2.0 - RIM).max(long / 2.0 + RIM);
                    let top = if self.docked { anchor.y } else { self.glass().y };
                    ((middle - long / 2.0).round(), h - (h - top + AWAY).round() - tall)
                }
                side => {
                    let x = if side == Side::Left { anchor.right() + AWAY } else { anchor.x - AWAY - long };
                    (x.round(), (anchor.center().y - tall / 2.0).min(h - tall - RIM).max(RIM).round())
                }
            };
            self.label.spot = rect(x, y, long, tall);
        }
        let spot = Rect { w: long, h: tall, ..self.label.spot };
        Some((node, spot, seen))
    }
}
