//! Próby całego okienka. Program i serwer są zmyślone.

use super::*;
use canvas::{
    geom::{pt, Size},
    gfx::Gfx,
    stage::{Button, Mods, Pointer, Stage},
};
use serde_json::{from_value, json, Value};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use super::words::tests::wednesday;

const HOUR: i64 = 3600;
const ENTER: u16 = 0x0d;

thread_local!(static AHEAD: Cell<i64> = const { Cell::new(0) });

fn now() -> i64 {
    wednesday() + AHEAD.get()
}
fn at(day: i64, hour: i64, minute: i64) -> i64 {
    wednesday() + ((day - 23) * 24 + hour - 9) * HOUR + (minute - 15) * 60
}
fn agent(name: &str, status: Option<&str>, routines: &[(&str, Option<i64>)]) -> Value {
    json!({ "id": format!("id-{name}"), "name": name, "status": status, "routines": routines.iter().map(|(name, next)| json!({ "name": name, "active": next.is_some(), "next": next })).collect::<Vec<_>>() })
}
fn bot(more: Value) -> Value {
    let mut all = json!({ "installed": true, "version": "0.95.0", "running": true, "scripts": true, "agents": null, "trouble": null, "server": false });
    all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    all
}
fn missing() -> Value {
    bot(json!({ "installed": false, "version": null, "running": false, "scripts": false }))
}
fn crew() -> Vec<Value> {
    vec![
        agent("Bruno", None, &[("Podsumowanie tygodnia", Some(at(26, 16, 0)))]), agent("Ada", None, &[("Sprawdzenie zgłoszeń", Some(at(23, 14, 0))), ("Poranny raport", Some(at(23, 11, 20))), ("Porządki w plikach", None), ("Kopia notatek", None)]),
        agent("Celina", None, &[("Szukanie nowości", None)]), agent("Darek", None, &[]),
    ]
}
fn afar(states: [Option<&str>; 3]) -> Vec<Value> {
    ["Ada", "Bruno", "Celina"].iter().zip(states).map(|(name, status)| agent(name, status, &[])).collect()
}
fn server(more: Value) -> Value {
    let mut all = bot(json!({ "installed": false, "version": null, "running": false, "scripts": false, "server": true, "agents": afar([Some("ready"), Some("working"), Some("ready")]) }));
    all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    all
}

struct Play {
    s: Stage<Card>,
    acts: Rc<RefCell<Vec<Act>>>,
    now: f64,
}

impl Play {
    fn shut() -> Play {
        AHEAD.set(0);
        let acts: Rc<RefCell<Vec<Act>>> = Rc::default();
        let heard = acts.clone();
        let mut card = Card::new(Rc::new(move |act| heard.borrow_mut().push(act)));
        card.clock = now;
        let mut s = Stage::new(card, Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 356.0, h: 580.0 }, 1.0));
        s.cx.motion.still = true;
        s.focus(true, 0.0);
        Play { s, acts, now: 0.0 }
    }
    fn open(state: Value) -> Play {
        let mut play = Play::shut();
        play.set(state);
        play.show();
        play
    }
    fn show(&mut self) {
        self.s.view.frame().open(None, &mut self.s.cx);
        self.s.view.opened(&mut self.s.cx);
        self.rest(300.0);
    }
    fn hide(&mut self) {
        self.s.view.frame().close(&mut self.s.cx);
        self.s.view.closed(&mut self.s.cx);
        self.rest(300.0);
    }
    /// Rysuje tylko wtedy, gdy okienko o to prosi, tak jak program.
    fn rest(&mut self, ms: f64) {
        let end = self.now + ms;
        loop {
            self.s.frame(self.now);
            match self.s.due() {
                Some(due) if due.max(self.now + 5.0) < end => self.now = due.max(self.now + 5.0),
                _ => break,
            }
        }
        self.now = end;
        self.s.frame(end);
    }
    fn set(&mut self, state: Value) {
        self.s.view.set(from_value(state).unwrap(), &mut self.s.cx);
        self.rest(60.0);
    }
    fn programs(&mut self, more: Value) {
        let mut one = json!({ "id": "openbot", "there": false, "can": false, "busy": true, "stage": "waiting", "share": null, "done": null, "all": null, "ended": null, "left": null });
        one.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        self.s.view.programs(from_value(json!([{ "id": "node" }, one])).unwrap_or_else(|_| from_value(json!([one])).unwrap()), &mut self.s.cx);
        self.rest(60.0);
    }
    fn chats(&mut self, chats: Value) {
        self.s.view.chats(from_value(chats).unwrap(), &mut self.s.cx);
        self.rest(60.0);
    }
    fn acts(&self) -> Vec<Act> {
        self.acts.borrow_mut().drain(..).collect()
    }
    fn says(&self, words: &str) -> bool {
        self.s.said().any(|said| said.contains(words))
    }
    /// Agenci z listy, tak jak czyta je czytnik ekranu.
    fn agents(&self) -> Vec<String> {
        self.s.roles().filter(|(id, ..)| ["Ada", "Bruno", "Celina", "Darek"].iter().any(|name| *id == Some(("openbot-agent", &*format!("id-{name}")).into()))).map(|(.., name, _, _)| name.to_owned()).collect()
    }
    fn button(&self, id: &str) -> Option<String> {
        self.s.roles().find(|(one, role, ..)| *one == Some(id.into()) && *role == Role::Button).map(|(.., name, _, _)| name.to_owned())
    }
    fn press(&mut self, id: &str) -> bool {
        let there = self.s.press(id, self.now);
        self.rest(60.0);
        there
    }
    fn agent(&mut self, id: &str) {
        assert!(self.s.press(("openbot-agent", id), self.now), "{id}");
        self.rest(60.0);
    }
    fn write(&mut self, words: &str) {
        for c in words.chars() {
            self.s.key(Key::Typed(c.into()), self.now);
        }
        self.rest(20.0);
    }
    fn key(&mut self, code: u16, mods: Mods) {
        self.s.key(Key::Down(code, mods), self.now);
        self.rest(20.0);
    }
    /// Program odpowiada na ostatnie pytanie o rozmowę.
    fn whole(&mut self, whole: Value) {
        self.s.view.changed("");
        let turn = self.acts.borrow().iter().rev().find_map(|act| if let Act::Talk { turn, .. } = act { Some(*turn) } else { None }).expect("pytanie o rozmowę");
        self.s.view.talk(turn, from_value(whole).unwrap(), &mut self.s.cx);
        self.rest(60.0);
    }
    /// Wszystko w rozmowie, od góry.
    fn log(&self) -> Vec<String> {
        let log = self.s.cx.place("openbot-words").expect("rozmowa");
        self.s.roles().filter(|(_, role, _, _, at)| matches!(role, Role::Item(_) | Role::Button) && at.x >= log.x && at.x > 20.0 && at.y >= log.y - 5000.0).map(|(.., name, _, _)| name.to_owned()).filter(|name| !["Wszyscy agenci", "Zacznij nową rozmowę", "Wyślij"].contains(&name.as_str())).collect()
    }
    fn end(&self) -> String {
        self.log().last().cloned().unwrap_or_default()
    }
    fn talks(&self) -> bool {
        self.s.cx.place("openbot-text").is_some()
    }
    fn fresh(&self) -> bool {
        self.button("openbot-fresh").is_some()
    }
    /// Ile brakuje do końca rozmowy.
    fn low(&self) -> f32 {
        let last = self.s.roles().filter(|(id, ..)| id.is_some()).filter(|(_, role, ..)| matches!(role, Role::Item(_))).map(|(.., at)| at.bottom()).fold(0.0, f32::max);
        last - self.s.cx.place("openbot-words").unwrap().bottom()
    }
}

fn said(request: &str, text: &str, state: &str, more: Value) -> Value {
    let mut one = json!({ "request": request, "text": text, "at": now(), "state": state, "since": null, "receipt": null, "answer": null, "ended": null, "why": null });
    one.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    one
}
fn line(id: &str, by: &str, text: &str, ago: i64) -> Value {
    json!({ "id": id, "by": by, "text": text, "at": now() - ago })
}
fn lines() -> Vec<Value> {
    vec![
        line("m1", "person", "Sprawdź faktury z listopada", 30 * HOUR), line("m2", "agent", "Sprawdzam. **Dwie** są po terminie.\n\n- 14/11\n- 22/11 <img src=x onerror=alert(1)>", 30 * HOUR - 60),
        line("m3", "other", "Potrzebuję tej listy do raportu", 2 * HOUR), line("m4", "system", "Agent zaczął od nowa", 2 * HOUR - 30), line("m5", "person", "Wyślij przypomnienia", 300),
    ]
}
fn chat(lines: Vec<Value>, more: Value) -> Value {
    let mut chat = json!({ "lines": lines, "more": false, "loading": false, "trouble": null });
    chat.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    json!({ "task": null, "said": [], "unread": false, "allowed": true, "chat": chat })
}

/* ---- lista ---- */

#[test]
fn agents_stand_by_what_comes_next() {
    let play = Play::open(bot(json!({ "agents": crew() })));
    assert_eq!(play.agents(), [
        "Ada, Poranny raport o 11:20, Sprawdzenie zgłoszeń o 14:00, 2 wstrzymane zadania", "Bruno, Podsumowanie tygodnia w sobotę o 16:00", "Celina, 1 wstrzymane zadanie", "Darek, Nie ma zaplanowanych zadań",
    ]);
    assert!(play.says("Działa, 4 agentów") && play.says("0.95.0") && play.says("Lokalnymi skryptami") && play.says("0.96.6 lub nowszy"));
    assert_eq!(play.button("openbot-main").as_deref(), Some("Otwórz OpenBota"));
    let acts = play.acts();
    for (act, count) in [(Act::Check, 1), (Act::About, 1), (Act::Faces, 1), (Act::Programs, 1), (Act::Icon, 1)] {
        assert_eq!(acts.iter().filter(|one| **one == act).count(), count, "{act:?}");
    }
    let card = play.s.cx.place("card").unwrap();
    assert_eq!(card.bottom(), 570.0, "przy dolnym pasku karta stoi na dole");
    assert_eq!(play.s.cx.reach.map(|reach| (reach.y, reach.bottom())), Some((card.y - 10.0, 580.0)), "puste miejsce nad kartą przepuszcza kliknięcia");
}

#[test]
fn those_who_wait_and_work_come_first() {
    let mut crew = crew();
    for (one, status) in crew.iter_mut().zip(["working", "ready", "needsPerson", "queued"]) {
        one["status"] = json!(status);
    }
    crew[0]["since"] = json!(wednesday() - 65 * 60);
    let play = Play::open(bot(json!({ "version": "0.96.6", "agents": crew })));
    let heads: Vec<String> = play.agents().iter().map(|one| one.split(", ").take(2).collect::<Vec<_>>().join(": ")).collect();
    assert_eq!(heads, ["Celina: czeka na Ciebie", "Bruno: pracuje od 1 godz.", "Darek: ma coś w kolejce", "Ada: Poranny raport o 11:20"]);
    assert!(play.says("Lokalnymi skryptami") && !play.says("lub nowszy"));
}

#[test]
fn without_agents_it_says_what_can_be_done() {
    for (state, title, text, risk, button) in [
        (missing(), "Nie ma go na tym komputerze", "osobny program", false, "Zobacz OpenBota na GitHubie"), (bot(json!({ "running": false })), "Wyłączony", "aż go uruchomisz", false, "Otwórz OpenBota"),
        (bot(json!({ "scripts": false })), "OpenBot nie pokazuje swoich agentów", "Local scripts", true, "Otwórz OpenBota"), (bot(json!({ "trouble": "notAllowed" })), "OpenBot nie pokazuje swoich agentów", "Lokalne skrypty", true, "Otwórz OpenBota"),
        (bot(json!({ "trouble": "closed" })), "nie podaje teraz listy", "Może dopiero się uruchamia", true, "Otwórz OpenBota"), (bot(json!({ "trouble": "noNode" })), "wymaga Node.js", "nodejs.org", false, "Otwórz OpenBota"),
        (bot(json!({ "trouble": "silent" })), "nie odpowiedział", "zapyta jeszcze raz", false, "Otwórz OpenBota"), (bot(json!({ "trouble": "unclear" })), "Nie da się odczytać", "Zaktualizuj", false, "Otwórz OpenBota"),
        (bot(json!({})), "Działa", "Sprawdzam agentów…", false, "Otwórz OpenBota"),
    ] {
        let play = Play::open(state);
        assert!(play.says(title) && play.says(text), "{title}: {:?}", play.s.said().collect::<Vec<_>>());
        assert_eq!((play.says("Zanim to włączysz"), play.says("Lokalnymi skryptami"), play.agents().len()), (risk, false, 0), "{title}");
        assert_eq!(play.button("openbot-main").as_deref(), Some(button), "{title}");
        assert!(play.s.cx.place("card").unwrap().h <= 560.0);
    }
}

#[test]
fn agents_of_a_server() {
    for (more, state, text, agents) in [
        (json!({ "agents": afar([Some("ready"), Some("working"), None])[..2] }), "Połączony z serwerem, 2 agentów", "", 2), (json!({ "agents": afar([None; 3]), "trouble": "away" }), "Serwer nie odpowiada, 3 agentów", "Może jest wyłączony", 3),
        (json!({ "agents": null, "trouble": "refused" }), "Brak dostępu", "Serwer nie przyjmuje klucza", 0), (json!({ "agents": null, "trouble": "unclear" }), "Niezrozumiała odpowiedź serwera", "Tasks", 0),
        (json!({ "agents": null, "trouble": "notAllowed" }), "", "nie obejmuje już żadnego", 0), (json!({ "agents": null }), "Łączę z serwerem…", "Łączę z serwerem…", 0),
    ] {
        let mut play = Play::open(server(more));
        assert!(play.says(state) && play.says(text), "{state}: {:?}", play.s.said().collect::<Vec<_>>());
        assert_eq!((play.agents().len(), play.says("Kliknij agenta")), (agents, agents > 0), "{state}");
        assert!(!play.says("Lokalnymi skryptami") && !play.says("lub nowszy") && play.button("openbot-main").is_none());
        play.programs(json!({ "busy": false, "can": true }));
        assert!(play.button("openbot-get").is_none(), "na serwerze nie ma czego instalować");
    }
    assert_eq!(Play::open(server(json!({}))).agents(), ["Bruno, pracuje", "Ada, wolny", "Celina, wolny"]);
}

#[test]
fn every_button_asks_for_its_own_thing() {
    let mut play = Play::open(bot(json!({ "running": false })));
    play.acts();
    assert!(play.press("openbot-setup") && play.press("openbot-main"));
    assert_eq!(play.acts(), [Act::Settings, Act::Open]);
    let mut play = Play::open(missing());
    assert!(!play.acts().contains(&Act::Icon), "bez OpenBota nie ma skąd wziąć ikony");
    play.press("openbot-main");
    assert_eq!(play.acts(), [Act::Home]);
    play.key(ESCAPE, Mods::default());
    assert_eq!(play.acts(), [Act::Close]);
}

#[test]
fn openbot_can_be_installed_from_here() {
    let mut play = Play::open(missing());
    assert!(play.button("openbot-get").is_none(), "jeszcze nie wiadomo, czy się da");
    play.programs(json!({ "busy": false, "stage": null, "can": true }));
    assert_eq!(play.button("openbot-get").as_deref(), Some("Zainstaluj OpenBot"));
    assert!(play.says("warunki jego autorów"));
    play.acts();
    play.press("openbot-get");
    assert!(play.acts().contains(&Act::Install));
    play.programs(json!({ "stage": "downloading", "share": 0.6, "done": 71, "all": 118 }));
    assert!(play.says("Pobieram: 71 z 118 MB") && play.says("Instaluję…") && !play.says("warunki jego autorów"));
    play.press("openbot-get");
    assert!(!play.acts().contains(&Act::Install), "już trwa");
    play.programs(json!({ "stage": "installing" }));
    assert!(play.says("Instaluję, to może potrwać minutę. Windows może zapytać o zgodę"));
    play.programs(json!({ "busy": false, "stage": null, "trouble": "Instalacja została przerwana." }));
    assert!(play.says("Instalacja została przerwana.") && play.says("Spróbuj ponownie"));
    play.programs(json!({ "busy": false, "stage": null, "there": true, "ended": { "what": "installed", "version": "0.96.6" }, "left": 60000 }));
    play.set(bot(json!({ "running": false, "version": "0.96.6" })));
    assert!(play.says("Zainstalowano, wersja 0.96.6") && play.button("openbot-get").is_none());
    assert_eq!(play.button("openbot-main").as_deref(), Some("Otwórz OpenBota"));
    play.rest(61_000.0);
    assert!(!play.says("Zainstalowano"), "po minucie to już nie nowina");
}

#[test]
fn a_refused_installation_says_why() {
    let mut play = Play::open(missing());
    play.programs(json!({ "busy": false, "stage": null, "can": true }));
    play.s.view.answer(&Act::Install, Err("Trwa inna instalacja".into()), &mut play.s.cx);
    play.rest(60.0);
    assert!(play.says("Trwa inna instalacja"));
}

#[test]
fn the_list_follows_the_program_and_the_clock() {
    let mut play = Play::open(Value::Null);
    assert_eq!((play.says("Działa"), play.button("openbot-main")), (false, None), "nic nie wiadomo, więc nic nie twierdzi");
    play.set(bot(json!({ "agents": crew() })));
    assert_eq!(play.agents().len(), 4);
    AHEAD.set(3 * HOUR);
    play.rest(21_000.0);
    assert_eq!(play.agents()[0], "Ada, Sprawdzenie zgłoszeń o 14:00, Poranny raport , 2 wstrzymane zadania", "termin, który minął, znika sam");
    AHEAD.set(0);
    let mut unsure = crew();
    unsure[0]["unsure"] = json!(true);
    unsure[0]["routines"][0]["next"] = Value::Null;
    play.set(bot(json!({ "agents": unsure })));
    assert!(play.agents().iter().any(|one| one.starts_with("Bruno") && one.contains("Nie udało się sprawdzić godzin")));
    play.set(bot(json!({ "agents": crew(), "trouble": "silent" })));
    assert!(play.agents().len() == 4 && play.says("nie odpowiedział"), "ostatnia lista zostaje, z wyjaśnieniem");
    play.set(bot(json!({ "running": false })));
    assert!(play.agents().is_empty() && play.says("Wyłączony"));
}

#[test]
fn many_agents_stay_inside_and_scroll() {
    let mut many: Vec<Value> = (0..12).map(|i| agent(&format!("Agent o bardzo długiej nazwie, która się nie zmieści, numer {i}"), None, &[("Zadanie o równie długiej nazwie, które też się nie mieści", Some(at(28, i, 0)))])).collect();
    many.push(json!({ "id": "x", "name": null, "routines": [{ "name": null, "active": true, "next": null }] }));
    let mut play = Play::open(bot(json!({ "agents": many })));
    let card = play.s.cx.place("card").unwrap();
    assert_eq!((card.y, card.h), (10.0, 560.0));
    assert!(play.s.cx.place("openbot-main").unwrap().bottom() < card.bottom());
    assert!(play.says("Agent bez nazwy") && play.says("Zadanie bez nazwy"));
    let (seen, all) = play.s.cx.roll("openbot-list").unwrap();
    assert!(all.h > seen.h + 300.0 && all.w <= seen.w, "{seen:?} {all:?}");
    let top = |play: &Play| play.s.place_of("Agent bez nazwy").unwrap().y;
    let before = top(&play);
    play.s.pointer(Pointer::Wheel(-3.0, pt(178.0, 250.0)), play.now);
    play.rest(400.0);
    assert_eq!((before - top(&play)).round(), 300.0);
}

#[test]
fn the_icon_of_openbot_is_asked_for_once_for_a_version() {
    let mut play = Play::open(bot(json!({ "agents": crew() })));
    play.set(bot(json!({ "agents": [] })));
    assert_eq!(play.acts().iter().filter(|act| **act == Act::Icon).count(), 1);
    play.set(bot(json!({ "version": "0.96.6" })));
    assert_eq!(play.acts().iter().filter(|act| **act == Act::Icon).count(), 1);
}

/* ---- rozmowa ---- */

#[test]
fn a_conversation_from_the_first_word_to_the_answer() {
    let mut play = Play::open(server(json!({})));
    play.acts();
    play.agent("id-Ada");
    assert_eq!(play.acts.borrow()[..], [Act::Turn(Some("id-Ada".into())), Act::Talk { agent: "id-Ada".into(), turn: 1 }]);
    assert!(play.log().is_empty(), "bez odpowiedzi programu nie wiadomo, czy rozmowa jest pusta");
    play.whole(json!({ "said": [] }));
    assert!(play.talks() && play.s.cx.focused("openbot-text") && play.agents().is_empty() && !play.fresh() && play.says("wolny") && play.end().contains("osobnym zadaniem"));
    assert_eq!(play.s.cx.place("card").unwrap().h, 560.0);
    play.write("Przygotuj raport");
    play.key(ENTER, Mods { shift: true, ..Mods::default() });
    play.write("z tygodnia ");
    play.acts();
    play.key(ENTER, Mods::default());
    assert_eq!(play.acts()[0], Act::Say { agent: "id-Ada".into(), text: "Przygotuj raport\nz tygodnia".into() });
    assert!(play.says("Napisz do agenta"), "pole jest puste");
    let mut after = |state: &str, more: Value| {
        play.whole(json!({ "said": [said("q1", "Przygotuj raport\nz tygodnia", state, more)] }));
        (play.end(), play.fresh())
    };
    assert_eq!(after("sending", json!({})), ("Wysyłam…".into(), false));
    assert_eq!(after("going", json!({})), ("Agent pracuje nad tym…".into(), false));
    assert!(after("needsPerson", json!({})).0.contains("tylko w OpenBocie"));
    let (end, fresh) = after("done", json!({ "ended": 5, "answer": "## Raport\n\n**Trzy** sprawy:\n- jedna\n- druga <img src=x onerror=alert(1)>\n\n```\nkod\n```" }));
    assert!(end.starts_with("## Raport") && fresh);
    for words in ["Raport", "Trzy sprawy:", "jedna", "druga <img src=x onerror=alert(1)>", "kod"] {
        assert!(play.s.said().any(|said| said == words), "{words}");
    }
    play.acts();
    play.press("openbot-fresh");
    assert_eq!(play.acts(), [Act::End { agent: "id-Ada".into() }]);
}

#[test]
fn every_agent_has_its_own_draft_and_escape_goes_back() {
    let mut play = Play::open(server(json!({})));
    play.agent("id-Ada");
    play.write("Jeszcze");
    play.press("openbot-back");
    assert!(!play.talks() && play.agents().len() == 3 && play.s.cx.focused(("openbot-agent", "id-Ada")));
    play.agent("id-Bruno");
    assert!(play.says("Bruno") && play.says("pracuje") && play.says("Napisz do agenta") && !play.says("Jeszcze"));
    play.key(ESCAPE, Mods::default());
    assert!(!play.talks());
    play.agent("id-Ada");
    assert!(play.says("Jeszcze"));
    let acts = play.acts();
    let turns: Vec<_> = acts.iter().filter_map(|act| if let Act::Turn(who) = act { Some(who.as_deref()) } else { None }).collect();
    assert_eq!(turns, [Some("id-Ada"), None, Some("id-Bruno"), None, Some("id-Ada")]);
    assert!(!acts.contains(&Act::Close));
    // Niewysłane słowa wracają też po zamknięciu okienka.
    play.hide();
    play.show();
    play.s.view.about(None, &mut play.s.cx);
    play.rest(60.0);
    assert!(!play.talks());
    play.agent("id-Ada");
    assert!(play.says("Jeszcze"));
    // A także w okienku zrobionym od nowa, na przykład po zmianie języka.
    play.write(" chwila");
    let drafts = play.s.view.drafts();
    let mut play = Play::shut();
    let card = std::mem::replace(&mut play.s.view, Card::new(Rc::new(|_| {})));
    play.s.view = card.with(drafts);
    play.set(server(json!({})));
    play.show();
    play.agent("id-Ada");
    assert!(play.says("Jeszcze chwila"));
}

#[test]
fn what_was_not_taken_can_be_sent_again() {
    let mut play = Play::open(server(json!({})));
    play.agent("id-Ada");
    play.whole(json!({ "said": [said("q2", "Jeszcze", "unsent", json!({ "why": "rate_limited" }))] }));
    assert_eq!(play.log().len(), 3);
    assert!(play.log()[1].contains("limit zadań na godzinę"));
    let again = play.s.roles().find(|(.., name, _, _)| *name == "Wyślij jeszcze raz").and_then(|(id, ..)| id).unwrap();
    play.acts();
    play.s.press(again, play.now);
    play.rest(20.0);
    assert_eq!(play.acts()[0], Act::Again { agent: "id-Ada".into(), request: "q2".into() });
    assert!(play.s.cx.focused("openbot-text"));

    // Odmowa programu: tekst wraca do pola, o ile nikt nie pisze następnego.
    let refuse = |play: &mut Play, words: &str| {
        let act = Act::Say { agent: "id-Ada".into(), text: words.into() };
        play.s.view.answer(&act, Err("Nie ma połączenia".into()), &mut play.s.cx);
        play.rest(60.0);
    };
    play.write("Ważne");
    play.press("openbot-send");
    refuse(&mut play, "Ważne");
    assert!(play.says("Ważne") && play.says("Nie ma połączenia") && play.fresh());
    play.key(ENTER, Mods::default());
    assert!(!play.says("Nie ma połączenia"), "następna próba zaczyna od nowa");
    play.write("Inne");
    refuse(&mut play, "Ważne");
    assert!(play.says("Inne") && !play.says("Ważne"));

    play.whole(json!({ "said": [said("q2", "Jeszcze", "going", json!({ "why": "refused" }))] }));
    assert!(play.end().contains("nie przyjmuje już klucza") && !play.fresh(), "odrzucony klucz to nie praca");
    play.set(bot(json!({})));
    assert!(!play.talks(), "bez serwera rozmowa się zamyka");
}

fn long() -> Value {
    json!({ "said": (0..14).map(|i| said(&format!("o{i}"), &format!("Pytanie numer {i}, trochę dłuższe niż jeden wiersz okienka"), "done", json!({ "answer": if i % 3 > 0 { json!("Odpowiedź.\n\n1. pierwsza\n2. druga z `kodem`") } else { Value::Null } }))).collect::<Vec<_>>() })
}

#[test]
fn a_long_conversation_opens_at_its_end() {
    let mut play = Play::open(server(json!({})));
    play.s.view.unread(vec!["id-Celina".into()], &mut play.s.cx);
    play.s.view.about(Some("id-Ada".into()), &mut play.s.cx);
    play.rest(60.0);
    assert!(!play.acts.borrow().iter().any(|act| matches!(act, Act::Turn(_))), "pasek sam wie, na kim otworzył");
    play.whole(long());
    assert!(play.log().contains(&"Gotowe, bez odpowiedzi.".into()));
    assert!((-9.0..=0.0).contains(&play.low()), "{}", play.low());
    let (seen, all) = play.s.cx.roll("openbot-log").unwrap();
    assert!(all.h > seen.h && all.w <= seen.w);
    // Kto czyta wyżej, tam zostaje, gdy coś przyjdzie. Rosnące pole nie zasłania końca.
    play.write("jeden\ndwa\ntrzy");
    assert!((-9.0..=0.0).contains(&play.low()), "{}", play.low());
    play.s.pointer(Pointer::Wheel(4.0, pt(178.0, 200.0)), play.now);
    play.rest(400.0);
    let place = |play: &Play| play.s.place_of("Pytanie numer 9, trochę dłuższe niż jeden wiersz okienka").unwrap().y;
    let before = place(&play);
    let mut more = long();
    more["said"].as_array_mut().unwrap().push(said("z", "Nowe", "sending", json!({})));
    play.whole(more);
    assert_eq!(place(&play), before);
    play.press("openbot-back");
    assert!(play.agents().iter().any(|one| one.starts_with("Celina, nowa odpowiedź")));
    play.key(ESCAPE, Mods::default());
    assert!(play.acts().contains(&Act::Close));
}

#[test]
fn opened_from_a_note_escape_closes_everything() {
    let mut play = Play::open(server(json!({})));
    play.s.view.about(Some("id-Bruno".into()), &mut play.s.cx);
    play.rest(60.0);
    play.key(ESCAPE, Mods::default());
    assert!(play.acts().contains(&Act::Close) && play.talks());
}

#[test]
fn a_change_does_not_take_a_pressed_agent_away() {
    let mut play = Play::open(server(json!({})));
    let bruno = play.s.cx.place(("openbot-agent", "id-Bruno")).unwrap().center();
    play.s.pointer(Pointer::Down(Button::Left, bruno), play.now);
    play.set(server(json!({ "agents": afar([Some("needsPerson"), Some("ready"), Some("ready")]) })));
    assert_eq!(play.agents()[0], "Bruno, pracuje");
    play.s.pointer(Pointer::Up(Button::Left, bruno), play.now);
    play.rest(60.0);
    assert!(play.talks() && play.says("Bruno"));
    play.key(ESCAPE, Mods::default());
    assert_eq!(play.agents()[0], "Ada, czeka na Ciebie");
}

#[test]
fn a_late_answer_about_someone_else_changes_nothing() {
    let mut play = Play::open(server(json!({})));
    play.agent("id-Ada");
    play.press("openbot-back");
    play.agent("id-Bruno");
    play.s.view.talk(1, from_value(json!({ "said": [said("q", "Tajne", "going", json!({}))] })).unwrap(), &mut play.s.cx);
    play.rest(60.0);
    assert!(!play.says("Tajne"));
}

/* ---- rozmowy z OpenBota ---- */

#[test]
fn the_list_shows_who_said_what_last() {
    let mut play = Play::open(server(json!({})));
    play.chats(json!({ "allowed": true, "lasts": { "id-Ada": { "by": "agent", "text": "Raport\n\ngotowy.", "at": now() - 120 }, "id-Bruno": { "by": "person", "text": "Wyślij przypomnienia", "at": now() - 300 } } }));
    assert_eq!(play.agents()[0], "Bruno, pracuje, Ty: Wyślij przypomnienia");
    assert!(play.says("9:10") && play.says("Raport gotowy.") && !play.says("nie ma uprawnienia"));
}

#[test]
fn the_whole_chat_from_openbot() {
    let mut play = Play::open(server(json!({})));
    play.agent("id-Bruno");
    play.whole(chat(lines(), json!({ "more": true })));
    let log = play.log();
    assert_eq!(log[..3], ["Wcześniejsze wiadomości", "Wczoraj, 03:15", "Sprawdź faktury z listopada"]);
    assert_eq!(log[4..], ["Dziś, 07:15", "Potrzebuję tej listy do raportu", "Agent zaczął od nowa", "Dziś, 09:10", "Wyślij przypomnienia", "Agent pracuje…"]);
    assert!(play.says("Od innego agenta") && !play.fresh());

    // To, co napisane tutaj, staje się częścią tamtej rozmowy.
    let mut both = chat(lines(), json!({ "more": true }));
    both["said"] = json!([said("q1", "I jeszcze Nowak", "going", json!({}))]);
    play.whole(both);
    assert_eq!(play.log()[play.log().len() - 2..], ["I jeszcze Nowak", "Agent pracuje nad tym…"]);
    let mut more = lines();
    more.extend([line("m6", "person", "I jeszcze Nowak", 0), line("m7", "agent", "Wysłane.", 0)]);
    play.whole(chat(more.clone(), json!({ "more": true })));
    assert_eq!(play.log()[play.log().len() - 3..], ["I jeszcze Nowak", "Wysłane.", "Agent pracuje…"]);
    assert!(play.low() <= 0.0, "{}", play.low());

    // Wcześniejsze przychodzą nad tym, co się czyta.
    play.s.pointer(Pointer::Wheel(50.0, pt(178.0, 200.0)), play.now);
    play.rest(400.0);
    play.acts();
    play.press("openbot-older");
    play.press("openbot-older");
    assert_eq!(play.acts(), [Act::Older { agent: "id-Bruno".into() }]);
    assert!(play.says("Pobieram…"));
    let place = |play: &Play| play.s.place_of("Sprawdź faktury z listopada").unwrap().y;
    let before = place(&play);
    let mut older: Vec<Value> = (0..6).map(|i| line(&format!("d{i}"), if i % 2 > 0 { "agent" } else { "person" }, &format!("Dawne {i}"), 33 * HOUR - i)).collect();
    older.extend(more.clone());
    play.whole(chat(older.clone(), json!({})));
    play.s.view.answer(&Act::Older { agent: "id-Bruno".into() }, Ok(()), &mut play.s.cx);
    play.rest(60.0);
    assert!((place(&play) - before).abs() < 2.0, "{} {before}", place(&play));
    assert_eq!(play.log()[1], "Dawne 0");

    play.whole(chat(older.clone(), json!({ "trouble": "away" })));
    assert!(play.end().contains("spróbuje jeszcze raz"));
    play.set(server(json!({ "agents": afar([Some("ready"); 3]) })));
    play.whole(chat(older, json!({})));
    assert_eq!(play.end(), "Wysłane.");
}

#[test]
fn a_chat_that_is_coming_and_an_empty_one() {
    let mut play = Play::open(server(json!({})));
    play.agent("id-Ada");
    play.whole(chat(Vec::new(), json!({ "loading": true })));
    assert_eq!(play.log(), ["Pobieram rozmowę z OpenBota…"]);
    play.whole(chat(Vec::new(), json!({})));
    assert!(play.log().len() == 1 && play.end().contains("Napisz pierwszą"));
}

#[test]
fn without_the_permission_it_says_why_there_are_no_chats() {
    let mut play = Play::open(server(json!({})));
    play.chats(json!({ "allowed": false, "lasts": {} }));
    assert!(play.says("uprawnienia „Chats”") && !play.says("Kliknij agenta"));
    play.acts();
    play.press("openbot-help");
    assert!(play.acts().contains(&Act::Settings));
    play.agent("id-Ada");
    play.whole(json!({ "said": [], "allowed": false }));
    assert!(play.says("uprawnienia „Chats”") && play.end().contains("osobnym zadaniem"));
}

#[test]
fn a_part_of_the_conversation_can_be_copied() {
    let mut play = Play::open(server(json!({})));
    play.agent("id-Bruno");
    play.whole(chat(lines(), json!({})));
    let place = |play: &Play, words: &str| play.s.place_of(words).unwrap();
    let (from, to) = (place(&play, "Sprawdzam. Dwie są po terminie."), place(&play, "22/11 <img src=x onerror=alert(1)>"));
    let (from, to) = (pt(from.x + 1.0, from.y + 8.0), pt(to.right() + 4.0, to.y + 8.0));
    play.s.pointer(Pointer::Down(Button::Left, from), play.now);
    play.s.pointer(Pointer::Move(to), play.now);
    play.s.pointer(Pointer::Up(Button::Left, to), play.now);
    play.rest(20.0);
    let copy = Mods { ctrl: true, ..Mods::default() };
    play.key(0x43, copy);
    assert_eq!(play.s.cx.clip.read().as_deref(), Some("Sprawdzam. Dwie są po terminie.\n14/11\n22/11 <img src=x onerror=alert(1)>"));
    play.key(0x41, copy);
    play.key(0x43, copy);
    let all = play.s.cx.clip.read().unwrap();
    assert!(all.starts_with("Sprawdź faktury z listopada\n") && all.contains("Od innego agenta\nPotrzebuję"), "{all}");
}

/* ---- spokój ---- */

#[test]
fn at_rest_no_frames_are_asked_for() {
    let mut play = Play::open(bot(json!({ "agents": crew() })));
    play.rest(400.0);
    assert!(play.s.due().is_none_or(|due| due - play.now > 15_000.0), "{:?}", play.s.due());
    play.hide();
    assert_eq!(play.s.due(), None);
    // W rozmowie zostaje najwyżej mruganie kursora w polu.
    let mut play = Play::open(server(json!({})));
    play.agent("id-Bruno");
    play.whole(chat(lines(), json!({})));
    play.s.cx.blur();
    play.rest(1000.0);
    assert!(play.s.due().is_none_or(|due| due - play.now > 15_000.0), "{:?}", play.s.due());
    play.s.cx.motion.still = false;
    play.hide();
    play.rest(1000.0);
    assert_eq!(play.s.due(), None, "schowane okienko nie rusza twarzami ani napisem");
}
