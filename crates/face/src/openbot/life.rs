//! Życie agentów OpenBota: mrugają, rozglądają się i podskakują, a po tym, jak się ruszają, widać, co robią. Pracujący wodzi oczami
//! i kiwa się, czekający na człowieka patrzy prosto i podskakuje, a ten, kto właśnie skończył, się cieszy. Oczy idą też za kursorem.
//! Obrazek bez osobnych oczu tylko się porusza.
//!
//! Postać i jej oczy to osobne małe warstwy, więc ruch zmienia tylko ich położenie i niczego nie maluje. Klatki są co `MOVING`
//! i tylko w trakcie ruchu, a między ruchami widok śpi aż do następnego.

use super::{
    faces::{self, Look, Mood},
    Agent, Status,
};
use crate::theme;
use canvas::{
    color::rgb,
    geom::{Mat, Point},
    node::*,
    stage::Cx,
};
use std::{
    collections::HashMap,
    hash::{BuildHasher, RandomState},
};

/// Milisekundy między klatkami ruchu.
const MOVING: f64 = 33.0;
/// Tylu naraz się rusza, reszta stoi.
const MOST: usize = 24;
const GLANCE: f64 = 140.0;
const BLINK: f64 = 200.0;
/// W tej części mrugnięcia oczy są zamknięte i wtedy zmienia się mina.
const SHUT: f64 = 0.35;
/// Tyle cieszy się ten, kto skończył.
const CHEER: f64 = 4500.0;
/// Dłużej nikt nie czeka na swój ruch, więc po takiej przerwie twarzy nie było widać.
const LONG: f64 = 4000.0;
const FORGET: f64 = 60_000.0;

type Way = [f32; 2];
const AHEAD: Way = [0.0, 0.0];
const AROUND: [Way; 5] = [[0.9, -0.3], [-0.9, -0.3], [0.8, 0.5], [-0.8, 0.5], [0.0, -0.9]];
const BUSY: [Way; 4] = [[0.9, -0.9], [-0.9, -0.8], [0.8, 0.5], [-0.8, 0.5]];

/// Ruchy całej postaci.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Step {
    Hop,
    Nod,
    Sway,
    Lean,
}

/// Postać w tej chwili: wysokość wyskoku w procentach jej boku, przechył w stopniach i wzrost.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Pose {
    lift: f32,
    tilt: f32,
    tall: f32,
    gaze: Way,
    /// Jak szeroko otwarte są oczy.
    lid: f32,
}

const STILL: Pose = Pose { lift: 0.0, tilt: 0.0, tall: 1.0, gaze: AHEAD, lid: 1.0 };

impl Step {
    fn time(self) -> f64 {
        match self {
            Step::Hop => 520.0,
            Step::Nod => 460.0,
            Step::Sway => 1100.0,
            Step::Lean => 900.0,
        }
    }
    /// `part` idzie od zera do jednego, a na końcu wszystko wraca na miejsce.
    fn at(self, part: f32) -> Pose {
        let wave = |part: f32, turns: f32| (part * std::f32::consts::PI * turns).sin();
        match self {
            Step::Hop if part < 0.2 => Pose { tall: 1.0 - wave(part / 0.2, 1.0) * 0.12, ..STILL },
            Step::Hop if part < 0.75 => {
                let up = wave((part - 0.2) / 0.55, 1.0);
                Pose { lift: up * 20.0, tall: 1.0 + up * 0.05, ..STILL }
            }
            Step::Hop => Pose { tall: 1.0 - wave((part - 0.75) / 0.25, 1.0) * 0.09, ..STILL },
            Step::Nod => Pose { tall: 1.0 - wave(part, 1.0) * 0.08, ..STILL },
            Step::Sway => Pose { tilt: wave(part, 2.0) * 7.0, ..STILL },
            Step::Lean => Pose { tilt: wave(part, 1.0) * 8.0, ..STILL },
        }
    }
}

struct Dice(u64);

impl Dice {
    fn part(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn between(&mut self, from: f64, to: f64) -> f64 {
        from + self.part() * (to - from)
    }
    fn one<T: Copy>(&mut self, list: &[T]) -> T {
        list[(self.part() * list.len() as f64) as usize]
    }
    /// Los, który nie odmawia dwa razy z rzędu, więc ruch nigdy nie ginie na długo.
    fn lucky(&mut self, missed: &mut bool, odds: f64) -> bool {
        *missed = !*missed && self.part() >= odds;
        !*missed
    }
}

struct Soul {
    status: Option<Status>,
    /// Ma oczy, którymi da się mrugnąć.
    eyes: bool,
    from: Way,
    to: Way,
    turned: f64,
    blinked: f64,
    step: Option<(Step, f64)>,
    cheer: f64,
    mood: Mood,
    missed: [bool; 2],
    next: f64,
    /// Kiedy go ostatnio widziano; `None`: od tamtej pory zasnął.
    seen: Option<f64>,
    follows: bool,
}

fn mood_of(status: Option<Status>) -> Mood {
    match status {
        Some(Status::Working) => Mood::Working,
        Some(Status::NeedsPerson) => Mood::Waiting,
        Some(Status::Finished) => Mood::Happy,
        _ => Mood::Usual,
    }
}

impl Soul {
    fn gaze(&self, now: f64) -> Way {
        let part = 1.0 - (1.0 - ((now - self.turned) / GLANCE).min(1.0)).powi(3) as f32;
        std::array::from_fn(|i| self.from[i] + (self.to[i] - self.from[i]) * part)
    }
    fn look(&mut self, to: Way, now: f64) {
        if self.to != to {
            (self.from, self.to, self.turned) = (self.gaze(now), to, now);
        }
    }
    fn blink(&mut self, now: f64) {
        if self.eyes { self.blinked = now } else { self.step = Some((Step::Nod, now)) }
    }

    /// Co zrobi teraz i kiedy znowu przyjdzie na niego pora.
    fn plan(&mut self, now: f64, dice: &mut Dice) {
        let wait = if self.status == Some(Status::Finished) || now < self.cheer {
            self.look(AHEAD, now);
            self.step = Some((if dice.part() < 0.7 { Step::Hop } else { Step::Sway }, now));
            (900.0, 1500.0)
        } else if self.status == Some(Status::Working) {
            let others: Vec<Way> = BUSY.into_iter().filter(|way| *way != self.to).collect();
            self.look(dice.one(&others), now);
            if dice.lucky(&mut self.missed[0], 0.4) {
                self.step = Some((Step::Nod, now));
            }
            if dice.part() < 0.3 {
                self.blink(now);
            }
            (700.0, 1500.0)
        } else if self.status == Some(Status::NeedsPerson) {
            self.look(AHEAD, now);
            if dice.lucky(&mut self.missed[1], 0.5) { self.step = Some((Step::Hop, now)) } else { self.blink(now) }
            (1500.0, 2800.0)
        } else {
            let what = dice.part();
            if what < 0.4 {
                self.blink(now);
            } else {
                self.look(if self.to == AHEAD { dice.one(&AROUND) } else { AHEAD }, now);
            }
            if what > if self.eyes { 0.8 } else { 0.4 } {
                self.step = Some((dice.one(&[Step::Sway, Step::Lean]), now));
            }
            (1300.0, 3600.0)
        };
        self.next = now + dice.between(wait.0, wait.1);
    }

    /// Jak teraz wygląda i czy jeszcze się rusza.
    fn pose(&mut self, now: f64) -> (Pose, bool) {
        let blinking = (now - self.blinked) / BLINK;
        let mood = if now < self.cheer { Mood::Happy } else { mood_of(self.status) };
        if mood != self.mood && blinking >= SHUT {
            // Mina zmienia się pod powiekami, a kto ich nie ma, zmienia ją od razu.
            if blinking < 1.0 || !self.eyes { self.mood = mood } else { self.blinked = now }
        }
        let part = (now - self.blinked) / BLINK;
        let lid = if part >= 1.0 { 1.0 } else if part < SHUT { 1.0 - part / SHUT * 0.92 } else { 0.08 + (part - SHUT) / (1.0 - SHUT) * 0.92 };
        self.step = self.step.filter(|(step, start)| now - start < step.time());
        let body = self.step.map_or(STILL, |(step, start)| step.at(((now - start) / step.time()) as f32));
        (Pose { gaze: self.gaze(now), lid: lid as f32, ..body }, part < 1.0 || self.step.is_some() || now - self.turned < GLANCE)
    }
}

/// Czyja to twarz i co na niej widać.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Who<'a> {
    pub id: &'a str,
    pub status: Option<Status>,
    /// Kropka: czeka na człowieka albo odpowiedział i nikt tego nie widział.
    pub dot: bool,
    /// Podskok pod kursorem, od zera do jednego.
    pub hop: f32,
}

impl<'a> Who<'a> {
    pub fn of(agent: &'a Agent, unread: bool) -> Self {
        Who { id: &agent.id, status: agent.status, dot: unread || agent.status == Some(Status::NeedsPerson), hop: 0.0 }
    }
}

/// Twarze jednego miejsca: paska, okienka albo karteczek. Pamięta, co kto właśnie robi.
pub struct Crew {
    known: HashMap<String, Soul>,
    dice: Dice,
    pointer: Option<Point>,
    moved: usize,
}

impl Default for Crew {
    fn default() -> Self {
        Crew::seeded(RandomState::new().hash_one(0))
    }
}

impl Crew {
    /// Zawsze te same losy, do prób i obrazków.
    pub fn seeded(seed: u64) -> Self {
        Crew { known: HashMap::new(), dice: Dice(seed | 1), pointer: None, moved: 0 }
    }

    /// Raz na klatkę, przed twarzami. `over`: kursor jest nad ich miejscem, więc patrzą na niego. To miejsce potrzebuje `Node::follow`.
    pub fn begin(&mut self, cx: &Cx, over: bool) {
        (self.pointer, self.moved) = (cx.pointer.filter(|_| over), 0);
        self.known.retain(|_, soul| soul.seen.is_none_or(|seen| cx.now - seen < FORGET));
    }

    /// Okno się schowało. Co stanie się pod jego nieobecność, to już nie nowość.
    pub fn sleep(&mut self) {
        self.known.values_mut().for_each(|soul| soul.seen = None);
    }

    fn pose(&mut self, cx: &mut Cx, id: Id, who: &Who, eyes: bool, awake: bool) -> (Pose, Mood) {
        let now = cx.now;
        self.moved += 1;
        if !awake || cx.still || self.moved > MOST {
            if let Some(soul) = self.known.get_mut(who.id) {
                (soul.seen, soul.step, soul.mood) = (None, None, mood_of(who.status));
            }
            return (STILL, mood_of(who.status));
        }
        let dice = &mut self.dice;
        let soul = self.known.entry(who.id.to_owned()).or_insert_with(|| Soul {
            status: who.status, eyes, from: AHEAD, to: AHEAD, turned: f64::NEG_INFINITY, blinked: f64::NEG_INFINITY, step: None, cheer: 0.0, mood: mood_of(who.status), missed: [false; 2],
            next: now + dice.between(100.0, 1600.0), seen: None, follows: false,
        });
        soul.eyes = eyes;
        if soul.status != who.status {
            // Kto skończył, ten się cieszy. Bez stanu nie wiadomo nic, bo na przykład serwer nie odpowiada.
            let watched = soul.seen.is_some_and(|seen| now - seen < LONG);
            soul.cheer = if watched && soul.status == Some(Status::Working) && who.status == Some(Status::Ready) { now + CHEER } else { 0.0 };
            (soul.status, soul.next) = (who.status, now);
        }
        soul.seen = Some(now);
        if let (Some(p), Some(face)) = (self.pointer, cx.place(id).filter(|face| !face.is_empty())) {
            let middle = face.center();
            // Skok co ćwierć: drobne ruchy ręki nie ruszają oczami.
            let way = [(p.x - middle.x) / face.w, (p.y - middle.y) / face.h].map(|far| (far.clamp(-1.0, 1.0) * 4.0).round() / 4.0);
            soul.look(way, now);
            soul.follows = true;
        } else if soul.follows {
            soul.look(AHEAD, now);
            soul.follows = false;
        }
        if now >= soul.next {
            let gaze = (soul.from, soul.to, soul.turned);
            soul.plan(now, dice);
            if soul.follows {
                (soul.from, soul.to, soul.turned) = gaze;
            }
        }
        let (pose, moves) = soul.pose(now);
        let next = if soul.cheer > now { soul.next.min(soul.cheer) } else { soul.next };
        cx.later(if moves { MOVING } else { (next - now).max(MOVING) });
        (pose, soul.mood)
    }

    /// Twarz o boku `size`. `id` to jej nazwa w oknie; po nim znajdzie się też jej miejsce (`Cx::place`). Bez `awake` stoi nieruchomo.
    pub fn face<M>(&mut self, cx: &mut Cx, id: impl Into<Id>, who: &Who, size: f32, awake: bool) -> Node<M> {
        let id = id.into();
        let album = faces::now();
        let look = album.get(who.id);
        let (pose, mood) = self.pose(cx, id, who, !matches!(look, Some(Look::Plain(_))), awake);
        let (body, eyes) = match look {
            Some(Look::Plain(body)) => (picture(body.clone(), size, size), None),
            Some(Look::Living { body, at, .. }) => (picture(body.clone(), size, size), look.and_then(|look| look.eyes(mood)).map(|eyes| picture(eyes.clone(), size, size).pivot(at.0, at.1))),
            None => {
                let (body, eyes, skin) = faces::drawn(who.id);
                (icon(body, size).filled().ink(skin), Some(icon(eyes, size).stroke(2.3).ink(rgb(0x14161c))))
            }
        };
        let eyes = eyes.map(|eyes| eyes.layer().id(id.of("oczy")).mat(Mat::scale(1.0, pose.lid)).mat(Mat::shift(pose.gaze[0] * 0.06 * size, pose.gaze[1] * 0.045 * size)));
        // Przysiad rozszerza, a wyskok zwęża, bo pluszowej postaci nie ubywa. Podskok pod kursorem zastępuje inne ruchy, a nie dokłada się do nich.
        let own = 1.0 - who.hop;
        let wide = (1.0 - pose.tall) * own;
        let moved = Mat::scale(1.0 + wide, 1.0 - wide).then(&Mat::turn(pose.tilt * own)).then(&Mat::shift(0.0, -pose.lift / 100.0 * size * own - 2.5 * who.hop));
        // Wolni i czekający w kolejce są spokojniejsi, żeby pracujących było widać od razu.
        let calm = look.is_none() && matches!(who.status, Some(Status::Ready | Status::Queued));
        let figure = stack([body]).kids(eyes).size(size, size).layer().id(id.of("postać")).pivot(0.5, 1.0).mat(moved).opacity(if calm { 0.62 } else { 1.0 }).off();
        stack([figure]).size(size, size).id(id).kids(who.dot.then(|| {
            // Obwódka z koloru szkła oddziela kropkę od twarzy.
            let (theme, side) = (theme::now(), size * 0.36);
            let ring = Place { r: Some(-4.0), t: Some(-4.0), ..Place::default() };
            stack([blank().size(side, side).round(side / 2.0).fill(theme.accent)]).size(side + 4.0, side + 4.0).place(ring).round(side / 2.0 + 2.0).fill(theme.solid).layer().id(id.of("kropka")).off()
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas::{geom::Size, gfx::Gfx, stage::{Pointer, Stage, View}};
    use std::rc::Rc;

    struct Box {
        crew: Crew,
        states: Vec<Option<Status>>,
        awake: bool,
    }
    impl View for Box {
        type Msg = ();
        fn view(&mut self, cx: &mut Cx) -> Node<()> {
            let over = cx.hovered("box");
            self.crew.begin(cx, over);
            let names = ["id-Ada", "id-Bruno", "id-Celina", "id-Darek", "id-Ewa", "id-Filip", "id-Gosia", "id-Henryk", "id-Iga"];
            let faces: Vec<_> = self.states.iter().zip(names).map(|(status, id)| self.crew.face(cx, ("face", id), &Who { id, status: *status, dot: false, hop: 0.0 }, 24.0, self.awake)).collect();
            row(faces).gap(4.0).pad(canvas::geom::Edges::all(8.0)).id("box").follow()
        }
        fn update(&mut self, _: (), _: &mut Cx) {}
    }
    fn stage(states: &[Option<Status>]) -> Stage<Box> {
        let view = Box { crew: Crew::seeded(7), states: states.to_vec(), awake: true };
        Stage::new(view, Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 280.0, h: 40.0 }, 1.0))
    }
    /// Klatki tylko wtedy, gdy widok o nie prosi. Zwraca, ile ich było.
    fn run(s: &mut Stage<Box>, from: f64, to: f64, mut see: impl FnMut(&Stage<Box>, f64)) -> usize {
        let (mut now, mut count) = (from, 0);
        while now < to {
            s.frame(now);
            see(s, now);
            count += 1;
            now = s.due().map_or(to, |due| due.max(now + 1.0));
        }
        count
    }
    fn mood(s: &Stage<Box>, id: &str) -> Mood {
        s.view.crew.known[id].mood
    }

    #[test]
    fn moving_changes_only_the_places_of_layers() {
        let mut s = stage(&[Some(Status::Ready), Some(Status::Working), Some(Status::NeedsPerson)]);
        s.frame(0.0);
        let still: Vec<_> = s.root.kids.iter().map(|figure| (figure.cmds.clone(), figure.kids[0].cmds.clone())).collect();
        let (mut bodies, mut eyes, mut shut) = ([0; 3], [0; 3], false);
        let mut before = s.root.clone();
        let count = run(&mut s, 0.0, 20_000.0, |s, _| {
            for (i, figure) in s.root.kids.iter().enumerate() {
                assert_eq!((&figure.cmds, &figure.kids[0].cmds), (&still[i].0, &still[i].1), "nic nie maluje się od nowa");
                bodies[i] += (figure.mat != before.kids[i].mat) as usize;
                eyes[i] += (figure.kids[0].mat != before.kids[i].kids[0].mat) as usize;
                shut |= figure.kids[0].mat.d < 0.3;
            }
            before = s.root.clone();
        });
        assert!(bodies.iter().chain(&eyes).all(|moves| *moves > 5) && shut, "{bodies:?} {eyes:?}");
        assert!(count < 20_000 / 33, "{count} klatek");
    }

    #[test]
    fn who_has_finished_is_glad_only_when_somebody_watched() {
        let mut s = stage(&[Some(Status::Working)]);
        run(&mut s, 0.0, 2000.0, |_, _| {});
        assert_eq!(mood(&s, "id-Ada"), Mood::Working);
        s.view.states = vec![Some(Status::Ready)];
        let mut glad = 0.0;
        run(&mut s, 2000.0, 8000.0, |s, now| if mood(s, "id-Ada") == Mood::Happy { glad = now });
        assert!((6000.0..6800.0).contains(&glad), "{glad}");
        for silent in [false, true] {
            s.view.states = vec![Some(Status::Working)];
            run(&mut s, 10_000.0, 11_000.0, |_, _| {});
            // Schowane okno albo serwer, który zamilkł.
            if silent { s.view.states = vec![None] } else { s.view.crew.sleep(); s.view.states = vec![Some(Status::Ready)] }
            run(&mut s, 11_000.0, 13_000.0, |s, now| assert!(now < 11_300.0 || mood(s, "id-Ada") == Mood::Usual));
        }
    }

    #[test]
    fn eyes_follow_the_pointer() {
        let mut s = stage(&[None, None, None]);
        s.frame(0.0);
        s.pointer(Pointer::Move(Point { x: 48.0, y: 20.0 }), 10.0);
        run(&mut s, 10.0, 5000.0, |_, _| {});
        let sides: Vec<f32> = s.root.kids.iter().map(|figure| figure.kids[0].mat.x).collect();
        assert!(sides[0] > 1.0 && sides[1] == 0.0 && sides[2] < -1.0, "{sides:?}");
        s.pointer(Pointer::Leave, 5000.0);
        s.frame(5000.0);
        s.frame(5150.0);
        assert!(s.view.crew.known.values().all(|soul| soul.to == AHEAD || soul.turned >= 5000.0));
    }

    #[test]
    fn asleep_or_without_animations_nobody_asks_for_a_frame() {
        let mut s = stage(&[Some(Status::Working); 9]);
        run(&mut s, 0.0, 3000.0, |_, _| {});
        assert!(s.due().is_some());
        for still in [false, true] {
            (s.view.awake, s.cx.motion.still) = (still, still);
            s.frame(3000.0);
            assert_eq!(s.due(), None);
            assert!(s.root.kids.iter().all(|figure| figure.mat == Mat::shift(figure.mat.x, 8.0) && figure.kids[0].mat == Mat::ID), "nikt nie zostaje w pół ruchu");
        }
    }

    #[test]
    fn a_dot_and_a_calm_face() {
        let agent = |status| Agent { id: "id-Ada".into(), status, ..Agent::default() };
        assert!(Who::of(&agent(Some(Status::NeedsPerson)), false).dot && Who::of(&agent(None), true).dot && !Who::of(&agent(Some(Status::Working)), false).dot);
        let s = |status| { let mut s = stage(&[status]); s.frame(0.0); s.root.kids[0].opacity };
        assert_eq!([Some(Status::Ready), Some(Status::Queued), Some(Status::Working), None].map(s), [0.62, 0.62, 1.0, 1.0]);
    }
}
