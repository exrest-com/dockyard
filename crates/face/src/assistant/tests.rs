//! Próby okna rozmowy: kliknięcia, klawisze i kolejność tego, co widać.

use super::*;
use canvas::{
    gfx::Gfx,
    stage::{Button, Mods, Pointer, Stage},
};
use serde_json::{from_value, json, Value};
use std::{cell::RefCell, rc::Rc};

const NONE: Mods = Mods { ctrl: false, shift: false, alt: false };

struct Play {
    s: Stage<Assistant>,
    acts: Rc<RefCell<Vec<Act>>>,
    now: f64,
}

impl Play {
    fn with(state: Value) -> Play {
        let acts: Rc<RefCell<Vec<Act>>> = Rc::default();
        let heard = acts.clone();
        let mut s = Stage::new(Assistant::new(Rc::new(move |act| heard.borrow_mut().push(act))), Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 416.0, h: 740.0 }, 1.0));
        s.cx.motion.still = true;
        s.focus(true, 0.0);
        let mut whole = json!({ "messages": [], "busy": false, "shown": true, "ask": null, "options": { "model": "", "ask_first": true }, "ready": true, "problem": null, "voice": null });
        whole.as_object_mut().unwrap().extend(state.as_object().unwrap().clone());
        s.view.load(from_value(whole).unwrap(), &mut s.cx);
        let mut play = Play { s, acts, now: 0.0 };
        play.open();
        play
    }
    fn new() -> Play {
        Play::with(json!({}))
    }
    fn open(&mut self) {
        self.s.view.frame().open(None, &mut self.s.cx);
        self.s.view.opened(&mut self.s.cx);
        self.rest(300.0);
    }
    /// Rysuje tylko wtedy, gdy okno o to prosi, tak jak program.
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
    fn user(&mut self, text: &str) -> &mut Self {
        self.hear(json!({ "kind": "user", "text": text }))
    }
    fn step(&mut self, text: &str, by: Option<&str>) -> &mut Self {
        self.hear(json!({ "kind": "step", "text": text, "by": by }))
    }
    fn voice(&mut self, phase: &str) -> &mut Self {
        self.hear(json!({ "kind": "voice", "phase": phase, "phrase": "hej pizza", "problem": null, "mic": true, "engine": "local" }))
    }
    fn acts(&self) -> Vec<Act> {
        self.acts.borrow_mut().drain(..).collect()
    }
    fn says(&self, words: &str) -> bool {
        self.s.said().any(|said| said.contains(words))
    }
    fn there(&self, id: &str) -> bool {
        self.s.roles().any(|(one, ..)| one == Some(id.into()))
    }
    fn press(&mut self, id: &str) -> &mut Self {
        assert!(self.s.press(id, self.now), "nie ma {id}");
        self.rest(20.0)
    }
    fn key(&mut self, code: u16) -> &mut Self {
        self.s.key(Key::Down(code, NONE), self.now);
        self.rest(20.0)
    }
    fn typed(&mut self, words: &str) -> &mut Self {
        for c in words.chars() {
            self.s.key(Key::Typed(c.to_string()), self.now);
        }
        self.rest(20.0)
    }
    fn field(&self) -> &str {
        self.s.view.field.text()
    }
    /// Co jest w rozmowie, po kolei.
    fn log(&self) -> Vec<String> {
        self.s.view.items.iter().map(|item| match &item.what {
            What::Said(who, words) => format!("{who:?}: {words}"),
            What::Run(_) => "praca".into(),
        }).collect()
    }
    fn speech(&mut self, installed: bool, live: Value, engine: &str) -> &mut Self {
        self.s.view.speech(Some(from_value(json!({ "options": { "phrase": "hej", "engine": engine }, "installed": installed, "live": live, "voices": [], "loading": null, "problem": null })).unwrap()), &mut self.s.cx);
        self.rest(20.0)
    }
}

#[test]
fn buttons_open_the_settings_and_so_does_a_missing_microphone() {
    let mut p = Play::new();
    assert_eq!(p.press("assistant-tune").acts(), [Act::Settings { voice: false }]);
    assert_eq!(p.press("assistant-mic").acts(), [Act::Speech]);
    assert_eq!(p.speech(false, json!(null), "local").acts(), [Act::Settings { voice: true }]);
    p.s.view.trouble("Nie udało się otworzyć Centrum.".into(), &mut p.s.cx);
    p.rest(20.0);
    assert!(p.says("Nie udało się otworzyć Centrum.") && !p.says("Co mam zrobić?"));
    assert_eq!(p.press("assistant-switch").acts(), [Act::Settings { voice: false }]);
    assert_eq!(p.press("assistant-retry").acts(), [Act::Reset]);
    assert!(p.says("Co mam zrobić?") && p.s.cx.focused(FIELD));
    assert_eq!((p.press("assistant-fresh").acts(), p.press("assistant-close").acts()), (vec![Act::Reset], vec![Act::Close]));
}

#[test]
fn an_order_runs_and_ends_with_a_folded_summary() {
    let mut p = Play::new();
    assert!(p.says("Co mam zrobić?") && p.s.cx.focused(FIELD));
    p.typed("  Otwórz Kalkulator ").key(key::ENTER);
    assert_eq!((p.acts(), p.field()), (vec![Act::Send("Otwórz Kalkulator".into())], ""));
    assert!(p.there("assistant-stop") && !p.there("assistant-send"), "w trakcie pracy zostaje Stop");
    p.user("Otwórz Kalkulator");
    assert!(p.says("Myślę") && !p.says("Co mam zrobić?"));
    p.step("Otwieram https://www.example.com/a?b=1", None).step("Klikam „OK”", None);
    assert!(p.says("Pracuję") && p.says("Otwieram example.com") && p.says("Klikam „OK”"));
    p.hear(json!({ "kind": "think" }));
    assert!(p.says("Myślę"));
    p.hear(json!({ "kind": "text", "delta": "Wynik to " })).hear(json!({ "kind": "text", "delta": "**333,5**." }));
    assert!(p.says("Piszę odpowiedź") && p.says("Wynik to 333,5."));
    p.typed("a");
    assert!(p.there("assistant-stop") && p.there("assistant-send"), "uwagę można dopisać");
    p.hear(json!({ "kind": "done", "ms": 4200 }));
    assert!(p.says("Gotowe w 4,2 s") && p.says("Klikam „OK”") && !p.says("Piszę odpowiedź") && !p.there("assistant-stop"));
    p.rest(1300.0);
    assert!(!p.says("Klikam „OK”"), "kroki się zwinęły");
    let head = p.s.roles().find(|(.., name, _, _)| *name == "Gotowe w 4,2 s").and_then(|(id, ..)| id).unwrap();
    p.s.press(head, p.now);
    p.rest(400.0);
    assert!(p.says("Klikam „OK”"));
    assert_eq!(p.log(), ["User: Otwórz Kalkulator", "praca", "Assistant: Wynik to **333,5**."]);
}

#[test]
fn steps_that_somebody_reads_do_not_fold() {
    let mut p = Play::new();
    p.user("a").step("Klikam „OK”", None).hear(json!({ "kind": "done", "ms": 100 }));
    let at = p.s.place_of("Klikam „OK”").unwrap().center();
    p.s.pointer(Pointer::Move(at), p.now);
    p.rest(2000.0);
    assert!(p.says("Klikam „OK”"));
}

#[test]
fn words_land_where_they_belong() {
    let mut p = Play::new();
    // Bez kroków po „Myślę” nie zostaje ślad.
    p.user("a").hear(json!({ "kind": "text", "delta": " \n" })).hear(json!({ "kind": "text", "delta": "b" }));
    assert!(!p.says("Myślę"));
    p.hear(json!({ "kind": "user", "text": "zapis mowy", "late": true })).hear(json!({ "kind": "text", "delta": "c" })).hear(json!({ "kind": "text", "delta": "d", "fresh": true })).hear(json!({ "kind": "done", "ms": 10 }));
    assert_eq!(p.log(), ["User: a", "User: zapis mowy", "Assistant: bc", "Assistant: d"]);
    // Odpowiedź podana z góry zastępuje tę, która już padła.
    p.user("e").hear(json!({ "kind": "text", "delta": "f" })).step("Klikam", None).hear(json!({ "kind": "say", "text": "g" })).hear(json!({ "kind": "done", "ms": 10 }));
    assert_eq!(p.log()[4..], ["User: e", "praca", "Assistant: g"]);
    p.hear(json!({ "kind": "reset" }));
    assert!(p.log().is_empty() && p.says("Co mam zrobić?") && p.says("Uruchamiam…"));
    p.hear(json!({ "kind": "ready" }));
    assert!(!p.says("Uruchamiam…"));
}

#[test]
fn stopping_and_errors_say_what_happened() {
    let mut p = Play::new();
    p.user("a").step("Klikam", None).press("assistant-stop");
    assert_eq!(p.acts(), [Act::Stop]);
    p.hear(json!({ "kind": "stopped" })).hear(json!({ "kind": "done", "ms": 12_400 }));
    assert!(p.says("Zatrzymano po 12 s"));
    p.user("b").step("Klikam", None).hear(json!({ "kind": "error", "message": "Brak sieci.", "login": false }));
    assert!(p.says("Przerwane") && p.says("Brak sieci.") && !p.there("assistant-retry"));
    p.user("c").hear(json!({ "kind": "error", "message": "Zaloguj się.", "login": true }));
    assert!(p.says("Zaloguj się.") && p.there("assistant-retry") && p.there("assistant-switch"));
    p.user("d");
    assert!(!p.there("assistant-retry"), "nowe polecenie zdejmuje kłopot");
    // Nie wysłało się: polecenie wraca do pustego pola, ale nie zamazuje nowego.
    p.s.view.unsent("d", &mut p.s.cx);
    p.s.view.unsent("e", &mut p.s.cx);
    assert_eq!(p.field(), "d");
}

#[test]
fn consent_needs_a_person_and_a_moment() {
    let mut p = Play::new();
    p.user("a").hear(json!({ "kind": "ask", "id": 7, "question": "Usunąć plik?" }));
    assert!(p.says("Usunąć plik?") && p.s.cx.focused(NO), "Enter bez czytania odmawia");
    p.press(YES);
    assert_eq!(p.acts(), [], "kliknięcie wycelowane w coś innego");
    // Głos ani to, co mówi program, nie odpowiada za człowieka.
    p.voice("listening").hear(json!({ "kind": "caption", "who": "user", "text": "tak, zrób to" })).hear(json!({ "kind": "heard", "text": "tak", "done": true })).hear(json!({ "kind": "user", "text": "tak", "late": true }));
    assert!(p.acts().is_empty() && p.there(YES));
    p.rest(400.0).press(YES);
    assert_eq!(p.acts(), [Act::Answer { id: 7, yes: true }]);
    assert!(!p.there(YES) && p.s.cx.focused(FIELD));

    p.hear(json!({ "kind": "ask", "id": 8, "question": "Na pewno?" })).key(key::ENTER);
    assert_eq!(p.acts(), [Act::Answer { id: 8, yes: false }]);
    // Odpowiedź z innego miejsca zamyka tylko swoje pytanie.
    p.hear(json!({ "kind": "ask", "id": 9, "question": "A to?" })).hear(json!({ "kind": "answered", "id": 8 }));
    assert!(p.there(YES));
    p.hear(json!({ "kind": "answered", "id": 9 }));
    assert!(!p.there(YES) && p.acts().is_empty());
}

#[test]
fn a_question_from_a_hidden_window_waits_again() {
    let mut p = Play::with(json!({ "busy": true, "ask": { "id": 3, "question": "Zainstalować?" } }));
    p.rest(5000.0);
    p.s.view.frame().close(&mut p.s.cx);
    p.s.view.closed(&mut p.s.cx);
    p.rest(300.0).open();
    assert!(p.s.cx.focused(NO));
    p.press(YES);
    assert!(p.acts().is_empty(), "człowiek dopiero ją zobaczył");
    p.rest(200.0).press(YES);
    assert_eq!(p.acts(), [Act::Answer { id: 3, yes: true }]);
}

#[test]
fn a_long_question_scrolls_and_its_buttons_stay() {
    let mut p = Play::new();
    p.user("a").hear(json!({ "kind": "ask", "id": 1, "question": "Bardzo długie pytanie o wszystko. ".repeat(40) }));
    let place = p.s.cx.place(YES).unwrap();
    assert!(place.bottom() < 680.0 && p.s.cx.place("assistant-ask").unwrap().h < 300.0);
    let at = p.s.cx.place("assistant-ask").unwrap();
    let at = pt(at.x + 40.0, at.y + 60.0);
    p.s.pointer(Pointer::Move(at), p.now);
    p.s.pointer(Pointer::Wheel(-2.0, at), p.now);
    p.rest(400.0);
    assert!(p.s.view.read.at() > 0.0);
}

#[test]
fn another_application_is_seen_until_it_goes_silent() {
    let mut p = Play::new();
    p.hear(json!({ "kind": "outside", "on": true, "name": "Codex" })).step("Przewijam", Some("Codex"));
    assert!(p.says("Steruje Codex") && p.says("Przewijam") && p.there("assistant-stop"));
    p.rest(20_000.0);
    assert!(p.says("Steruje Codex"), "polecenie trwa");
    p.hear(json!({ "kind": "outside", "on": false, "name": "Codex" }));
    assert!(p.says("Czekam na kolejny krok"));
    p.rest(11_000.0);
    assert!(p.says("Steruje Codex"));
    p.rest(1100.0);
    assert!(p.says("1 krok") && !p.there("assistant-stop"));
    // Zadanie własne i obce naraz: krok mówi, czyj jest.
    p.user("a").step("Klikam", Some("Codex"));
    assert!(p.says("Codex: Klikam"));
}

#[test]
fn silence_counts_also_in_a_hidden_window() {
    let mut p = Play::new();
    p.step("Klikam", Some("Codex"));
    p.now += 60_000.0; // przez ten czas nikt nie rysował
    p.s.cx.motion.now = p.now;
    p.step("Piszę", Some("Codex"));
    assert_eq!(p.log(), ["praca", "praca"]);
}

#[test]
fn escape_stops_then_closes_but_keeps_what_was_started() {
    let mut p = Play::new();
    p.voice("listening").key(key::ESCAPE).voice("dictating").key(key::ESCAPE).voice("waiting").key(key::ESCAPE);
    assert_eq!(p.acts(), [Act::Stop, Act::Dictate { on: false, keep: true }, Act::Close]);
    p.typed("abc").key(key::ESCAPE);
    assert!(p.acts().is_empty() && p.field() == "abc");
}

#[test]
fn the_ball_talks_interrupts_and_ends() {
    let mut p = Play::new();
    assert!(p.says("Kliknij i mów"));
    p.voice("waiting");
    assert!(p.says("Powiedz „Hej pizza” albo kliknij"));
    p.press("assistant-ball").speech(false, json!({ "ready": true }), "openai");
    assert_eq!(p.acts(), [Act::Speech, Act::Talk(true)]);
    p.voice("connecting").press("assistant-ball").speech(false, json!(null), "openai");
    assert_eq!(p.acts(), [Act::Speech, Act::Talk(false)]);
    p.voice("speaking").press("assistant-ball").speech(true, json!(null), "local");
    assert_eq!(p.acts(), [Act::Speech, Act::Talk(true)], "przerywa i mówi");
    p.voice("listening").hear(json!({ "kind": "caption", "who": "user", "text": "otwórz notatnik" }));
    assert!(p.says("otwórz notatnik") && !p.says("Słucham…"));
    p.hear(json!({ "kind": "caption", "who": "assistant", "text": "nie to" }));
    assert!(p.says("otwórz notatnik"));
    p.voice("thinking");
    assert!(p.says("Myślę") && !p.says("otwórz notatnik"));
    p.voice("off");
    p.s.view.unheard("Mikrofon jest zajęty.".into(), &mut p.s.cx);
    p.rest(20.0);
    assert!(p.says("Mikrofon jest zajęty."));
}

#[test]
fn a_long_caption_shows_its_end() {
    let long = "jeden dwa trzy cztery pięć sześć siedem osiem dziewięć dziesięć jedenaście dwanaście trzynaście";
    let tail = tail_of(long);
    assert!(tail.starts_with('…') && long.ends_with(tail.trim_start_matches('…')) && tail.chars().count() <= 71 && !tail.contains("dwa trzy"));
    assert_eq!(tail_of("krótko"), "krótko");
}

#[test]
fn dictation_writes_after_what_is_there() {
    let mut p = Play::new();
    p.typed("Zapisz").press("assistant-mic").speech(true, json!(null), "local");
    assert_eq!(p.acts(), [Act::Speech, Act::Dictate { on: true, keep: true }]);
    let heard = |p: &mut Play, words: &str, done: bool| {
        p.hear(json!({ "kind": "heard", "text": words, "done": done }));
        p.field().to_owned()
    };
    p.voice("dictating");
    assert!(p.says("Zapisuję…"));
    assert_eq!(heard(&mut p, "spotkanie", false), "Zapisz spotkanie");
    assert_eq!(heard(&mut p, "spotkania z  Anią", false), "Zapisz spotkania z Anią", "następne rozpoznanie poprawia poprzednie");
    // Kto dopisuje za wypowiedzią, temu nowe słowa wchodzą przed jego tekst.
    p.typed(" jutro");
    assert_eq!(heard(&mut p, "spotkania z Anią i Olą", false), "Zapisz spotkania z Anią i Olą jutro");
    // Kto poprawi słowa z wypowiedzi, temu już nie wrócą.
    p.key(key::HOME);
    for _ in 0.."Zapisz spotkania".chars().count() {
        p.key(key::RIGHT);
    }
    p.key(key::BACK).typed("e");
    assert_eq!(p.field(), "Zapisz spotkanie z Anią i Olą jutro");
    assert_eq!(heard(&mut p, "spotkania z Anią i Olą o ósmej", true), "Zapisz spotkanie z Anią i Olą o ósmej jutro");
    // Wysłane polecenie nie dostaje spóźnionych słów, a dyktowanie się kończy.
    p.key(key::ENTER);
    assert_eq!(p.acts(), [Act::Dictate { on: false, keep: false }, Act::Send("Zapisz spotkanie z Anią i Olą o ósmej jutro".into())]);
    assert_eq!(heard(&mut p, "spóźnione", true), "");
}

#[test]
fn a_hidden_window_does_not_record() {
    let mut p = Play::new();
    p.voice("dictating").hear(json!({ "kind": "window", "shown": false }));
    assert_eq!(p.acts(), [Act::Dictate { on: false, keep: true }]);
    p.voice("waiting").hear(json!({ "kind": "window", "shown": false }));
    assert!(p.acts().is_empty());
    // Końcówka przychodzi już po zamknięciu i zostaje w poleceniu, które czeka na człowieka.
    p.s.view.recall("Otwórz notatnik i zapisz", &mut p.s.cx);
    p.hear(json!({ "kind": "heard", "text": "plik", "done": true }));
    assert_eq!(p.s.view.draft(), "Otwórz notatnik i zapisz plik");
}

#[test]
fn history_comes_back_folded_and_a_joined_work_is_read_again() {
    let mut p = Play::with(json!({ "messages": [
        { "who": "user", "text": "a" }, { "who": "step", "text": "Klikam" }, { "who": "step", "text": "Piszę" }, { "who": "assistant", "text": "b" }, { "who": "user", "text": "c" }, { "who": "step", "text": "Czytam" }] , "busy": true }));
    assert!(p.says("2 kroki") && !p.says("Klikam") && p.says("Czytam") && p.says("Pracuję") && p.there("assistant-stop"));
    p.hear(json!({ "kind": "done", "ms": 10 }));
    assert_eq!(p.acts(), [Act::State]);
}

#[test]
fn an_example_is_sent_by_a_click() {
    let mut p = Play::new();
    let at = p.s.place_of("Znajdź najnowszy PDF w Pobranych i go otwórz").unwrap().center();
    p.s.pointer(Pointer::Move(at), p.now);
    p.s.pointer(Pointer::Down(Button::Left, at), p.now);
    p.s.pointer(Pointer::Up(Button::Left, at), p.now);
    assert_eq!(p.rest(20.0).acts(), [Act::Send("Znajdź najnowszy PDF w Pobranych i go otwórz".into())]);
}

#[test]
fn at_rest_nothing_is_drawn() {
    let mut p = Play::new();
    p.s.cx.motion.still = false;
    p.user("a").step("Klikam", None).hear(json!({ "kind": "text", "delta": "b" }));
    p.rest(3000.0);
    assert!(p.s.due().is_some_and(|due| due < p.now + 50.0), "praca się rusza");
    p.hear(json!({ "kind": "done", "ms": 10 }));
    p.s.focus(false, p.now); // bez migającego kursora
    p.rest(4000.0);
    assert_eq!(p.s.due(), None);
}

#[test]
fn a_long_conversation_builds_only_what_is_near_and_is_copied_whole() {
    let mut p = Play::new();
    for at in 0..60 {
        p.user(&format!("Pytanie numer {at}")).hear(json!({ "kind": "text", "delta": "Odpowiedź" })).hear(json!({ "kind": "done", "ms": 10 }));
    }
    p.rest(1000.0);
    let built = |p: &Play| p.s.roles().filter(|(.., name, _, _)| name.starts_with("Pytanie numer")).count();
    let place = p.s.place_of("Pytanie numer 59").unwrap();
    assert!(place.bottom() < 640.0 && built(&p) < 30, "{place:?} {}", built(&p));
    let at = pt(200.0, 300.0);
    p.s.pointer(Pointer::Move(at), p.now);
    p.s.pointer(Pointer::Wheel(200.0, at), p.now);
    p.rest(1000.0);
    assert!(p.says("Pytanie numer 0") && (p.s.view.reel.at(), built(&p) < 30) == (0.0, true));
    // Zaznaczyć i skopiować da się wszystko.
    p.s.cx.blur();
    p.rest(20.0);
    p.s.key(Key::Down(0x41, Mods { ctrl: true, ..NONE }), p.now);
    p.rest(40.0);
    let words = p.s.view.choice.text().unwrap();
    assert!(words.starts_with("Pytanie numer 0\nOdpowiedź") && words.ends_with("Pytanie numer 59\nOdpowiedź"));
}

#[test]
fn a_huge_text_does_not_fit_in_the_field_and_it_says_so() {
    let mut play = Play::new();
    play.s.key(Key::Typed("a".repeat(19_000)), play.now);
    play.rest(20.0);
    assert!(!play.says("20 000 znaków"));
    play.s.key(Key::Typed("a".repeat(11_000)), play.now);
    play.rest(20.0);
    assert!(play.field().len() == 20_000 && play.says("20 000 znaków"));
}
