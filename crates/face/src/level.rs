//! Suwak głośności i jasności: zachowanie i dwa kształty, gruby z ikoną w środku i cienka kreska. Nie wie, czym
//! steruje: oddaje polecenia (`Order`), a program potem mówi, że skończył (`answered`).

use crate::{keys, music::SPEAKER, theme};
use canvas::{
    color::{black, Color, CLEAR},
    curve::{over, EASE, OUT, PLAIN},
    geom::{pt, rect, Mat, Rect},
    gfx::{pen, Cmd, Paint, Shape},
    motion::Motion,
    node::{blank, draw, icon, part, row, Drag, Id, Len, Node, Ring, Role, Side},
    stage::Cx,
    text::{Text, Type},
};

/// Tyle po ruchu ręki nie słuchamy wartości, które właśnie do nas wracają.
const QUIET: f64 = 400.0;

/// Stan z programu.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct At {
    pub level: u8,
    pub muted: bool,
}

/// Co wysłać. W drodze jest najwyżej jedno polecenie.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Order {
    Level(u8),
    Mute(bool),
}

/// Co robi ręka. Miejsce jest częścią drogi uchwytu, od zera do jednego.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hand {
    /// Wciśnięcie na samym uchwycie nic jeszcze nie zmienia.
    Grip(Option<f32>),
    Move(f32),
    Free,
    /// Ząbki kółka.
    Turn(f32),
    /// Klawisz: o ile, a skrajne wartości prowadzą na koniec.
    Step(i32),
    /// Od razu na miejsce: czytnik ekranu.
    To(f32),
}

#[derive(Default, Debug)]
pub struct Level {
    now: At,
    /// Ruch nie zdejmuje wyciszenia, dopóki ktoś go sam nie zdejmie. Tak ma mikrofon.
    pub held: bool,
    /// Kolejne ruchy czekają, a liczy się ostatni z nich.
    wanted: Option<u8>,
    /// Kliknięte po ostatnim ruchu suwaka.
    hush: Option<bool>,
    busy: bool,
    gripped: bool,
    /// Ręka trzyma suwak jeszcze po poprzednim właścicielu.
    foreign: bool,
    moved: Option<f64>,
    latest: At,
    waiting: bool,
    /// Ułamek procentu z kółka.
    rest: f32,
}

impl Level {
    pub fn held() -> Self {
        Level { held: true, ..Level::default() }
    }
    pub fn at(&self) -> At {
        self.now
    }
    pub fn gripped(&self) -> bool {
        self.gripped || self.foreign
    }

    /// Stan z zewnątrz. Gdy ręka jest na suwaku albo nasza zmiana jest w drodze, poczeka.
    pub fn show(&mut self, at: At, now: f64) {
        (self.latest, self.waiting) = (at, true);
        self.settle(now);
    }

    fn settle(&mut self, now: f64) -> Option<f64> {
        if !self.waiting || self.busy || self.gripped {
            return None; // odpowiedź albo puszczenie i tak da następną klatkę
        }
        let left = self.moved.map_or(0.0, |moved| moved + QUIET - now);
        if left > 0.0 {
            return Some(left);
        }
        (self.now, self.waiting) = (self.latest, false);
        None
    }

    /// Co klatkę: wartość, która czekała, wchodzi na swoje miejsce.
    pub fn tick(&mut self, motion: &mut Motion) {
        if let Some(left) = self.settle(motion.now) {
            motion.later(left);
        }
    }

    /// Od teraz suwak dotyczy czegoś innego: niewysłane ruchy przepadają, a ręka zaczyna od nowa.
    pub fn replace(&mut self, at: Option<At>) {
        (self.wanted, self.hush, self.waiting, self.moved) = (None, None, false, None);
        self.foreign |= self.gripped;
        self.gripped = false;
        if let Some(at) = at {
            (self.now, self.latest) = (at, at);
        }
    }

    /// Puszcza suwak, bo okienko się zamknęło.
    pub fn release(&mut self) {
        (self.gripped, self.foreign) = (false, false);
    }

    fn next(&mut self) -> Option<Order> {
        if self.busy {
            return None;
        }
        let next = self.wanted.take().map(Order::Level).or_else(|| self.hush.take().map(Order::Mute));
        self.busy = next.is_some();
        next
    }

    /// Poprzednie polecenie się skończyło, także błędem. Zwraca następne.
    pub fn answered(&mut self, now: f64) -> Option<Order> {
        self.busy = false;
        self.moved = Some(now); // potwierdzenie tej zmiany może być jeszcze w drodze
        self.next()
    }

    pub fn mute(&mut self, now: f64) -> Option<Order> {
        self.moved = Some(now);
        self.now.muted = !self.now.muted;
        self.hush = Some(self.now.muted);
        self.next()
    }

    fn set(&mut self, level: i32, now: f64) -> Option<Order> {
        if self.foreign {
            self.now = self.latest;
            return None;
        }
        let level = level.clamp(0, 100) as u8;
        self.moved = Some(now);
        self.now = At { level, muted: self.now.muted && (self.held || level == 0) };
        (self.wanted, self.hush) = (Some(level), None); // głośność i tak zdejmuje wyciszenie
        self.next()
    }

    pub fn hand(&mut self, hand: Hand, now: f64) -> Option<Order> {
        let level = self.now.level as i32;
        match hand {
            Hand::Grip(at) => {
                // Suwak mógł zniknąć pod ręką, a wtedy o puszczeniu nikt nie powiedział.
                (self.gripped, self.foreign) = (true, false);
                at.and_then(|at| self.pull(at, now))
            }
            Hand::Move(at) | Hand::To(at) => self.pull(at, now),
            Hand::Free => {
                self.release();
                None
            }
            Hand::Turn(notches) => {
                self.rest += notches * 2.0; // ząbek myszy to 2%; gładzik daje drobniejsze ruchy
                let by = self.rest.trunc();
                self.rest -= by;
                if by == 0.0 { None } else { self.set(level + by as i32, now) }
            }
            Hand::Step(by) => ((level + by).clamp(0, 100) != level).then(|| self.set(level + by, now)).flatten(),
        }
    }

    /// Ręka drgnęła, ale procent jest ten sam: nie ma czego wysyłać.
    fn pull(&mut self, at: f32, now: f64) -> Option<Order> {
        let level = (at.clamp(0.0, 1.0) * 100.0).round() as i32;
        if level == self.now.level as i32 && !self.foreign { None } else { self.set(level, now) }
    }
}

/// Klawisze suwaka, takie jak w przeglądarce: strzałki o krok, PageUp i PageDown o dziesiątą część, Home i End na koniec.
pub fn step(code: u16) -> Option<i32> {
    Some(match code {
        keys::LEFT | keys::DOWN => -1,
        keys::UP | keys::RIGHT => 1,
        keys::PAGE_UP => 10,
        keys::PAGE_DOWN => -10,
        keys::HOME => -1000,
        keys::END => 1000,
        _ => return None,
    })
}

/// Zamienia przeciąganie na miejsce na drodze uchwytu o szerokości `thumb`; `at` to miejsce, w którym teraz stoi.
pub fn pull(how: Drag, thumb: f32, at: f32) -> Hand {
    let part = |x: f32, w: f32| ((x - thumb / 2.0) / (w - thumb).max(1.0)).clamp(0.0, 1.0);
    match how {
        Drag::Down { x, w, .. } => {
            let middle = thumb / 2.0 + (w - thumb) * at;
            Hand::Grip(((x - middle).abs() > thumb / 2.0).then(|| part(x, w)))
        }
        Drag::Move { x, w, .. } => Hand::Move(part(x, w)),
        Drag::Up { .. } | Drag::Lost => Hand::Free,
    }
}

/* ---- cienka kreska ---- */

const THUMB: f32 = 12.0;

/// Cienki suwak z okienka muzyki: gałka pokazuje się dopiero pod kursorem i z klawiatury, zamiast obwódki. `at` od zera do jednego,
/// `None` w `hand`, gdy nie działa. Granice i ustawianie z czytnika (`range`, `slide`) daje ten, kto wie, co suwak znaczy.
pub fn thin<M: 'static>(cx: &mut Cx, id: Id, at: f32, hand: Option<fn(Hand) -> M>) -> Node<M> {
    let theme = theme::now();
    let (hovered, held) = (cx.hovered(id), cx.held(id));
    let size = if hand.is_none() { 0.0 } else if held { 1.2 } else if hovered || cx.ringed(id) { 1.0 } else { 0.0 };
    let size = cx.ease(id.of("thumb"), size, over(220.0, EASE));
    let (full, track, scale) = (theme.text, theme.edge, cx.scale);
    let body = draw(0.0, 20.0, move |r: Rect, _| {
        let y = ((r.y + (r.h - 5.0) / 2.0) * scale).floor() / scale; // cała kreska na pełnych pikselach
        let done = THUMB / 2.0 + (r.w - THUMB) * at;
        let line = rect(r.x, y, r.w, 5.0);
        let mut all = vec![
            Cmd::Push { mat: Mat::ID, clip: Some((line, 3.0)), opacity: 1.0, mask: None },
            Cmd::Fill(Shape::Box(line, [3.0; 4]), track.into()),
            Cmd::Fill(Shape::Box(rect(r.x, y, done, 5.0), [0.0; 4]), full.into()),
            Cmd::Pop,
        ];
        if size > 0.0 {
            let side = THUMB * size;
            let ball = rect(r.x + done - side / 2.0, y + 2.5 - side / 2.0, side, side);
            all.push(Cmd::Shadow { rect: ball.shift(0.0, 1.0), round: side / 2.0, blur: 3.0, color: black(0.45) });
            all.push(Cmd::Fill(Shape::Oval(ball), canvas::color::white(1.0).into()));
        }
        all
    }).w(Len::Part(1.0));
    let node = blank().id(id).h(20.0).kid(body).ring(Ring::Off).layer();
    match hand {
        Some(hand) => node.drag(move |how| hand(pull(how, THUMB, at))),
        None => node,
    }
}

/* ---- gruby, z ikoną w środku ---- */

/// Wygląd grubego suwaka. Wypełnienie rusza dopiero za ikoną, żeby uchwyt nie chował się pod przyciskiem wyciszania.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Strip {
    pub tall: f32,
    pub bend: f32,
    pub thumb: f32,
    /// Od tego miejsca zaczyna się droga uchwytu.
    pub begin: f32,
    /// Najwęższe wypełnienie.
    pub least: f32,
    /// Biała gałka zamiast kreski.
    pub ball: bool,
    pub track: Color,
    pub full: Color,
    pub quiet: Color,
    pub ink: Color,
    /// Obwódka wypełnienia, na jasnym tle.
    pub rim: Color,
    pub font: f32,
    pub right: f32,
}

impl Strip {
    /// `mac` to suwak jak w macOS, a bez niego taki w kolorze akcentu. `small` nie ma ikony, jak w mikserze.
    pub fn new(mac: bool, small: bool) -> Strip {
        let theme = theme::now();
        let shade = |dark: f32, light: f32| if theme.light { black(light) } else { canvas::color::white(dark) };
        if mac {
            let tall = if small { 18.0 } else { 24.0 };
            Strip {
                tall, bend: if small { 8.0 } else { 12.0 }, thumb: tall, begin: if small { 0.0 } else { 24.0 }, least: if small { 0.0 } else { 48.0 }, ball: true,
                track: shade(0.13, 0.11), full: canvas::color::white(1.0), quiet: shade(0.18, 0.1), ink: black(if theme.light { 0.5 } else { 0.55 }), rim: if theme.light { black(0.2) } else { CLEAR },
                font: 11.0, right: if small { 9.0 } else { 10.0 },
            }
        } else {
            let tall = if small { 22.0 } else { 38.0 };
            Strip {
                tall, bend: if small { 8.0 } else { 12.0 }, thumb: 14.0, begin: if small { 0.0 } else { tall }, least: 0.0, ball: false,
                track: theme.raised, full: theme.accent, quiet: theme.edge, ink: theme.on_accent, rim: CLEAR,
                font: if small { 11.0 } else { 12.0 }, right: if small { 9.0 } else { 12.0 },
            }
        }
    }

    /// `lead` to ikona na początku, szeroka do `begin`; gdy jest przyciskiem, ma klucz `id.of("lead")` i nie ma własnej obwódki.
    /// `hand` zamienia ruch na wiadomość widoku.
    pub fn node<M: 'static>(self, cx: &mut Cx, id: Id, at: At, name: &str, lead: Option<Node<M>>, hand: impl Fn(Hand) -> M + Clone + 'static) -> Node<M> {
        let theme = theme::now();
        let hushed = at.muted || at.level == 0;
        let quiet = cx.on(id.of("quiet"), hushed, over(200.0, PLAIN));
        let part = at.level as f32 / 100.0;
        let number = Text { words: format!("{}%", at.level), look: Type { size: self.font, weight: 600, tabular: true, ..Type::default() }, ..Text::default() };
        let number = cx.words().block(&number, None);
        let fill = self.full.mix(self.quiet, quiet);
        let grip = if hushed { theme.muted } else { self.ink.fade(0.55) };
        let (ink, muted) = (self.ink, theme.muted);
        let hush = muted.alpha(1.0 - (1.0 - muted.a).powi(2)); // przy wyciszeniu procenty są wyraźniejsze niż zwykły drugi napis
        let body = draw(0.0, self.tall, move |r: Rect, _| {
            let reach = self.begin + self.thumb + (r.w - self.begin - self.thumb) * part;
            let done = rect(r.x, r.y, reach.max(self.least), r.h);
            let whole = Some((r, self.bend));
            let mut all = vec![Cmd::Push { mat: Mat::ID, clip: whole, opacity: 1.0, mask: None }, Cmd::Fill(Shape::Box(r, [0.0; 4]), self.track.into())];
            all.push(Cmd::Fill(Shape::Box(done, [self.bend.min(done.w / 2.0); 4]), fill.into()));
            if self.rim.a > 0.0 {
                all.push(Cmd::Line(Shape::Box(done.grow(-0.25), [self.bend - 0.25; 4]), Paint::Solid(self.rim), pen(0.5)));
            }
            let thumb = rect(r.x + reach - self.thumb, r.y, self.thumb, r.h);
            if self.ball {
                all.push(Cmd::Shadow { rect: thumb.shift(0.0, 1.0), round: r.h / 2.0, blur: 4.0, color: black(0.34) });
                all.push(Cmd::Fill(Shape::Oval(thumb.grow(0.5)), black(0.14).into()));
                all.push(Cmd::Fill(Shape::Oval(thumb), canvas::color::white(1.0).into()));
            } else {
                let c = thumb.center();
                // Kreska ma 16 pikseli, a w niskim suwaku tyle, ile się zmieści.
                let high = 16.0f32.min(r.h);
                all.push(Cmd::Fill(Shape::Box(rect((c.x - 1.5).round(), c.y - high / 2.0, 3.0, high), [0.0; 4]), grip.into()));
            }
            // Procenty leżą na całym suwaku, więc tam, gdzie doszło wypełnienie, zmieniają kolor co do piksela.
            let spot = pt(r.right() - self.right - number.size.w, r.y + (r.h - number.size.h) / 2.0);
            if hushed {
                all.push(Cmd::Text(number.clone(), spot, hush));
            } else {
                for (from, to, color) in [(r.x, r.x + reach, ink), (r.x + reach, r.right(), muted)] {
                    if to > spot.x && from < r.right() {
                        all.extend([Cmd::Push { mat: Mat::ID, clip: Some((rect(from, r.y, to - from, r.h), 0.0)), opacity: 1.0, mask: None }, Cmd::Text(number.clone(), spot, color), Cmd::Pop]);
                    }
                }
            }
            all.push(Cmd::Pop);
            all
        }).w(Len::Part(1.0)).at(0.0, 0.0);
        let value = format!("{}%{}", at.level, if at.muted { words::pick(", wyciszone", ", muted") } else { "" });
        let (move_by, put, turn) = (hand.clone(), hand.clone(), hand);
        let range = blank().id(id).grow(1.0).drag(move |how| move_by(pull(how, self.thumb, part))).role(Role::Slider, name).value(value)
            .range(at.level as f32, 0.0, 100.0).slide(move |to| put(Hand::To(to / 100.0))).ring(Ring::Off);
        let ring = cx.ringed(id) || cx.ringed(id.of("lead"));
        let lead = lead.map(|lead| lead.w(self.begin).ink(if hushed { theme.text } else { self.ink }).ring(Ring::Off));
        row([body]).kids(lead).kid(range).align(Side::Stretch).h(self.tall).when(ring, |node| node.kid(theme::ring(self.bend))).id(id.of("strip")).wheel(move |by| turn(Hand::Turn(by))).layer()
    }
}

/// Głośnik: fale według głośności, wyciszony ma krzyżyk. Pod kursorem fale przebiegają od środka.
pub fn speaker<M: 'static>(cx: &mut Cx, id: Id, at: At, side: f32, hovered: bool) -> Node<M> {
    let (mute, low, high) = (at.muted || at.level == 0, !at.muted && at.level > 0, !at.muted && at.level >= 50);
    let mut wave = |name: &str, shown: bool, late: f32| {
        if shown { ripple(cx, id.of(name), hovered, 500.0, late) } else { 0.0 }
    };
    let (low, high) = (wave("low", low, 0.0), wave("high", high, 100.0));
    icon(SPEAKER, side).part(part("low").opacity(low)).part(part("high").opacity(high)).part(part("mute").opacity(if mute { 1.0 } else { 0.0 }))
}

/// Jeden przebieg: `0% { opacity: .15 } 60% { opacity: 1 }`, od wejścia kursora. Bez niego zawsze jeden.
pub fn ripple(cx: &mut Cx, id: Id, hovered: bool, ms: f32, late: f32) -> f32 {
    let since = cx.since(id, usize::from(hovered));
    let t = (since.unwrap_or(f64::INFINITY) as f32 - late) / ms;
    if !hovered || cx.still || t >= 1.0 {
        return 1.0;
    }
    cx.soon();
    if t < 0.0 { 1.0 } else { canvas::curve::keys(t, &[(0.0, 0.15), (0.6, 1.0)], OUT, 1.0) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn at(level: u8, muted: bool) -> At {
        At { level, muted }
    }

    /// Jedno polecenie naraz, potem najnowsza wartość, a spóźniona wiadomość nie cofa suwaka.
    #[test]
    fn one_order_travels_and_late_news_waits() {
        let mut level = Level::default();
        level.show(at(40, false), 0.0);
        assert_eq!(level.at(), at(40, false));
        assert_eq!(level.hand(Hand::Grip(Some(0.5)), 1000.0), Some(Order::Level(50)));
        assert_eq!((level.hand(Hand::Move(0.6), 1010.0), level.hand(Hand::Move(0.7), 1020.0)), (None, None));
        level.show(at(50, false), 1030.0);
        assert_eq!(level.at().level, 70);
        assert_eq!(level.answered(1040.0), Some(Order::Level(70)));
        assert_eq!(level.answered(1050.0), None);
        level.show(at(70, false), 1060.0);
        level.hand(Hand::Free, 1070.0);
        level.show(at(30, false), 1080.0);
        let mut motion = Motion::default();
        motion.begin(1100.0);
        level.tick(&mut motion);
        assert_eq!((level.at().level, motion.end()), (70, Some(1450.0)), "czeka, aż wrócą nasze własne wartości");
        motion.begin(1450.0);
        level.tick(&mut motion);
        assert_eq!((level.at().level, motion.end()), (30, None));
    }

    #[test]
    fn moving_takes_the_mute_off_unless_it_is_held() {
        let mut level = Level::default();
        level.show(at(40, true), 0.0);
        level.hand(Hand::Move(0.0), 500.0);
        assert_eq!(level.at(), at(0, true), "zero to nadal cisza");
        level.hand(Hand::Move(0.1), 510.0);
        assert_eq!(level.at(), at(10, false));
        let mut microphone = Level::held();
        microphone.show(at(40, true), 0.0);
        microphone.hand(Hand::Move(0.9), 500.0);
        assert_eq!(microphone.at(), at(90, true));
    }

    #[test]
    fn muting_waits_for_its_turn_and_a_later_move_cancels_it() {
        let mut level = Level::default();
        level.show(at(40, false), 0.0);
        assert_eq!(level.hand(Hand::Move(0.5), 1.0), Some(Order::Level(50)));
        assert_eq!((level.hand(Hand::Move(0.6), 2.0), level.mute(3.0)), (None, None));
        assert_eq!((level.answered(4.0), level.answered(5.0), level.answered(6.0)), (Some(Order::Level(60)), Some(Order::Mute(true)), None));
        assert_eq!(level.mute(7.0), Some(Order::Mute(false)));
        level.mute(8.0);
        level.hand(Hand::Move(0.7), 9.0);
        assert_eq!((level.answered(10.0), level.answered(11.0)), (Some(Order::Level(70)), None));
    }

    /// Gra już kto inny, więc ręka, która jeszcze trzyma suwak, nie zmienia jego głośności.
    #[test]
    fn another_owner_does_not_get_the_old_moves() {
        let mut level = Level::default();
        level.show(at(40, false), 0.0);
        level.hand(Hand::Grip(None), 1.0);
        level.hand(Hand::Move(0.5), 2.0);
        level.hand(Hand::Move(0.6), 3.0);
        level.replace(Some(at(80, false)));
        assert_eq!((level.hand(Hand::Move(0.2), 4.0), level.answered(5.0), level.at().level), (None, None, 80));
        level.hand(Hand::Free, 6.0);
        assert_eq!(level.hand(Hand::Grip(Some(0.2)), 7.0), Some(Order::Level(20)));
    }

    #[test]
    fn the_wheel_and_the_keys_move_it_too() {
        let mut level = Level::default();
        level.show(at(95, false), 0.0);
        assert_eq!(level.hand(Hand::Turn(0.4), 1.0), None);
        assert_eq!(level.hand(Hand::Turn(0.4), 1.0), Some(Order::Level(96)));
        level.answered(2.0);
        assert_eq!(level.hand(Hand::Step(step(keys::PAGE_UP).unwrap()), 3.0), Some(Order::Level(100)));
        level.answered(4.0);
        assert_eq!(level.hand(Hand::Step(1), 5.0), None, "dalej się nie da");
        assert_eq!(level.hand(Hand::Step(step(keys::HOME).unwrap()), 6.0), Some(Order::Level(0)));
        level.answered(7.0);
        assert_eq!((level.hand(Hand::To(0.4), 8.0), level.gripped()), (Some(Order::Level(40)), false));
        assert_eq!(step(0x41), None);
    }

    #[test]
    fn a_press_on_the_thumb_does_not_move_it() {
        let down = |x: f32| pull(Drag::Down { x, y: 0.0, w: 212.0, h: 20.0 }, 12.0, 0.5);
        assert_eq!((down(106.0), down(111.0), down(56.0)), (Hand::Grip(None), Hand::Grip(None), Hand::Grip(Some(0.25))));
        assert_eq!(pull(Drag::Move { x: 500.0, y: 0.0, w: 212.0, h: 20.0, dx: 0.0, dy: 0.0 }, 12.0, 0.5), Hand::Move(1.0));
    }
}
