//! Kółko myszy nad paskiem zmienia głośność. W drodze jest najwyżej jedno polecenie, a ruchy z tego czasu idą razem jako następne.

/// Tyle po ostatnim ruchu widać głośność zamiast zwykłej treści.
const LINGER: f64 = 1200.0;

#[derive(Default, Debug)]
pub struct Wheel {
    /// Ułamek procentu, który czeka na następny ruch.
    rest: f32,
    /// Ruch, który jeszcze nie poszedł.
    turn: i32,
    sending: bool,
    until: f64,
}

impl Wheel {
    /// Ząbek to 2%; gładzik daje drobniejsze ruchy. Zwraca, o ile zmienić teraz.
    pub fn roll(&mut self, notches: f32, now: f64) -> Option<i32> {
        self.rest += notches * 2.0;
        let by = self.rest.trunc();
        self.rest -= by;
        if by == 0.0 {
            return None;
        }
        self.turn += by as i32;
        self.until = now + LINGER;
        self.next()
    }

    fn next(&mut self) -> Option<i32> {
        if self.sending || self.turn == 0 {
            return None;
        }
        self.sending = true;
        Some(std::mem::take(&mut self.turn).clamp(-100, 100))
    }

    /// Poprzednie polecenie doszło; zwraca następne.
    pub fn sent(&mut self) -> Option<i32> {
        self.sending = false;
        self.next()
    }

    /// Kto klika, chce już przycisków, a nie głośności.
    pub fn settle(&mut self) {
        self.until = 0.0;
    }

    /// Porzuca ruchy jeszcze niewysłane, bo były dla kogoś innego.
    pub fn drop(&mut self) {
        self.turn = 0;
    }

    /// Czy widać głośność. Pilnuje też klatki, w której ma zniknąć.
    pub fn turning(&self, motion: &mut canvas::motion::Motion) -> bool {
        let left = self.until - motion.now;
        if left > 0.0 {
            motion.later(left);
        }
        left > 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_order_travels_and_the_rest_waits() {
        let mut wheel = Wheel::default();
        assert_eq!(wheel.roll(1.0, 0.0), Some(2));
        assert_eq!((wheel.roll(1.0, 1.0), wheel.roll(2.0, 2.0)), (None, None));
        assert_eq!(wheel.sent(), Some(6));
        assert_eq!(wheel.sent(), None);
        assert_eq!(wheel.roll(-1.0, 3.0), Some(-2));
    }

    #[test]
    fn small_moves_add_up() {
        let mut wheel = Wheel::default();
        assert_eq!(wheel.roll(0.2, 0.0), None);
        assert_eq!(wheel.roll(0.2, 0.0), None);
        assert_eq!(wheel.roll(0.2, 0.0), Some(1));
    }
}
