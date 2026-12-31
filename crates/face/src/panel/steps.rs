//! Zmiana układu: pasek zjeżdża za krawędź, przy której stoi, układa się od nowa, gdy nic nie widać, czeka, aż program przestawi
//! okna, i wraca zza tej, przy której stanie.

use crate::look::Look;
use canvas::motion::Motion;
use std::rc::Rc;

/// Tyle pasek zjeżdża z ekranu; tyle samo jest w src/look.rs.
pub const LEAVE: f64 = 180.0;
/// Najdłużej tyle czekamy, aż program przestawi okna.
const PATIENCE: f64 = 900.0;
/// Po tylu wszystko stoi już na swoim miejscu.
const SETTLED: f64 = 700.0;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Step {
    #[default]
    Rest,
    Out(f64),
    Wait(f64),
    In(f64),
}

#[derive(Default)]
pub struct Steps {
    pub step: Step,
    next: Option<Rc<Look>>,
    wanted: u32,
    landed: u32,
}

impl Steps {
    /// Nowy styl. Układ z numerem zmienia się w krokach, reszta od razu: wtedy zwraca go z powrotem.
    pub fn look(&mut self, look: Rc<Look>, seen: bool, now: f64) -> Option<Rc<Look>> {
        let number = look.shift;
        if number > 0 && seen {
            self.wanted = number;
            if !matches!(self.step, Step::Out(_) | Step::Wait(_)) {
                self.step = Step::Out(now);
            }
        }
        if matches!(self.step, Step::Out(_)) {
            self.next = Some(look); // zjeżdżający pasek zostaje jeszcze taki, jaki był
            return None;
        }
        Some(look)
    }

    /// Okna stoją już po zmianie o tym numerze.
    pub fn landed(&mut self, number: u32) {
        self.landed = self.landed.max(number);
    }

    /// Zwraca styl, który ma zacząć obowiązywać w tej chwili.
    pub fn go(&mut self, motion: &mut Motion) -> Option<Rc<Look>> {
        let now = motion.now;
        let mut due = |at: f64| {
            if now < at {
                motion.later(at - now);
            }
            now >= at
        };
        let mut next = None;
        if let Step::Out(since) = self.step {
            if due(since + LEAVE) {
                (self.step, next) = (Step::Wait(now), self.next.take());
            }
        }
        if let Step::Wait(since) = self.step {
            if self.landed >= self.wanted || due(since + PATIENCE) {
                self.step = Step::In(now);
            }
        }
        if let Step::In(since) = self.step {
            if due(since + SETTLED) {
                self.step = Step::Rest;
            }
        }
        next
    }

    /// Kończy zmianę od razu, bo nikt jej nie widzi.
    pub fn finish(&mut self) -> Option<Rc<Look>> {
        self.step = Step::Rest;
        self.next.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_new_look_starts_when_nothing_is_seen() {
        let mut steps = Steps::default();
        let mut motion = Motion::default();
        let look = |shift| Rc::new(Look { shift, ..Look::default() });
        assert!(steps.look(look(0), true, 0.0).is_some());
        assert!(steps.look(look(3), false, 0.0).is_some(), "schowany pasek zmienia się od razu");
        assert!(steps.look(look(4), true, 0.0).is_none());
        let mut at = |steps: &mut Steps, now: f64| {
            motion.begin(now);
            steps.go(&mut motion).map(|look| look.shift)
        };
        assert_eq!(at(&mut steps, 100.0), None);
        assert_eq!(at(&mut steps, 180.0), Some(4));
        assert_eq!(steps.step, Step::Wait(180.0));
        steps.landed(3);
        at(&mut steps, 300.0);
        assert_eq!(steps.step, Step::Wait(180.0));
        steps.landed(4);
        at(&mut steps, 310.0);
        assert_eq!(steps.step, Step::In(310.0));
        at(&mut steps, 2000.0);
        assert_eq!(steps.step, Step::Rest);
    }
}
