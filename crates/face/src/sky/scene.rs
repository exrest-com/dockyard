//! Niebo za bieżącą pogodą w okienku: chmury płyną, pada tak mocno jak na dworze, w nocy migają gwiazdy.
//!
//! Każdy kawałek to osobna warstwa namalowana raz, a ruch to tylko jej przesunięcie i krycie, więc niczego nie maluje się od nowa.
//! Dlatego zanikanie u dołu nie jest maską na całości, tylko kryciem kawałka tam, gdzie właśnie jest.

use super::{describe, sway, turn, Inks, Kind};
use crate::theme;
use canvas::{
    curve::{keys, Curve, BOTH},
    geom::{pt, Mat, Size},
    gfx::Paint,
    node::{blank, Id, Node},
    stage::Cx,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum What {
    Shine,
    Spark,
    Puff,
    Haze,
    Rain,
    Snow,
    Lightning,
}

/// Kawałek nieba: miejsce w częściach całości i `t`, od którego zależy rozmiar, tempo i początek ruchu.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Bit {
    what: What,
    x: f32,
    y: f32,
    t: f32,
}

/// Rozrzut bez losowania: kolejne wielokrotności takich liczb nigdy nie układają się w rzędy.
fn many(what: What, count: usize) -> impl Iterator<Item = Bit> {
    (0..count).map(move |i| {
        let spread = |step: f64, grain: f64| ((((i + 1) as f64 * step) % 1.0) * grain).round() as f32 / grain as f32;
        Bit { what, x: spread(0.7549, 1000.0), y: spread(0.5698, 1000.0), t: spread(0.618, 100.0) }
    })
}

fn bits(kind: Kind, force: u8, day: bool) -> Vec<Bit> {
    use What::*;
    let falls = force as usize * 12;
    let list: &[(What, usize)] = match kind {
        Kind::Clear if day => &[(Shine, 1)],
        Kind::Clear => &[(Spark, 16)],
        Kind::Partly if day => &[(Shine, 1), (Puff, 2)],
        Kind::Partly => &[(Spark, 9), (Puff, 2)],
        Kind::Cloudy => &[(Puff, 4)],
        Kind::Fog => &[(Haze, 4)],
        Kind::Rain => &[(Puff, 3), (Rain, falls)],
        Kind::Snow => &[(Puff, 3), (Snow, falls)],
        Kind::Storm => &[(Puff, 3), (Rain, 36), (Lightning, 1)],
    };
    list.iter().flat_map(|(what, count)| many(*what, *count)).collect()
}

/// Gdzie kawałek jest w chwili `t`, jak duży i jak mocno go widać. `None`, gdy animacje są wyłączone: krople i płatki stałyby wtedy
/// w jednym rzędzie u góry, więc ich nie ma.
struct Pose {
    x: f32,
    y: f32,
    size: Size,
    mat: Mat,
    opacity: f32,
}

fn pose(bit: Bit, whole: Size, now: Option<f64>) -> Option<Pose> {
    let Bit { what, x, y, t } = bit;
    let (left, top) = (x * whole.w, y * whole.h);
    let size = |w: f32, h: f32| Size { w, h };
    let ahead = |ms: f64| t as f64 * ms;
    let float = |ms: f64| Mat::shift(now.map_or(0.0, |now| -46.0 + 98.0 * sway(now + ahead(ms), ms, false)), 0.0);
    let fall = |x: f32, y: f32, size: Size, ms: f64, first: f64, opacity: f32, way: &dyn Fn(f32) -> (f32, f32)| {
        now.map(|now| {
            let (dx, dy) = way(turn(now, ms, first));
            // Na dole kropla jest niewidoczna, ale nie znika: znikająca byłaby co chwilę malowana od nowa.
            Pose { x, y, size, mat: Mat::shift(dx, dy), opacity: (opacity * left_of(y + dy + size.h / 2.0, whole.h)).max(0.001) }
        })
    };
    match what {
        What::Shine => {
            let near = now.map_or(1.0, |now| sway(now, 6000.0, false));
            let scale = 0.9 + 0.1 * near;
            Some(Pose { x: -60.0, y: -70.0, size: size(260.0, 260.0), mat: Mat::scale(scale, scale), opacity: 0.75 + 0.25 * near })
        }
        What::Spark => {
            let blink = now.map_or(1.0, |now| keys(turn(now, 3400.0, ahead(3400.0)), &[(0.5, 0.15)], BOTH, 1.0));
            Some(Pose { x: left, y: top * 0.8, size: size(2.0, 2.0), mat: Mat::ID, opacity: blink * left_of(top * 0.8 + 1.0, whole.h) })
        }
        What::Puff => Some(Pose { x: left - 90.0, y: top * 0.5 - 30.0, size: size(210.0, 90.0), mat: float(17_000.0), opacity: 1.0 }),
        What::Haze => Some(Pose { x: -0.2 * whole.w, y: top, size: size(1.4 * whole.w, 46.0), mat: float(13_000.0), opacity: 1.0 }),
        What::Rain => fall(left * 1.12, -18.0, size(1.5, 15.0), 750.0 + ahead(500.0), ahead(7000.0), 0.25 + t * 0.4, &|k| (-26.0 * k, 214.0 * k)),
        What::Snow => {
            let side = 2.0 + t * 3.0;
            let way = |k: f32| {
                let at = |frames: &[(f32, f32)]| keys(k, frames, Curve::Linear, 0.0);
                (at(&[(0.0, 0.0), (0.25, 9.0), (0.5, -5.0), (0.75, 8.0), (1.0, -3.0)]), at(&[(0.0, 0.0), (0.25, 50.0), (0.5, 100.0), (0.75, 150.0), (1.0, 204.0)]))
            };
            fall(left, -8.0, size(side, side), 5000.0 + ahead(4000.0), ahead(31_000.0), 0.3 + t * 0.45, &way)
        }
        What::Lightning => {
            let frames = [(0.0, 0.0), (0.6, 0.0), (0.61, 1.0), (0.63, 0.0), (0.65, 1.0), (0.68, 0.0), (1.0, 0.0)];
            now.map(|now| Pose { x: 0.0, y: 0.0, size: whole, mat: Mat::ID, opacity: keys(turn(now, 7000.0, 0.0), &frames, Curve::Linear, 0.0) })
        }
    }
}

/// Niebo zanika ku dołowi od 55% swojej wysokości.
const FADES: f32 = 0.55;

/// Ile z kawałka zostaje na tej wysokości.
fn left_of(y: f32, high: f32) -> f32 {
    ((1.0 - y / high) / (1.0 - FADES)).clamp(0.0, 1.0)
}

/// To samo jako maska kawałka, który sięga od `y` na `tall` w dół i nie rusza się w pionie.
fn fade(y: f32, tall: f32, high: f32) -> Option<Paint> {
    let at = |part: f32| (part * high - y) / tall;
    let white = canvas::color::white(1.0);
    (y + tall > high * FADES).then(|| Paint::Linear { from: pt(0.0, at(FADES)), to: pt(0.0, at(1.0)), stops: vec![(0.0, white), (1.0, white.alpha(0.0))] })
}

fn paint(what: What, inks: Inks) -> Paint {
    let radial = |w: f32, h: f32, color: canvas::color::Color| Paint::Radial { at: pt(0.5, 0.5), r: Size { w, h }, stops: vec![(0.0, color), (1.0, color.alpha(0.0))] };
    let down = |stops| Paint::Linear { from: pt(0.0, 0.0), to: pt(0.0, 1.0), stops };
    match what {
        // Koło sięga rogów kwadratu, a kończy się w 66% tej drogi.
        What::Shine => radial(0.66 * std::f32::consts::FRAC_1_SQRT_2, 0.66 * std::f32::consts::FRAC_1_SQRT_2, inks.sun.fade(0.34)),
        What::Puff => radial(0.5, 0.5, inks.cloud.fade(0.13)),
        What::Haze => {
            let mist = inks.cloud.fade(0.13);
            down(vec![(0.0, mist.alpha(0.0)), (0.5, mist), (1.0, mist.alpha(0.0))])
        }
        What::Rain => down(vec![(0.0, inks.rain.alpha(0.0)), (1.0, inks.rain)]),
        What::Lightning => down(vec![(0.0, inks.cloud.fade(0.42)), (1.0, inks.cloud.alpha(0.0))]),
        What::Spark | What::Snow => inks.text.into(),
    }
}

/// Niebo o takim rozmiarze, przycięte do rogów `round`. `moving=false` to okienko zamknięte: nic się nie rusza i nic nie prosi o klatkę.
/// Leży w swoich warstwach, więc to, co ma być nad nim, też musi mieć własną.
pub fn scene<M: 'static>(cx: &mut Cx, id: impl Into<Id>, code: i64, day: bool, whole: Size, round: f32, moving: bool) -> Node<M> {
    let id: Id = id.into();
    let sight = describe(code);
    let now = if cx.still {
        None
    } else {
        let now = cx.age(id.of(("scene", sight.kind as usize * 8 + sight.force as usize * 2 + day as usize)));
        if moving {
            // Krople i płatki lecą szybko, a chmury i światło prawie stoją.
            cx.later(if matches!(sight.kind, Kind::Rain | Kind::Snow | Kind::Storm) { 16.0 } else { 60.0 });
        }
        Some(now)
    };
    let inks = Inks::of(&theme::now());
    let list = bits(sight.kind, sight.force, day).into_iter().enumerate().filter_map(|(i, bit)| {
        let pose = pose(bit, whole, now).filter(|pose| pose.opacity > 0.0)?;
        let node = blank().id(id.of(i)).at(pose.x, pose.y).size(pose.size.w, pose.size.h).round(pose.size.w.min(pose.size.h) / 2.0).fill(paint(bit.what, inks));
        let node = if matches!(bit.what, What::Rain | What::Snow | What::Spark) { node } else { node.round(0.0).with(fade(pose.y, pose.size.h, whole.h), |node, mask| node.mask(mask)) };
        Some(node.mat(pose.mat).opacity(pose.opacity).layer())
    });
    blank().size(whole.w, whole.h).round(round).clip().off().kids(list)
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas::{gfx::Gfx, stage::{Stage, View}};
    use std::rc::Rc;

    const WHOLE: Size = Size { w: 358.0, h: 190.0 };

    fn count(kind: Kind, force: u8, day: bool, what: What) -> usize {
        bits(kind, force, day).iter().filter(|bit| bit.what == what).count()
    }

    #[test]
    fn it_falls_as_hard_as_outside() {
        assert_eq!((count(Kind::Rain, 1, true, What::Rain), count(Kind::Rain, 3, true, What::Rain), count(Kind::Snow, 2, false, What::Snow)), (12, 36, 24));
        assert_eq!((count(Kind::Clear, 0, true, What::Shine), count(Kind::Clear, 0, false, What::Spark), count(Kind::Partly, 0, false, What::Spark)), (1, 16, 9));
        assert_eq!(count(Kind::Storm, 3, true, What::Lightning), 1);
        let second = bits(Kind::Clear, 0, false)[1];
        assert_eq!((second.x, second.y, second.t), (0.51, 0.14, 0.24), "ten sam rozrzut co na stronie");
    }

    #[test]
    fn a_drop_falls_through_and_fades_near_the_bottom() {
        let drop = Bit { what: What::Rain, x: 0.5, y: 0.0, t: 0.0 };
        let at = |now: f64| pose(drop, WHOLE, Some(now)).unwrap();
        assert_eq!((at(0.0).mat, at(0.0).opacity), (Mat::shift(0.0, 0.0), 0.25));
        assert!((at(375.0).mat.x + 13.0).abs() < 1e-3 && (at(375.0).mat.y - 107.0).abs() < 1e-3);
        assert!(at(600.0).opacity < 0.1 && at(740.0).opacity == 0.001, "na dole jej nie widać, ale jest");
        assert!(pose(drop, WHOLE, None).is_none(), "bez animacji nie ma kropel");
        assert!(pose(Bit { what: What::Puff, ..drop }, WHOLE, None).is_some_and(|pose| pose.mat == Mat::ID), "chmury zostają i stoją");
    }

    struct One(bool);
    impl View for One {
        type Msg = ();
        fn view(&mut self, cx: &mut Cx) -> Node<()> {
            blank().full().kid(scene(cx, "sky", 65, true, WHOLE, 21.0, self.0))
        }
        fn update(&mut self, _: (), _: &mut Cx) {}
    }

    #[test]
    fn a_closed_popup_and_turned_off_animations_ask_for_nothing() {
        let stage = |moving: bool, still: bool| {
            let mut stage = Stage::new(One(moving), Cx::new(Rc::new(Gfx::new().unwrap()), WHOLE, 1.0));
            stage.cx.motion.still = still;
            stage.frame(100.0);
            stage
        };
        assert_eq!(stage(true, false).due(), Some(116.0));
        assert_eq!((stage(false, false).due(), stage(true, true).due()), (None, None));
        assert_eq!(stage(true, true).root.count(), 4, "z całej ulewy zostają trzy chmury");
        let mut rain = stage(true, false);
        let whole = rain.root.count();
        for i in 1..60 {
            rain.frame(100.0 + i as f64 * 16.0);
            assert_eq!(rain.root.count(), whole, "krople nie znikają i nie wracają");
        }
    }
}
