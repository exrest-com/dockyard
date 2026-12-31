//! Asystent w rozmowie: kula z kropek. Słuchając, stroszy się od głosu, myśląc, zwija się w wirujący pierścień,
//! a mówiąc, faluje. Kropki maluje procesor, bo kilkaset osobnych kółek kosztowałoby kartę więcej niż jeden mały obrazek.

use crate::theme;
use canvas::{
    gfx::Picture,
    node::{blank, picture, Node},
    stage::Cx,
};
use std::f32::consts::TAU;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mood {
    #[default]
    Idle,
    Listen,
    Think,
    Speak,
}

/// Na szybkim monitorze 60 klatek na sekundę w zupełności wystarcza, a spokojnej kuli połowa.
const FRAME: f64 = 15.0;
const CALM: f64 = 32.0;
/// Barwy asystenta od lewej do prawej: niebieski, fiolet, róż. Te same co w poświacie.
const HUES: [[[f32; 3]; 3]; 2] = [[[92.0, 188.0, 255.0], [170.0, 128.0, 255.0], [255.0, 112.0, 184.0]], [[0.0, 122.0, 232.0], [122.0, 62.0, 224.0], [214.0, 38.0, 124.0]]];

struct Dot {
    y: f32,
    ring: f32,
    angle: f32,
    seed: f32,
    tube: f32,
}

pub struct Sphere {
    size: f32,
    dots: Vec<Dot>,
    dot: f32,
    mood: Mood,
    /// Udział każdego stanu; przenikają się, nigdy nie przeskakują.
    share: [f32; 4],
    goal: f32,
    level: f32,
    turn: f32,
    time: f32,
    before: f64,
    last: Option<(Picture, (u32, bool, Mood))>,
}

fn mix(a: f32, b: f32, share: f32) -> f32 {
    a + (b - a) * share
}
/// Do celu zbliża się tak samo szybko przy każdej liczbie klatek na sekundę.
fn reach(now: f32, goal: f32, ms: f32, pace: f32) -> f32 {
    mix(now, goal, 1.0 - (-ms / pace).exp())
}
/// Barwa dla miejsca 0–1 w poprzek kuli.
fn hue(at: f32, light: bool) -> [f32; 3] {
    let stops = &HUES[light as usize];
    let spot = at.clamp(0.0, 0.9999) * 2.0;
    let from = spot as usize;
    std::array::from_fn(|i| mix(stops[from][i], stops[from + 1][i], spot - from as f32))
}

impl Sphere {
    /// `size` to bok w pikselach logicznych, `count` liczba kropek.
    pub fn new(size: f32, count: usize) -> Self {
        // Równo rozłożone punkty na kuli (spirala Fibonacciego).
        let dots = (0..count).map(|i| {
            let y = 1.0 - 2.0 * (i as f32 + 0.5) / count as f32;
            // `tube` nie może iść w parze z kątem, bo pierścień ułożyłby się w kreski.
            Dot { y, ring: (1.0 - y * y).sqrt(), angle: (i as f64 * std::f64::consts::PI * (3.0 - 5f64.sqrt()) % std::f64::consts::TAU) as f32, seed: (i as f32 * 0.618034).fract(), tube: (i as f32 * 0.7548777).fract() * TAU }
        }).collect();
        Sphere {
            // W małej kuli kropki muszą być względnie większe.
            dot: (size / 220.0).powf(0.6) * (420.0 / count as f32).sqrt(),
            size, dots, mood: Mood::Idle, share: [1.0, 0.0, 0.0, 0.0], goal: 0.0, level: 0.0, turn: 0.0, time: 0.0, before: 0.0, last: None,
        }
    }
    pub fn mood(&mut self, mood: Mood) {
        if self.mood != mood && matches!(mood, Mood::Idle | Mood::Think) {
            self.goal = 0.0;
        }
        self.mood = mood;
    }
    pub fn level(&mut self, level: f32) {
        self.goal = level.clamp(0.0, 1.0);
    }

    pub fn node<M>(&mut self, cx: &mut Cx) -> Node<M> {
        let side = (self.size * cx.scale).round().max(1.0) as u32;
        let look = (side, theme::now().light, self.mood);
        let gone = cx.now - self.before;
        let shares = std::array::from_fn(|i| (i == self.mood as usize) as u8 as f32);
        if cx.still {
            // Bez ruchu: po jednym nieruchomym obrazie na stan.
            if self.last.as_ref().is_none_or(|last| last.1 != look) {
                self.share = shares;
                self.level = if matches!(self.mood, Mood::Listen | Mood::Speak) { 0.4 } else { 0.0 };
                self.last = Some((self.paint(side, look.1), look));
            }
        } else if self.last.as_ref().is_none_or(|last| last.1 .0 != side) || gone >= FRAME - 1.0 {
            let ms = gone.clamp(0.0, 60.0) as f32;
            self.before = cx.now;
            for (share, goal) in self.share.iter_mut().zip(shares) {
                *share = reach(*share, goal, ms, 130.0);
            }
            // Szybko w górę, spokojnie w dół.
            self.level = reach(self.level, self.goal, ms, if self.goal > self.level { 55.0 } else { 170.0 });
            self.time += ms / 1000.0;
            self.turn = (self.turn + ms / 1000.0 * (0.22 + self.share[2] * 2.1 + self.level * 0.5)) % (TAU * 5.0);
            self.last = Some((self.paint(side, look.1), look));
        }
        if !cx.still {
            let calm = self.mood == Mood::Idle && self.share[0] > 0.99;
            let left = self.before + if calm { CALM } else { FRAME } - cx.now;
            cx.later(left.max(1.0));
        }
        let Some((image, _)) = &self.last else { return blank() };
        picture(image.clone(), self.size, self.size).shrink(0.0).layer()
    }

    fn paint(&self, side: u32, light: bool) -> Picture {
        let [idle, listen, think, speak] = self.share;
        let (time, level, scale) = (self.time, self.level, side as f32 / self.size);
        let (middle, radius) = (self.size / 2.0, self.size * 0.335);
        let breath = 1.0 + (time * 1.6).sin() * 0.012 * (1.0 - think);
        let (sin, cos) = mix(0.32, 0.95, think).sin_cos();
        let mut paper = vec![[0f32; 4]; (side * side) as usize];

        // Łuna za kulą rośnie razem z głosem.
        let glow = hue(0.35 + 0.3 * (time * 0.5).sin(), light);
        let strength = (0.1 + level * 0.34 + think * 0.1) * (1.0 - idle * 0.5);
        let (from, far) = (radius * 0.3 * scale, middle * scale);
        for (at, spot) in paper.iter_mut().enumerate() {
            let (x, y) = ((at as u32 % side) as f32 + 0.5 - far, (at as u32 / side) as f32 + 0.5 - far);
            let a = strength * (1.0 - ((x * x + y * y).sqrt() - from) / (far - from)).clamp(0.0, 1.0);
            *spot = [glow[2] * a, glow[1] * a, glow[0] * a, 255.0 * a];
        }

        for dot in &self.dots {
            let around = dot.angle + self.turn;
            // Kula → pierścień: kropki spływają z niej na powierzchnię obwarzanka.
            let height = mix(dot.y, dot.tube.sin() * 0.2, think);
            let wide = mix(dot.ring, 0.93 + dot.tube.cos() * 0.2, think);
            let jump = (time * 9.0 + dot.seed * 40.0).sin().max(0.0) * level * 0.34 * listen;
            let wave = (dot.y * 7.0 - time * 6.5).sin() * (0.035 + level * 0.13) * speak;
            let out = radius * breath * (1.0 + jump + wave + level * 0.06);
            let (x, z) = (around.cos() * wide * out, around.sin() * wide * out);
            let (top, depth) = (height * out * cos - z * sin, height * out * sin + z * cos);
            let near = (depth / radius + 1.0) / 2.0; // 0 z tyłu, 1 z przodu
            let chase = (dot.angle + self.turn * 0.2 - time * 3.4).cos().max(0.0).powi(3) * think; // światło biegnące po pierścieniu
            let lit = (0.3 * idle + (jump + wave.abs()) * 3.2 + 0.6 * (1.0 - idle) + chase).min(1.0);
            let tone = hue(0.5 + x / radius * 0.5, light).map(|v| mix(if light { 40.0 } else { 236.0 }, v, lit));
            let alpha = (mix(0.12, 0.95, near) * (1.0 + chase * 0.5)).clamp(0.0, 1.0);
            let r = (self.dot * mix(0.5, 1.5, near) * (1.0 + (jump + chase * 0.5) * 0.9)).max(0.05) * scale;
            // Miękki brzeg dodaje małej kropce więcej, niż jej pole, więc tyle się jej odejmuje.
            let alpha = alpha * if r < 0.5 { 3.0 * r * r / (r + 0.5).powi(3) } else { r * r / (r * r + 1.0 / 12.0) };
            let (x, y) = ((middle + x) * scale, (middle + top) * scale);
            let ends = |at: f32| ((at - r - 1.0).max(0.0) as u32, ((at + r + 1.0).max(0.0) as u32 + 1).min(side));
            let ((left, right), (up, down)) = (ends(x), ends(y));
            for row in up..down {
                for col in left..right {
                    let (dx, dy) = (col as f32 + 0.5 - x, row as f32 + 0.5 - y);
                    let a = alpha * (r + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
                    if a > 0.0 {
                        let spot = &mut paper[(row * side + col) as usize];
                        *spot = std::array::from_fn(|i| mix(spot[i], [tone[2], tone[1], tone[0], 255.0][i], a));
                    }
                }
            }
        }
        let data = paper.iter().flatten().map(|v| (v + 0.5) as u8).collect();
        Picture::brief(side, side, data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas::{geom::Size, gfx::Gfx};
    use std::rc::Rc;

    fn cx(still: bool) -> Cx {
        let mut cx = Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 176.0, h: 176.0 }, 1.0);
        cx.motion.still = still;
        cx.motion.now = 1000.0;
        cx
    }

    #[test]
    fn it_draws_no_more_often_than_it_has_to() {
        let (mut cx, mut ball) = (cx(false), Sphere::new(176.0, 420));
        let _: Node<()> = ball.node(&mut cx);
        let first = ball.last.as_ref().unwrap().0.clone();
        cx.motion.now += 5.0;
        let _: Node<()> = ball.node(&mut cx);
        assert!(ball.last.as_ref().unwrap().0 == first, "za wcześnie na następną klatkę");
        cx.motion.now += 12.0;
        let _: Node<()> = ball.node(&mut cx);
        assert!(ball.last.as_ref().unwrap().0 != first);
    }

    #[test]
    fn moods_blend_and_the_voice_falls_slowly() {
        let (mut cx, mut ball) = (cx(false), Sphere::new(78.0, 170));
        ball.mood(Mood::Listen);
        ball.level(1.0);
        for _ in 0..30 {
            cx.motion.now += 16.0;
            let _: Node<()> = ball.node(&mut cx);
        }
        assert!(ball.share[1] > 0.95 && ball.level > 0.95);
        ball.mood(Mood::Think);
        for _ in 0..10 {
            cx.motion.now += 16.0;
            let _: Node<()> = ball.node(&mut cx);
        }
        assert!(ball.share[1] > 0.2 && ball.share[2] > 0.6 && (0.2..0.6).contains(&ball.level), "{:?} {}", ball.share, ball.level);
    }

    #[test]
    fn with_animations_off_there_is_one_picture_for_a_mood() {
        let (mut cx, mut ball) = (cx(true), Sphere::new(78.0, 170));
        let mut shot = |ball: &mut Sphere| {
            let _: Node<()> = ball.node(&mut cx);
            cx.motion.now += 500.0;
            ball.last.as_ref().unwrap().0.clone()
        };
        let first = shot(&mut ball);
        assert!(shot(&mut ball) == first);
        ball.mood(Mood::Speak);
        assert!(shot(&mut ball) != first && ball.level == 0.4);
    }
}
