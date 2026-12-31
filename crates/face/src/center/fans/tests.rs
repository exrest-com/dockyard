use super::{state::*, *};
use crate::center::{self, trial::Trial, Chapter};
use canvas::{
    geom::pt,
    node::Role,
    stage::{Button, Pointer},
};
use serde_json::{from_value, json, Value};

const USUAL: [(u8, u8); 6] = [(30, 20), (50, 30), (60, 46), (70, 68), (80, 92), (88, 100)];

fn card(at: u32, more: Value) -> Value {
    let base = json!({ "id": format!("nvidia/0/fan{at}"), "name": format!("Wentylator {}", at + 1), "device": "Karta", "min": 30, "max": 100, "rest": true, "speed": 41, "rpm": 1200 + at * 60, "hands": "auto", "curve": USUAL, "sensors": ["nvidia/0/core"] });
    merge(base, more)
}
fn socket(name: &str, rpm: u32, more: Value) -> Value {
    let pump = name == "Pompka";
    let base = json!({ "id": format!("board/x/{name}"), "name": name, "pump": pump, "speed": if rpm > 0 { 35 } else { 40 }, "rpm": rpm, "can": true, "min": if pump { 60 } else { 30 }, "max": 100, "manual": false, "curve": USUAL, "sensors": ["cpu/package"] });
    merge(base, more)
}
fn merge(mut base: Value, more: Value) -> Value {
    if let (Some(base), Value::Object(more)) = (base.as_object_mut(), more) {
        base.extend(more);
    }
    base
}
fn off() -> Value {
    json!({ "sensors": [{ "id": "nvidia/0/core", "name": "Karta graficzna", "heat": 60 }], "fans": [card(0, json!({})), card(1, json!({}))], "machine": {} })
}
/// Karta działa według krzywej.
fn works(first: Value, second: Value) -> Value {
    let one = |at, more| card(at, merge(json!({ "driven": "curve", "wish": 46, "hands": "manual" }), more));
    merge(off(), json!({ "on": true, "status": "works", "installed": true, "fans": [one(0, first), one(1, second)] }))
}
/// Odczyt płyty działa, a karta stoi z boku.
fn board(fans: Value) -> Value {
    let sensors = json!([{ "id": "cpu/package", "name": "Procesor", "heat": 55 }, { "id": "board/x/heat3", "name": "Chipset", "heat": 58 }]);
    merge(off(), json!({ "installed": true, "machine": { "on": true, "status": "works", "sensors": sensors, "fans": fans } }))
}
fn sockets() -> Value {
    json!([socket("Pompka", 0, json!({})), socket("Obudowa 1", 732, json!({})), socket("Obudowa 3", 0, json!({}))])
}

fn acts(all: Vec<center::Act>) -> Vec<Act> {
    all.into_iter().filter_map(|act| if let center::Act::Fans(act) = act { Some(act) } else { None }).collect()
}
fn orders(all: &[Act]) -> Vec<Order> {
    all.iter().filter_map(|act| if let Act::Order(_, order) = act { Some(order.clone()) } else { None }).collect()
}
fn rules(all: &[Act]) -> Vec<Rule> {
    orders(all).into_iter().filter_map(|order| if let Order::Rule(rule) = order { Some(rule) } else { None }).collect()
}

/// Program na niby: pamięta stan i odpowiada na wszystko od razu.
struct Rig {
    trial: Trial,
    state: Value,
    late: bool,
    /// Prośby, na które nikt jeszcze nie odpowiedział.
    open: Vec<Act>,
}

impl Rig {
    fn open(state: Value) -> Self {
        let mut rig = Rig { trial: Trial::open(Chapter::Fans), state, late: false, open: Vec::new() };
        rig.trial.hear(center::Said::Fans(Said::Load(from_value(json!({ "gpu": { "name": "Karta", "heat": 60, "fan": 0 } })).ok())));
        rig.answer(1, None);
        rig.trial.said();
        rig
    }
    fn answer(&mut self, turn: u32, refusal: Option<&str>) {
        let answer = refusal.map_or_else(|| Ok(from_value(self.state.clone()).expect("stan")), |words| Err(words.to_string()));
        self.trial.hear(center::Said::Fans(Said::State(turn, answer)));
    }
    fn set(&mut self, state: Value) {
        self.state = state;
        // Następne pytanie wychodzi dwie sekundy po odpowiedzi.
        self.trial.wait(2100.0);
        self.serve();
    }
    /// Odpowiada na wszystko, o co dział zapytał, i oddaje to.
    fn serve(&mut self) -> Vec<Act> {
        let mut all = Vec::new();
        for _ in 0..4 {
            let said = acts(self.trial.said());
            for act in self.open.drain(..).chain(said.clone()).collect::<Vec<_>>() {
                match &act {
                    Act::State(turn) | Act::Order(turn, _) if !self.late => self.answer(*turn, None),
                    Act::Load => self.trial.hear(center::Said::Fans(Said::Load(from_value(json!({ "gpu": { "name": "Karta", "heat": 60, "fan": 0 } })).ok()))),
                    _ => {}
                }
            }
            all.extend(said);
        }
        all
    }
    fn press(&mut self, name: &str) -> Vec<Act> {
        let said = acts(self.trial.press(name));
        self.open.extend(said.clone());
        said
    }
    /// Kliknięcie i od razu odpowiedź.
    fn click(&mut self, name: &str) -> Vec<Order> {
        let said = self.press(name);
        for act in &said {
            if let Act::State(turn) | Act::Order(turn, _) = act {
                self.answer(*turn, None);
            }
        }
        let mut all = orders(&said);
        all.extend(orders(&self.serve()));
        all
    }
    fn page(&self) -> &Page {
        &self.trial.stage.view.fans
    }
    fn points(&self) -> Points {
        let page = self.page();
        page.seen(&page.snapshot(self.trial.now)).expect("krzywa").points
    }
    /// Przesuwa punkt myszą o tyle pikseli.
    fn pull(&mut self, index: usize, dx: f32, dy: f32) -> Vec<Act> {
        let from = self.trial.stage.cx.place(grip(index)).expect("punkt").center();
        let to = pt(from.x + dx, from.y + dy);
        let now = self.trial.now;
        for what in [Pointer::Move(from), Pointer::Down(Button::Left, from), Pointer::Move(to), Pointer::Up(Button::Left, to)] {
            self.trial.stage.pointer(what, now);
        }
        self.trial.wait(100.0);
        let said = acts(self.trial.said());
        self.open.extend(said.clone());
        said
    }
    fn typed(&mut self, index: usize, part: usize, words: &str) {
        self.trial.stage.cx.focus(curve::entry(index, part));
        self.trial.wait(50.0);
        self.trial.stage.view.fans.numbers.choose(index, part);
        self.trial.typed(words);
    }
    fn locked(&self, name: &str) -> bool {
        self.trial.stage.items().iter().filter(|item| item.name == name).all(|item| !item.press)
    }
}

/* ---- znaczenie danych ---- */

fn now_of(state: Value) -> Now {
    let page = Page { state: Some(from_value(state).unwrap()), heard: 0.0, asked: 0.0, ..Page::default() };
    page.snapshot(100.0)
}

#[test]
fn a_curve_grows_evenly_between_points_and_stands_beyond_them() {
    assert_eq!([0.0, 30.0, 55.0, 60.0, 69.0, 99.0].map(|heat| speed_at(&USUAL, heat)), [20, 20, 38, 46, 66, 100]);
    assert_eq!(within(&USUAL, 30, 90)[..2], [(30, 30), (50, 30)]);
}

#[test]
fn a_tile_and_the_reason_say_who_really_steers() {
    let say = |state: Value| {
        let now = now_of(state);
        (holder(&now.fans[0], &now).0, reason(&now.fans[0], &now))
    };
    assert_eq!(say(works(json!({}), json!({}))), (Who::Us, "obrotów przy 60°C".into()));
    assert_eq!(say(works(json!({ "wish": 45 }), json!({}))), (Who::Us, "Dockyard pomija drobne wahania".into()));
    assert_eq!(say(works(json!({ "driven": "auto", "wish": 20 }), json!({}))), (Who::Own, "karta decyduje sama".into()));
    assert_eq!(say(works(json!({ "wish": 20 }), json!({}))), (Who::Us, "za chwilę zdecyduje sama karta".into()));
    assert_eq!(say(works(json!({ "driven": "full" }), json!({}))), (Who::Full, "teraz pełne obroty, dla bezpieczeństwa".into()));
    assert_eq!(say(works(json!({ "driven": null }), json!({}))), (Who::Wait, "Dockyard jeszcze nie steruje".into()));
    assert_eq!(say(merge(off(), json!({ "fans": [card(0, json!({ "hands": "manual" }))] }))), (Who::Other, "teraz steruje inny program".into()));
    assert_eq!(say(off()), (Who::Own, "teraz steruje karta".into()));
}

#[test]
fn a_header_left_in_manual_mode_is_somebody_elses_only_when_such_a_program_runs() {
    let held = |more: Value, rival: Option<&str>| {
        let mut state = board(json!([socket("Obudowa 1", 700, more)]));
        state["machine"]["rival"] = json!(rival);
        let now = now_of(state);
        let one = now.sockets().next().unwrap();
        holder(one, &now)
    };
    assert_eq!(held(json!({ "manual": true }), None), (Who::Own, "BIOS".into()));
    assert_eq!(held(json!({ "manual": true }), Some("FanControl")), (Who::Other, "FanControl".into()));
    assert_eq!(held(json!({ "on": true, "driven": "other" }), None), (Who::Other, "inny program".into()));
    assert_eq!(held(json!({ "driven": "curve", "spinning": true }), None).0, Who::Trial);
    assert_eq!(held(json!({ "driven": "other", "spinning": true }), None).0, Who::Other, "cudzego nie rozkręca i nie udaje, że tak");
}

#[test]
fn turns_in_words() {
    let words = |first: Value, second: Value| {
        let now = now_of(works(first, second));
        turning(&now.fans, &now)
    };
    let two = |a: &str, b: &str| (a.to_string(), b.to_string());
    assert_eq!(words(json!({}), json!({})), two("1200–1260", "obrotów na minutę · ustawione 41%"));
    assert_eq!(words(json!({ "rpm": 0, "speed": 0 }), json!({ "rpm": 0, "speed": 0 })), two("Stoją", "0 obrotów na minutę"));
    assert_eq!(words(json!({ "rpm": null }), json!({})), two("41%", "ustawione, obrotów nie podaje"));
    assert_eq!(words(json!({ "rpm": null, "speed": null }), json!({ "rpm": null })), two("–", "nie podaje obrotów"));
    assert_eq!((number(9999), number(12_345)), ("9999".into(), "12\u{a0}345".into()));
}

/* ---- widok ogólny ---- */

#[test]
fn control_is_off_at_first_and_a_refusal_takes_the_switch_back() {
    let mut rig = Rig::open(off());
    assert_eq!(rig.trial.role("Karta graficzna"), Some(Role::Switch(false)));
    assert!(rig.trial.reads("Karta steruje sobą sama. Przy włączeniu Windows zapyta") && rig.trial.reads("Battlefield 6") && rig.trial.reads("odczyt jest wyłączony"));
    let said = rig.press("Karta graficzna");
    let [Act::Order(turn, Order::Switch(true))] = said[..] else { panic!("{said:?}") };
    assert!(rig.trial.reads("Czekam na zgodę administratora w oknie Windows…"));
    assert!(rig.locked("Karta graficzna") && rig.locked("Płyta główna i procesor"));
    rig.answer(turn, Some("Bez zgody administratora nie da się tego zrobić"));
    assert!(rig.trial.reads("Bez zgody administratora nie da się tego zrobić"));
    rig.serve();
    assert_eq!((rig.trial.role("Karta graficzna"), rig.trial.focus()), (Some(Role::Switch(false)), "Karta graficzna".into()));
}

#[test]
fn both_switches_turn_on_and_off() {
    let mut rig = Rig::open(works(json!({}), json!({})));
    assert!(rig.trial.reads("Działa według krzywej"));
    assert_eq!(rig.click("Karta graficzna"), [Order::Switch(false)]);
    assert_eq!(rig.click("Płyta główna i procesor"), [Order::Machine(true)]);
    rig.set(board(sockets()));
    assert!(rig.trial.reads("Działa. Gniazdami steruje BIOS") && rig.trial.reads("czujnik w procesorze") && rig.trial.reads("Chipset") && !rig.trial.reads("Battlefield 6"));
    assert_eq!(rig.click("Płyta główna i procesor"), [Order::Machine(false)]);
    rig.trial.rests();
}

#[test]
fn removing_the_helper_asks_first() {
    let mut rig = Rig::open(merge(off(), json!({ "installed": true })));
    assert!(rig.press("Usuń pomocnika").is_empty() && rig.trial.reads("Kliknij jeszcze raz, żeby usunąć pomocnika"));
    rig.trial.wait(800.0);
    assert_eq!(orders(&rig.press("Na pewno?")), [Order::Remove]);
    assert!(rig.trial.reads("Usuwam pomocnika. Windows zapyta o zgodę administratora…"));
}

#[test]
fn a_missing_driver_and_an_old_helper_have_their_buttons() {
    let mut rig = Rig::open(merge(off(), json!({ "machine": { "missing": "Nie ma sterownika PawnIO." } })));
    assert!(rig.locked("Płyta główna i procesor") && rig.trial.reads("Nie ma sterownika PawnIO.") && rig.trial.reads("potrzebny sterownik PawnIO"));
    assert_eq!(rig.press("Pobierz PawnIO"), [Act::Driver]);
    rig.set(merge(works(json!({}), json!({})), json!({ "outdated": true })));
    assert!(rig.trial.reads("Pomocnik jest ze starszej wersji Dockyarda"));
    assert_eq!(rig.click("Odśwież"), [Order::Switch(true)]);
    rig.set(merge(board(sockets()), json!({ "outdated": true })));
    assert_eq!(rig.click("Odśwież"), [Order::Machine(true)]);
}

#[test]
fn a_card_without_control_is_only_shown() {
    let mut rig = Rig::open(merge(off(), json!({ "support": "Ta karta nie pozwala programom zmieniać obrotów" })));
    assert!(rig.locked("Karta graficzna") && rig.trial.reads("Tą kartą nie da się sterować") && rig.trial.reads("Ta karta nie pozwala programom zmieniać obrotów") && rig.trial.reads("41% · tylko odczyt"));
    assert_eq!(rig.trial.role("Wentylator 1"), None);
    rig.set(json!({ "support": "Sterowanie działa na razie tylko z kartami NVIDIA" }));
    assert!(rig.trial.reads("Wentylator karty") && rig.trial.reads("Stoi"), "obroty podaje Windows");
}

#[test]
fn a_header_without_a_signal_stands_apart_and_one_that_lost_it_stays() {
    let mut rig = Rig::open(board(sockets()));
    assert_eq!((rig.trial.value("Obudowa 1"), rig.trial.value("Obudowa 3")), ("732 obr./min, 35% · BIOS".into(), "bez sygnału, 40% · BIOS".into()));
    rig.set(board(json!([socket("Obudowa 1", 0, json!({})), socket("Obudowa 9", 0, json!({ "can": false }))])));
    assert_eq!(rig.trial.value("Obudowa 1"), "sygnał zniknął, 40% · BIOS");
    assert!(!rig.trial.reads("Obudowa 9"), "bez sterowania i bez sygnału nie ma co pokazać");
}

#[test]
fn numbers_go_away_when_answers_stop_coming() {
    let mut rig = Rig::open(board(sockets()));
    rig.late = true;
    assert!(rig.trial.reads("55°C"));
    for _ in 0..5 {
        rig.trial.wait(2000.0);
    }
    assert!(!rig.trial.reads("55°C") && rig.trial.reads("Nie udało się sprawdzić karty") && rig.trial.value("Obudowa 1") == "–, nie wiadomo");
    let asked = acts(rig.trial.said());
    let Some(Act::State(turn)) = asked.iter().find(|act| matches!(act, Act::State(_))) else { panic!("{asked:?}") };
    rig.answer(*turn, None);
    assert!(rig.trial.reads("55°C"));
}

#[test]
fn only_a_watched_section_asks() {
    let mut rig = Rig::open(off());
    rig.trial.wait(2100.0);
    let asked = acts(rig.trial.said());
    assert!(asked.contains(&Act::Load) && asked.iter().any(|act| matches!(act, Act::State(_))));
    rig.trial.stage.view.rest(&mut rig.trial.stage.cx);
    for act in asked {
        if let Act::State(turn) = act {
            rig.answer(turn, None);
        }
    }
    rig.trial.wait(9000.0);
    assert_eq!(acts(rig.trial.said()), []);
}

/* ---- strona wentylatora ---- */

#[test]
fn a_tile_opens_its_page_and_every_way_leads_back() {
    let mut rig = Rig::open(board(sockets()));
    let inside = |rig: &Rig| rig.trial.has("Przywróć zwykłą");
    for way in 0..4 {
        rig.press("Obudowa 1");
        assert!(inside(&rig) && rig.trial.reads("Najmniej 30%"), "droga {way}");
        assert_eq!(rig.trial.stage.cx.focus_id(), Some(Id::from(page::HOME)));
        match way {
            0 => drop(rig.trial.press_at("Wentylatory", 1)),
            1 => rig.trial.key(keys::ESCAPE),
            2 => rig.trial.key(keys::BROWSER_BACK),
            _ => drop(rig.trial.press_at("Wentylatory", 0)),
        }
        assert!(!inside(&rig), "droga {way}");
        if way < 3 {
            assert_eq!(rig.trial.focus(), "Obudowa 1");
        }
        rig.serve();
    }
}

#[test]
fn arrows_go_through_all_fans_in_the_order_of_tiles() {
    let mut rig = Rig::open(board(sockets()));
    rig.press("Wentylator 1");
    let mut round = Vec::new();
    for _ in 0..4 {
        round.push(rig.page().title.clone());
        let next = rig.trial.stage.roles().find(|(_, _, said, ..)| said.starts_with("Następny: ")).map(|(_, _, said, ..)| said.to_string()).unwrap();
        rig.press(&next);
        rig.serve();
    }
    assert_eq!(round, ["Wentylatory karty", "Obudowa 1", "Pompka", "Obudowa 3"]);
    assert_eq!(rig.page().title, "Wentylatory karty");
    rig.press("Poprzedni: Obudowa 3");
    assert_eq!(rig.page().title, "Obudowa 3");
}

#[test]
fn a_header_is_taken_over_spun_up_and_marked_as_a_pump() {
    let mut rig = Rig::open(board(sockets()));
    rig.press("Obudowa 1");
    let fan = || "board/x/Obudowa 1".to_string();
    assert!(rig.trial.reads("Steruje BIOS") && rig.trial.reads("Krzywa niżej zadziała po włączeniu"));
    let said = rig.press("Dockyard steruje tym gniazdem");
    let [Act::Order(turn, Order::Socket { on: true, .. })] = &said[..] else { panic!("{said:?}") };
    assert!(rig.trial.reads("Przełączam…") && rig.trial.reads("Steruje Dockyard"));
    rig.state = board(json!([socket("Obudowa 1", 732, json!({ "on": true, "driven": "curve", "wish": 38 }))]));
    rig.answer(*turn, None);
    assert!(rig.trial.reads("Obroty idą według krzywej niżej") && rig.trial.focus() == "Dockyard steruje tym gniazdem");
    assert_eq!(rig.click("Rozkręć na chwilę"), [Order::Spin { fan: fan() }]);
    assert_eq!(rig.click("To pompka"), [Order::Pump { fan: fan(), on: true }]);
    rig.set(board(json!([socket("Obudowa 1", 732, json!({ "on": true, "driven": "curve", "wish": 100, "spinning": true, "marked": true, "pump": true, "min": 60 }))])));
    assert!(rig.trial.reads("Pełne obroty przez chwilę") && rig.trial.reads("Pompka nigdy nie zejdzie poniżej 60%.") && rig.trial.reads("Najmniej 60%"));
    assert_eq!(rig.click("Rozkręcam…"), [], "drugi raz w tym czasie nic nie wysyła");
    assert_eq!(rig.click("To pompka"), [Order::Pump { fan: fan(), on: false }]);
    rig.trial.press_at("Wentylatory", 1);
    rig.serve();
    assert!(rig.trial.reads("Działa. Dockyard steruje: Obudowa 1"));
}

#[test]
fn a_point_moved_by_hand_is_saved_once_for_the_fan_on_the_page() {
    let mut rig = Rig::open(board(sockets()));
    rig.press("Obudowa 1");
    let said = rules(&rig.pull(1, 0.0, -60.0));
    assert_eq!(said.len(), 1);
    assert_eq!((said[0].fan.as_deref(), &said[0].sensors, said[0].points.as_ref()), (Some("board/x/Obudowa 1"), &None, Some(&rig.points())));
    assert!(rig.points()[1].1 > 30 && rig.points()[0] == (30, 30));
    // Bez ruchu nie ma czego zapisywać.
    rig.serve();
    assert_eq!(rules(&rig.pull(1, 0.0, 0.0)), []);
    rig.press("Wentylatory");
    rig.trial.press_at("Wentylatory", 0);
    rig.serve();
    rig.press("Wentylator 1");
    assert_eq!(rules(&rig.pull(4, 0.0, 20.0))[0].fan, None, "ze wspólnej strony karty zmienia się wszystkim");
}

#[test]
fn a_change_waits_on_the_screen_for_its_own_answer() {
    let mut rig = Rig::open(works(json!({}), json!({})));
    rig.press("Wentylator 1");
    let before = rig.points();
    let turn = |all: Vec<Act>| all.iter().find_map(|act| if let Act::Order(turn, _) = act { Some(*turn) } else { None }).expect("zapis");
    let first = turn(rig.pull(1, 0.0, -40.0));
    let second = turn(rig.pull(1, 0.0, -40.0));
    let mine = rig.points();
    rig.answer(first, None);
    assert_eq!(rig.points(), mine, "odpowiedź na wcześniejszy zapis nie cofa późniejszego");
    rig.answer(second, Some("Nie udało się zapisać ustawień"));
    rig.serve();
    assert!(rig.points() == before && rig.trial.reads("Nie udało się zapisać ustawień"));
}

#[test]
fn an_answer_from_before_an_order_does_not_count() {
    let mut rig = Rig::open(off());
    rig.trial.wait(2100.0);
    let asked = acts(rig.trial.said()).into_iter().find_map(|act| if let Act::State(turn) = act { Some(turn) } else { None }).unwrap();
    let said = rig.press("Karta graficzna");
    let [Act::Order(turn, _)] = said[..] else { panic!("{said:?}") };
    let was = std::mem::replace(&mut rig.state, works(json!({}), json!({})));
    rig.answer(turn, None);
    rig.state = was;
    rig.answer(asked, None);
    assert_eq!(rig.trial.role("Karta graficzna"), Some(Role::Switch(true)));
}

#[test]
fn numbers_are_typed_stepped_and_dropped() {
    let mut rig = Rig::open(works(json!({}), json!({})));
    rig.press("Wentylator 1");
    rig.typed(2, 1, "55");
    assert_eq!(rig.points(), USUAL, "niedopisana liczba jeszcze nic nie zmienia");
    rig.trial.key(keys::ENTER);
    assert_eq!(rig.points()[2], (60, 55));
    rig.trial.wait(500.0);
    assert_eq!(rules(&rig.serve()).len(), 1);
    rig.typed(2, 0, "99");
    rig.trial.key(keys::ENTER);
    assert_eq!(rig.points()[2].0, 67, "staje przed następnym punktem");
    rig.trial.wait(500.0);
    rig.serve();
    rig.typed(1, 1, "7");
    rig.trial.key(keys::ESCAPE);
    assert!(rig.trial.has("Przywróć zwykłą") && rig.points() == USUAL, "Escape porzuca liczbę, a strona zostaje");
    rig.trial.stage.cx.focus(curve::entry(2, 1));
    rig.trial.key(keys::UP);
    rig.trial.key(keys::UP);
    assert_eq!(rig.points()[2], (60, 48));
    rig.serve();
    rig.typed(3, 0, "74");
    rig.trial.stage.view.rest(&mut rig.trial.stage.cx);
    assert_eq!(rules(&acts(rig.trial.said()))[0].points.as_ref().unwrap()[3].0, 74, "zapisuje się też to, czego nikt nie zatwierdził");
}

#[test]
fn sensors_are_sent_with_the_curve_and_the_last_one_stays() {
    let mut rig = Rig::open(board(sockets()));
    rig.press("Obudowa 1");
    let said = rules(&rig.press("Karta graficzna"));
    assert_eq!(said.len(), 1);
    assert_eq!(said[0].sensors.as_deref(), Some(&["cpu/package".to_string(), "nvidia/0/core".into()][..]));
    assert_eq!(said[0].points.as_deref(), Some(&USUAL[..]));
    assert_eq!(rig.trial.role("Karta graficzna"), Some(Role::Item(true)));
    rig.serve();
    assert_eq!(rules(&rig.press("Procesor")), [], "jakiejś musi słuchać");
}

#[test]
fn different_curves_open_one_by_one_and_get_sensors_apart() {
    let mut state = works(json!({}), json!({ "curve": [[30, 40], [60, 50], [88, 100]], "rest": false }));
    state["sensors"] = json!([{ "id": "nvidia/0/core", "name": "Karta graficzna", "heat": 47 }, { "id": "nvidia/0/hot", "name": "Najgorętsze miejsce", "heat": 62 }]);
    let mut rig = Rig::open(state);
    rig.press("Wentylator 1");
    assert_eq!((rig.trial.role("Wentylator 1"), rig.trial.role("Wszystkie")), (Some(Role::Item(true)), Some(Role::Item(false))));
    rig.press("Wszystkie");
    assert!(rig.trial.reads("Te wentylatory mają różne ustawienia.") && rig.points()[0] == (30, 30), "nie niżej, niż może każdy");
    let first = rules(&rig.press("Najgorętsze miejsce"));
    let rest = rules(&rig.serve());
    let fans: Vec<_> = first.iter().chain(&rest).map(|rule| (rule.fan.clone().unwrap(), rule.points.as_ref().unwrap().len(), rule.sensors.as_ref().unwrap().len())).collect();
    assert_eq!(fans, [("nvidia/0/fan0".into(), 6, 2), ("nvidia/0/fan1".into(), 3, 2)]);
    assert_eq!(rules(&rig.press("Przywróć zwykłą")), [Rule { fan: None, points: None, sensors: None }]);
}

#[test]
fn leaving_saves_and_a_fan_that_vanished_takes_its_change_along() {
    let mut rig = Rig::open(board(sockets()));
    rig.press("Obudowa 1");
    rig.trial.stage.cx.focus(grip(1));
    rig.trial.stage.key(Key::Down(keys::UP, Default::default()), rig.trial.now);
    rig.open = acts(rig.trial.press_at("Wentylatory", 1));
    let said = rules(&rig.open);
    assert_eq!(said[0].points.as_ref().unwrap()[1], (50, 31));
    rig.serve();

    rig.press("Obudowa 1");
    rig.serve();
    rig.trial.wait(2100.0);
    let asked = acts(rig.trial.said()).into_iter().find_map(|act| if let Act::State(turn) = act { Some(turn) } else { None }).expect("pytanie");
    rig.trial.stage.cx.focus(grip(1));
    rig.trial.stage.key(Key::Down(keys::UP, Default::default()), rig.trial.now);
    let mut game = board(json!([]));
    game["machine"]["game"] = json!("Battlefield 6");
    rig.state = game;
    rig.answer(asked, None);
    rig.trial.wait(600.0);
    assert_eq!(rules(&rig.serve()), []);
    assert!(rig.trial.reads("Tego wentylatora teraz nie widać. Odłączone na czas gry: Battlefield 6. Gniazdami steruje BIOS") && rig.page().edits.is_empty());
}

#[test]
fn a_change_of_two_fans_goes_away_with_the_one_that_vanished() {
    let mut rig = Rig::open(works(json!({}), json!({})));
    rig.press("Wentylator 1");
    assert_eq!(rig.page().pick, None);
    rig.trial.wait(2100.0);
    let asked = acts(rig.trial.said()).into_iter().find_map(|act| if let Act::State(turn) = act { Some(turn) } else { None }).expect("pytanie");
    rig.trial.stage.cx.focus(grip(1));
    rig.trial.stage.key(Key::Down(keys::UP, Default::default()), rig.trial.now);
    let mut alone = works(json!({}), json!({}));
    alone["fans"].as_array_mut().unwrap().pop();
    rig.state = alone;
    rig.answer(asked, None);
    rig.trial.wait(600.0);
    let said = rules(&rig.serve());
    assert_eq!((said.len(), said[0].fan.as_deref(), said[0].points.as_ref().unwrap()[1]), (1, Some("nvidia/0/fan0"), (50, 31)), "ten, który został, dostaje zmianę");
    rig.set(works(json!({}), json!({})));
    assert!(rig.page().edits.is_empty(), "drugi wraca z tym, co mówi program");
}

#[test]
fn nothing_moves_when_nobody_touches_it() {
    let mut rig = Rig::open(board(sockets()));
    rig.trial.rests();
    rig.serve();
    rig.press("Obudowa 1");
    rig.serve();
    rig.trial.stage.cx.blur();
    rig.trial.rests();
}
