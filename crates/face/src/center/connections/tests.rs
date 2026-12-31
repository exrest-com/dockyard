use super::{calendars::{Change, Hue}, *};
use crate::{calendar::Tone, center::{parts::Parts, trial::Trial, widgets, Act as Order, Said as Told}, keys};
use serde_json::{from_value, json, Value};

impl Trial {
    fn told(&mut self, said: Said) {
        self.hear(Told::Connections(said));
    }
    fn calendars(&mut self, turn: u32, calendars: Value, google: Value) {
        self.told(Said::Calendars(turn, from_value(json!({ "calendars": calendars, "most": 8, "google": google })).ok()));
    }
}

fn asks(all: Vec<Act>) -> Vec<Order> {
    all.into_iter().map(Order::Connections).collect()
}
fn asked(all: &[Order]) -> u32 {
    match all {
        [Order::Connections(Act::Ask(Ask::Calendars, turn))] => *turn,
        _ => panic!("{all:?}"),
    }
}
fn two() -> Value {
    json!([
        { "id": 1, "name": "Praca", "color": "teal", "on": true, "host": "calendar.google.com", "seen": 1_766_999_900 },
        { "id": 2, "name": "Rodzina", "color": "amber", "on": true, "host": "outlook.live.com", "seen": 1_766_999_900 },
    ])
}
fn open(calendars: Value, google: Value) -> Trial {
    let mut trial = Trial::open(Chapter::Connections);
    let said = trial.said();
    for act in [Act::Check, Act::Ask(Ask::Calendars, 1), Act::Ask(Ask::Server, 0), Act::Ask(Ask::Bot, 0), Act::Ask(Ask::Github, 0), Act::Ask(Ask::Limits, 0), Act::Ask(Ask::Music, 0)] {
        assert!(said.contains(&Order::Connections(act)));
    }
    trial.calendars(1, calendars, google);
    trial.wait(600.0);
    trial.said();
    trial
}

const FIELD: &str = "Tajny adres iCal";
const SECRET: &str = "https://example.com/private-na-niby/basic.ics";

#[test]
fn an_address_leaves_its_field_at_once_and_the_calendar_comes() {
    let mut trial = open(json!([]), json!({}));
    assert_eq!(trial.press("Połącz"), []);
    assert_eq!(trial.focus(), FIELD);
    assert_eq!(trial.press("Otwórz ustawienia Google"), asks(vec![Act::Google]));
    trial.press("Połącz");
    trial.typed(SECRET);
    trial.key(keys::ENTER);
    let said = trial.said();
    assert_eq!(said, asks(vec![Act::Add(Secret(SECRET.into()))]));
    assert!(!format!("{said:?}").contains("private"));
    assert_eq!(trial.value(FIELD), "");
    assert!(trial.reads("Sprawdzam adres…"));
    assert_eq!(trial.press("Połącz"), [], "sprawdza się raz");
    trial.told(Said::Added(Err("Pod tym adresem nie ma kalendarza".into())));
    let turn = asked(&trial.said());
    trial.calendars(turn, json!([]), json!({}));
    assert!(trial.reads("Pod tym adresem nie ma kalendarza"));
    assert_eq!(trial.focus(), FIELD);
    trial.typed(SECRET);
    trial.key(keys::ENTER);
    trial.said();
    trial.told(Said::Added(Ok(1)));
    let turn = asked(&trial.said());
    trial.calendars(turn, two(), json!({}));
    assert_eq!(trial.focus(), "Zmień nazwę albo kolor: Praca");
    assert!(!trial.has(FIELD) && !trial.reads("Nie ma tam tajnego adresu?") && trial.reads("Kto zna ten adres"));
    trial.press("Dodaj");
    assert_eq!(trial.focus(), FIELD);
    trial.typed("x");
    trial.press("Anuluj");
    assert!(!trial.has(FIELD));
    trial.press("Dodaj");
    assert_eq!(trial.value(FIELD), "");
    trial.press("Anuluj");
    trial.rests();
}

#[test]
fn a_name_and_a_colour_change_at_once() {
    let mut trial = open(two(), json!({}));
    trial.press("Zmień nazwę albo kolor: Praca");
    assert_eq!(trial.focus(), "Nazwa z kalendarza");
    trial.typed(" Biuro ");
    trial.said();
    trial.key(keys::ENTER);
    let name = Act::Change { id: 1, change: Change::Name("Praca Biuro".into()) };
    assert_eq!(trial.said(), asks(vec![name.clone()]));
    assert!(trial.has("Zmień nazwę albo kolor: Praca Biuro"));
    let turn = asked(&trial.answer(Order::Connections(name), Err("Nie udało się zapisać")));
    trial.calendars(turn, two(), json!({}));
    assert!(trial.has("Zmień nazwę albo kolor: Praca") && trial.reads("Nie udało się zapisać"));
    let tone = |tone| asks(vec![Act::Change { id: 1, change: Change::Color(Hue(tone)) }]);
    assert_eq!(trial.press("Różowy"), tone(Tone::Pink));
    assert_eq!(trial.role("Różowy"), Some(Role::Item(true)));
    trial.key(keys::RIGHT);
    assert_eq!((trial.said(), trial.focus()), (tone(Tone::Violet), "Fioletowy".into()));
    trial.key(keys::ESCAPE);
    assert!(!trial.has("Fioletowy"));
    assert_eq!(trial.focus(), "Zmień nazwę albo kolor: Praca");
    assert_eq!(trial.press("Pokazuj wydarzenia: Rodzina"), asks(vec![Act::Change { id: 2, change: Change::On(false) }]));
    assert!(trial.reads("outlook.live.com, wydarzenia ukryte"));
    assert_eq!(serde_json::to_value(Change::Color(Hue(Tone::Slate))).unwrap(), json!({ "option": "color", "value": "slate" }));
}

#[test]
fn disconnecting_asks_first() {
    let mut trial = open(two(), json!({}));
    let out = "Odłącz: Praca";
    assert_eq!(trial.press(out), []);
    assert!(trial.reads("Na pewno? Kliknij jeszcze raz"));
    trial.key(keys::TAB);
    assert!(!trial.reads("Na pewno?"), "klawiatura poszła gdzie indziej");
    trial.press(out);
    trial.wait(300.0);
    assert_eq!(trial.press(out), asks(vec![Act::Remove(1)]));
    assert!(trial.reads("Odłączam…"));
    let turn = asked(&trial.answer(Order::Connections(Act::Remove(1)), Ok(())));
    trial.calendars(turn, json!([two()[1]]), json!({}));
    assert!(!trial.has(out));
    assert_eq!(trial.focus(), "Dodaj");
}

#[test]
fn signing_in_waits_and_can_be_called_off() {
    let none = json!({ "ready": true });
    let mut trial = open(json!([]), none.clone());
    assert!(trial.has("Mam adres iCal") && !trial.has(FIELD) && !trial.reads("Kto zna ten adres"));
    trial.press("Mam adres iCal");
    assert_eq!(trial.focus(), FIELD);
    trial.press("Mam adres iCal");
    let sign = "Zaloguj się przez Google";
    assert_eq!(trial.press(sign), asks(vec![Act::SignIn]));
    assert_eq!(trial.press(sign), []);
    let turn = asked(&trial.answer(Order::Connections(Act::SignIn), Ok(())));
    trial.calendars(turn, json!([]), json!({ "ready": true, "step": "browser" }));
    assert!(trial.reads("Dokończ w przeglądarce"));
    assert_eq!(trial.focus(), "Anuluj");
    assert_eq!(trial.press("Anuluj"), asks(vec![Act::CancelSignIn]));
    trial.calendars(0, json!([]), json!({ "ready": true, "step": "reading" }));
    trial.calendars(0, json!([{ "id": 3, "name": "Główny", "color": "green", "on": true, "host": "Google", "seen": 1_766_999_900 }]), json!({ "ready": true, "account": "in", "left": 3 }));
    assert_eq!(trial.focus(), "Zmień nazwę albo kolor: Główny");
    assert!(trial.reads("3 kalendarze się nie zmieściły: najwyżej 8 razem") && !trial.has(sign) && !trial.reads("Kto zna ten adres"));
    let out = "Wyloguj: Google";
    assert_eq!(trial.press(out), []);
    trial.wait(300.0);
    assert_eq!(trial.press(out), asks(vec![Act::SignOut]));
    trial.said();
    trial.told(Said::SignedOut(Ok(false)));
    let turn = asked(&trial.said());
    trial.calendars(turn, json!([]), none);
    assert!(trial.reads("Google tego nie potwierdził"));
    assert_eq!(trial.focus(), sign);
}

#[test]
fn what_went_wrong_can_be_put_away() {
    let mut trial = open(two(), json!({ "ready": true, "trouble": "Minęło 5 minut" }));
    assert!(trial.reads("Minęło 5 minut"));
    assert_eq!(trial.press("Anuluj"), asks(vec![Act::CancelSignIn]));
    assert!(!trial.reads("Minęło 5 minut") && trial.has("Dodaj"));
    trial.calendars(0, two(), json!({ "ready": true, "account": "out" }));
    assert_eq!(trial.press("Zaloguj się ponownie"), asks(vec![Act::SignIn]));
    trial.calendars(0, two(), json!({ "ready": false, "account": "out" }));
    assert!(!trial.has("Zaloguj się ponownie") && trial.reads("google-client.json"));
}

#[test]
fn a_calendar_that_is_off_is_turned_on_here() {
    let mut trial = open(two(), json!({}));
    trial.stage.view.parts(Parts::read(&json!({ "calendar": false })));
    trial.stage.cx.redraw();
    trial.wait(300.0);
    assert_eq!(trial.press("Włącz"), [Order::Set { part: Part::Calendar, on: true }]);
    assert!(!trial.has("Włącz"));
}

#[test]
fn every_tile_says_how_it_is_and_leads_to_widgets() {
    let mut trial = open(two(), json!({}));
    trial.told(Said::Server(Some("example.com".into())));
    trial.told(Said::Bot(None));
    trial.told(Said::Github(from_value(json!({ "on": true, "trouble": { "kind": "signedOut" } })).ok()));
    trial.told(Said::Limits(from_value(json!({ "sources": [{ "id": "claude", "kind": "claude", "on": true, "who": "ania@example.com" }, { "id": "claude-1", "kind": "claude", "on": true, "who": "b@example.com" }] })).ok()));
    trial.told(Said::Music(None));
    for (tile, about, there) in [("OpenBot", "Połączono z serwerem: example.com", "OpenBot"), ("GitHub", "GitHub CLI czeka na logowanie", "GitHub"), ("Konta AI", "Połączono: Claude (2)", "Limity"), ("Odtwarzacz", "Nie wybrano odtwarzacza", "Muzyka")] {
        trial.press("Połączenia");
        trial.press(tile);
        assert!(trial.reads(about), "{about}");
        trial.press(&format!("Ustawienia: {tile}"));
        assert_eq!((trial.stage.view.chapter(), trial.role(there)), (Chapter::Widgets, Some(Role::Tab(true))));
    }
    assert!(!trial.said().iter().any(|act| matches!(act, Order::Widgets(widgets::Act::Connect { .. }))));
}

#[test]
fn the_gear_of_the_calendar_leads_to_the_list() {
    let mut trial = open(two(), json!({}));
    trial.press("OpenBot");
    trial.stage.view.left(crate::center::Left { section: None, at: Some("calendar".into()), news: false }, &mut trial.stage.cx);
    trial.wait(500.0);
    assert_eq!(trial.role("Kalendarz"), Some(Role::Tab(true)));
    trial.wait(3000.0);
    trial.rests();
}

#[test]
fn an_address_does_not_wait_in_a_folded_form() {
    let ready = json!({ "ready": true });
    let mut trial = open(json!([]), ready.clone());
    trial.press("Mam adres iCal");
    trial.typed(SECRET);
    trial.calendars(0, two(), json!({ "ready": true, "account": "in" }));
    assert!(!trial.has(FIELD));
    trial.calendars(0, two(), ready);
    trial.press("Dodaj");
    assert!(!trial.has(FIELD), "instrukcja zaczyna się od nowa");
    trial.press("Mam adres iCal");
    assert_eq!(trial.press("Połącz"), [], "pole jest puste");
}
