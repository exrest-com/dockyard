//! Wyspa: pasek zebrany w pigułkę na środku górnej krawędzi (`bar.island` w stylu). Na co dzień widać środek, a boki
//! wysuwają się po najechaniu. Gdy na pigułkę wejdzie czyjeś okno, zostaje sam zegar. Okienko otwiera się dokładnie na niej,
//! więc zwija się pod nim, a na Starcie zjeżdża na dół. Okno paska jest większe i przycięte do kształtu, który stąd dostaje
//! (src/pill.rs).

use canvas::{
    curve::{over, Curve, Move, GROW},
    geom::Rect,
    motion::Motion,
};
use serde::{Deserialize, Serialize};

/// Od krawędzi ekranu; tyle samo jest w src/pill.rs.
pub const DROP: f32 = 10.0;
/// Od końca pigułki do treści.
const SIDE: f32 = 9.0;
/// Między częściami.
const GAP: f32 = 4.0;
/// Zapas na cień dookoła.
const SHADOW: f32 = 8.0;
pub const MINI: (f32, f32, f32) = (92.0, 30.0, 5.0);
/// Od pigułki do dołu Startu.
const FOOT: f32 = 8.0;
/// Tyle na dole Startu zajmuje guzik zasilania.
const POWER: f32 = 48.0;
pub const SHUT: Move = over(400.0, Curve::Bezier(0.3, 0.9, 0.3, 1.0));
/// Przelot nad pigułką jej nie rozwija, a zjechanie z niej na moment nie zwija.
const ENTER: f64 = 70.0;
const LEAVE: f64 = 260.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    /// Zwykły pasek, a nie pigułka.
    #[default]
    Off,
    Rest,
    Peek,
    /// Sam zegar pod cudzym oknem.
    Mini,
    /// Pod okienkiem, które z niej wyrosło.
    Under,
    /// Na dole Startu.
    Sunk,
}

/// Okienko, które wyrosło z pigułki (zdarzenie `pill-popup`).
#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct Open {
    pub name: String,
    pub width: f32,
    pub height: f32,
}

impl Open {
    /// Karta bywa węższa od okna, gdy nie ma w niej pogody ani planu.
    fn card(&self) -> f32 {
        if self.name == "calendar" { self.width.min(342.0) } else { self.width }
    }
}

/// Kształt dla programu (`pill_shape`).
#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct Shape {
    pub width: f32,
    pub height: f32,
    pub top: f32,
    pub aside: f32,
    pub rest: f32,
    pub tall: f32,
    pub reach: (f32, f32, f32, f32),
    pub flying: bool,
}

/// Gdzie są rzeczy, które przelecą do okienka: `[x, y, szerokość, wysokość]` od środka ekranu i jego góry.
#[derive(Clone, PartialEq, Debug, Default, Serialize)]
pub struct Marks {
    pub cover: Option<[f32; 4]>,
    pub clock: Option<[f32; 4]>,
}

/// Miejsce pigułki i jej części.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Spot {
    pub width: f32,
    pub height: f32,
    pub top: f32,
    /// Środek pigułki, liczony od środka ekranu.
    pub aside: f32,
    /// Lewy brzeg każdej części, liczony od środka ekranu.
    pub at: [f32; 3],
    /// Prawy brzeg treści na Starcie.
    end: Option<f32>,
}

fn even(width: f32) -> f32 {
    2.0 * (width / 2.0).ceil() // środek ma wypadać na całym pikselu
}

#[derive(Default)]
pub struct Pill {
    /// Długości części: lewej, środkowej i prawej.
    pub parts: [f32; 3],
    pub height: f32,
    pub screen: f32,
    pub covered: bool,
    /// Ktoś obcy steruje komputerem, a zatrzymuje się go przyciskiem z lewej części.
    pub held: bool,
    pub popup: Option<Open>,
    pub mode: Mode,
    over: bool,
    /// Wskaźnik wszedł albo wyszedł: kiedy to zadziała.
    wait: Option<(f64, bool)>,
    near: bool,
    last: Option<(f32, f32, f32, f32)>,
    /// Granice, które obejmują całą drogę, i chwila, w której się kończy.
    moving: Option<((f32, f32, f32, f32), bool, f64)>,
    how: Option<Move>,
    size: f32,
}

impl Pill {
    /// Ile miejsca mają wszystkie części razem.
    pub fn room(screen: f32) -> f32 {
        screen - 2.0 * (SHADOW + SIDE + GAP)
    }

    fn mode_now(&self) -> Mode {
        match &self.popup {
            Some(open) if open.name == "start" => Mode::Sunk,
            Some(_) => Mode::Under,
            None if self.over || self.held => Mode::Peek,
            None if self.covered => Mode::Mini,
            None => Mode::Rest,
        }
    }

    fn rest(&self) -> f32 {
        even(self.parts[1].max(MINI.0 - 2.0 * SIDE) + 2.0 * SIDE)
    }

    /// Rozwinięta pigułka: środek stoi tam, gdzie stał, żeby nic nie uciekało spod kursora, a boki dosuwają się do niego. Dopiero gdy
    /// któryś nie mieści się w oknie, przesuwa się wszystko.
    fn spread(&self, [left, center, right]: [f32; 3]) -> Spot {
        let half = self.rest() / 2.0;
        let most = self.screen / 2.0 - SHADOW - GAP;
        let from = (-half).min(if self.parts[0] > 0.0 { left - SIDE } else { 0.0 });
        let to = half.max(if self.parts[2] > 0.0 { right + self.parts[2] + SIDE } else { 0.0 });
        let size = even(to - from);
        let aside = ((from + to) / 2.0).round();
        let push = (-most - (aside - size / 2.0)).max(0.0) - (aside + size / 2.0 - most).max(0.0);
        Spot { width: size, height: self.height, top: DROP, aside: aside + push, at: [left + push, center + push, right + push], end: None }
    }

    fn usual(&self) -> [f32; 3] {
        let middle = -self.parts[1] / 2.0;
        [middle - GAP - self.parts[0], middle, -middle + GAP]
    }

    /// Rozmiar pigułki i miejsce każdej części w tym stanie.
    pub fn spot(&self, mode: Mode) -> Spot {
        let at = self.usual();
        let plain = Spot { width: self.rest(), height: self.height, top: DROP, aside: 0.0, at, end: None };
        match (mode, &self.popup) {
            (Mode::Mini, _) => Spot { width: MINI.0, height: MINI.1, top: MINI.2, ..plain },
            (Mode::Under, Some(open)) => Spot { width: even(self.rest().min(open.card() - 16.0)), ..plain },
            (Mode::Peek, _) => self.spread(at),
            (Mode::Sunk, Some(open)) => {
                let half = open.width / 2.0 - 12.0;
                Spot { width: 2.0 * half, top: DROP + open.height - FOOT - self.height, at: [-half, -half, half - POWER - self.parts[2]], end: Some(half - POWER), ..plain }
            }
            _ => plain,
        }
    }

    /// Szerokość tła: rozwinięta pigułka, liczona od środka ekranu, sięga dalszego brzegu.
    pub fn canvas(&self) -> f32 {
        let open = self.spread(self.usual());
        open.width + 2.0 * open.aside.abs()
    }

    /// Ile z treści mieści się na dole Startu: od lewej to, co zwykle w pigułce, a od prawej reszta. `None`: wszystko.
    pub fn bottom(&self) -> Option<f32> {
        if self.mode != Mode::Sunk {
            return None;
        }
        let spot = self.spot(Mode::Sunk);
        spot.end.map(|end| end + spot.width / 2.0)
    }

    pub fn sees(&self, side: usize) -> bool {
        match self.mode {
            Mode::Off => true,
            mode if side == 1 => !matches!(mode, Mode::Mini | Mode::Under),
            mode => mode == Mode::Peek || side == 2 && mode == Mode::Sunk,
        }
    }

    pub fn leave_style(&mut self) {
        *self = Pill { covered: self.covered, held: self.held, popup: self.popup.take(), ..Pill::default() };
    }

    /// Wskaźnik nad pigułką: rozwija ją i zwija z małym opóźnieniem.
    pub fn point(&mut self, near: bool, motion: &mut Motion) {
        if near != self.near {
            self.near = near;
            self.wait = if near { (!self.over).then_some((motion.now + ENTER, true)) } else { self.over.then_some((motion.now + LEAVE, false)) };
        }
        if let Some((at, over)) = self.wait {
            if motion.now >= at {
                (self.over, self.wait) = (over, None);
            } else {
                motion.later(at - motion.now);
            }
        }
    }

    /// Z pigułki coś wyrosło albo do niej wróciło.
    pub fn grown(&mut self, open: Option<Open>) {
        (self.popup, self.over, self.wait) = (open, false, None);
    }

    fn edges(spot: &Spot) -> (f32, f32, f32, f32) {
        let half = spot.width / 2.0;
        (spot.aside - half - SHADOW, spot.top - SHADOW, spot.end.unwrap_or(spot.aside + half + SHADOW), spot.top + spot.height + if spot.end.is_none() { SHADOW } else { 0.0 })
    }

    /// Następny stan: gdzie wszystko ma stać i jakim ruchem tam dojedzie. `None` to pierwszy raz, bez ruchu.
    pub fn step(&mut self, motion: &mut Motion) -> (Spot, Option<Move>, Shape) {
        let before = self.mode;
        self.mode = self.mode_now();
        let next = self.spot(self.mode);
        let here = Self::edges(&next);
        if self.last != Some(here) {
            let size = next.width * next.height;
            let sunk = [self.mode, before].contains(&Mode::Sunk);
            self.how = self.last.map(|_| if size >= self.size && !sunk { GROW } else { SHUT });
            if let Some(last) = self.last {
                let flying = self.moving.is_some_and(|moving| moving.1) || before != self.mode && sunk;
                // Sprężyna na chwilę przekracza cel, więc po bokach jest zapas.
                let wide = |(l, t, r, b): (f32, f32, f32, f32)| (l - 12.0, t, r + 12.0, b + 6.0);
                let (from, to) = (self.moving.map_or(wide(last), |moving| moving.0), wide(here));
                let reach = (from.0.min(to.0), from.1.min(to.1), from.2.max(to.2), from.3.max(to.3));
                self.moving = Some((reach, flying, motion.now + if flying { SHUT.ms } else { GROW.ms } as f64 + 40.0));
            }
            (self.last, self.size) = (Some(here), size);
        }
        if let Some((.., until)) = self.moving {
            if motion.now >= until {
                self.moving = None;
            } else {
                motion.later(until - motion.now);
            }
        }
        let (reach, flying) = self.moving.map_or((here, false), |moving| (moving.0, moving.1));
        let reach = (reach.0.round(), reach.1.round(), reach.2.round(), reach.3.round());
        let shape = Shape { width: next.width, height: next.height, top: next.top, aside: next.aside, rest: self.rest(), tall: self.height, reach, flying };
        (next, self.how, shape)
    }
}

/// Miejsce rzeczy w części pigułki, przeniesione tam, gdzie ta część dojedzie.
pub fn mark(spot: &Spot, side: usize, place: Rect) -> [f32; 4] {
    [spot.at[side] + place.x, spot.top + place.y, place.w, place.h]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pill() -> Pill {
        Pill { parts: [420.0, 180.0, 300.0], height: 40.0, screen: 1400.0, ..Pill::default() }
    }
    fn open(name: &str, width: f32, height: f32) -> Option<Open> {
        Some(Open { name: name.into(), width, height })
    }

    #[test]
    fn the_middle_stays_where_it_was_when_the_pill_opens() {
        let pill = pill();
        let (rest, peek) = (pill.spot(Mode::Rest), pill.spot(Mode::Peek));
        assert_eq!((rest.width, rest.aside), (198.0, 0.0));
        assert_eq!(rest.at[1], peek.at[1]);
        assert_eq!(peek.at[0] + 420.0 + GAP, peek.at[1]);
        assert!(peek.aside - peek.width / 2.0 <= peek.at[0] - SIDE + 1.0);
        assert!(pill.canvas() >= peek.width);
    }

    #[test]
    fn a_long_side_pushes_everything_back_into_the_window() {
        let pill = Pill { parts: [900.0, 180.0, 40.0], ..pill() };
        let peek = pill.spot(Mode::Peek);
        assert!(peek.aside - peek.width / 2.0 >= -700.0 + SHADOW);
        assert_eq!(peek.at[0] + 900.0 + GAP, peek.at[1]);
    }

    #[test]
    fn a_popup_hides_it_and_start_takes_it_down() {
        let mut motion = Motion::default();
        motion.begin(0.0);
        let mut pill = pill();
        let (_, how, shape) = pill.step(&mut motion);
        assert_eq!((pill.mode, how, shape.flying), (Mode::Rest, None, false));
        pill.grown(open("start", 660.0, 470.0));
        motion.begin(10.0);
        let (spot, how, shape) = pill.step(&mut motion);
        assert_eq!((pill.mode, how, shape.flying), (Mode::Sunk, Some(SHUT), true));
        assert_eq!((spot.width, spot.top), (636.0, 10.0 + 470.0 - 8.0 - 40.0));
        assert!(shape.reach.1 <= 2.0 && shape.reach.3 >= spot.top + 40.0, "w locie widać obie drogi");
        assert!(pill.sees(2) && !pill.sees(0));
        motion.begin(600.0);
        assert!(!pill.step(&mut motion).2.flying);
        pill.grown(open("calendar", 690.0, 560.0));
        motion.begin(700.0);
        assert_eq!(pill.step(&mut motion).0.width, 198.0);
        assert_eq!(pill.mode, Mode::Under);
    }

    #[test]
    fn a_passing_pointer_does_not_open_it() {
        let mut motion = Motion::default();
        let mut pill = pill();
        let mut at = |pill: &mut Pill, now: f64, near: bool| {
            motion.begin(now);
            pill.point(near, &mut motion);
            pill.step(&mut motion);
            pill.mode
        };
        assert_eq!(at(&mut pill, 0.0, true), Mode::Rest);
        assert_eq!(at(&mut pill, 40.0, false), Mode::Rest);
        assert_eq!(at(&mut pill, 200.0, false), Mode::Rest);
        assert_eq!(at(&mut pill, 300.0, true), Mode::Rest);
        assert_eq!(at(&mut pill, 371.0, true), Mode::Peek);
        assert_eq!(at(&mut pill, 400.0, false), Mode::Peek);
        assert_eq!(at(&mut pill, 500.0, true), Mode::Peek, "wrócił w porę");
        assert_eq!(at(&mut pill, 900.0, false), Mode::Peek);
        assert_eq!(at(&mut pill, 1161.0, false), Mode::Rest);
        pill.covered = true;
        assert_eq!(at(&mut pill, 1200.0, false), Mode::Mini);
        pill.held = true;
        assert_eq!(at(&mut pill, 1300.0, false), Mode::Peek);
    }
}
