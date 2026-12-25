//! Krótkie, ciche sygnały wyliczane w kodzie.

use crate::speak::Pcm;
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    /// „Słucham”: dwa dźwięki w górę.
    Listening,
    /// „Koniec”: dwa dźwięki w dół.
    Done,
}

const RATE: u32 = 16_000;
/// Ułamek pełnej głośności.
const VOLUME: f32 = 0.12;
const NOTE: usize = RATE as usize * 70 / 1000;
/// Narastanie i wyciszanie, bez których słychać trzask.
const FADE: usize = RATE as usize / 100;

impl Cue {
    pub(crate) fn pcm(self) -> Pcm {
        let notes = match self {
            Cue::Listening => [660.0, 880.0],
            Cue::Done => [880.0, 660.0],
        };
        let samples = notes
            .into_iter()
            .flat_map(|pitch: f32| {
                (0..NOTE).map(move |i| {
                    let fade = (i.min(NOTE - 1 - i) as f32 / FADE as f32).min(1.0);
                    let wave = (TAU * pitch * i as f32 / RATE as f32).sin();
                    (wave * fade * VOLUME * f32::from(i16::MAX)) as i16
                })
            })
            .collect();
        Pcm { rate: RATE, samples }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cues_are_short_quiet_and_without_clicks() {
        for cue in [Cue::Listening, Cue::Done] {
            let pcm = cue.pcm();
            assert!(pcm.samples.len() < pcm.rate as usize / 4);
            assert!(pcm.samples.iter().all(|s| s.unsigned_abs() < 4000));
            assert_eq!((pcm.samples.first(), pcm.samples.last()), (Some(&0), Some(&0)));
        }
    }
}
