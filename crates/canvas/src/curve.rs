//! Krzywe ruchu: te same, które mają arkusze stylów, więc ruch wygląda jak dotąd.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Curve {
    Linear,
    /// `cubic-bezier(x1, y1, x2, y2)`
    Bezier(f32, f32, f32, f32),
    /// `linear(…)`: miejsca (czas, wartość), rosnąco.
    Table(&'static [(f32, f32)]),
}

pub const EASE: Curve = Curve::Bezier(0.22, 1.0, 0.36, 1.0);
/// Domyślne `ease`, `ease-out` i `ease-in-out` z CSS.
pub const PLAIN: Curve = Curve::Bezier(0.25, 0.1, 0.25, 1.0);
pub const OUT: Curve = Curve::Bezier(0.0, 0.0, 0.58, 1.0);
pub const BOTH: Curve = Curve::Bezier(0.42, 0.0, 0.58, 1.0);
/// Sprężyna ikon: przeskakuje cel, cofa się i osiada.
const SPRING_AT: &[(f32, f32)] = &[(0.0, 0.0), (0.07, 0.32), (0.18, 0.93), (0.27, 1.18), (0.32, 1.22), (0.44, 1.08), (0.56, 0.97), (0.66, 0.98), (0.80, 1.01), (1.0, 1.0)];
/// Rośnięcie wyspy: raz przekracza cel o parę procent.
const GROW_AT: &[(f32, f32)] = &[
    (0.0, 0.0), (0.025, 0.018), (0.05, 0.07), (0.10, 0.239), (0.15, 0.443), (0.20, 0.641), (0.25, 0.806), (0.30, 0.927), (0.35, 1.004), (0.40, 1.044),
    (0.45, 1.056), (0.50, 1.05), (0.55, 1.036), (0.60, 1.02), (0.65, 1.007), (0.70, 0.999), (0.77, 0.995), (0.85, 0.996), (1.0, 1.0),
];

impl Curve {
    pub fn at(&self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match *self {
            Curve::Linear => t,
            Curve::Table(points) => {
                let after = points.iter().position(|p| p.0 >= t).unwrap_or(points.len() - 1).max(1);
                let ((t0, v0), (t1, v1)) = (points[after - 1], points[after]);
                v0 + (v1 - v0) * ((t - t0) / (t1 - t0)).clamp(0.0, 1.0)
            }
            Curve::Bezier(x1, y1, x2, y2) => {
                if t <= 0.0 || t >= 1.0 {
                    return t;
                }
                let of = |a: f32, b: f32, s: f32| {
                    let r = 1.0 - s;
                    3.0 * r * r * s * a + 3.0 * r * s * s * b + s * s * s
                };
                let (mut low, mut high) = (0.0f32, 1.0f32);
                for _ in 0..20 {
                    let s = (low + high) / 2.0;
                    if of(x1, x2, s) < t {
                        low = s;
                    } else {
                        high = s;
                    }
                }
                of(y1, y2, (low + high) / 2.0)
            }
        }
    }
}

/// Jak `transition`: ile trwa zmiana, po jakiej krzywej i po jakim czasie rusza (milisekundy).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Move {
    pub ms: f32,
    pub curve: Curve,
    pub late: f32,
}

pub const fn over(ms: f32, curve: Curve) -> Move {
    Move { ms, curve, late: 0.0 }
}

impl Move {
    pub const fn after(self, late: f32) -> Move {
        Move { late, ..self }
    }
}

pub const SPRING: Move = over(550.0, Curve::Table(SPRING_AT));
pub const GROW: Move = over(620.0, Curve::Table(GROW_AT));
/// Szybka zmiana tła pod kursorem.
pub const TOUCH: Move = over(120.0, PLAIN);

/// Wartość między klatkami kluczowymi `(czas, wartość)`. Jak w CSS krzywa działa w każdym odcinku osobno, a brakujący początek
/// i koniec to `rest`, czyli wygląd bez ruchu.
pub fn keys(t: f32, frames: &[(f32, f32)], curve: Curve, rest: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let mut before = (0.0, rest);
    for &(at, value) in frames {
        if t <= at {
            let span = at - before.0;
            return if span <= 0.0 { value } else { before.1 + (value - before.1) * curve.at((t - before.0) / span) };
        }
        before = (at, value);
    }
    let span = 1.0 - before.0;
    if span <= 0.0 {
        return before.1;
    }
    before.1 + (rest - before.1) * curve.at((t - before.0) / span)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_start_and_end_where_they_should() {
        for curve in [Curve::Linear, EASE, PLAIN, OUT, BOTH, SPRING.curve, GROW.curve] {
            assert_eq!((curve.at(0.0), curve.at(1.0)), (0.0, 1.0), "{curve:?}");
        }
        assert!((SPRING.curve.at(0.32) - 1.22).abs() < 1e-4);
        assert!((BOTH.at(0.5) - 0.5).abs() < 1e-3);
        assert!(EASE.at(0.2) > 0.6, "zaczyna szybko");
    }

    #[test]
    fn keyframes_leave_from_rest_and_come_back() {
        let shake = |t| keys(t, &[(0.25, -7.0), (0.55, 5.0), (0.8, -2.0)], Curve::Linear, 0.0);
        assert_eq!((shake(0.0), shake(0.25), shake(0.55), shake(1.0)), (0.0, -7.0, 5.0, 0.0));
        assert!((shake(0.4) + 1.0).abs() < 1e-4);
        assert_eq!(keys(0.5, &[(0.0, 2.0), (1.0, 4.0)], Curve::Linear, 0.0), 3.0);
    }
}
