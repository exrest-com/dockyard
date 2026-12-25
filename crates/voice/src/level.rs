//! Głośność od 0 do 1, w tej samej skali dla mikrofonu i dla naszego głosu.

use std::collections::VecDeque;

/// Tyle pomiarów na sekundę dźwięku.
pub(crate) const PER_SECOND: u32 = 25;

/// Z sumy kwadratów `count` próbek od -1 do 1.
pub(crate) fn loudness(energy: f32, count: usize) -> f32 {
    let decibels = 10.0 * (energy / count.max(1) as f32).max(1e-10).log10();
    ((decibels + 55.0) / 45.0).clamp(0.0, 1.0)
}

/// Głośność oddanego dźwięku, podawana dopiero wtedy, gdy naprawdę go słychać.
#[derive(Default)]
pub(crate) struct Meter {
    written: u64,
    energy: f32,
    count: usize,
    /// Do której próbki sięga pomiar i ile wyniósł.
    ahead: VecDeque<(u64, f32)>,
}

impl Meter {
    pub fn add(&mut self, samples: &[i16], rate: u32) {
        let every = (rate / PER_SECOND) as usize;
        for &sample in samples {
            self.written += 1;
            self.energy += (f32::from(sample) / 32768.0).powi(2);
            self.count += 1;
            if self.count >= every {
                self.ahead.push_back((self.written, loudness(self.energy, self.count)));
                (self.energy, self.count) = (0.0, 0);
            }
        }
    }

    /// Dźwięk, który nie jest mową, np. sygnał.
    pub fn skip(&mut self, samples: usize) {
        self.written += samples as u64;
    }

    /// Najnowszy pomiar, który już wybrzmiał; `waiting` próbek czeka jeszcze w głośniku.
    pub fn heard(&mut self, waiting: u32) -> Option<f32> {
        let played = self.written.saturating_sub(waiting.into());
        let mut last = None;
        while self.ahead.front().is_some_and(|(end, _)| *end <= played) {
            last = self.ahead.pop_front().map(|(_, level)| level);
        }
        last
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_directions_share_one_scale() {
        assert_eq!(loudness(0.0, 640), 0.0);
        assert_eq!(loudness(640.0, 640), 1.0);
        let mut meter = Meter::default();
        meter.add(&[3277; 640], 16_000);
        let ours = meter.heard(0).unwrap();
        assert!((ours - loudness(640.0 * 0.1 * 0.1, 640)).abs() < 0.01, "{ours}");
    }

    #[test]
    fn level_waits_until_the_sound_is_heard() {
        let mut meter = Meter::default();
        meter.skip(100);
        meter.add(&[8000; 1280], 16_000);
        assert_eq!(meter.heard(1000), None);
        assert!(meter.heard(640).is_some());
        assert_eq!(meter.heard(640), None, "każdy pomiar podajemy raz");
        assert!(meter.heard(0).is_some());
    }
}
