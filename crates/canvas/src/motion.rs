//! Ruch: wartości, które dochodzą do celu po krzywej, i zegar. Widok mówi w każdej klatce, dokąd wartość zmierza, a dostaje ją taką,
//! jaka jest teraz. Kto niczego nie rusza, ten nie prosi o następną klatkę i program śpi.

use crate::{
    color::Color,
    curve::{over, Curve, Move},
    node::Id,
};
use std::collections::HashMap;

struct Way {
    from: [f32; 4],
    to: [f32; 4],
    start: f64,
    how: Move,
    /// Ile obrazów ma cała droga; zero to nowy w każdej klatce.
    count: u32,
    seen: u64,
}

struct Mark {
    value: u64,
    start: Option<f64>,
    seen: u64,
}

#[derive(Default)]
pub struct Motion {
    /// Czas tej klatki w milisekundach.
    pub now: f64,
    /// Człowiek wyłączył animacje w systemie.
    pub still: bool,
    ways: HashMap<Id, Way>,
    marks: HashMap<Id, Mark>,
    turn: u64,
    next: Option<f64>,
}

impl Way {
    fn at(&self, now: f64) -> ([f32; 4], bool) {
        let step = self.how.ms as f64 / self.count as f64;
        let gone = if self.count > 0 { ((now - self.start) / step + 1e-3).floor() * step } else { now - self.start };
        let t = gone as f32 - self.how.late;
        if t >= self.how.ms - if self.count > 0 { 0.01 } else { 0.0 } {
            return (self.to, true);
        }
        let k = self.how.curve.at(t / self.how.ms);
        (std::array::from_fn(|i| self.from[i] + (self.to[i] - self.from[i]) * k), false)
    }
}

impl Motion {
    /// Zaczyna klatkę.
    pub fn begin(&mut self, now: f64) {
        self.now = now;
        self.turn += 1;
        self.next = None;
    }

    /// Kończy klatkę i oddaje czas następnej. Zapomina to, o co nikt w niej nie pytał.
    pub fn end(&mut self) -> Option<f64> {
        let turn = self.turn;
        self.ways.retain(|_, way| way.seen == turn);
        self.marks.retain(|_, mark| mark.seen == turn);
        self.next
    }

    /// Następna klatka od razu.
    pub fn soon(&mut self) {
        self.next = Some(self.now);
    }

    /// Następna klatka najpóźniej za tyle milisekund.
    pub fn later(&mut self, ms: f64) {
        let at = self.now + ms;
        self.next = Some(self.next.map_or(at, |next| next.min(at)));
    }

    fn go(&mut self, key: Id, first: [f32; 4], to: [f32; 4], how: Move) -> [f32; 4] {
        let (now, turn) = (self.now, self.turn);
        let way = self.ways.entry(key).or_insert(Way { from: first, to: first, start: f64::NEG_INFINITY, how, count: 0, seen: turn });
        way.seen = turn;
        if way.to != to {
            way.from = way.at(now).0;
            (way.to, way.start, way.how, way.count) = (to, now, how, 0);
        }
        if self.still {
            way.start = f64::NEG_INFINITY;
            return to;
        }
        let (value, done) = way.at(now);
        let wait = (way.start - now) as f32 + way.how.late;
        if !done {
            if wait > 0.0 { self.later(wait as f64) } else { self.soon() }
        }
        value
    }

    /// Wartość w drodze do `to`. Pierwszy raz od razu jest na miejscu.
    pub fn ease(&mut self, key: impl Into<Id>, to: f32, how: Move) -> f32 {
        self.go(key.into(), [to, 0.0, 0.0, 0.0], [to, 0.0, 0.0, 0.0], how)[0]
    }

    /// To samo, ale pierwszy raz rusza z `from`: wejście elementu.
    pub fn enter(&mut self, key: impl Into<Id>, from: f32, to: f32, how: Move) -> f32 {
        self.go(key.into(), [from, 0.0, 0.0, 0.0], [to, 0.0, 0.0, 0.0], how)[0]
    }

    /// Oszczędny ruch liczby, która zmienia się cały dzień: rysuje się tylko tyle razy, żeby każda klatka
    /// przesunęła ją o `grain`, najwyżej 30 razy na sekundę. Bez `from` pierwszy cel widać od razu.
    pub fn glide(&mut self, key: impl Into<Id>, from: Option<f32>, to: f32, ms: f32, grain: f32) -> f32 {
        let (now, turn, first) = (self.now, self.turn, [from.unwrap_or(to), 0.0, 0.0, 0.0]);
        // Dokładnie 1 - (1 - t)³.
        let how = over(ms, Curve::Bezier(1.0 / 3.0, 1.0, 2.0 / 3.0, 1.0));
        let way = self.ways.entry(key.into()).or_insert(Way { from: first, to: first, start: f64::NEG_INFINITY, how, count: 0, seen: turn });
        way.seen = turn;
        if way.to[0] != to {
            way.from = way.at(now).0;
            let count = (ms / 33.0).round().min(((to - way.from[0]).abs() / grain).ceil()) as u32;
            (way.to[0], way.start, way.how, way.count) = (to, if count < 2 { f64::NEG_INFINITY } else { now }, how, count);
        }
        if self.still {
            way.start = f64::NEG_INFINITY;
            return to;
        }
        let (value, done) = way.at(now);
        if !done {
            let step = ms as f64 / way.count as f64;
            let next = way.start + (((now - way.start) / step + 1e-3).floor() + 1.0) * step;
            self.later(next - now);
        }
        value[0]
    }

    /// Od zera do jednego i z powrotem, zależnie od warunku.
    pub fn on(&mut self, key: impl Into<Id>, yes: bool, how: Move) -> f32 {
        self.ease(key, yes as u8 as f32, how)
    }

    /// Cztery wartości w jednym ruchu, na przykład przesunięcie, obrót i skala ikony.
    pub fn pose(&mut self, key: impl Into<Id>, to: [f32; 4], how: Move) -> [f32; 4] {
        self.go(key.into(), to, to, how)
    }

    pub fn tint(&mut self, key: impl Into<Id>, to: Color, how: Move) -> Color {
        // Przemnożone, żeby kolor bez krycia nie przyciemniał drogi.
        let flat = [to.r * to.a, to.g * to.a, to.b * to.a, to.a];
        let [r, g, b, a] = self.go(key.into(), flat, flat, how);
        if a <= 0.0 { to.alpha(0.0) } else { Color { r: r / a, g: g / a, b: b / a, a } }
    }

    /// Ile milisekund minęło od ostatniej zmiany `value`. Pierwsza wartość nie jest zmianą. Kto chce ruchu, prosi o klatki sam.
    pub fn since(&mut self, key: impl Into<Id>, value: impl Into<Id>) -> Option<f64> {
        let (now, turn, value) = (self.now, self.turn, value.into().0);
        let mark = self.marks.entry(key.into()).or_insert(Mark { value, start: None, seen: turn });
        mark.seen = turn;
        if mark.value != value {
            (mark.value, mark.start) = (value, Some(now));
        }
        mark.start.map(|start| now - start)
    }

    /// Ruch, który trwa `ms` od zmiany `value`: od zera do jednego, a potem `None`.
    pub fn play(&mut self, key: impl Into<Id>, value: impl Into<Id>, ms: f32) -> Option<f32> {
        let gone = self.since(key, value)? as f32;
        if gone >= ms || self.still {
            return None;
        }
        self.soon();
        Some(gone / ms)
    }

    /// Jak `play`, ale od pierwszego pojawienia się.
    pub fn age(&mut self, key: impl Into<Id>) -> f64 {
        let (now, turn) = (self.now, self.turn);
        let mark = self.marks.entry(key.into()).or_insert(Mark { value: 0, start: Some(now), seen: turn });
        mark.seen = turn;
        now - mark.start.unwrap_or(now)
    }

    /// Miejsce w pętli, od zera do jednego, i następna klatka za `every` milisekund.
    pub fn round(&mut self, ms: f64, every: f64) -> f32 {
        if self.still {
            return 0.0;
        }
        self.later(every);
        (self.now.rem_euclid(ms) / ms) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::{over, Curve};

    const EVEN: Move = over(100.0, Curve::Linear);

    fn ask(m: &mut Motion, now: f64, to: f32) -> (f32, Option<f64>) {
        m.begin(now);
        let value = m.ease("a", to, EVEN);
        (value, m.end())
    }

    #[test]
    fn a_value_travels_and_then_the_program_sleeps() {
        let mut m = Motion::default();
        assert_eq!(ask(&mut m, 0.0, 1.0), (1.0, None), "pierwszy raz bez ruchu");
        assert_eq!(ask(&mut m, 10.0, 0.0), (1.0, Some(10.0)));
        assert_eq!(ask(&mut m, 60.0, 0.0), (0.5, Some(60.0)));
        // Zawrócona w połowie rusza z miejsca, w którym jest.
        assert_eq!(ask(&mut m, 60.0, 1.0).0, 0.5);
        assert_eq!(ask(&mut m, 110.0, 1.0).0, 0.75);
        assert_eq!(ask(&mut m, 160.0, 1.0), (1.0, None));
    }

    #[test]
    fn a_late_move_waits_without_drawing() {
        let mut m = Motion::default();
        m.begin(0.0);
        assert_eq!(m.enter("b", 0.0, 1.0, EVEN.after(50.0)), 0.0);
        assert_eq!(m.end(), Some(50.0));
    }

    #[test]
    fn turned_off_animations_jump() {
        let mut m = Motion { still: true, ..Motion::default() };
        ask(&mut m, 0.0, 0.0);
        assert_eq!(ask(&mut m, 1.0, 1.0), (1.0, None));
    }

    #[test]
    fn a_glide_draws_only_as_often_as_it_shows() {
        let mut m = Motion::default();
        let mut ask = |now: f64, from: Option<f32>, to: f32| {
            m.begin(now);
            let value = m.glide("g", from, to, 600.0, 0.5);
            (value, m.end())
        };
        assert_eq!(ask(0.0, None, 10.0), (10.0, None), "pierwszy cel od razu");
        assert_eq!(ask(10.0, None, 10.3), (10.3, None), "za mało, żeby to było widać");
        // Dwa punkty to cztery kroki po 150 ms, a klatki innych niczego tu nie dodają.
        assert_eq!(ask(1000.0, None, 12.3), (10.3, Some(1150.0)));
        assert_eq!(ask(1100.0, None, 12.3), (10.3, Some(1150.0)));
        let (value, next) = ask(1150.0, None, 12.3);
        assert!((value - (10.3 + 2.0 * (1.0 - 0.75f32.powi(3)))).abs() < 1e-3 && next.is_some_and(|at| (at - 1300.0).abs() < 1e-6), "{value} {next:?}");
        assert_eq!(ask(1600.0, None, 12.3), (12.3, None));
        // Daleka droga ma najwyżej 18 kroków.
        let mut at = 2000.0;
        let mut frames = 0;
        while let (_, Some(next)) = ask(at, None, 90.0) {
            (at, frames) = (next, frames + 1);
        }
        assert_eq!(frames, 18);
        let mut m = Motion::default();
        m.begin(0.0);
        assert_eq!((m.glide("n", Some(25.0), 60.0, 600.0, 0.5), m.end().is_some()), (25.0, true), "wejście rusza z podanego miejsca");
    }

    #[test]
    fn a_change_starts_a_play_once() {
        let mut m = Motion::default();
        let mut see = |now: f64, value: usize| {
            m.begin(now);
            let at = m.play("c", value, 100.0);
            m.end();
            at
        };
        assert_eq!((see(0.0, 1), see(10.0, 2), see(60.0, 2), see(110.0, 2), see(900.0, 2)), (None, Some(0.0), Some(0.5), None, None));
    }

    #[test]
    fn what_is_gone_is_forgotten() {
        let mut m = Motion::default();
        ask(&mut m, 0.0, 0.0);
        m.begin(1.0);
        m.end();
        assert_eq!(ask(&mut m, 2.0, 1.0).0, 1.0, "wraca jako nowa");
    }
}
