use super::*;
use crate::{center::{trial::Trial, Act as Order, Chapter, Said as Told}, keys};
use canvas::stage::{Mods, Pointer};
use serde_json::{from_value, json};

fn account(id: &str, kind: &str, who: &str) -> serde_json::Value {
    json!({ "id": id, "kind": kind, "on": true, "who": who, "usage": { "session": { "used": 22 }, "week": { "used": 52 } } })
}

impl Trial {
    fn tell(&mut self, said: Said) {
        self.hear(Told::Widgets(said));
    }
}

fn open() -> Trial {
    let mut trial = Trial::open(Chapter::Widgets);
    let program = |id: &str| json!({ "id": id, "there": id != "gemini", "can": id != "aeri", "newer": if id == "openbot" { Some("0.97.0") } else { None } });
    let agent = |name: &str| json!({ "id": format!("id-{name}"), "name": name });
    trial.tell(Said::Place(0, from_value(json!({ "place": "Przykładowo", "region": "Polska", "show_place": true })).ok()));
    trial.tell(Said::Music(0, from_value(json!({ "places": [{ "id": "aeri", "name": "Aeri" }, { "id": "own", "name": "Osobne okno" }], "place": "aeri", "others": false })).ok()));
    trial.tell(Said::Programs(0, ["claude", "codex", "gemini", "openbot", "aeri"].map(|id| from_value(program(id)).unwrap()).into()));
    trial.tell(Said::Limits(0, from_value(json!({ "sources": [account("claude", "claude", "ania@example.com"), account("claude-1", "claude", "praca@example.com"), { "id": "gemini", "kind": "gemini", "on": true, "trouble": "missing" }] })).ok()));
    trial.tell(Said::Server(1, Ok(None)));
    trial.tell(Said::Bot(0, from_value(json!({ "installed": true, "running": true, "scripts": true, "agents": [agent("Borys"), agent("Ada"), agent("Celina")] })).ok()));
    trial.tell(Said::Folder(0, Some((None, vec!["id-Ada".into()]))));
    trial.tell(Said::Notes(0, Some(true)));
    trial.tell(Said::Bell(0, Some(false)));
    trial.tell(Said::Gauges(0, from_value(json!({ "cpu": true, "memory": true })).ok()));
    trial.wait(1000.0);
    trial.said();
    trial
}

fn asks(all: Vec<Act>) -> Vec<Order> {
    all.into_iter().map(Order::Widgets).collect()
}

#[test]
fn opening_asks_about_everything_and_then_every_page_rests() {
    let mut trial = Trial::open(Chapter::Widgets);
    let said = trial.said();
    for what in [Ask::Forecast, Ask::Place, Ask::Music, Ask::Programs, Ask::Limits, Ask::Accounts, Ask::Server, Ask::Bot, Ask::Faces, Ask::Folder, Ask::Notes, Ask::Bell, Ask::Gauges] {
        assert!(said.iter().any(|act| matches!(act, Order::Widgets(Act::Ask(one, _)) if *one == what)), "{what:?}");
    }
    let at = |act: Act| said.iter().position(|one| *one == Order::Widgets(act.clone())).unwrap();
    assert!(at(Act::Ask(Ask::Programs, 1)) < at(Act::CheckPrograms) && at(Act::Ask(Ask::Limits, 1)) < at(Act::CheckLimits));
    let mut trial = open();
    for (part, _) in TABS {
        trial.press(part.name());
        if !matches!(part, Part::Weather | Part::Openbot) {
            trial.rests();
        }
    }
}

#[test]
fn weather_changes_its_look_and_place() {
    let mut trial = open();
    assert_eq!(trial.press("Godziny"), asks(vec![Act::Weather(weather::Change::Hours(false))]));
    assert_eq!(trial.press("Nazwa miejscowości"), asks(vec![Act::ShowPlace(false)]));
    trial.press("Zmień");
    trial.typed("Kra");
    assert!(trial.said().is_empty());
    trial.wait(1200.0);
    assert_eq!(trial.said(), asks(vec![Act::Find("Kra".into())]));
    let place: Place = from_value(json!({ "name": "Kraków", "region": "małopolskie, Polska", "lat": 50.0, "lon": 19.9 })).unwrap();
    trial.tell(Said::Found { query: "Kr".into(), places: Ok(vec![Place::default()]) });
    trial.key(keys::ENTER);
    assert!(trial.said().is_empty(), "wynik dla starego tekstu");
    trial.tell(Said::Found { query: "Kra".into(), places: Ok(vec![place.clone()]) });
    trial.key(keys::ENTER);
    assert_eq!(trial.said(), asks(vec![Act::Choose(place)]));
}

#[test]
fn music_takes_a_place_from_the_list_and_asks_again_when_it_is_saved() {
    let mut trial = open();
    trial.press("Muzyka");
    assert_eq!(trial.press("Pokazuj muzykę z innych aplikacji"), asks(vec![Act::MusicOthers(true)]));
    assert_eq!(trial.role("Pokazuj muzykę z innych aplikacji"), Some(Role::Switch(true)));
    let again = trial.answer(Order::Widgets(Act::MusicOthers(true)), Err("Nie da się"));
    assert!(matches!(&again[..], [Order::Widgets(Act::Ask(Ask::Music, turn))] if *turn > 0));
    trial.press("Gdzie otwierać YouTube Music");
    trial.key(keys::DOWN);
    trial.key(keys::ENTER);
    assert_eq!(trial.said(), asks(vec![Act::MusicPlace("own".into())]));
    trial.rests();
}

#[test]
fn limits_change_their_look_and_an_account_needs_a_second_click_to_leave() {
    let mut trial = open();
    trial.press("Limity");
    assert_eq!(trial.press("Same pierścienie"), asks(vec![Act::Limits(limits::Change::Detail("rings"))]));
    assert_eq!(trial.press("Zainstaluj Antigravity CLI"), asks(vec![Act::Install { id: "gemini".into(), stale: false }]));
    assert_eq!(trial.press("Pokazuj na pasku: Claude, praca@example.com"), asks(vec![Act::ShowAccount { id: "claude-1".into(), on: false }]));
    let out = "Usuń konto: Claude, praca@example.com";
    assert_eq!(trial.press(out), []);
    trial.wait(400.0);
    assert_eq!(trial.press(out), asks(vec![Act::Forget("claude-1".into())]));
    assert_eq!(trial.press(out), [], "już się wylogowuje");
}

#[test]
fn signing_in_shows_its_code_and_can_be_stopped() {
    let mut trial = open();
    trial.press("Limity");
    assert_eq!(trial.press("Dodaj konto: Codex"), asks(vec![Act::AddAccount("codex")]));
    trial.answer(Order::Widgets(Act::AddAccount("codex")), Ok(()));
    trial.tell(Said::Accounts(from_value(json!({ "turn": 2, "courses": { "codex": { "on": true, "code": "TEST-1234", "link": "https://example.com/test" } } })).unwrap()));
    assert!(trial.has("Kod do przepisania"));
    trial.press("Kopiuj kod");
    assert_eq!(trial.stage.cx.clip.read().as_deref(), Some("TEST-1234"));
    assert!(trial.has("Skopiowano"));
    trial.rests();
    assert!(!trial.has("Skopiowano"));
    assert_eq!(trial.press("Otwórz jeszcze raz"), asks(vec![Act::OpenAccount("codex")]));
    assert_eq!(trial.press("Anuluj"), asks(vec![Act::CancelAccount("codex")]));
}

#[test]
fn the_key_of_a_server_leaves_its_field_at_once() {
    let mut trial = open();
    trial.press("OpenBot");
    assert_eq!(trial.press("Połącz"), [], "pusty adres");
    trial.typed("https://example.com/mcp");
    trial.key(keys::ENTER);
    assert_eq!(trial.said(), []);
    trial.typed("klucz-na-niby");
    trial.said();
    trial.key(keys::ENTER);
    let connect = Act::Connect { address: "https://example.com/mcp".into(), key: Secret("klucz-na-niby".into()) };
    assert_eq!(trial.said(), asks(vec![connect.clone()]));
    assert!(!format!("{connect:?}").contains("na-niby"));
    let value = |trial: &Trial, name: &str| trial.stage.roles().find(|(_, _, said, ..)| *said == name).map(|(_, _, _, value, ..)| value.unwrap_or_default().to_string()).unwrap();
    assert_eq!(value(&trial, "Klucz (API key)"), "");
    assert_eq!(trial.press("Połącz"), [], "trwa sprawdzanie");
    // Odmowa: adres zostaje, klucz trzeba wkleić od nowa.
    let again = trial.answer(Order::Widgets(connect.clone()), Err("Zły klucz"));
    let [Order::Widgets(Act::Ask(Ask::Server, turn))] = again[..] else { panic!("{again:?}") };
    trial.tell(Said::Server(turn, Ok(None)));
    assert_eq!(value(&trial, "Adres (URL)"), "https://example.com/mcp");
    trial.typed("drugi-na-niby");
    trial.key(keys::ENTER);
    assert!(matches!(&trial.said()[..], [Order::Widgets(Act::Connect { key, .. })] if key.0 == "drugi-na-niby"));
    trial.answer(Order::Widgets(connect), Ok(()));
    trial.tell(Said::Server(turn + 1, Ok(Some("example.com".into()))));
    assert!(!trial.has("Klucz (API key)"));
    assert_eq!(trial.press("Rozłącz"), []);
    trial.wait(300.0);
    assert_eq!(trial.press("Na pewno?"), asks(vec![Act::Disconnect]));
}

#[test]
fn a_face_is_chosen_with_arrows_and_pasted_with_a_shortcut() {
    let mut trial = open();
    trial.press("OpenBot");
    assert_eq!(trial.role("Ada"), Some(Role::Item(true)));
    assert!(trial.has("Usuń ten obrazek"));
    trial.press("Borys");
    assert!(!trial.has("Usuń ten obrazek"));
    trial.key(keys::RIGHT);
    assert_eq!(trial.role("Celina"), Some(Role::Item(true)));
    trial.stage.key(Key::Down(b'V' as u16, Mods { ctrl: true, ..Mods::default() }), trial.now);
    trial.wait(100.0);
    assert_eq!(trial.said(), asks(vec![Act::Paste("id-Celina".into())]));
    let red = Picture::new(40, 40, [0, 0, 255, 255].repeat(1600));
    trial.tell(Said::Pasted { id: "id-Celina".into(), picture: Some(red) });
    assert!(matches!(&trial.said()[..], [Order::Widgets(Act::Face { id, image: Some(image) })] if id == "id-Celina" && image.starts_with("data:image/png;base64,")));
    assert_eq!(trial.press("Wybierz folder"), asks(vec![Act::FolderPick]));
    assert_eq!(trial.press("Wybierz folder"), [], "okno wyboru jest otwarte");
    let again = trial.answer(Order::Widgets(Act::FolderPick), Ok(()));
    let [Order::Widgets(Act::Ask(Ask::Folder, turn))] = again[..] else { panic!("{again:?}") };
    trial.tell(Said::Folder(turn, Some((Some(faces::Folder { name: "Postacie".into(), path: "C:/Postacie".into(), count: 3 }), vec![]))));
    assert_eq!(trial.press("Nie używaj"), asks(vec![Act::FolderDrop]));
}

#[test]
fn small_switches_ask_the_program() {
    let mut trial = open();
    trial.press("Obciążenie");
    assert_eq!(trial.press("Dysk"), asks(vec![Act::Gauge { gauge: "disk", on: true }]));
    trial.press("OpenBot");
    assert_eq!(trial.press("Karteczki od agentów"), asks(vec![Act::Notes(false)]));
    trial.press("Powiadomienia");
    assert_eq!(trial.press("Liczba zamiast kropki"), asks(vec![Act::Bell(true)]));
}

#[test]
fn a_gear_opens_the_page_of_its_widget() {
    let mut trial = open();
    // Pogoda i obciążenie nie mają zębatki.
    for (part, at) in TABS.into_iter().filter(|(_, at)| Chapter::home(at).is_some()) {
        trial.stage.view.left(crate::center::Left { section: Some(Chapter::Widgets as usize), at: Some(at.into()), news: false }, &mut trial.stage.cx);
        trial.wait(500.0);
        assert_eq!(trial.role(part.name()), Some(Role::Tab(true)), "{at}");
        let id = trial.stage.view.widgets.spot(at);
        assert!(trial.stage.cx.place(id).is_some(), "{at}");
    }
    trial.wait(3000.0);
    trial.rests();
}

#[test]
fn the_weather_sample_rests_when_it_is_scrolled_away() {
    let mut trial = open();
    trial.stage.cx.size.h = 580.0;
    trial.press(Part::Weather.name());
    let sample = |trial: &Trial| (trial.stage.cx.place("próbka pogody").is_some(), trial.stage.cx.visible("próbka pogody").is_some());
    assert!(trial.frames() > 3);
    assert_eq!(sample(&trial), (true, true));
    trial.stage.pointer(Pointer::Move(canvas::geom::pt(800.0, 300.0)), trial.now);
    for _ in 0..5 {
        trial.stage.pointer(Pointer::Wheel(-1.0, canvas::geom::pt(800.0, 300.0)), trial.now);
        trial.wait(300.0);
    }
    trial.rests(); // nikt na nią nie patrzy
    assert_eq!(sample(&trial), (true, false));
}
