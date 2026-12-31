//! Zmiana układu: półka zjeżdża za krawędź, przy której stoi, układa się od nowa, gdy nic nie widać, czeka, aż program przestawi okno,
//! i wraca już jako dok albo na odwrót, czasem przy innej krawędzi.

use super::{due, Dock, Mode, Side};
use crate::{look::Look, theme::Theme};
use canvas::{geom::Mat, stage::Cx};
use std::rc::Rc;

/// Tyle półka zjeżdża z ekranu; tyle samo jest w `src/look.rs`.
pub const LEAVE: f64 = 180.0;
/// Najdłużej tyle czekamy, aż program przestawi okna.
const PATIENCE: f64 = 900.0;
/// Okno doku rusza chwilę po pasku.
const LATE: f64 = 70.0;
/// Po tylu milisekundach od powrotu ikony są już na miejscu.
const SETTLED: f64 = 900.0;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Step {
    #[default]
    Rest,
    Out(f64),
    /// Od kiedy czeka i do kiedy jeszcze poczeka, gdy okna już stoją.
    Wait(f64, Option<f64>),
    In(f64),
}

#[derive(Default)]
pub struct Shift {
    step: Step,
    next: Option<Rc<Look>>,
    /// Numer zmiany, na którą czekamy, i tej, po której okna już stoją.
    wanted: u32,
    landed: u32,
}

impl Shift {
    /// Półki nie ma na ekranie albo właśnie z niego zjeżdża.
    pub fn away(&self) -> bool {
        self.leaves() || self.waits()
    }
    pub fn leaves(&self) -> bool {
        matches!(self.step, Step::Out(_))
    }
    /// Nic nie widać, więc wszystko staje na miejscu od razu.
    pub fn waits(&self) -> bool {
        matches!(self.step, Step::Wait(..))
    }
    /// Od kiedy ikony wyrastają.
    pub fn arrives(&self) -> Option<f64> {
        if let Step::In(since) = self.step { Some(since) } else { None }
    }
}

impl Dock {
    /// Nowy styl albo nowy układ (zdarzenie `look`). Układ z numerem w `shift` zmienia się w krokach, reszta od razu.
    pub fn look(&mut self, look: Rc<Look>, light: bool, cx: &mut Cx) {
        if self.light != light {
            self.light = light;
            self.theme = Rc::new(Theme::new(&self.style(), light));
        }
        let number = look.shift;
        self.shift.next = Some(look);
        if number > 0 && self.look.is_some() && self.mode != Mode::Hidden {
            self.shift.wanted = number;
            if !self.shift.away() {
                self.shift.step = Step::Out(cx.now);
                return;
            }
        }
        if !self.shift.leaves() {
            self.apply(cx); // zjeżdżająca półka zostaje jeszcze taka, jaka była
        }
    }

    /// Okna stoją już po zmianie o tym numerze (zdarzenie `landed`).
    pub fn landed(&mut self, number: u32) {
        self.shift.landed = self.shift.landed.max(number);
    }

    fn apply(&mut self, cx: &mut Cx) {
        let Some(look) = self.shift.next.take() else { return };
        self.theme = Rc::new(Theme::new(&look, self.light));
        self.docked = look.docked;
        self.stand(look.side());
        self.look = Some(look);
        self.arrange(&[], cx);
    }

    /// Półka staje przy innej krawędzi. To, co ustawiono wzdłuż poprzedniej, znika bez śladu.
    fn stand(&mut self, side: Side) {
        if self.side == side {
            return;
        }
        self.side = side;
        (self.cursor, self.chase, self.extra, self.lift) = (None, None, 0.0, Mat::ID);
        self.pushed.clear();
        self.label = Default::default();
        for cell in &mut self.list {
            (cell.size, cell.from, cell.ripple) = (1.0, None, None);
        }
    }

    pub(super) fn step_shift(&mut self, cx: &mut Cx) {
        let now = cx.now;
        if let Step::Out(since) = self.shift.step {
            if due(cx, since + LEAVE) {
                self.shift.step = Step::Wait(now, None);
                self.apply(cx);
            }
        }
        if let Step::Wait(since, until) = self.shift.step {
            // W czasie ostatniego czekania mogła przyjść następna zmiana.
            if self.shift.landed < self.shift.wanted && !due(cx, since + PATIENCE) {
                self.shift.step = Step::Wait(since, None);
                return;
            }
            let until = until.unwrap_or(now + LATE);
            self.shift.step = Step::Wait(since, Some(until));
            if due(cx, until) {
                self.come_back();
                self.shift.step = Step::In(now);
            }
        }
        if let Step::In(since) = self.shift.step {
            if due(cx, since + SETTLED) {
                self.shift.step = Step::Rest;
            }
        }
    }

    /// Ikony wyrastają od środka ku bokom.
    fn come_back(&mut self) {
        let middle = (self.list.iter().filter(|cell| cell.is_app()).count() as f32 - 1.0) / 2.0;
        for (i, cell) in self.list.iter_mut().filter(|cell| cell.is_app()).enumerate() {
            cell.late = (60.0 + (i as f32 - middle).abs() * 28.0).round();
        }
        self.fit(); // dok oddał miejsce przy jednej krawędzi i zajął przy innej, więc może się zmieścić inaczej
        self.report(true);
    }

    /// Kończy zmianę od razu, bez ruchu.
    pub(super) fn finish_shift(&mut self, cx: &mut Cx) {
        if self.shift.away() {
            self.apply(cx);
            self.come_back();
        }
        self.shift.step = Step::Rest;
    }
}
