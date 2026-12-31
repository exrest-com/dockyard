//! Okienko i duże okno na zmyślonym koncie.

use super::*;
use canvas::{
    geom::{pt, Point, Size},
    gfx::Gfx,
    node::Role,
    stage::{Button, Mods, Pointer, Stage},
};
use serde_json::json;
use std::cell::RefCell;

const NOW: i64 = 1_798_193_107_000;
const WHEN: &str = "2026-12-25T09:05:07.000Z";

fn repo(name: &str, ci: Value, open: u64) -> Value {
    json!({ "name": name, "owner": owner_of(name), "about": "A sample repository", "url": format!("https://github.com/{name}"), "private": true, "archived": false, "pushed": WHEN, "open": open, "ci": ci })
}
fn repos() -> Vec<Value> {
    vec![repo("acme/panel", json!("good"), 0), repo("acme/shop", json!("bad"), 1), repo("acme/site", Value::Null, 2)]
}
fn saved(repo: &Value, name: &str) -> Value {
    let mut repo = repo.clone();
    repo["saved"] = name.into();
    repo
}
fn who(login: &str, name: &str) -> Value {
    json!({ "login": login, "name": name, "avatar": "" })
}
fn state() -> Value {
    let changes: Vec<Value> = (0..14usize).map(|i| json!({
        "id": format!("x:{i}"), "kind": (["merged", "opened", "commit"][i % 3]), "repo": (["acme/panel", "acme/shop", "acme/site"][i % 3]), "title": format!("Sample change number {}", i + 1),
        "number": if i % 3 == 2 { Value::Null } else { json!(40 + i) }, "count": 1 + i % 4, "into": null, "who": "someone", "when": WHEN, "url": "https://github.com/acme/panel",
    })).collect();
    json!({ "now": { "me": who("someone", "Someone"), "owners": [who("someone", "Someone"), who("acme", "Acme")], "repos": repos(), "changes": changes }, "trouble": null, "unread": ["x:0"], "added": [] })
}
fn trouble(message: &str) -> Trouble {
    Trouble { kind: "other".into(), message: message.into() }
}

/// Program na niby, który odpowiada od razu.
struct Fake {
    state: Value,
    pinned: Value,
    place: Value,
    signing: Value,
    looks: Vec<(Look, Value)>,
    /// Pytania zaczynające się tak kończą się kłopotem.
    refuse: Option<(&'static str, &'static str)>,
    /// Na to nie odpowiada, dopóki próba sama tego nie zrobi.
    slow: Option<&'static str>,
}

impl Fake {
    fn new() -> Self {
        Fake {
            state: state(), pinned: json!([["someone", []], ["acme", [saved(&repos()[0], "acme/old-panel")]]]), place: Value::Null, signing: Value::Null, looks: Vec::new(), refuse: None, slow: None,
        }
    }
    /// To, co stoi po lewej: zapisana kolejność i przypięte znane sprzed otwarcia.
    fn side() -> Self {
        let mut fake = Fake::new();
        let all = |list: Vec<Value>| list.iter().map(|repo| saved(repo, repo["name"].as_str().unwrap())).collect::<Vec<_>>();
        fake.pinned = json!([["someone", []], ["acme", all(repos())], ["other", all(theirs())]]);
        fake.state["added"] = json!([who("other", "Other")]);
        fake.state["order"] = json!(["acme", "gone"]);
        fake.state["pins"] = json!({ "lists": fake.pinned, "age": 5 });
        fake
    }
    fn answer(&self, ask: &Ask) -> Result<Value, Trouble> {
        let name = format!("{ask:?}");
        if let Some((_, message)) = self.refuse.filter(|(start, _)| name.starts_with(start)) {
            return Err(trouble(message));
        }
        Ok(match ask {
            Ask::Repo(_) => json!({ "branch": "main", "ci": "good", "pulls": [], "changes": self.state["now"]["changes"].as_array().unwrap()[..3] .to_vec() }),
            Ask::Look { look, .. } => self.looks.iter().find(|(one, _)| one == look).map_or(Value::Null, |(_, data)| data.clone()),
            Ask::Pinned => self.pinned.clone(),
            Ask::Visit(_) | Ask::AddOwner(_) => json!({ "account": who("other", "Other"), "repos": theirs() }),
            Ask::Accounts => json!([{ "login": "someone", "active": true, "fine": true }, { "login": "work", "active": false, "fine": true }, { "login": "old", "active": false, "fine": false }]),
            Ask::SignIn => json!({ "on": true, "code": null, "trouble": null }),
            _ => Value::Null,
        })
    }
}
fn theirs() -> Vec<Value> {
    vec![repo("other/kit", json!("good"), 0), repo("other/docs", json!("good"), 0)]
}

struct Rig {
    stage: Stage<GitHub>,
    acts: Rc<RefCell<Vec<Act>>>,
    /// Wszystko, o co strona prosiła.
    asked: Vec<Ask>,
    other: Vec<Act>,
    late: Vec<u64>,
    fake: Fake,
    now: f64,
}

impl Rig {
    fn new(fake: Fake, big: bool) -> Rig {
        theme::set(crate::look::Look { explorer: "tiles".into(), ..Default::default() }, false);
        let acts: Rc<RefCell<Vec<Act>>> = Rc::default();
        let heard = acts.clone();
        let tell = Rc::new(move |act| heard.borrow_mut().push(act));
        let clock = || (NOW, 60);
        let (view, size) = if big { (GitHub::window(tell, clock), Size { w: 1280.0, h: 700.0 }) } else { (GitHub::new(tell, clock), Size { w: 1016.0, h: 720.0 }) };
        let mut rig = Rig { stage: Stage::new(view, Cx::new(Rc::new(Gfx::new().unwrap()), size, 1.0)), acts, asked: Vec::new(), other: Vec::new(), late: Vec::new(), fake, now: 0.0 };
        rig.stage.focus(true, 0.0);
        if !big {
            rig.stage.view.frame().open(None, &mut rig.stage.cx);
            rig.stage.view.opened(&mut rig.stage.cx);
        }
        rig.wait(900.0);
        rig
    }
    fn big() -> Rig {
        Rig::new(Fake::new(), true)
    }
    fn side() -> Rig {
        Rig::new(Fake::side(), true)
    }

    fn hear(&mut self) {
        loop {
            let acts: Vec<Act> = self.acts.borrow_mut().drain(..).collect();
            if acts.is_empty() {
                return;
            }
            self.stage.cx.motion.now = self.now;
            for act in acts {
                let (view, cx, fake) = (&mut self.stage.view, &mut self.stage.cx, &self.fake);
                match act {
                    Act::State => view.set(serde_json::from_value(fake.state.clone()).unwrap(), cx),
                    Act::Place => view.place(serde_json::from_value(fake.place.clone()).unwrap(), cx),
                    Act::Signing => view.signing(serde_json::from_value(fake.signing.clone()).unwrap(), cx),
                    Act::Ask(turn, ask) => {
                        if fake.slow.is_some_and(|slow| format!("{ask:?}").starts_with(slow)) {
                            self.late.push(turn);
                        } else {
                            view.answer(turn, fake.answer(&ask), cx);
                        }
                        self.asked.push(ask);
                    }
                    other => self.other.push(other),
                }
            }
        }
    }
    fn wait(&mut self, ms: f64) {
        self.hear();
        self.stage.cx.redraw();
        let end = self.now + ms;
        while self.stage.due().is_some_and(|due| due <= end) {
            self.now = self.stage.due().unwrap().max(self.now + 1.0).min(end);
            self.stage.frame(self.now);
            self.hear();
            if self.now >= end {
                break;
            }
        }
        self.now = end;
    }
    fn tell(&mut self, tell: impl FnOnce(&mut GitHub, &mut Cx)) {
        self.stage.cx.motion.now = self.now;
        tell(&mut self.stage.view, &mut self.stage.cx);
        self.wait(400.0);
    }
    fn fire(&mut self, state: Value) {
        self.tell(|view, cx| view.set(serde_json::from_value(state).unwrap(), cx));
    }
    fn press(&mut self, id: impl Into<Id>) {
        assert!(self.stage.press(id, self.now), "nie ma takiego przycisku");
        self.wait(400.0);
    }
    fn key(&mut self, code: u16, alt: bool) -> bool {
        let taken = self.stage.key(Key::Down(code, Mods { alt, ..Mods::default() }), self.now);
        self.wait(400.0);
        taken
    }
    fn write(&mut self, words: &str) {
        self.stage.key(Key::Typed(words.into()), self.now);
        self.wait(50.0);
    }
    fn says(&self, words: &str) -> bool {
        self.stage.said().any(|said| said == words)
    }
    fn title(&self) -> String {
        self.stage.view.title.clone()
    }
    fn tab(&mut self, at: usize) {
        self.press(Id::from("tabs").of(at));
    }
    /// Nazwy repozytoriów na liście, od góry.
    fn names(&self) -> String {
        self.stage.roles().filter(|(_, role, name, ..)| *role == Role::Button && name.contains('/') && !name.contains(':')).map(|(_, _, name, ..)| short_name(name).to_owned()).collect::<Vec<_>>().join(",")
    }
    /// Pinezki na liście: nazwa i to, czy jest przypięte.
    fn pins(&self) -> Vec<(String, bool)> {
        let is = |name: &str| ["Przypnij: ", "Odepnij: "].iter().any(|start| name.starts_with(start));
        self.stage.roles().filter_map(|(_, role, name, ..)| match role { Role::Switch(on) if is(name) => Some((name.to_owned(), on)), _ => None }).collect()
    }
    fn pin(&mut self, name: &str) {
        self.press(Id::from("pin").of(name));
    }
    fn count(&self, start: &str) -> usize {
        self.asked.iter().filter(|ask| format!("{ask:?}").starts_with(start)).count()
    }
    fn last(&self, start: &str) -> Option<&Ask> {
        self.asked.iter().rev().find(|ask| format!("{ask:?}").starts_with(start))
    }
    /// Lista po lewej tak, jak ją widać: „acme:panel,shop someone:”.
    fn list(&self) -> String {
        let mut rows: Vec<(f32, bool, String)> = self.stage.roles().filter(|(_, role, _, _, place)| matches!(role, Role::Item(_)) && place.right() < 256.0 && place.y > 60.0).map(|(_, _, name, _, place)| (place.y, place.h > 30.0, name.to_owned())).collect();
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut made = String::new();
        for (_, owner, name) in rows {
            if owner {
                made += &format!("{}{}:", if made.is_empty() { "" } else { " " }, name.to_lowercase());
            } else {
                made += &format!("{}{name}", if made.ends_with(':') { "" } else { "," });
            }
        }
        made
    }
    fn current(&self) -> Vec<String> {
        self.stage.roles().filter(|(_, role, _, _, place)| *role == Role::Item(true) && place.right() < 256.0).map(|(_, _, name, ..)| name.to_owned()).collect()
    }
    fn spot(&mut self, id: Id) -> Point {
        let place = self.stage.cx.place(id).unwrap();
        pt(place.x + 60.0, place.center().y)
    }
    fn point(&mut self, what: Pointer) {
        self.stage.pointer(what, self.now);
        self.wait(16.0);
    }
    /// Ciągnie od środka jednego do środka drugiego i jeszcze o `by`.
    fn drag(&mut self, from: Id, to: Id, by: f32, drop: bool) {
        let (a, b) = (self.spot(from), self.spot(to));
        self.point(Pointer::Down(Button::Left, a));
        for step in 1..=6 {
            self.point(Pointer::Move(pt(a.x, a.y + (b.y + by - a.y) * step as f32 / 6.0)));
        }
        if drop {
            self.point(Pointer::Up(Button::Left, pt(a.x, b.y + by)));
            self.wait(400.0);
        }
    }
    /// Po chwili bez zdarzeń okno nie prosi o klatki.
    fn rests(&mut self) {
        self.stage.pointer(Pointer::Leave, self.now);
        self.stage.focus(false, self.now); // inaczej mruga kursor w wyszukiwaniu
        // Na odświeżanie bez odpowiedzi strona czeka do 35 s.
        self.wait(1500.0);
        assert!(self.stage.due().is_none_or(|due| due > self.now + 300.0), "nic się nie rusza: {:?}", self.stage.due());
        self.wait(40_000.0);
        assert_eq!(self.stage.due(), None);
    }
}

fn owner(login: &str) -> Id {
    Id::from("owner").of(login)
}
fn nail(login: &str, repo: &str) -> Id {
    Id::from("nail").of(login).of(repo)
}

#[test]
fn the_large_window_has_a_frame_and_the_popup_does_not() {
    let mut rig = Rig::big();
    assert!(rig.says("Sample change number 1") && rig.says("acme/panel · Weszło #40 · someone") && rig.says("Dzisiaj"));
    let grips = [pt(500.0, 40.0), pt(320.0, 36.0), pt(1000.0, 10.0)].map(|p| rig.stage.gripped(p));
    let not = [pt(1083.0, 43.0), pt(1249.0, 43.0), pt(600.0, 300.0), pt(100.0, 40.0)].map(|p| rig.stage.gripped(p));
    assert_eq!((grips, not), ([true; 3], [false; 4]), "chwyta się nagłówek, a nie przyciski ani treść");
    let named = |rig: &Rig, name: &str| rig.stage.roles().any(|(.., one, _, _)| one == name);
    assert!(named(&rig, "Zamknij") && !named(&rig, "Powiększ"));
    assert_eq!(rig.other, [Act::Seen]);
    rig.rests();
    let mut rig = Rig::new(Fake::new(), false);
    assert!(!named(&rig, "Zamknij") && !rig.stage.gripped(pt(500.0, 40.0)));
    rig.press("enlarge");
    assert!(matches!(&rig.other[..], [Act::Seen, Act::Window(spot)] if spot.trail.is_empty() && spot.marks == ["x:0"]), "{:?}", rig.other);
    rig.rests();
}

#[test]
fn pins_change_at_once_and_come_back_when_refused() {
    let mut rig = Rig::big();
    assert_eq!((rig.list().as_str(), rig.count("Pinned")), ("someone: acme:panel", 1), "o przypięte pyta się raz");
    rig.tab(2);
    assert_eq!(rig.names(), "panel");
    rig.tab(1);
    assert_eq!(rig.pins().iter().map(|pin| pin.1).collect::<Vec<_>>(), [true, false, false]);
    rig.pin("acme/shop");
    let pin = |name: &str, saved: &str, on| Ask::Pin { owner: "acme".into(), name: name.into(), saved: saved.into(), on };
    assert_eq!(rig.last("Pin {"), Some(&pin("acme/shop", "acme/shop", true)));
    rig.pin("acme/site");
    assert_eq!(rig.pins()[2], ("Odepnij: acme/site".into(), true));
    rig.pin("acme/site");
    assert_eq!(rig.pins()[2], ("Przypnij: acme/site".into(), false));
    assert!(rig.stage.view.trail.is_empty(), "wiersz się nie otwiera");
    rig.tab(2);
    rig.pin("acme/panel");
    assert_eq!((rig.names().as_str(), rig.last("Pin {")), ("shop", Some(&pin("acme/panel", "acme/old-panel", false))), "zapisane pod dawną nazwą");
    rig.fake.refuse = Some(("Pin {", "No room"));
    rig.pin("acme/shop");
    assert!(rig.names() == "shop" && rig.says("No room"));
    rig.fire(state());
    assert!(!rig.says("No room"));
    rig.press(owner("someone"));
    assert!(rig.stage.said().any(|said| said.contains("Pinezkę")));
}

#[test]
fn an_organisation_is_added_and_removed() {
    let mut rig = Rig::big();
    let add = |rig: &mut Rig, name: &str| {
        rig.press("add");
        rig.write(name);
        rig.key(keys::ENTER, false);
    };
    rig.fake.refuse = Some(("AddOwner", "Nobody"));
    add(&mut rig, "nobody");
    assert!(rig.says("Nobody"));
    rig.fake.refuse = None;
    rig.press("add");
    rig.fake.slow = Some("AddOwner");
    add(&mut rig, "slow");
    assert!(rig.says("Szukam…"));
    rig.key(keys::ESCAPE, false);
    rig.press("add");
    let late = rig.late.remove(0);
    rig.tell(|view, cx| view.answer(late, Err(trouble("Late")), cx));
    assert!(!rig.says("Late") && !rig.says("Szukam…"), "o porzuconej nazwie nic nie mówi");
    rig.press("add");
    rig.fake.slow = None;
    add(&mut rig, "https://github.com/other");
    assert_eq!((rig.last("AddOwner"), rig.names().as_str(), rig.title().as_str()), (Some(&Ask::AddOwner("https://github.com/other".into())), "kit,docs", "GitHub"));
    assert!(rig.says("Other") && !rig.says("Zmiany"), "nie ma listy zmian");
    // Jej lista przypiętych jeszcze nie przyszła, więc nikt nie wie, co już jest przypięte.
    assert!(rig.pins().is_empty() || !rig.stage.press(Id::from("pin").of("other/docs"), rig.now));
    assert_eq!(rig.count("Pin {"), 0);
    let mut more = rig.fake.pinned.as_array().unwrap().clone();
    more.push(json!(["other", [saved(&theirs()[0], "other/kit")]]));
    rig.fake.pinned = more.into();
    rig.press("refresh");
    let mut with = state();
    with["added"] = json!([who("other", "Other")]);
    rig.fire(with.clone());
    assert_eq!(rig.pins(), [("Odepnij: other/kit".into(), true), ("Przypnij: other/docs".into(), false)]);
    let was = rig.count("Pinned");
    rig.fire(with.clone());
    assert_eq!(rig.count("Pinned"), was);
    let mut third = with.clone();
    third["added"] = json!([who("other", "Other"), who("third", "Third")]);
    rig.fire(third);
    assert_eq!(rig.count("Pinned"), was + 1, "dodana w drugim oknie przynosi swoje przypięte");
    rig.fire(with);
    assert_eq!(rig.names(), "kit,docs");
    rig.press(Id::from("drop").of("other"));
    assert_eq!(rig.last("RemoveOwner"), Some(&Ask::RemoveOwner("other".into())));
    assert!(rig.current() == ["Wszystko"] && !rig.list().contains("other"));
}

#[test]
fn accounts_are_changed_and_nothing_of_the_old_one_stays() {
    let mut rig = Rig::big();
    rig.press("account");
    for name in ["work", "old", "Zaloguj się na nim ponownie", "Dodaj konto"] {
        assert!(rig.says(name), "{name}");
    }
    assert!(rig.stage.cx.focused(Id::from("login").of(0)));
    rig.key(keys::ESCAPE, false);
    assert!(!rig.says("Dodaj konto") && rig.stage.cx.focused("account"));
    rig.press("account");
    rig.press(Id::from("login").of(1));
    assert_eq!(rig.last("Switch"), Some(&Ask::Switch("work".into())));
    assert!(!rig.says("Dodaj konto"));
    rig.fire(json!({ "now": null, "trouble": null, "unread": [], "added": [] }));
    assert!(!rig.says("Dodaj organizację") && !rig.says("Sample change number 1"));
    rig.fire(json!({ "now": { "me": who("work", "Work"), "owners": [who("work", "Work")], "repos": [], "changes": [] }, "trouble": null, "unread": [], "added": [] }));
    assert!(rig.says("work") && rig.says("Konto work · 0 repozytoriów"));
    rig.rests();
}

#[test]
fn one_change_of_the_account_at_a_time() {
    let mut fake = Fake::new();
    fake.slow = Some("Switch");
    let mut rig = Rig::new(fake, true);
    rig.press("account");
    rig.press(Id::from("login").of(1));
    rig.press(Id::from("login").of(1));
    rig.key(keys::ESCAPE, false);
    rig.press("account");
    for at in 0..3 {
        rig.press(Id::from("login").of(at));
    }
    assert_eq!((rig.count("Switch"), rig.count("SignIn")), (1, 0));
    let turn = rig.late[0];
    rig.tell(|view, cx| view.answer(turn, Err(trouble("Nie wyszło")), cx));
    assert!(rig.says("Nie wyszło"));
    rig.press(Id::from("login").of(1));
    assert_eq!(rig.count("Switch"), 2, "po odpowiedzi można spróbować znowu");
}

#[test]
fn signing_in_shows_the_code_and_older_news_does_not_win() {
    let mut rig = Rig::big();
    let step = |code: Option<&str>, turn: Option<u64>| -> Option<Step> { serde_json::from_value(json!({ "on": code.is_some(), "code": code, "trouble": null, "turn": turn })).unwrap() };
    rig.press("account");
    rig.press("login-add");
    assert!(rig.says("Logowanie do GitHuba") && !rig.says("Sample change number 1") && rig.count("SignIn") == 1);
    rig.tell(|view, cx| view.signing(step(Some("AB12-CD34"), Some(7)), cx));
    rig.tell(|view, cx| view.signing(step(None, Some(6)), cx));
    assert!(rig.says("AB12-CD34"));
    rig.press("signing-go");
    assert_eq!(rig.other.last(), Some(&Act::Open("https://github.com/login/device".into())));
    rig.press("signing-stop");
    assert!(rig.other.last() == Some(&Act::StopSigning) && rig.says("Sample change number 1"));
    rig.tell(|view, cx| view.signing(Some(Step { trouble: Some(trouble("Too late")), ..Step::default() }), cx));
    assert!(rig.says("Too late") && rig.says("Spróbuj jeszcze raz"));
    rig.tell(|view, cx| view.signing(Some(Step::default()), cx));
    assert!(!rig.says("Too late"));

    let mut fake = Fake::new();
    fake.state = json!({ "now": null, "trouble": { "kind": "signedOut" }, "unread": [], "added": [] });
    fake.signing = json!({ "on": true, "code": "ZX98-YW76", "trouble": null });
    let mut rig = Rig::new(fake, false);
    assert!(rig.says("ZX98-YW76"), "kod sprzed zamknięcia okienka");
    rig.press("signing-stop");
    rig.press("fix");
    assert!(rig.says("Logowanie do GitHuba") && rig.count("SignIn") == 1);
}

#[test]
fn a_pinned_repository_opens_at_once_and_back_leads_to_the_list() {
    let mut rig = Rig::side();
    assert_eq!((rig.list().as_str(), rig.count("Pinned")), ("acme:panel,shop,site someone: other:kit,docs", 0));
    rig.press(nail("acme", "acme/shop"));
    assert_eq!((rig.title().as_str(), rig.current()), ("shop – GitHub", vec!["shop".into()]));
    rig.press(nail("other", "other/kit"));
    assert_eq!((rig.title().as_str(), rig.current()), ("kit – GitHub", vec!["kit".into()]));
    rig.press("back");
    assert_eq!((rig.title().as_str(), rig.current()), ("GitHub", vec!["Wszystko".into()]));
    assert!(rig.other.contains(&Act::Title("kit – GitHub".into())));
}

#[test]
fn a_hand_changes_the_order() {
    let mut rig = Rig::side();
    rig.drag(nail("acme", "acme/site"), nail("acme", "acme/panel"), -4.0, true);
    assert_eq!(rig.list(), "acme:site,panel,shop someone: other:kit,docs");
    assert_eq!(rig.last("ArrangePins"), Some(&Ask::ArrangePins { owner: "acme".into(), names: ["acme/site", "acme/panel", "acme/shop"].map(String::from).into() }));
    assert_eq!(rig.current(), ["Wszystko"], "upuszczenie to nie kliknięcie");
    rig.drag(nail("acme", "acme/site"), nail("other", "other/docs"), 0.0, true);
    assert_eq!(rig.list(), "acme:panel,shop,site someone: other:kit,docs", "nie wychodzi ze swojej organizacji");
    rig.drag(owner("other"), owner("acme"), -6.0, false);
    rig.fire(Fake::side().state);
    assert!(rig.stage.view.side.order().is_some(), "nowości nie wyjmują jej z ręki");
    let at = rig.spot(owner("other"));
    rig.point(Pointer::Up(Button::Left, at));
    rig.wait(400.0);
    assert_eq!(rig.list(), "other:kit,docs acme:panel,shop,site someone:");
    assert_eq!(rig.last("Arrange("), Some(&Ask::Arrange(["other", "acme", "someone"].map(String::from).into())));
    let was = rig.asked.len();
    rig.drag(owner("other"), owner("someone"), 10.0, false);
    assert!(rig.list().starts_with("acme:"));
    rig.key(keys::ESCAPE, false);
    assert_eq!((rig.list().as_str(), rig.asked.len()), ("other:kit,docs acme:panel,shop,site someone:", was), "Escape odkłada na miejsce");
    rig.point(Pointer::Up(Button::Left, pt(100.0, 400.0)));
    assert_eq!((rig.asked.len(), rig.current()), (was, vec!["Wszystko".into()]));
    // Puszczone obok listy, a potem wskaźnik wraca nad nią.
    let at = rig.spot(nail("acme", "acme/shop"));
    rig.point(Pointer::Down(Button::Left, at));
    rig.point(Pointer::Move(pt(700.0, at.y + 1.0)));
    rig.point(Pointer::Up(Button::Left, pt(700.0, at.y + 1.0)));
    for by in [2.0, 20.0, 60.0] {
        rig.point(Pointer::Move(pt(at.x, at.y + by)));
    }
    assert_eq!((rig.list().as_str(), rig.asked.len()), ("other:kit,docs acme:panel,shop,site someone:", was));
    rig.rests();
}

#[test]
fn the_keyboard_changes_the_order_too() {
    let mut rig = Rig::side();
    let alt = |rig: &mut Rig, id: Id, code: u16| {
        rig.stage.cx.focus(id);
        assert!(rig.key(code, true) && rig.stage.cx.focused(id), "klawiatura zostaje na tym samym");
    };
    alt(&mut rig, owner("other"), keys::UP);
    assert_eq!(rig.list(), "acme:panel,shop,site other:kit,docs someone:");
    rig.fake.slow = Some("Pinned");
    let was = rig.count("Pinned");
    rig.press("refresh");
    alt(&mut rig, nail("acme", "acme/panel"), keys::DOWN);
    assert_eq!((rig.count("Pinned") - was, rig.list().as_str()), (2, "acme:shop,panel,site other:kit,docs someone:"), "tamta odpowiedź byłaby sprzed zmiany");
    rig.fake.slow = None;
    rig.fake.refuse = Some(("Arrange(", "Disk full"));
    alt(&mut rig, owner("other"), keys::UP);
    assert!(rig.list() == "acme:shop,panel,site other:kit,docs someone:" && rig.says("Disk full"), "{}", rig.list());
}

#[test]
fn an_organisation_folds_and_a_long_list_stays_short() {
    let mut rig = Rig::side();
    for (on, list) in [(true, "acme: someone: other:kit,docs"), (false, "acme:panel,shop,site someone: other:kit,docs")] {
        rig.press(Id::from("fold").of("acme"));
        assert_eq!((rig.list().as_str(), rig.last("Fold")), (list, Some(&Ask::Fold { login: "acme".into(), on })));
    }
    let many: Vec<Value> = (0..9).map(|i| format!("acme/part-{i}")).map(|name| saved(&repo(&name, Value::Null, 0), &name)).collect();
    rig.tell(|view, cx| view.pins(serde_json::from_value(json!([["acme", many]])).unwrap(), cx));
    assert!(rig.list().starts_with("acme:part-0,part-1,part-2,part-3,part-4,part-5 ") && rig.says("Jeszcze 3"), "{}", rig.list());
    rig.press(Id::from("rest").of("acme"));
    assert!(rig.names().split(',').count() == 9 && rig.current() == ["Acme"]);
}

#[test]
fn another_branch_opens_the_folder_from_the_top() {
    let commit = "0123456789abcdef0123456789abcdef01234567";
    let folder = |branch: &str, path: &str| json!({ "branch": branch, "branches": ["main", "nowy-wyglad", "poprawki"], "path": path, "folder": true, "entries": [{ "name": "src", "path": "src", "folder": true, "size": null }, { "name": "main.rs", "path": "main.rs", "folder": false, "size": 120 }] });
    let mut fake = Fake::new();
    fake.looks = vec![(Look::files("acme/panel", None, "src"), folder(commit, "src")), (Look::files("acme/panel", Some("poprawki"), ""), folder("poprawki", ""))];
    fake.place = json!({ "owner": "", "tab": "repos", "trail": [{ "look": { "what": "files", "repo": "acme/panel", "path": "src" } }], "marks": [], "wanted": "", "at": 0 });
    let mut rig = Rig::new(fake, true);
    assert!(rig.says("commit 0123456") && rig.says("120 B"));
    rig.press("branch");
    assert!(["main", "nowy-wyglad", "poprawki"].iter().all(|name| rig.says(name)));
    rig.press(Id::from(choice::LIST).of(3));
    assert_eq!(rig.last("Look"), Some(&Ask::Look { look: Look::files("acme/panel", Some("poprawki"), ""), after: None }));
    assert!(rig.says("poprawki") && !rig.says("nowy-wyglad"));
}

/// Odpowiedzi z przykładu obrazków, po jednej z każdego rodzaju.
fn examples() -> Vec<(Look, Value)> {
    let all: Vec<Value> = serde_json::from_str(include_str!("../../examples/desk/github.json")).unwrap();
    all.into_iter().map(|one| (serde_json::from_value(one["look"].clone()).unwrap(), one["data"].clone())).collect()
}
fn at(look: &Look, part: Option<&str>) -> Rig {
    let mut fake = Fake::new();
    fake.looks = examples();
    fake.place = json!({ "owner": "", "tab": "changes", "trail": [{ "look": look, "part": part }], "marks": [], "wanted": "", "at": 0 });
    Rig::new(fake, true)
}

#[test]
fn every_kind_of_page_is_shown_and_then_rests() {
    for (look, _) in examples() {
        let mut rig = at(&look, None);
        assert!(rig.stage.view.trail[0].read.is_some(), "{look:?}");
        let words = match &look {
            Look::Files { path, .. } if path.is_empty() => "Cargo.toml",
            Look::Files { path, .. } if path == "README.md" => "Building",
            Look::Files { .. } => "1 KB · 17 wierszy",
            Look::Pulls { .. } => "#40 · ada · 1 komentarz",
            Look::Pull { .. } => "faster → main",
            Look::Issues { .. } => "#12 · bob · 5 komentarzy",
            Look::Issue { .. } => "Seen here too.",
            Look::Commits { .. } => "Mend the shadow under the card",
            Look::Commit { .. } => "4 pliki",
            Look::Runs { .. } => "Checks · main · pull request · someone",
            Look::Run { .. } => "1 min 15 s",
            Look::Log { .. } => "Log testu",
            Look::Releases { .. } => "8 MB · 21 pobrań",
            Look::Changes { .. } => "",
        };
        assert!(rig.stage.said().any(|said| said.contains(words)), "{look:?}: {:?}", rig.stage.said().collect::<Vec<_>>());
        // Test, który trwa, wciąż się kręci.
        if !matches!(look, Look::Runs { .. }) {
            rig.rests();
        }
    }
}

#[test]
fn a_document_shows_its_source_and_says_that_it_was_copied() {
    let mut rig = at(&Look::files("acme/panel", None, "README.md"), None);
    let source = |rig: &Rig| rig.stage.said().any(|said| said.contains("**panel**"));
    assert!(!source(&rig));
    rig.press("raw");
    assert!(source(&rig) && rig.says("Pokaż gotowe"));
    rig.press("raw");
    rig.press("copy");
    assert!(rig.says("Skopiowane") && !rig.says("Kopiuj"));
    rig.wait(1500.0);
    assert!(rig.says("Kopiuj"));
}

#[test]
fn files_of_a_pull_request_fold_and_their_heads_stay_in_view() {
    let pull = Look::Pull { repo: "acme/panel".into(), number: 41 };
    let mut rig = at(&pull, Some("files"));
    let code = "use std::fmt;";
    let shown = |rig: &Rig| rig.stage.said().any(|said| said.contains(code));
    let file = Id::from("file").of("src/panel.rs");
    assert!(shown(&rig));
    rig.press(file);
    assert!(!shown(&rig));
    rig.press(file);
    assert!(shown(&rig));
    let mut rig = { rig.stage.cx.size.h = 400.0; rig };
    rig.wait(50.0);
    let before = rig.stage.place_of("src/panel.rs").unwrap().y;
    rig.stage.pointer(Pointer::Wheel(-1.5, pt(700.0, 300.0)), rig.now);
    rig.wait(900.0);
    let (now, line) = (rig.stage.place_of("src/panel.rs").unwrap().y, rig.stage.cx.place(rig.stage.view.list()).unwrap());
    assert!(before - now < 40.0 && now >= line.y, "nagłówek trzyma się góry: {before} {now}");
    rig.press(Id::from("choice").of(0));
    assert!(rig.says("faster → main"));
}

#[test]
fn a_log_opens_on_its_first_error() {
    let look = Look::Log { repo: "acme/panel".into(), job: 5, title: "build".into(), url: String::new() };
    let mut text: Vec<String> = (0..600).map(|line| format!("line {line}")).collect();
    text[300] = "##[error]expected".into();
    let mut fake = Fake::new();
    fake.looks = vec![(look.clone(), json!({ "text": text.join("\n"), "cut": false }))];
    fake.place = json!({ "owner": "", "tab": "changes", "trail": [{ "look": look }], "marks": [], "wanted": "", "at": 0 });
    let mut rig = Rig::new(fake, true);
    let seen = rig.stage.view.trail[0].reel.at();
    let line = 300.5 * 20.8 + 11.0;
    assert!((line - seen - 290.0).abs() < 60.0, "{seen}");
    rig.key(keys::END, false);
    assert!(rig.stage.view.trail[0].reel.at() > 11_000.0);
    rig.rests();
}

#[test]
fn a_late_answer_after_a_change_of_place_is_kept_but_not_shown() {
    let look = Look::Issues { repo: "acme/panel".into(), state: data::State::Open };
    let mut fake = Fake::new();
    fake.looks = examples();
    fake.slow = Some("Look");
    let mut rig = Rig::new(fake, true);
    rig.press(nail("acme", "acme/panel"));
    rig.stage.send(Msg::Go(look.clone()));
    rig.wait(300.0);
    assert!(!rig.says("The panel is late"));
    let turn = rig.late.remove(0);
    rig.press("back");
    let answer = examples().into_iter().find(|(one, _)| *one == look).unwrap().1;
    rig.tell(|view, cx| view.answer(turn, Ok(answer), cx));
    assert!(!rig.says("The panel is late"));
    rig.stage.send(Msg::Go(look));
    rig.wait(300.0);
    assert!(rig.says("The panel is late") && rig.late.is_empty(), "przeczytane widać od razu");
}

#[test]
fn closing_the_popup_forgets_what_was_read() {
    let mut rig = Rig::new(Fake::new(), false);
    rig.press(nail("acme", "acme/panel"));
    assert!(rig.title() == "panel – GitHub" || !rig.stage.view.trail.is_empty());
    rig.key(keys::ESCAPE, false);
    assert!(rig.stage.view.trail.is_empty() && !rig.other.contains(&Act::Close));
    rig.key(keys::ESCAPE, false);
    assert_eq!(rig.other.last(), Some(&Act::Close));
    rig.tell(|view, cx| {
        view.frame().close(cx);
        view.closed(cx);
    });
    rig.wait(2000.0);
    assert!(rig.stage.view.kept.is_empty() && rig.stage.view.owners.pins.data.is_none());
    assert_eq!(rig.stage.due(), None);
}
