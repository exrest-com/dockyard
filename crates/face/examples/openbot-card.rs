//! Obrazki okienka OpenBota: `cargo run -p face --example openbot-card -- <folder> [nazwa…]`. Niczego nie pokazuje na ekranie.
//! Dane są zmyślone.

mod desk;

use canvas::{geom::{pt, Size}, stage::{Key, Mods, Pointer, Stage}};
use desk::Desk;
use face::{openbot::card::{Act, Card}, popup::Popup};
use serde_json::{from_value, json, Value};
use std::{cell::RefCell, rc::Rc};

/// Środa, 23 grudnia 2026, kwadrans po dziewiątej w Polsce.
const NOW: i64 = 1_798_013_700;
const HOUR: i64 = 3600;

fn at(day: i64, hour: i64, minute: i64) -> i64 {
    NOW + (day - 23) * 24 * HOUR + (hour - 9) * HOUR + (minute - 15) * 60
}
fn agent(name: &str, status: Option<&str>, routines: &[(&str, Option<i64>)]) -> Value {
    json!({ "id": format!("id-{name}"), "name": name, "status": status, "routines": routines.iter().map(|(name, next)| json!({ "name": name, "active": next.is_some(), "next": next })).collect::<Vec<_>>() })
}
fn bot(more: Value) -> Value {
    let mut all = json!({ "installed": true, "version": "0.95.0", "running": true, "scripts": true, "agents": null, "trouble": null, "server": false });
    all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    all
}
fn crew(busy: bool) -> Vec<Value> {
    let is = |status| busy.then_some(status);
    let mut bruno = agent("Bruno", is("working"), &[("Podsumowanie tygodnia", Some(at(26, 16, 0)))]);
    bruno["since"] = json!(busy.then_some(NOW - 65 * 60));
    vec![bruno, agent("Ada", is("ready"), &[("Sprawdzenie zgłoszeń", Some(at(23, 14, 0))), ("Poranny raport", Some(at(23, 11, 20))), ("Porządki w plikach", None), ("Kopia notatek", None)]), agent("Celina", is("needsPerson"), &[("Szukanie nowości", None)]), agent("Darek", is("queued"), &[])]
}
fn server() -> Value {
    bot(json!({ "installed": false, "version": null, "running": false, "server": true, "agents": [agent("Ada", Some("ready"), &[]), agent("Bruno", Some("working"), &[]), agent("Celina", Some("ready"), &[])] }))
}
fn line(id: &str, by: &str, text: &str, ago: i64) -> Value {
    json!({ "id": id, "by": by, "text": text, "at": NOW - ago })
}
fn lasts() -> Value {
    json!({ "allowed": true, "lasts": {
        "id-Ada": { "by": "agent", "text": "Raport gotowy. Znalazłam trzy sprawy, które warto sprawdzić jeszcze dziś, a resztę opisałam w pliku.", "at": NOW - 120 },
        "id-Bruno": { "by": "person", "text": "Wyślij przypomnienia", "at": NOW - 300 }, "id-Celina": { "by": "agent", "text": "Gotowe.", "at": NOW - 80 * HOUR },
    } })
}

struct Play {
    stage: Stage<Card>,
    acts: Rc<RefCell<Vec<Act>>>,
    now: f64,
}

impl Play {
    fn open(desk: &Desk, state: Value) -> Play {
        let acts: Rc<RefCell<Vec<Act>>> = Rc::default();
        let heard = acts.clone();
        let mut card = Card::new(Rc::new(move |act| heard.borrow_mut().push(act)));
        card.clock = || NOW;
        let mut stage = desk.stage(card, Size { w: 356.0, h: 580.0 }, 1.0);
        stage.cx.motion.still = true;
        stage.focus(true, 0.0);
        stage.view.set(from_value(state).unwrap(), &mut stage.cx);
        stage.view.frame().open(None, &mut stage.cx);
        stage.view.opened(&mut stage.cx);
        let mut play = Play { stage, acts, now: 0.0 };
        play.run(400.0);
        play
    }
    fn run(&mut self, ms: f64) {
        let end = self.now + ms;
        while self.now < end {
            self.stage.frame(self.now);
            self.now += 20.0;
        }
    }
    fn answer(&mut self, whole: Value) {
        let turn = self.acts.borrow().iter().rev().find_map(|act| if let Act::Talk { turn, .. } = act { Some(*turn) } else { None }).expect("pytanie o rozmowę");
        self.stage.view.talk(turn, from_value(whole).unwrap(), &mut self.stage.cx);
        self.run(300.0);
    }
    fn agent(&mut self, id: &str) {
        self.stage.press(("openbot-agent", id), self.now);
        self.run(100.0);
    }
    fn programs(&mut self, more: Value) {
        let mut one = json!({ "id": "openbot", "there": false, "can": false, "busy": true, "stage": "waiting" });
        one.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        self.stage.view.programs(from_value(json!([one])).unwrap(), &mut self.stage.cx);
        self.run(600.0);
    }
}

fn main() {
    let desk = Desk::open();
    for style in ["dockyard", "macos", "island"] {
        desk.style(style);
        let save = |name: &str, play: &Play| desk.save(&format!("{style}-{name}"), &play.stage);
        let lists = [
            ("list", bot(json!({ "agents": crew(false) }))), ("busy", bot(json!({ "version": "0.96.6", "agents": crew(true) }))), ("scripts-off", bot(json!({ "scripts": false }))), ("starting", bot(json!({ "trouble": "closed" }))),
            ("no-node", bot(json!({ "trouble": "noNode" }))), ("closed", bot(json!({ "running": false }))), ("server", server()), ("unknown", Value::Null),
        ];
        for (name, state) in lists {
            save(name, &Play::open(&desk, state));
        }
        let mut play = Play::open(&desk, bot(json!({ "installed": false, "version": null, "running": false })));
        play.programs(json!({ "busy": false, "stage": null, "can": true }));
        save("missing", &play);
        play.programs(json!({ "stage": "downloading", "share": 0.6, "done": 71, "all": 118 }));
        save("install-downloading", &play);
        play.programs(json!({ "stage": "installing" }));
        save("install-installing", &play);
        play.programs(json!({ "busy": false, "stage": null, "trouble": "Instalacja została przerwana." }));
        save("install-failed", &play);
        play.programs(json!({ "busy": false, "stage": null, "there": true, "ended": { "what": "installed", "version": "0.96.6" }, "left": 60000 }));
        play.stage.view.set(from_value(bot(json!({ "running": false, "version": "0.96.6" }))).unwrap(), &mut play.stage.cx);
        play.run(300.0);
        save("install-done", &play);

        let many: Vec<Value> = (0..12).map(|i| agent(&format!("Agent o bardzo długiej nazwie, która się nie zmieści, numer {i}"), None, &[("Zadanie o równie długiej nazwie, które też się nie mieści", Some(at(28, i, 0)))])).collect();
        save("many", &Play::open(&desk, bot(json!({ "agents": many }))));

        /* ---- rozmowa ---- */
        let mut play = Play::open(&desk, server());
        play.agent("id-Ada");
        play.answer(json!({ "said": [] }));
        save("talk-empty", &play);
        play.answer(json!({ "said": [{ "request": "q1", "text": "Przygotuj raport\nz tygodnia", "at": NOW, "state": "done", "ended": NOW, "answer": "## Raport\n\n**Trzy** sprawy:\n- jedna\n- druga <img src=x onerror=alert(1)>\n\n```\nkod\n```" }] }));
        save("talk-answer", &play);
        let states = json!({ "said": [
            { "request": "a", "text": "Raport", "at": NOW, "state": "failed" }, { "request": "b", "text": "Jeszcze", "at": NOW, "state": "unsent", "why": "rate_limited" },
            { "request": "c", "text": "Ważne", "at": NOW, "state": "needsPerson" }, { "request": "d", "text": "Na koniec", "at": NOW, "state": "going" },
        ] });
        play.answer(states);
        save("talk-states", &play);
        for c in "Pierwszy wiersz\nDrugi, dużo dłuższy, który na pewno się złamie\n\nI ostatni".chars() {
            play.stage.key(Key::Typed(c.to_string()), play.now);
        }
        play.run(100.0);
        save("talk-writing", &play);

        let mut play = Play::open(&desk, server());
        play.stage.view.unread(vec!["id-Celina".into()], &mut play.stage.cx);
        play.run(100.0);
        save("talk-list", &play);
        play.stage.view.about(Some("id-Ada".into()), &mut play.stage.cx);
        play.run(100.0);
        let said: Vec<Value> = (0..14).map(|i| json!({ "request": format!("o{i}"), "text": format!("Pytanie numer {i}, trochę dłuższe niż jeden wiersz okienka"), "at": NOW - 90000 + i, "state": "done", "ended": NOW, "answer": if i % 3 > 0 { json!("Odpowiedź.\n\n1. pierwsza\n2. druga z `kodem`") } else { Value::Null } })).collect();
        play.answer(json!({ "said": said }));
        save("talk-long", &play);

        let mut play = Play::open(&desk, server());
        play.stage.view.chats(from_value(lasts()).unwrap(), &mut play.stage.cx);
        play.run(100.0);
        save("chats-list", &play);
        play.agent("id-Bruno");
        let lines = [
            line("m1", "person", "Sprawdź faktury z listopada", 30 * HOUR), line("m2", "agent", "Sprawdzam. **Dwie** są po terminie.\n\n- 14/11\n- 22/11 <img src=x onerror=alert(1)>", 30 * HOUR - 60),
            line("m3", "other", "Potrzebuję tej listy do raportu", 2 * HOUR), line("m4", "system", "Agent zaczął od nowa", 2 * HOUR - 30), line("m5", "person", "Wyślij przypomnienia", 300),
        ];
        play.answer(json!({ "said": [], "allowed": true, "chat": { "lines": lines, "more": true, "loading": false, "trouble": null } }));
        save("chats", &play);
        // Zaznaczony kawałek od jednej wiadomości do drugiej.
        let place = |play: &Play, words: &str| play.stage.place_of(words).expect("wiadomość");
        let (from, to) = (place(&play, "Sprawdzam. Dwie są po terminie."), place(&play, "Potrzebuję tej listy do raportu"));
        play.stage.pointer(Pointer::Down(canvas::stage::Button::Left, pt(from.x + 70.0, from.y + 8.0)), play.now);
        play.stage.pointer(Pointer::Move(pt(to.x + 80.0, to.y + 8.0)), play.now);
        play.stage.pointer(Pointer::Up(canvas::stage::Button::Left, pt(to.x + 80.0, to.y + 8.0)), play.now);
        play.run(100.0);
        save("chats-chosen", &play);

        let mut play = Play::open(&desk, server());
        play.stage.view.chats(from_value(json!({ "allowed": false, "lasts": {} })).unwrap(), &mut play.stage.cx);
        play.run(100.0);
        save("chats-hint", &play);
        play.agent("id-Ada");
        play.answer(json!({ "said": [], "allowed": false }));
        save("chats-hint-talk", &play);

        // Najechanie na nagłówek: robot mruga i kiwa antenką.
        let mut play = Play::open(&desk, bot(json!({ "agents": crew(false) })));
        play.stage.cx.motion.still = false;
        let head = place(&play, "OpenBot");
        play.stage.pointer(Pointer::Move(pt(head.x + 10.0, head.y + 5.0)), play.now);
        for ms in [100.0, 240.0, 380.0] {
            play.run(if ms == 100.0 { 120.0 } else { 140.0 });
            save(&format!("wave-{ms}"), &play);
        }
        play.stage.key(Key::Down(0x09, Mods::default()), play.now);
        play.run(400.0);
        save("focus", &play);
    }

    // To samo po angielsku, bo zdania mają inną długość.
    words::set(words::Language::En);
    desk.style("dockyard");
    let save = |name: &str, play: &Play| desk.save(&format!("english-{name}"), &play.stage);
    save("busy", &Play::open(&desk, bot(json!({ "version": "0.96.6", "agents": crew(true) }))));
    save("scripts-off", &Play::open(&desk, bot(json!({ "scripts": false }))));
    let mut play = Play::open(&desk, server());
    play.stage.view.chats(from_value(json!({ "allowed": false, "lasts": {} })).unwrap(), &mut play.stage.cx);
    play.run(100.0);
    save("hint", &play);
    play.agent("id-Bruno");
    play.answer(json!({ "said": [{ "request": "a", "text": "Report", "at": NOW, "state": "unsent", "why": "away" }, { "request": "b", "text": "And this", "at": NOW, "state": "needsPerson" }], "allowed": false }));
    save("talk", &play);
}
