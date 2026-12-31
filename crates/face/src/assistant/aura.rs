//! Poświata: trzy plamy światła, które płyną i rosną od głosu. W rozmowie bije od dołu okna, a w oknie `aura` spływa z górnej krawędzi
//! ekranu. Okno `aura` przepuszcza kliknięcia; dźwiękiem rozmowy zajmuje się program.

use super::{bits::FLOW, event::Event};
use crate::{theme, Tell};
use canvas::{
    color::rgb,
    curve::{over, BOTH, OUT},
    geom::{pt, Mat, Size},
    gfx::Paint,
    node::{blank, stack, Node},
    stage::{Cx, View},
};
use serde::Deserialize;

/// Liczba, która zmienia się z głosem. Dogania go równo, ale rysuje się najwyżej 60 razy na sekundę.
#[derive(Default)]
pub struct Level {
    from: f32,
    to: f32,
    at: f64,
}

impl Level {
    pub fn set(&mut self, to: f32, now: f64) {
        self.from = self.now(now);
        (self.to, self.at) = (to.clamp(0.0, 1.0), now);
    }
    fn now(&self, now: f64) -> f32 {
        self.from + (self.to - self.from) * ((now - self.at) as f32 / 140.0).clamp(0.0, 1.0)
    }
    pub fn see(&self, cx: &mut Cx) -> f32 {
        if cx.still {
            return self.to;
        }
        if self.from != self.to && cx.now - self.at < 140.0 {
            cx.later(15.0);
        }
        self.now(cx.now)
    }
    /// Tyle, ile jest teraz, bez pytania o następną klatkę.
    pub fn is(&self) -> f32 {
        self.to
    }
}

/// Skąd bije poświata.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum From {
    /// Od dołu okna rozmowy.
    Window,
    /// Z górnej krawędzi ekranu. Pod spodem może być jasna, kolorowa tapeta, więc barwy są mocniejsze niż na ciemnym szkle.
    Screen,
}

/// Płynie tylko wtedy, gdy ją widać; zgaszona staje tam, gdzie była.
#[derive(Default)]
pub struct Aurora {
    time: f64,
    before: f64,
    pub level: Level,
}

/// Położenie plamy w częściach pola: odsunięcie od lewej (ujemne od prawej), od krawędzi, szerokość i wysokość; potem okres i skrajne ułożenia.
type Blob = (bool, f32, f32, f32, f32, f32, [f32; 3], [f32; 3]);

const fn blob(right: bool, side: f32, base: f32, w: f32, h: f32, way: usize) -> Blob {
    let (ms, from, to) = match way {
        0 => (7000.0, [0.0, 0.0, 1.0], [0.34, -0.12, 1.12]),
        1 => (9000.0, [0.0, 0.0, 1.0], [-0.30, 0.08, 0.92]),
        _ => (6000.0, [-0.14, 0.0, 0.94], [0.16, -0.10, 1.1]),
    };
    (right, side, base, w, h, ms, from, to)
}

const WINDOW: [Blob; 3] = [blob(false, -0.28, -0.34, 0.84, 0.96, 0), blob(true, -0.26, -0.30, 0.88, 1.04, 1), blob(false, 0.04, -0.52, 0.92, 1.0, 2)];
const SCREEN: [Blob; 3] = [blob(false, -0.04, -0.58, 0.52, 1.12, 0), blob(true, -0.04, -0.58, 0.54, 1.16, 1), blob(false, 0.18, -0.62, 0.64, 1.38, 2)];

impl Aurora {
    /// Pole poświaty o tym rozmiarze. `shown` mówi, na ile ją widać, a `flows`, czy płynie.
    pub fn node<M>(&mut self, cx: &mut Cx, size: Size, from: From, shown: f32, flows: bool) -> Node<M> {
        let ms = std::mem::replace(&mut self.before, cx.now);
        if shown <= 0.0 {
            return blank().at(0.0, 0.0).size(size.w, size.h);
        }
        if flows && !cx.still {
            self.time += (cx.now - ms).clamp(0.0, 100.0);
            cx.later(FLOW);
        }
        let theme = theme::now();
        let level = self.level.see(cx);
        let screen = from == From::Screen;
        let hues = [theme.glow_pink, theme.glow_violet, theme.glow_blue];
        let strong = if screen { [0.88, 0.92, 0.96] } else { [0.42, 0.54, 0.60] };
        let blobs = (0..3).map(|i| {
            let (right, side, base, w, h, ms, a, b) = if screen { SCREEN[i] } else { WINDOW[i] };
            let (w, h) = (w * size.w, h * size.h);
            let leg = self.time / ms as f64;
            let t = leg.fract() as f32;
            let t = BOTH.at(if leg as u64 % 2 == 1 { 1.0 - t } else { t });
            let [x, y, grown] = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
            let hue = hues[i].alpha(strong[i]);
            let left = if right { size.w - w - side * size.w } else { side * size.w };
            // Ta z ekranu to odbicie tej z okna, więc rośnie w dół.
            let (top, y) = if screen { (base * size.h, -y) } else { (size.h - h - base * size.h, y) };
            blank().at(left, top).size(w, h)
                .fill(Paint::Radial { at: pt(0.5, 0.5), r: Size { w: 0.5, h: 0.5 }, stops: vec![(0.0, hue), (0.42, hue.fade(0.46)), (0.74, hue.fade(0.12)), (1.0, hue.fade(0.0))] })
                .mat(Mat::scale(grown, grown).then(&Mat::shift(x * w, y * h))).layer()
        });
        let grown = if cx.still { Mat::ID } else if screen { Mat::scale(1.0, 0.86 + level * 0.3) } else { Mat::scale(1.0 + level * 0.1, 1.0 + level * 0.26) };
        let bright = if screen { 0.82 + level * 0.18 } else { 0.6 + level * 0.4 };
        let light = stack(blobs).at(0.0, 0.0).size(size.w, size.h).pivot(0.5, if screen { 0.0 } else { 1.0 }).mat(grown).opacity(bright).layer();
        stack([light]).at(0.0, 0.0).size(size.w, size.h).clip().opacity(shown).layer()
    }
}

/// Czym świeci: rozmową albo pracą. Program przysyła to zdarzeniem `aura`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Glow {
    Listen,
    Think,
    Speak,
    Idle,
    /// Asystent steruje komputerem.
    Work,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// Poświata zgasła, okno można schować (`aura_over`).
    Over,
}

/// Widok okna `aura`.
pub struct Aura {
    tell: Tell<Act>,
    aurora: Aurora,
    glow: Option<Glow>,
    /// Kiedy zgasła.
    out: Option<f64>,
}

impl Aura {
    pub fn new(tell: Tell<Act>) -> Self {
        Aura { tell, aurora: Aurora::default(), glow: None, out: None }
    }
    /// Zdarzenie `aura`; `None` gasi.
    pub fn set(&mut self, glow: Option<Glow>, cx: &mut Cx) {
        self.aurora.level.set(0.0, cx.now);
        self.out = glow.is_none().then_some(cx.now);
        self.glow = glow;
        cx.redraw();
    }
    /// Nic już nie świeci, więc okno można schować.
    pub fn is_out(&self) -> bool {
        self.glow.is_none() && self.out.is_none()
    }
    /// Zdarzenie `agent`; obchodzi ją tylko głośność.
    pub fn hear(&mut self, event: &Event, cx: &mut Cx) {
        if let Event::Level { level } = event {
            if self.glow.is_some() {
                self.aurora.level.set(*level, cx.now);
                cx.redraw();
            }
        }
    }
}

const GONE: f64 = 650.0;

impl View for Aura {
    type Msg = ();

    fn view(&mut self, cx: &mut Cx) -> Node<()> {
        let theme = theme::now();
        let size = cx.size;
        if let Some(out) = self.out {
            let left = GONE - (cx.now - out);
            if left <= 0.0 {
                self.out = None;
                (self.tell)(Act::Over);
            } else {
                cx.later(left);
            }
        }
        // Przy pracy ma tylko dać znać, że asystent steruje, a nie zasłaniać okien.
        let goal = match self.glow {
            None => 0.0,
            Some(Glow::Work) => 0.5,
            Some(_) => 1.0,
        };
        let shown = cx.enter("lit", 0.0, goal, over(600.0, OUT));
        let light = self.aurora.node(cx, size, From::Screen, shown, self.glow.is_some());
        // Świetlista krawędź, z której wszystko spływa.
        let stops = vec![(0.04, theme.glow_pink.fade(0.0)), (0.24, theme.glow_pink), (0.5, rgb(0xbfe6ff)), (0.76, theme.glow_violet), (0.96, theme.glow_violet.fade(0.0))];
        let edge = blank().at(0.0, 0.0).size(size.w, 3.0).opacity(shown).fill(Paint::Linear { from: pt(0.0, 0.5), to: pt(1.0, 0.5), stops }).layer();
        stack([light, edge]).full().off()
    }
    fn update(&mut self, _: (), _: &mut Cx) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas::{gfx::Gfx, stage::Stage};
    use std::{cell::RefCell, rc::Rc};

    #[test]
    fn it_glows_with_the_voice_goes_out_and_says_so_once() {
        let acts: Rc<RefCell<Vec<Act>>> = Rc::default();
        let heard = acts.clone();
        let mut s = Stage::new(Aura::new(Rc::new(move |act| heard.borrow_mut().push(act))), Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 900.0, h: 240.0 }, 1.0));
        s.frame(0.0);
        assert_eq!(s.due(), None, "zgaszona nie rysuje");
        s.view.hear(&Event::Level { level: 0.7 }, &mut s.cx);
        assert_eq!(s.view.aurora.level.is(), 0.0);
        s.view.set(serde_json::from_str("\"listen\"").unwrap(), &mut s.cx);
        s.view.hear(&Event::Level { level: 0.7 }, &mut s.cx);
        s.frame(10.0);
        assert!(s.due().is_some());
        for at in 1..60 {
            s.frame(at as f64 * 20.0);
        }
        assert_eq!(s.view.aurora.level.see(&mut s.cx), 0.7);
        s.view.set(None, &mut s.cx);
        s.frame(1210.0);
        s.frame(1820.0);
        assert!(acts.borrow().is_empty());
        s.frame(1831.0);
        s.frame(1900.0);
        assert_eq!((acts.borrow().len(), s.due()), (1, None));
    }

    #[test]
    fn lit_again_it_does_not_say_it_is_over() {
        let acts: Rc<RefCell<Vec<Act>>> = Rc::default();
        let heard = acts.clone();
        let mut s = Stage::new(Aura::new(Rc::new(move |act| heard.borrow_mut().push(act))), Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 900.0, h: 240.0 }, 1.0));
        for (at, glow) in [(0.0, Some(Glow::Work)), (300.0, None), (600.0, Some(Glow::Think))] {
            s.frame(at);
            s.view.set(glow, &mut s.cx);
        }
        s.frame(601.0);
        s.frame(1500.0);
        assert!(acts.borrow().is_empty());
    }
}
