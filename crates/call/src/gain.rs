//! Mikrofony bywają ciche. Mowa ma docierać podobnie głośno z każdego, a szum ma zostać szumem.

/// Tak głośna ma być mowa (średnia z 20 ms).
const AIM: f32 = 0.09;
/// Cichsze niż to nie jest mową i niczego nie zmienia.
const NOISE: f32 = 0.004;
const MOST: f32 = 8.0;

pub struct Gain(f32);

impl Gain {
    pub fn new() -> Self {
        Gain(2.0)
    }

    /// Jedna paczka (20 ms), na miejscu.
    pub fn apply(&mut self, samples: &mut [f32]) {
        let before = self.0;
        let loud = level(samples);
        if loud > NOISE {
            let wish = (AIM / loud).clamp(1.0, MOST);
            // W dół od razu, w górę powoli: przerwa po krzyku nie ma podnosić szumu.
            self.0 += (wish - self.0) * if wish < self.0 { 0.2 } else { 0.02 };
        }
        let count = samples.len().max(1) as f32;
        for (at, sample) in samples.iter_mut().enumerate() {
            let gain = before + (self.0 - before) * at as f32 / count;
            *sample = soft(*sample * gain);
        }
    }
}

/// Nad 0,8 dźwięk zgina się zamiast trzaskać.
fn soft(v: f32) -> f32 {
    let over = v.abs() - 0.8;
    if over <= 0.0 { v } else { (0.8 + 0.2 * (over / 0.2).tanh()).copysign(v) }
}

/// Średnia głośność.
pub fn level(samples: &[f32]) -> f32 {
    (samples.iter().map(|v| v * v).sum::<f32>() / samples.len().max(1) as f32).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn speech(loud: f32) -> Vec<f32> {
        (0..320).map(|i| loud * std::f32::consts::SQRT_2 * (i as f32 * 0.1).sin()).collect()
    }

    fn after(gain: &mut Gain, loud: f32, times: usize) -> f32 {
        (0..times).map(|_| {
            let mut frame = speech(loud);
            gain.apply(&mut frame);
            level(&frame)
        }).last().unwrap()
    }

    #[test]
    fn quiet_and_loud_speech_come_out_alike() {
        let mut gain = Gain::new();
        assert!((after(&mut gain, 0.02, 300) - AIM).abs() < 0.01);
        assert!((after(&mut gain, 0.2, 60) - 0.2).abs() < 0.01, "głośnej nie ścisza");
        assert!(after(&mut gain, 0.002, 300) < 0.01, "szum zostaje szumem");
    }

    #[test]
    fn nothing_goes_past_full_scale() {
        let mut gain = Gain(8.0);
        let mut frame = speech(0.6);
        gain.apply(&mut frame);
        assert!(frame.iter().all(|v| v.abs() <= 1.0));
    }
}
