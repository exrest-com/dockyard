//! Dział Wentylatory: rozmowa z programem, niezapisane zmiany krzywych i przechodzenie między widokiem ogólnym a stroną wentylatora. Samym sprzętem steruje program. Co widać, jest w `overview`, `page` i `curve`, a co znaczą dane, w `state`.

pub mod curve;
mod overview;
mod page;
pub mod state;

use super::{bits::Sure, desk::Desk, Section};
use crate::keys;
use canvas::{
    curve::EASE,
    field::Input,
    geom::Mat,
    node::{column, Drag, Id, Node},
    stage::{Cx, Key},
};
use curve::{grip, shift, under, Numbers, Seen, CHART};
use state::{hottest, least, place, same_rules, within, Busy, Kind, Load, Now, One, Points, State, What};
use std::collections::{HashMap, HashSet, VecDeque};
use words::{pick, say};

/// Krzywa i czujniki. `fan: None` to wszystkie wentylatory karty; `points: None` przywraca zwykłą krzywą i zwykłe czujniki.
#[derive(Clone, PartialEq, Debug)]
pub struct Rule {
    pub fan: Option<String>,
    pub points: Option<Points>,
    pub sensors: Option<Vec<String>>,
}

/// Polecenie dla sprzętu.
#[derive(Clone, PartialEq, Debug)]
pub enum Order {
    /// Oddaje kartę Dockyardowi albo z powrotem jej samej (`fans_switch`, `on`).
    Switch(bool),
    /// Odinstalowuje pomocnika (`fans_remove`).
    Remove,
    /// Odczyt płyty i procesora (`fans_machine`, `on`).
    Machine(bool),
    /// Gniazdo płyty (`fans_socket`).
    Socket { fan: String, on: bool },
    /// Pełne obroty na chwilę (`fans_spin`).
    Spin { fan: String },
    /// W gnieździe jest pompka (`fans_pump`).
    Pump { fan: String, on: bool },
    /// Zapisuje krzywą (`fans_rule`).
    Rule(Rule),
}

/// Prośby tylko tego działu.
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// Karta i procesor według Windows (`load_state`). Odpowiedź: `Said::Load`.
    Load,
    /// Stan wentylatorów (`fans_state`). Odpowiedź: `Said::State` z tym samym numerem.
    State(u32),
    /// Polecenie. Odpowiedź, czyli nowy stan albo powód odmowy, też w `Said::State` z tym samym numerem.
    Order(u32, Order),
    /// Otwiera https://pawnio.eu/ w przeglądarce (`github_open`, `url`). Odmowa do `Window::answered`.
    Driver,
}

/// Co program mówi temu działowi.
#[derive(Clone, PartialEq, Debug)]
pub enum Said {
    Load(Option<Load>),
    State(u32, Result<State, String>),
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Card,
    Board,
    Renew,
    Again,
    Remove,
    Unsure,
    Driver,
    Open(String),
    Back,
    Step(i32),
    Reset,
    Plug,
    Spin,
    Pump,
    Choose(Option<String>),
    Listen(String),
    Pull(usize, Drag),
    Slide(usize, f32),
    Entry(usize, usize, Input),
    Nudge(usize, usize, i32),
}

/// Między odczytami.
const EVERY: f64 = 2000.0;
/// Starszy odczyt nie mówi już, co jest teraz.
const STALE: f64 = 8000.0;
/// Tyle po wyłączeniu karta może jeszcze stać w trybie ręcznym po nas.
const TAKES: f64 = 6000.0;
/// Klawisze przesuwają punkt po trochu, więc zapis czeka na ostatni z nich.
const SOON: f64 = 400.0;
/// Zaraz po zapisie usługa może jeszcze liczyć według poprzedniej krzywej.
const SETTLES: f64 = 300.0;
const NEVER: f64 = f64::NEG_INFINITY;

/// Zmiana, której program jeszcze nie potwierdził.
#[derive(Clone, Default)]
struct Edit {
    turn: u32,
    curve: Option<Points>,
    sensors: Option<Vec<String>>,
}

/// Co zrobić po odpowiedzi.
enum After {
    Poll,
    /// Odblokować przełączniki. Zablokowany gubi klawiaturę, więc ją odzyskuje.
    Free(Option<Id>),
    /// Zdjąć zmiany, które właśnie zapisano, a przedtem wysłać resztę krzywych.
    Keep { sent: Vec<(String, u32)>, rest: VecDeque<Rule> },
}

struct Flight {
    when: f64,
    order: bool,
    /// Czy polecenie, po którym pytamy, się udało.
    good: bool,
    after: After,
}

/// Punkt w ręku.
struct Hand {
    key: Vec<String>,
    /// Krzywa z początku ruchu, więc podniesieni sąsiedzi wracają na miejsce.
    before: Points,
}

pub struct Page {
    state: Option<State>,
    heard: f64,
    load: Option<Load>,
    loaded: f64,
    /// Od kiedy ktoś na to patrzy.
    begun: f64,
    watched: bool,
    /// Nie udało się zapytać o wentylatory.
    failed: bool,
    /// Kiedy wyłączono sterowanie kartą.
    left: f64,
    busy: Option<Busy>,
    /// Gniazda, z których przyszedł już sygnał obrotów.
    spun: HashSet<String>,
    edits: HashMap<String, Edit>,
    /// Kiedy wentylatorowi zapisano krzywą.
    saved: HashMap<String, f64>,

    // Odpowiedzi przychodzą w dowolnej kolejności. Pytanie wysłane, zanim skończyło się jakieś polecenie, może go nie znać.
    turn: u32,
    settled: u32,
    newest: u32,
    asked: f64,
    flights: HashMap<u32, Flight>,
    /// Kiedy zapytać znowu o kartę z Windows i o wentylatory. Każde ma swój zegar, żeby jedno nie czekało na drugie.
    polls: [Option<f64>; 2],

    /// Wentylatory, których punkty na ekranie są nowsze niż wysłane.
    unsaved: Option<Vec<String>>,
    later: Option<f64>,
    hand: Option<Hand>,

    sure: Sure,
    /// Otwarta jest strona wentylatora.
    opened: bool,
    /// Którego; `None` to wszystkie na karcie.
    pick: Option<String>,
    /// Kafelek, z którego ktoś wszedł.
    from: Option<String>,
    scrolled: f32,
    /// Zostaje, gdy wentylator zniknie.
    title: String,
    numbers: Numbers,
    captions: Vec<usize>,
    /// Numer wejścia strony i z której strony wchodzi.
    slide: (usize, f32),
}

impl Default for Page {
    fn default() -> Self {
        Page {
            state: None, heard: NEVER, load: None, loaded: NEVER, begun: 0.0, watched: false, failed: false, left: NEVER, busy: None, spun: HashSet::new(), edits: HashMap::new(), saved: HashMap::new(), turn: 0, settled: 0, newest: 0,
            asked: NEVER, flights: HashMap::new(), polls: [None; 2], unsaved: None, later: None, hand: None, sure: Sure::default(), opened: false, pick: None, from: None, scrolled: 0.0, title: String::new(), numbers: Numbers::default(),
            captions: Vec::new(), slide: (0, 0.0),
        }
    }
}

/// Jeden przystanek strzałek w tytule: wentylator i jego nazwa.
type Stop = (Option<String>, String);

/// Wentylatory karty z tą samą krzywą otwierają się razem.
fn whole(now: &Now) -> bool {
    now.fans.len() > 1 && same_rules(&now.fans)
}
fn shared(id: &str, now: &Now) -> Option<String> {
    Some(id.to_string()).filter(|_| !(whole(now) && now.fans.iter().any(|fan| fan.id == id)))
}
fn on_card(name: &str) -> String {
    say!("{name} karty", "{name} on the card")
}
/// Strony po kolei, tak jak kafelki.
fn stops(now: &Now) -> Vec<Stop> {
    let mut all: Vec<Stop> = if whole(now) { vec![(None, pick("Wentylatory karty", "Card fans").into())] } else { now.fans.iter().map(|fan| (Some(fan.id.clone()), on_card(&fan.name))).collect() };
    for silent in [false, true] {
        all.extend(now.sockets().filter(|one| one.silent == silent).map(|one| (Some(one.id.clone()), one.name.clone())));
    }
    all
}

impl Page {
    /* ---- co wiadomo teraz ---- */

    /// Odczyt, który się zestarzał, traci liczby, a nie udaje obecnego.
    fn snapshot(&self, time: f64) -> Now {
        let old = self.failed || time - self.heard > STALE;
        let blank = |sensors: &[state::Sensor]| -> Vec<state::Sensor> { sensors.iter().map(|sensor| state::Sensor { heat: sensor.heat.filter(|_| !old), ..sensor.clone() }).collect() };
        let look = |fan: &state::Fan, kind: Kind, runs: bool, plug: bool| {
            let known = self.asked - self.saved.get(&fan.id).copied().unwrap_or(NEVER) > SETTLES;
            let (mute, edit) = (plug && fan.rpm == Some(0), self.edits.get(&fan.id));
            let mut one = One { fan: fan.clone(), kind, plug, runs, edited: edit.is_some(), silent: mute && !self.spun.contains(&fan.id), quieted: mute && self.spun.contains(&fan.id) };
            one.fan.wish = fan.wish.filter(|_| known && !old);
            if old {
                (one.fan.speed, one.fan.rpm) = (None, None);
            }
            if let Some(edit) = edit {
                one.fan.curve = edit.curve.clone().unwrap_or(one.fan.curve);
                one.fan.sensors = edit.sensors.clone().unwrap_or(one.fan.sensors);
            }
            one
        };
        let state = self.state.clone().unwrap_or_default();
        let reads = state.machine.on && state.machine.game.is_none();
        // Kartą bez sterowania nie ma czego otwierać.
        let kind = if state.support.is_some() { Kind::Gauge } else { Kind::Card };
        let known: Vec<One> = state.fans.iter().filter(|fan| !fan.curve.is_empty()).map(|fan| look(fan, kind, state.on, false)).collect();
        let plugs = state.machine.fans.iter().filter(|fan| reads && !fan.curve.is_empty()).map(|fan| look(fan, if fan.can { Kind::Socket } else { Kind::Gauge }, fan.on, true))
            .filter(|one| one.kind == Kind::Socket || one.rpm != Some(0) || one.quieted).collect();
        let fine = time - self.loaded <= STALE;
        let load = self.load.as_ref().filter(|_| fine);
        let gpu = load.and_then(|load| load.gpu.clone());
        // Karta, której wentylatora nie znamy bliżej, ale Windows podaje jego obroty.
        let spare = || gpu.iter().filter_map(|gpu| gpu.fan).map(|rpm| One {
            fan: state::Fan { id: "windows/gpu".into(), name: pick("Wentylator karty", "Card fan").into(), rpm: Some(rpm), ..Default::default() }, kind: Kind::Gauge, plug: false, runs: false, edited: false, silent: false, quieted: false,
        }).collect();
        Now {
            known: self.state.is_some(), old, lost: self.failed || time - self.heard.max(self.begun) > STALE, leaving: time - self.left < TAKES, busy: self.busy.clone(), on: state.on, status: state.status, trouble: state.trouble,
            sensors: blank(&state.sensors), fans: known.iter().filter(|one| one.kind == Kind::Card).cloned().collect(), plugs, cards: if known.is_empty() { spare() } else { known }, support: state.support, installed: state.installed, outdated: state.outdated,
            cpu: load.filter(|_| !(self.state.is_some() && state.machine.on)).and_then(|load| load.cpu_heat), gpu, loaded: fine,
            machine: self.state.is_some().then(|| state::Board { sensors: if reads { blank(&state.machine.sensors) } else { Vec::new() }, ..state.machine }),
        }
    }

    /// Pokazane wentylatory.
    fn chosen(&self, now: &Now) -> Vec<One> {
        if !self.opened {
            return Vec::new();
        }
        let socket: Vec<One> = now.sockets().filter(|one| self.pick.as_ref() == Some(&one.id)).cloned().collect();
        if socket.is_empty() { now.fans.iter().filter(|one| self.pick.as_ref().is_none_or(|pick| *pick == one.id)).cloned().collect() } else { socket }
    }

    /// To, co widać na wykresie. Krzywa jest już w granicach tego wentylatora.
    fn seen(&self, now: &Now) -> Option<Seen> {
        let some = self.chosen(now);
        let first = some.first()?;
        let (floor, roof) = (some.iter().map(|one| least(one)).max()?, some.iter().map(|one| one.max).min()?);
        Some(Seen { key: some.iter().map(|one| one.id.clone()).collect(), points: within(&first.curve, floor, roof), floor, roof, border: some.iter().map(|one| one.min).max()?, heat: hottest(first, now).heat, idle: !self.runs(first, now) })
    }

    /* ---- rozmowa z programem ---- */

    /// Odpowiedź programu.
    pub fn hear(&mut self, said: Said, desk: &mut Desk, cx: &mut Cx) {
        match said {
            Said::Load(load) => {
                (self.load, self.loaded) = (load, cx.now);
                self.polls[0] = self.watched.then_some(cx.now + EVERY);
            }
            Said::State(turn, answer) => self.answer(turn, answer, desk, cx),
        }
        self.settle_gone(cx.now);
    }

    fn answer(&mut self, turn: u32, answer: Result<State, String>, desk: &mut Desk, cx: &mut Cx) {
        let Some(Flight { when, order, good, after }) = self.flights.remove(&turn) else { return };
        if !order {
            match answer {
                Ok(state) if turn >= self.settled.max(self.newest) => {
                    self.newest = turn;
                    self.take(state, when, cx.now);
                }
                Err(_) if matches!(after, After::Poll) => self.failed = true,
                _ => {}
            }
            return self.finish(after, good, desk, cx);
        }
        let late = turn < self.settled;
        self.turn += 1;
        self.settled = self.turn;
        let good = answer.is_ok();
        desk.note = answer.as_ref().err().cloned().unwrap_or_default();
        match answer {
            Ok(state) if !late => {
                self.take(state, when, cx.now);
                self.finish(after, good, desk, cx);
            }
            _ => self.ask(after, good, desk, cx.now), // nie wiadomo, co naprawdę jest
        }
    }

    fn take(&mut self, state: State, when: f64, now: f64) {
        if let Some(was) = &self.state {
            if was.on && !state.on {
                self.left = now;
            }
            if let Some(load) = self.load.as_mut().filter(|_| was.machine.on && !state.machine.on) {
                load.cpu_heat = None; // ta temperatura mogła być jeszcze z naszego odczytu
            }
        }
        self.spun.extend(state.machine.fans.iter().filter(|fan| fan.rpm.is_some_and(|rpm| rpm > 0)).map(|fan| fan.id.clone()));
        (self.state, self.heard, self.asked, self.failed) = (Some(state), now, when, false);
    }

    fn finish(&mut self, after: After, good: bool, desk: &mut Desk, cx: &mut Cx) {
        match after {
            After::Poll => self.polls[1] = self.watched.then_some(cx.now + EVERY),
            After::Free(place) => {
                self.busy = None;
                if let Some(place) = place.filter(|_| cx.focus_id().is_none()) {
                    cx.focus(place);
                }
            }
            After::Keep { sent, mut rest } => {
                if let Some(rule) = rest.pop_front().filter(|_| good) {
                    return self.send(Order::Rule(rule), After::Keep { sent, rest }, desk, cx.now);
                }
                for (id, turn) in sent {
                    if self.edits.get(&id).is_some_and(|edit| edit.turn == turn) {
                        self.edits.remove(&id);
                    }
                    self.saved.insert(id, cx.now);
                }
            }
        }
    }

    fn ask(&mut self, after: After, good: bool, desk: &mut Desk, now: f64) {
        self.turn += 1;
        self.flights.insert(self.turn, Flight { when: now, order: false, good, after });
        desk.tell(super::Act::Fans(Act::State(self.turn)));
    }
    fn send(&mut self, order: Order, after: After, desk: &mut Desk, now: f64) {
        self.turn += 1;
        self.flights.insert(self.turn, Flight { when: now, order: true, good: true, after });
        desk.tell(super::Act::Fans(Act::Order(self.turn, order)));
    }

    /// Polecenie, które blokuje przełączniki. `home` to przełącznik, z którego karty wyszło.
    fn order(&mut self, busy: Busy, home: Id, order: Order, desk: &mut Desk, cx: &Cx) {
        let near = cx.focus_id().filter(|id| *id == home || page::BUTTONS.iter().any(|name| *id == Id::from(*name)));
        self.busy = Some(busy);
        self.send(order, After::Free(near.map(|_| home)), desk, cx.now);
    }

    /* ---- zmiany krzywej i czujników ---- */

    fn edit(&mut self, curve: Option<Points>, sensors: Option<Vec<String>>, now: f64) {
        let ids: Vec<String> = self.chosen(&self.snapshot(now)).iter().map(|one| one.id.clone()).collect();
        self.turn += 1;
        for id in &ids {
            let edit = self.edits.entry(id.clone()).or_default();
            edit.turn = self.turn;
            edit.curve = curve.clone().or(edit.curve.take());
            edit.sensors = sensors.clone().or(edit.sensors.take());
        }
        if curve.is_some() {
            self.unsaved = Some(ids);
        }
    }

    /// Dopóki nie ma odpowiedzi na ostatnią zmianę, na ekranie jest ona, a nie to, co mówi program.
    fn keep(&mut self, rules: Vec<Rule>, desk: &mut Desk, now: f64) {
        (self.later, self.unsaved) = (None, None);
        let sent = self.chosen(&self.snapshot(now)).iter().map(|one| (one.id.clone(), self.edits.get(&one.id).map_or(0, |edit| edit.turn))).collect();
        let mut rest = VecDeque::from(rules);
        if let Some(rule) = rest.pop_front() {
            self.send(Order::Rule(rule), After::Keep { sent, rest }, desk, now);
        }
    }
    fn save(&mut self, desk: &mut Desk, now: f64) {
        if let Some(seen) = self.seen(&self.snapshot(now)) {
            self.keep(vec![Rule { fan: self.pick.clone(), points: Some(seen.points), sensors: None }], desk, now);
        }
    }
    fn drop(&mut self, desk: &mut Desk, now: f64) {
        if self.unsaved.is_some() {
            self.save(desk, now);
        }
    }
    /// Liczba, której nie zatwierdzono, też ma się zapisać, gdy strona znika.
    fn settle(&mut self, now: f64) {
        if let Some((index, part)) = self.numbers.typed() {
            self.typed(index, part, now);
        }
    }
    fn send_all(&mut self, desk: &mut Desk, now: f64) {
        self.settle(now);
        self.drop(desk, now);
    }

    fn move_to(&mut self, points: &[(u8, u8)], index: usize, heat: f32, speed: f32, now: f64) {
        let Some(seen) = self.seen(&self.snapshot(now)).filter(|_| index < points.len()) else { return };
        let points = shift(points, index, heat, speed, seen.floor, seen.roof);
        // Samo kliknięcie punktu niczego nie zmienia, więc nie ma też czego zapisywać.
        if points != seen.points {
            self.edit(Some(points), None, now);
        }
    }
    /// Bierze wpisaną liczbę.
    fn typed(&mut self, index: usize, part: usize, now: f64) {
        let (Some(value), Some(seen)) = (self.numbers.value(index, part), self.seen(&self.snapshot(now))) else { return };
        let Some((heat, speed)) = seen.points.get(index).map(|(heat, speed)| (*heat as f32, *speed as f32)) else { return };
        if value != [heat, speed][part] {
            self.move_to(&seen.points, index, if part == 0 { value } else { heat }, if part == 0 { speed } else { value }, now);
            self.later = Some(now + SOON);
        }
    }
    /// Strzałka przy liczbie: krok od tego, co stoi w polu, i od razu.
    fn nudge(&mut self, index: usize, part: usize, by: i32, now: f64) {
        let Some(seen) = self.seen(&self.snapshot(now)).filter(|seen| index < seen.points.len()) else { return };
        let (heat, speed) = seen.points[index];
        let (low, high) = if part == 0 { curve::room(&seen.points, index) } else { (seen.floor, seen.roof) };
        let was = self.numbers.now(index, part).unwrap_or(if part == 0 { heat } else { speed } as f32);
        self.numbers.undo();
        let to = (was + by as f32).min(high as f32).max(low as f32);
        self.move_to(&seen.points, index, if part == 0 { to } else { heat as f32 }, if part == 0 { speed as f32 } else { to }, now);
        self.later = Some(now + SOON);
    }

    fn pull(&mut self, index: usize, drag: Drag, desk: &mut Desk, cx: &mut Cx) {
        match drag {
            Drag::Down { .. } => {
                self.settle(cx.now); // inaczej ruch zacząłby od krzywej sprzed wpisania
                self.later = None;
                self.hand = self.seen(&self.snapshot(cx.now)).map(|seen| Hand { key: seen.key, before: seen.points });
            }
            Drag::Move { .. } => {
                let (Some(at), Some(chart), Some(seen)) = (cx.pointer, cx.place(CHART), self.seen(&self.snapshot(cx.now))) else { return };
                // Gniazdo może zniknąć w trakcie ruchu, na przykład na czas gry.
                let Some(before) = self.hand.as_ref().filter(|hand| hand.key == seen.key).map(|hand| hand.before.clone()) else { return };
                let (heat, speed) = under(chart, at.x, at.y);
                self.move_to(&before, index, heat, speed, cx.now);
            }
            Drag::Up { .. } | Drag::Lost => {
                self.hand = None;
                self.drop(desk, cx.now);
            }
        }
    }

    /// Czujniki wysyła się razem z krzywą, więc wentylatory z różnymi krzywymi dostają je osobno, każdy ze swoją.
    fn listen(&mut self, id: &str, desk: &mut Desk, now: f64) {
        let snapshot = self.snapshot(now);
        let some = self.chosen(&snapshot);
        let Some(first) = some.first() else { return };
        let heard: Vec<String> = state::sources(first, &snapshot).iter().map(|sensor| sensor.id.clone()).filter(|one| first.sensors.contains(one) != (one == id)).collect();
        if heard.is_empty() {
            return; // jakiejś musi słuchać
        }
        self.edit(None, Some(heard.clone()), now);
        let rule = |fan: Option<String>, one: &One| Rule { fan, points: Some(one.curve.clone()), sensors: Some(heard.clone()) };
        let rules = if some.iter().all(|one| one.curve == first.curve) { vec![rule(self.pick.clone(), first)] } else { some.iter().map(|one| rule(Some(one.id.clone()), one)).collect() };
        self.keep(rules, desk, now);
    }

    /// Wentylator zniknął: niezapisanej zmiany nie wolno przenieść na inny.
    fn settle_gone(&mut self, now: f64) {
        let now = self.snapshot(now);
        if self.opened && self.pick.is_none() && now.fans.len() == 1 {
            self.pick = Some(now.fans[0].id.clone());
        }
        // Także wtedy, gdy z kilku razem został jeden: zmiana zniknionego wróciłaby z nim, jakby działała.
        let here = self.chosen(&now);
        if let Some(unsaved) = &mut self.unsaved {
            for id in unsaved.extract_if(.., |id| here.iter().all(|one| one.id != *id)) {
                self.edits.remove(&id);
            }
            if unsaved.is_empty() {
                (self.unsaved, self.later) = (None, None);
            }
        }
    }

    /* ---- widok ogólny i strona wentylatora ---- */

    fn turn_to(&mut self, inside: bool, way: f32, desk: &mut Desk) {
        if inside {
            self.scrolled = desk.rolled;
        }
        self.opened = inside;
        self.captions.clear();
        self.numbers.undo();
        desk.roll = Some(if inside { 0.0 } else { self.scrolled });
        self.slide = (self.slide.0 + 1, way);
    }
    fn open(&mut self, id: String, desk: &mut Desk, cx: &mut Cx) {
        self.pick = shared(&id, &self.snapshot(cx.now));
        self.from = Some(id);
        self.sure.away();
        self.turn_to(true, 1.0, desk);
        cx.focus(page::HOME);
    }
    fn back(&mut self, desk: &mut Desk, cx: &mut Cx) {
        self.send_all(desk, cx.now);
        self.turn_to(false, -1.0, desk);
        if let Some(from) = &self.from {
            cx.focus(overview::tile(from));
        }
    }
    /// Na którym przystanku stoimy. Jeden wentylator ze wspólnej strony karty to wciąż ten sam przystanek.
    fn stop_at(&self, all: &[Stop], now: &Now) -> usize {
        let at = self.pick.as_deref().and_then(|id| shared(id, now)).or_else(|| now.fans.first().filter(|_| !whole(now)).map(|fan| fan.id.clone()));
        all.iter().position(|(id, _)| *id == at).unwrap_or(0)
    }
    fn step(&mut self, by: i32, desk: &mut Desk, now: f64) {
        self.send_all(desk, now);
        let snapshot = self.snapshot(now);
        let all = stops(&snapshot);
        if all.is_empty() {
            return;
        }
        let (id, _) = &all[(self.stop_at(&all, &snapshot) as i32 + by).rem_euclid(all.len() as i32) as usize];
        self.from = id.clone().or_else(|| snapshot.fans.first().map(|fan| fan.id.clone()));
        self.pick = id.clone();
        self.captions.clear();
        self.slide = (self.slide.0 + 1, by as f32);
    }

    /// Po tylu milisekundach coś na ekranie się zmieni, choćby program milczał.
    fn wait(&mut self, desk: &mut Desk, cx: &mut Cx) {
        let now = cx.now;
        if self.later.is_some_and(|at| at <= now) {
            self.later = None;
            self.drop(desk, now);
        }
        if self.polls[0].is_some_and(|at| at <= now) {
            self.polls[0] = None;
            desk.tell(super::Act::Fans(Act::Load));
        }
        if self.polls[1].is_some_and(|at| at <= now) {
            self.polls[1] = None;
            self.ask(After::Poll, true, desk, now);
        }
        // Gdy następna odpowiedź się spóźnia, liczby trzeba zdjąć z ekranu także bez niej.
        let ages = [self.heard, self.loaded, self.begun].map(|at| Some(at + STALE + 50.0));
        for at in ages.into_iter().chain([self.later, self.polls[0], self.polls[1], Some(self.left + TAKES + 50.0)]).flatten().filter(|at| at.is_finite() && *at > now) {
            cx.later(at - now);
        }
    }
}

impl Section for Page {
    type Msg = Msg;

    fn start(&mut self, desk: &mut Desk, cx: &mut Cx) {
        (self.watched, self.begun, self.failed, self.polls) = (true, cx.now, false, [None; 2]);
        desk.tell(super::Act::Fans(Act::Load));
        self.ask(After::Poll, true, desk, cx.now);
    }
    fn stop(&mut self, desk: &mut Desk, cx: &mut Cx) {
        self.send_all(desk, cx.now);
        self.sure.away();
        (self.watched, self.polls) = (false, [None; 2]);
    }
    fn leave(&mut self, _: &mut Desk, _: &mut Cx) {
        self.opened = false;
    }
    fn again(&mut self, desk: &mut Desk, cx: &mut Cx) {
        if self.opened {
            self.send_all(desk, cx.now);
            self.scrolled = 0.0;
            self.turn_to(false, 0.0, desk);
        }
    }
    fn flush(&mut self, desk: &mut Desk, now: f64) {
        self.send_all(desk, now);
    }

    fn node(&mut self, cx: &mut Cx, desk: &mut Desk, room: f32) -> Node<Msg> {
        self.wait(desk, cx);
        let now = self.snapshot(cx.now);
        let inside = if self.opened { self.page(cx, &now, room) } else { self.overview(cx, &now, room) };
        let (turn, way) = self.slide;
        match cx.play("wejście wentylatora", turn, 240.0).filter(|_| turn > 0 && way != 0.0) {
            Some(t) => {
                let far = EASE.at(t);
                column([inside]).opacity(far.max(0.001)).mat(Mat::shift(way * 22.0 * (1.0 - far), 0.0))
            }
            None => column([inside]),
        }
    }

    fn update(&mut self, message: Msg, desk: &mut Desk, cx: &mut Cx) -> Option<super::Act> {
        let time = cx.now;
        match message {
            Msg::Card | Msg::Board | Msg::Renew | Msg::Again | Msg::Plug | Msg::Spin | Msg::Pump => self.flip(message, desk, cx),
            Msg::Remove => {
                if self.sure.press(time) {
                    self.sure.away();
                    let about = Some(pick("Usuwam pomocnika. Windows zapyta o zgodę administratora…", "Removing the helper. Windows will ask for administrator permission…"));
                    self.order(Busy { what: What::Card, on: false, about }, overview::switch(What::Card), Order::Remove, desk, cx);
                }
            }
            Msg::Unsure => self.sure.away(),
            Msg::Driver => return Some(super::Act::Fans(Act::Driver)),
            Msg::Open(id) => self.open(id, desk, cx),
            Msg::Back => self.back(desk, cx),
            Msg::Step(by) => self.step(by, desk, time),
            Msg::Reset => {
                self.numbers.undo();
                self.edit(None, None, time); // odpowiedź na wcześniejszy zapis już tej zmiany nie zdejmie
                self.keep(vec![Rule { fan: self.pick.clone(), points: None, sensors: None }], desk, time);
            }
            Msg::Choose(id) => {
                self.send_all(desk, time); // to jeszcze zmiana poprzedniego wentylatora
                self.pick = id;
                self.captions.clear();
                self.settle_gone(time);
            }
            Msg::Listen(id) => self.listen(&id, desk, time),
            Msg::Pull(index, drag) => self.pull(index, drag, desk, cx),
            Msg::Slide(index, to) => {
                if let Some(seen) = self.seen(&self.snapshot(time)).filter(|seen| index < seen.points.len()) {
                    self.move_to(&seen.points, index, seen.points[index].0 as f32, to, time);
                    self.later = Some(time + SOON);
                }
            }
            Msg::Entry(index, part, input) => {
                let enter = matches!(input, Input::Key(Key::Down(keys::ENTER, _)));
                if self.numbers.take(index, part, input, cx) == curve::Said::Done(index, part) {
                    self.typed(index, part, time);
                    if enter {
                        self.numbers.choose(index, part);
                    }
                }
            }
            Msg::Nudge(index, part, by) => self.nudge(index, part, by, time),
        }
        None
    }

    fn key(&mut self, key: &Key, desk: &mut Desk, cx: &mut Cx) -> bool {
        let Key::Down(code, mods) = key else { return false };
        if !self.opened || mods.ctrl || mods.alt {
            return false;
        }
        match *code {
            keys::ESCAPE => {
                if !self.numbers.undo() {
                    self.back(desk, cx);
                }
                return true;
            }
            keys::BROWSER_BACK => {
                self.back(desk, cx);
                return true;
            }
            _ => {}
        }
        let (heat, speed) = match *code {
            keys::LEFT => (-1.0, 0.0),
            keys::RIGHT => (1.0, 0.0),
            keys::UP => (0.0, 1.0),
            keys::DOWN => (0.0, -1.0),
            _ => return false,
        };
        if let Some((index, part)) = self.numbers.at(cx).filter(|_| speed != 0.0) {
            self.nudge(index, part, speed as i32, cx.now);
            return true;
        }
        let Some(seen) = self.seen(&self.snapshot(cx.now)) else { return false };
        let Some(index) = (0..seen.points.len()).find(|index| cx.focused(grip(*index))) else { return false };
        let (at, was) = seen.points[index];
        self.move_to(&seen.points, index, at as f32 + heat, was as f32 + speed, cx.now);
        self.later = Some(cx.now + SOON);
        true
    }

    fn focused(&mut self, id: Id, _: &mut Desk) {
        if id != Id::from(page::REMOVE) {
            self.sure.away();
        }
    }
}

/// Urządzenie czujnika: karta, z której jest.
fn device<'a>(sensor: &'a state::Sensor, now: &'a Now) -> &'a str {
    let home = place(&sensor.id);
    now.fans.iter().find(|fan| fan.id.starts_with(home) && fan.id[home.len()..].starts_with('/')).map_or(&sensor.name, |fan| &fan.device)
}

#[cfg(test)]
mod tests;
