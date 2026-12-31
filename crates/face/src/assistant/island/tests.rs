//! Próby wyspy: kiedy stoi, co mówi i co robią kliknięcia.

use super::*;
use canvas::{geom::{pt, Size}, gfx::Gfx, stage::{Pointer, Stage}};
use serde_json::{from_value, json, Value};
use std::cell::RefCell;

struct Play {
    s: Stage<Island>,
    acts: Rc<RefCell<Vec<Act>>>,
    now: f64,
}

impl Play {
    fn new() -> Play {
        let acts: Rc<RefCell<Vec<Act>>> = Rc::default();
        let heard = acts.clone();
        let s = Stage::new(Island::new(Rc::new(move |act| heard.borrow_mut().push(act))), Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 356.0, h: 370.0 }, 1.0));
        let mut play = Play { s, acts, now: 0.0 };
        play.rest(10.0);
        play
    }
    fn rest(&mut self, ms: f64) -> &mut Self {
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
        self
    }
    fn hear(&mut self, event: Value) -> &mut Self {
        self.s.view.hear(from_value(event).unwrap(), &mut self.s.cx);
        self.rest(20.0)
    }
    fn user(&mut self) -> &mut Self {
        self.hear(json!({ "kind": "user", "text": "a" }))
    }
    fn step(&mut self, text: &str, by: Option<&str>) -> &mut Self {
        self.hear(json!({ "kind": "step", "text": text, "by": by }))
    }
    fn voice(&mut self, phase: &str) -> &mut Self {
        self.trouble(phase, None)
    }
    fn trouble(&mut self, phase: &str, problem: Option<&str>) -> &mut Self {
        self.hear(json!({ "kind": "voice", "phase": phase, "phrase": "hej", "problem": problem, "mic": true, "engine": "openai" }))
    }
    fn done(&mut self) -> &mut Self {
        self.hear(json!({ "kind": "done", "ms": 10 }))
    }
    fn acts(&self) -> Vec<Act> {
        self.acts.borrow_mut().drain(..).collect()
    }
    fn line(&self) -> &str {
        self.s.view.line.text()
    }
    fn press(&mut self, id: &str) -> &mut Self {
        assert!(self.s.press(id, self.now), "nie ma {id}");
        self.rest(20.0)
    }
    fn there(&self, id: &str) -> bool {
        self.s.roles().any(|(one, ..)| one == Some(id.into()))
    }
    fn says(&self, words: &str) -> bool {
        self.s.said().any(|said| said == words)
    }
    fn size(&self) -> Size {
        self.s.cx.place("island").map(|place| Size { w: place.w, h: place.h }).unwrap_or_default()
    }
}

#[test]
fn it_comes_with_the_work_and_goes_after_the_result() {
    let mut p = Play::new();
    assert_eq!((p.s.due(), p.s.cx.reach), (None, Some(Rect::default())), "schowana nie rysuje i nie łapie kliknięć");
    p.user();
    assert_eq!(p.acts(), [Act::Shown(true), Act::Aura(Some(Glow::Work))]);
    assert_eq!(p.line(), "Myślę");
    p.rest(1000.0);
    assert!(p.says("0:01"));
    p.step("Otwieram https://www.example.com/a", None);
    assert_eq!(p.line(), "Otwieram example.com");
    p.hear(json!({ "kind": "text", "delta": "**Gotowe**, wynik to `333`." }));
    assert_eq!(p.line(), "Piszę odpowiedź");
    p.done();
    assert_eq!((p.line(), p.acts()), ("Gotowe, wynik to 333.", vec![Act::Aura(None)]));
    p.rest(5900.0);
    assert!(p.acts().is_empty());
    p.rest(500.0);
    assert_eq!((p.acts(), p.s.due()), (vec![Act::Shown(false)], None));
}

#[test]
fn a_result_under_the_pointer_stays() {
    let mut p = Play::new();
    p.user().done();
    assert_eq!(p.line(), "Gotowe");
    p.s.pointer(Pointer::Move(pt(178.0, 25.0)), p.now);
    p.acts();
    p.rest(9000.0);
    assert!(p.acts().is_empty());
    p.s.pointer(Pointer::Leave, p.now);
    p.rest(2000.0);
    assert_eq!(p.acts(), [Act::Shown(false)]);
}

#[test]
fn it_opens_into_steps_and_an_answer() {
    let mut p = Play::new();
    p.user();
    for step in ["Klikam „A”", "Klikam „B”", "Klikam „C”", "Klikam „D”"] {
        p.step(step, None);
    }
    p.rest(400.0);
    assert!(p.size().h == 38.0 && !p.says("Klikam „B”"));
    p.acts();
    p.press("island-head").rest(400.0);
    assert!(p.size().w == 340.0 && p.says("Klikam „B”") && !p.says("Klikam „A”") && p.there("island-stop") && !p.there("island-dismiss"), "{:?}", p.size());
    assert_eq!(p.press("island-stop").press("island-open").acts(), [Act::Stop, Act::Open]);
    p.hear(json!({ "kind": "stopped" })).done();
    assert!(p.line() == "Zatrzymano" && !p.says("Klikam „B”") && p.there("island-dismiss"));
    p.acts();
    p.press("island-dismiss").rest(300.0);
    assert_eq!(p.acts(), [Act::Shown(false)]);
    // Następna praca zaczyna od zwiniętej.
    p.user().rest(400.0);
    assert!(p.size().h == 38.0 && p.size().w < 340.0);
}

#[test]
fn the_open_conversation_hides_it() {
    let mut p = Play::new();
    p.hear(json!({ "kind": "window", "shown": true })).user();
    assert!(p.acts().is_empty(), "widać to w rozmowie");
    p.hear(json!({ "kind": "window", "shown": false }));
    assert_eq!(p.acts(), [Act::Shown(true), Act::Aura(Some(Glow::Work))]);
    p.done();
    p.acts();
    p.hear(json!({ "kind": "window", "shown": true })).rest(300.0).hear(json!({ "kind": "window", "shown": false }));
    assert_eq!(p.acts(), [Act::Shown(false)], "wynik widać było w rozmowie");
}

#[test]
fn another_application_goes_after_a_silence() {
    let mut p = Play::new();
    p.hear(json!({ "kind": "outside", "on": true, "name": "Codex" })).step("Klikam", Some("Codex"));
    assert!(p.says("Codex") && p.line() == "Klikam");
    p.rest(20_000.0);
    assert!(p.s.view.shown);
    p.step("Czytam", Some("Cursor"));
    assert_eq!(p.line(), "Cursor: Czytam");
    p.hear(json!({ "kind": "outside", "on": false, "name": "Codex" })).rest(11_900.0);
    assert!(p.s.view.shown);
    p.rest(300.0);
    assert!(!p.s.view.shown);
    p.step("Klikam", Some("Codex")).hear(json!({ "kind": "stopped" }));
    assert_eq!(p.line(), "Zatrzymano");
}

#[test]
fn a_talk_listens_thinks_and_speaks_whole_sentences() {
    let mut p = Play::new();
    p.voice("connecting");
    assert_eq!((p.line(), p.acts()), ("Łączę…", vec![Act::Shown(true), Act::Aura(Some(Glow::Idle))]));
    p.voice("listening").rest(400.0);
    assert_eq!((p.line(), p.acts(), p.size().h), ("Słucham…", vec![Act::Aura(Some(Glow::Listen))], 78.0));
    p.hear(json!({ "kind": "caption", "who": "user", "text": "otwórz" })).hear(json!({ "kind": "caption", "who": "assistant", "text": "nie" }));
    assert_eq!(p.line(), "otwórz");
    // Rozmowa zajmuje wyspę: cudze kroki jej nie zabierają.
    p.step("Klikam", Some("Codex"));
    assert_eq!(p.line(), "otwórz");
    p.voice("thinking");
    assert_eq!(p.line(), "Myślę");
    p.hear(json!({ "kind": "text", "delta": "Otwieram notatnik. Zaraz", "fresh": true })).voice("speaking");
    assert_eq!(p.line(), "Otwieram notatnik.");
    p.hear(json!({ "kind": "text", "delta": " wpiszę. Kon" }));
    assert_eq!(p.line(), "Otwieram notatnik. Zaraz wpiszę.");
    // Spóźniony zapis pytania nie zaczyna od nowa.
    p.hear(json!({ "kind": "user", "text": "otwórz", "late": true })).step("Piszę", None);
    assert_eq!(p.line(), "Otwieram notatnik. Zaraz wpiszę.");
    p.hear(json!({ "kind": "text", "delta": "Koniec." })).done().voice("listening");
    assert_eq!(p.line(), "Słucham…");
    p.acts();
    p.voice("off").rest(300.0);
    assert_eq!(p.acts(), [Act::Aura(None), Act::Shown(false)], "samo słuchanie znika od razu");
}

#[test]
fn a_sentence_nobody_answered_goes_back_to_listening() {
    let mut p = Play::new();
    p.voice("listening").user();
    assert_eq!(p.line(), "Myślę");
    p.done();
    assert_eq!(p.line(), "Słucham…");
}

#[test]
fn what_went_wrong_can_be_read() {
    let mut p = Play::new();
    p.voice("connecting").trouble("off", Some("Brak internetu."));
    assert_eq!(p.line(), "Brak internetu.");
    assert!(p.s.view.end == End::Bad && p.s.view.shown);
    p.rest(6300.0);
    assert!(!p.s.view.shown);
    p.trouble("off", Some("Znowu."));
    assert!(!p.s.view.shown, "bez rozmowy nie ma komu tego mówić");
    p.user().hear(json!({ "kind": "error", "message": "Nie udało się.", "login": false }));
    assert_eq!(p.line(), "Nie udało się.");
}

#[test]
fn closing_it_ends_the_talk() {
    let mut p = Play::new();
    p.voice("listening").press("island-head");
    p.acts();
    p.press("island-dismiss");
    assert_eq!(p.acts(), [Act::Stop, Act::Hush, Act::Aura(None)]);
}

#[test]
fn it_joins_what_already_goes_on() {
    let state = |shown: bool, phase: &str| from_value(json!({ "messages": [], "busy": true, "shown": shown, "ask": null, "ready": true, "problem": null, "voice": { "phase": phase, "phrase": "hej", "problem": null, "mic": true, "engine": "local" } })).unwrap();
    let mut p = Play::new();
    p.s.view.load(state(false, "waiting"), &mut p.s.cx);
    assert_eq!(p.acts(), [Act::Shown(true), Act::Aura(Some(Glow::Work))]);
    let mut p = Play::new();
    p.s.view.load(state(true, "off"), &mut p.s.cx);
    p.rest(20.0);
    assert!(p.acts().is_empty() && !p.s.view.shown, "widać to w rozmowie");
}

#[test]
fn answers_lose_their_marks() {
    assert_eq!(plain("## Raport\n\n- **a**  `b`\n#bez"), "Raport - a b #bez");
    assert_eq!((sentences("Tak. Nie wiem"), sentences("3.5 i"), sentences("Co?! Dobrze…")), (Some("Tak."), None, Some("Co?! Dobrze…")));
}
