//! Tnie ciągły dźwięk na wypowiedzi według tego, gdzie [`crate::Detector`] słyszy mowę.

use crate::engine::{RATE, WINDOW};
use std::collections::VecDeque;

/// Tyle dźwięku sprzed wykrycia mowy dokładamy, żeby nie zgubić pierwszej głoski. Z połową tego
/// rozpoznawanie myliło się wyraźnie częściej.
const PREROLL: usize = RATE as usize;
/// Kolejne okna z mową, które rozpoczynają wypowiedź; pojedyncze to zwykle stuknięcie.
pub(crate) const ONSET: usize = 3;
/// Krótsze niż ok. 0,2 s to nie słowo.
const MIN_VOICED: usize = 6;

pub(crate) enum Step {
    Nothing,
    Started,
    /// Puste, gdy mowy było za mało, by coś w niej rozpoznawać.
    Ended(Vec<f32>),
}

#[derive(Default)]
pub(crate) struct Segmenter {
    before: VecDeque<f32>,
    audio: Vec<f32>,
    active: bool,
    onset: usize,
    voiced: usize,
    silent: usize,
    /// `voiced` ostatnio skończonej wypowiedzi.
    spoken: usize,
}

impl Segmenter {
    pub fn push(&mut self, window: &[f32], speech: bool, end_ms: usize, max_ms: usize) -> Step {
        let samples = |ms: usize| ms * RATE as usize / 1000;
        if !self.active {
            self.before.extend(window);
            let excess = self.before.len().saturating_sub(PREROLL);
            self.before.drain(..excess);
            self.onset = if speech { self.onset + 1 } else { 0 };
            if self.onset < ONSET {
                return Step::Nothing;
            }
            self.active = true;
            self.voiced = self.onset;
            self.silent = 0;
            self.audio = self.before.drain(..).collect();
            return Step::Started;
        }
        self.audio.extend_from_slice(window);
        if speech {
            self.voiced += 1;
            self.silent = 0;
        } else {
            self.silent += WINDOW;
        }
        if self.silent >= samples(end_ms) || self.audio.len() >= samples(max_ms) {
            return Step::Ended(self.take());
        }
        Step::Nothing
    }

    /// Dźwięk trwającej wypowiedzi.
    pub fn current(&self) -> Option<&[f32]> {
        self.active.then_some(&self.audio[..])
    }

    /// Od tylu próbek trwająca wypowiedź milczy.
    pub fn silent(&self) -> usize {
        self.silent
    }

    /// Ile okien z mową miała ostatnio skończona wypowiedź.
    pub fn spoken(&self) -> usize {
        self.spoken
    }

    /// Kończy wypowiedź od razu, bez czekania na ciszę.
    pub fn flush(&mut self) -> Option<Vec<f32>> {
        self.active.then(|| self.take())
    }

    pub fn reset(&mut self) {
        *self = Segmenter::default();
    }

    fn take(&mut self) -> Vec<f32> {
        let audio = std::mem::take(&mut self.audio);
        let voiced = self.voiced;
        let enough = voiced >= MIN_VOICED;
        self.reset();
        self.spoken = voiced;
        if enough {
            audio
        } else {
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(pattern: &[(bool, usize)]) -> (usize, Vec<usize>) {
        let mut segmenter = Segmenter::default();
        let (mut started, mut ended) = (0, Vec::new());
        for &(speech, windows) in pattern {
            for _ in 0..windows {
                match segmenter.push(&[0.0; WINDOW], speech, 700, 20_000) {
                    Step::Started => started += 1,
                    Step::Ended(audio) => ended.push(audio.len()),
                    Step::Nothing => {}
                }
            }
        }
        (started, ended)
    }

    #[test]
    fn ends_after_silence() {
        let (started, ended) = run(&[(false, 40), (true, 30), (false, 10), (true, 10), (false, 30)]);
        assert_eq!(started, 1, "krótka przerwa nie dzieli wypowiedzi");
        assert_eq!(ended.len(), 1);
        assert!(ended[0] >= 40 * WINDOW + PREROLL - 3 * WINDOW);
    }

    #[test]
    fn clicks_are_ignored() {
        assert_eq!(run(&[(true, 2), (false, 50)]), (0, vec![]));
        assert_eq!(run(&[(true, 4), (false, 50)]), (1, vec![0]));
    }

    #[test]
    fn endless_speech_is_cut() {
        let (started, ended) = run(&[(true, 1500)]);
        assert_eq!(ended.len(), 2);
        assert_eq!(started, 3);
    }
}
