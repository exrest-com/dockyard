//! Krzywa: przy ilu stopniach jaki procent obrotów.

use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;

const HEAT: RangeInclusive<u8> = 20..=100;
const POINTS: RangeInclusive<usize> = 2..=8;
/// Tyle stopni dzieli sąsiednie punkty, tak samo jak w ui/heat-curve.js.
const GAP: u8 = 3;

/// Punkty (°C, % obrotów) od najchłodniejszego.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Curve(pub Vec<(u8, u8)>);

impl Default for Curve {
    /// Poniżej 55°C karta decyduje sama i może zatrzymać wentylatory. W spoczynku miewa koło 50°C, więc próg jest
    /// wyżej, żeby nie ruszały i nie stawały w kółko.
    fn default() -> Self {
        Self(vec![(30, 10), (55, 30), (64, 45), (72, 65), (79, 88), (84, 100)])
    }
}

impl Curve {
    /// Im cieplej, tym obroty nie mogą być niższe, a punkty nie mogą stać jeden na drugim.
    pub fn is_sound(&self) -> bool {
        let points = &self.0;
        POINTS.contains(&points.len())
            && points.iter().all(|(heat, speed)| HEAT.contains(heat) && *speed <= 100)
            && points.windows(2).all(|pair| pair[0].0.saturating_add(GAP) <= pair[1].0 && pair[0].1 <= pair[1].1)
    }

    /// Między punktami obroty rosną równo, a poza nimi się nie zmieniają. Tak samo liczy ui/heat-common.js.
    pub fn at(&self, heat: u8) -> u8 {
        let points = &self.0;
        let Some(next) = points.iter().position(|(at, _)| *at >= heat) else {
            return points.last().map_or(100, |(_, speed)| *speed);
        };
        if next == 0 {
            return points[0].1;
        }
        let ((low, from), (high, to)) = (points[next - 1], points[next]);
        let part = f32::from(heat - low) / f32::from(high - low);
        (f32::from(from) + part * (f32::from(to) - f32::from(from))).round() as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_rising_curves_pass() {
        assert!(Curve::default().is_sound());
        let sound = |points: &[(u8, u8)]| Curve(points.to_vec()).is_sound();
        assert!(sound(&[(20, 0), (100, 100)]) && sound(&[(40, 50), (43, 50)]));
        for bad in [
            &[][..], &[(50, 50)], &[(50, 60), (60, 50)], &[(60, 50), (50, 60)], &[(50, 50), (52, 60)], &[(19, 0), (60, 50)],
            &[(20, 0), (101, 50)], &[(20, 0), (60, 101)], &[(254, 0), (255, 0)], &[(20, 0), (30, 0), (40, 0), (50, 0), (60, 0), (70, 0), (80, 0), (90, 0), (100, 0)],
        ] {
            assert!(!sound(bad), "{bad:?}");
        }
    }

    #[test]
    fn speed_rises_evenly_between_points() {
        let curve = Curve(vec![(40, 20), (60, 60), (80, 100)]);
        assert_eq!([0, 40, 45, 50, 60, 70, 80, 200].map(|heat| curve.at(heat)), [20, 20, 30, 40, 60, 80, 100, 100]);
    }
}
