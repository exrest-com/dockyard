//! Ułożenie ikony w jej miejscu i ruchy, które na chwilę je przejmują.

use crate::look::Side;
use canvas::{
    curve::{keys, Curve, EASE, OUT},
    geom::Mat,
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pose {
    pub x: f32,
    pub y: f32,
    pub sx: f32,
    pub sy: f32,
    /// Stopnie.
    pub turn: f32,
}

pub const REST: Pose = Pose { x: 0.0, y: 0.0, sx: 1.0, sy: 1.0, turn: 0.0 };

pub fn pose((x, y): (f32, f32), size: f32) -> Pose {
    Pose { x, y, sx: size, sy: size, turn: 0.0 }
}

impl Pose {
    /// Najpierw obrót, potem wielkość, na końcu przesunięcie.
    pub fn mat(&self) -> Mat {
        Mat::turn(self.turn).then(&Mat::scale(self.sx, self.sy)).then(&Mat::shift(self.x, self.y))
    }
    /// Najwyżej przesunięta: obraz można pokazać piksel w piksel.
    pub fn flat(&self) -> bool {
        self.sx == 1.0 && self.sy == 1.0 && self.turn == 0.0
    }
    fn squeeze(self, side: Side, long: f32, thick: f32) -> Self {
        let (sx, sy) = if side.upright() { (thick, long) } else { (long, thick) };
        Pose { sx, sy, ..self }
    }
}

/// Klatki kluczowe całego ułożenia; bez początku i końca wychodzi z `rest` i do niego wraca.
pub fn along(t: f32, frames: &[(f32, Pose)], curve: Curve, rest: Pose) -> Pose {
    let one = |part: fn(&Pose) -> f32| keys(t, &frames.iter().map(|(at, pose)| (*at, part(pose))).collect::<Vec<_>>(), curve, part(&rest));
    Pose { x: one(|p| p.x), y: one(|p| p.y), sx: one(|p| p.sx), sy: one(|p| p.sy), turn: one(|p| p.turn) }
}

/// Co ikona właśnie robi. Naraz tylko jedno; dalsze na liście wypiera wcześniejsze.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Play {
    /// Kołysze się pod wskaźnikiem.
    Jiggle,
    /// Podskakuje, bo ją kliknięto albo już tu była.
    Hop,
    /// Kosz przysiada po połknięciu plików.
    Gulp,
    /// Spada na półkę, przysiada i się odbija.
    Land,
    /// Wyrasta po zmianie układu, z takim opóźnieniem.
    Arrive(f32),
}

/// Tak długo pamięta się o ruchu, choć sam trwa krócej: w tym czasie ikona się nie kołysze.
pub const KEPT: f64 = 900.0;

impl Play {
    /// Kiedy ruch się kończy, licząc z opóźnieniem.
    pub fn long(self) -> f32 {
        match self {
            Play::Jiggle => 500.0,
            Play::Hop => 450.0,
            Play::Gulp => 550.0,
            Play::Land => 620.0,
            Play::Arrive(late) => 500.0 + late,
        }
    }

    /// Ułożenie i krycie po `ms` milisekundach. `rest` to ułożenie bez tego ruchu.
    pub fn at(self, ms: f32, side: Side, rest: Pose) -> (Pose, f32) {
        if ms >= self.long() {
            return (rest, 1.0);
        }
        let step = |deep: f32, size: f32| pose(side.deep(deep), size);
        match self {
            Play::Jiggle => {
                let turn = keys(ms / 500.0, &[(0.25, -7.0), (0.55, 5.0), (0.8, -2.0)], OUT, 0.0);
                // Obrót jest osobno i działa po całej reszcie, więc obraca też przesunięcie.
                let (sin, cos) = turn.to_radians().sin_cos();
                (Pose { x: rest.x * cos - rest.y * sin, y: rest.x * sin + rest.y * cos, turn: rest.turn + turn, ..rest }, 1.0)
            }
            Play::Hop => (along(ms / 450.0, &[(0.35, step(9.0, 1.0))], EASE, rest), 1.0),
            Play::Gulp => {
                let frames = [(0.3, Pose { sx: 1.1, sy: 0.84, ..pose((0.0, 3.0), 1.0) }), (0.65, Pose { sx: 0.95, sy: 1.07, ..pose((0.0, -5.0), 1.0) })];
                (if ms < 50.0 { rest } else { along((ms - 50.0) / 500.0, &frames, EASE, rest) }, 1.0)
            }
            Play::Land => {
                const FALL: Curve = Curve::Bezier(0.3, 0.7, 0.3, 1.0);
                let frames = [
                    (0.0, Pose { turn: -7.0, ..step(46.0, 1.35) }),
                    (0.45, step(-4.0, 1.0).squeeze(side, 1.12, 0.8)),
                    (0.65, step(8.0, 1.0).squeeze(side, 0.96, 1.06)),
                    (0.83, step(-1.0, 1.0).squeeze(side, 1.03, 0.96)),
                    (1.0, REST),
                ];
                let t = ms / 620.0;
                (along(t, &frames, FALL, rest), keys(t, &[(0.0, 0.0), (0.2, 1.0)], FALL, 1.0))
            }
            Play::Arrive(late) => {
                let t = ((ms - late) / 500.0).max(0.0);
                (along(t, &[(0.0, step(-24.0, 0.4))], EASE, rest), keys(t, &[(0.0, 0.0)], EASE, 1.0))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_landing_comes_from_inside_the_screen_and_settles() {
        for side in [Side::Bottom, Side::Left, Side::Right] {
            let at = |ms| Play::Land.at(ms, side, REST);
            let (first, seen) = at(0.0);
            assert_eq!(((first.x, first.y), first.turn, seen), (side.deep(46.0), -7.0, 0.0));
            let (low, seen) = at(0.45 * 620.0);
            let (long, thick) = if side.upright() { (low.sy, low.sx) } else { (low.sx, low.sy) };
            assert!((long - 1.12).abs() < 1e-3 && (thick - 0.8).abs() < 1e-3 && seen == 1.0, "{low:?}");
            assert_eq!(at(620.0), (REST, 1.0));
        }
    }

    #[test]
    fn a_hop_starts_and_ends_where_the_icon_is() {
        let raised = pose((0.0, -2.0), 1.2);
        assert_eq!(Play::Hop.at(0.0, Side::Bottom, raised).0, raised);
        let top = Play::Hop.at(0.35 * 450.0, Side::Bottom, raised).0;
        assert!((top.y + 9.0).abs() < 1e-3 && (top.sx - 1.0).abs() < 1e-3);
        assert_eq!(Play::Hop.at(450.0, Side::Bottom, raised).0, raised);
        assert_eq!(Play::Gulp.at(20.0, Side::Bottom, REST).0, REST, "kosz chwilę czeka");
    }

    #[test]
    fn those_who_arrive_later_wait_unseen() {
        let (early, late) = (Play::Arrive(60.0).at(200.0, Side::Bottom, REST), Play::Arrive(300.0).at(200.0, Side::Bottom, REST));
        assert!(early.1 > 0.5 && late == (pose((0.0, 24.0), 0.4), 0.0), "{early:?} {late:?}");
    }
}
