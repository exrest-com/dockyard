//! Krąg w miejscu, które asystent właśnie klika. Okno 72 na 72 przepuszcza kliknięcia.

use crate::{theme, Tell};
use canvas::{
    color::{black, white},
    curve::EASE,
    geom::{pt, Mat, Size},
    gfx::Paint,
    node::{blank, stack, Node, Pack, Side},
    stage::{Cx, View},
};

const LONG: f64 = 520.0;

#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// Krąg zgasł, okno można schować (`touch_over`).
    Over,
}

/// Widok okna `touch`.
pub struct Touch {
    tell: Tell<Act>,
    since: Option<f64>,
}

impl Touch {
    pub fn new(tell: Tell<Act>) -> Self {
        Touch { tell, since: None }
    }
    /// Nic już nie świeci, więc okno można schować.
    pub fn is_out(&self) -> bool {
        self.since.is_none()
    }
    /// Zdarzenie `touch`: następne kliknięcie zaczyna od nowa.
    pub fn play(&mut self, cx: &mut Cx) {
        self.since = Some(cx.now);
        cx.redraw();
    }
}

impl View for Touch {
    type Msg = ();

    fn view(&mut self, cx: &mut Cx) -> Node<()> {
        let Some(since) = self.since else { return blank().full() };
        let gone = cx.now - since;
        if gone >= LONG {
            self.since = None;
            (self.tell)(Act::Over);
            return blank().full();
        }
        cx.soon();
        let t = EASE.at((gone / LONG) as f32);
        let accent = theme::now().accent;
        let wave = blank().size(60.0, 60.0).round(30.0).edge(2.0, accent)
            .fill(Paint::Radial { at: pt(0.5, 0.5), r: Size { w: 0.66, h: 0.66 }, stops: vec![(0.45, accent.fade(0.0)), (1.0, accent.fade(0.35))] })
            .opacity(1.0 - t).mat(Mat::scale(0.2 + 0.8 * t, 0.2 + 0.8 * t)).own(Side::Center).layer();
        let grown = 0.4 + 0.6 * (t / 0.3).min(1.0);
        let disc = |size: f32| blank().size(size, size).round(size / 2.0).own(Side::Center);
        let dot = stack([disc(12.0).fill(accent).shadow(0.0, 1.0, 5.0, black(0.5)), disc(16.0).fill(white(0.85)), disc(12.0).fill(accent)])
            .size(28.0, 28.0).pack(Pack::Center).opacity(((1.0 - t) / 0.7).min(1.0)).mat(Mat::scale(grown, grown)).own(Side::Center).layer();
        stack([wave, dot]).full().align(Side::Center).pack(Pack::Center).off()
    }
    fn update(&mut self, _: (), _: &mut Cx) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas::{gfx::Gfx, stage::Stage};
    use std::{cell::Cell, rc::Rc};

    #[test]
    fn only_the_last_ring_says_it_is_over() {
        let over = Rc::new(Cell::new(0));
        let heard = over.clone();
        let mut s = Stage::new(Touch::new(Rc::new(move |_| heard.set(heard.get() + 1))), Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 72.0, h: 72.0 }, 1.0));
        s.frame(0.0);
        assert_eq!(s.due(), None);
        s.view.play(&mut s.cx);
        s.frame(1.0);
        s.frame(400.0);
        s.view.play(&mut s.cx);
        s.frame(600.0);
        assert_eq!(over.get(), 0);
        s.frame(925.0);
        s.frame(930.0);
        assert_eq!((over.get(), s.due()), (1, None));
    }
}
