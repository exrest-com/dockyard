//! Rozmowa z asystentem: okno `assistant`. Stan trzyma program (src/agent.rs, src/voice.rs); to okno można
//! w każdej chwili zamknąć i otworzyć. Obok leżą pozostałe okna asystenta: `island`, `aura` i `touch`.

pub mod aura;
pub mod bits;
pub mod event;
pub mod island;
pub mod run;
pub mod sphere;
pub mod touch;

use crate::{
    format::{self, fit},
    keys as key,
    popup::{Frame, Popup, ROOM},
    reel::{Reel, Roll},
    select::Select,
    sign::Orb,
    theme, Tell,
};
use aura::{Aurora, From};
use bits::{arrive, Rolling, Tone};
use canvas::{
    curve::{over, Curve, EASE, OUT, PLAIN},
    field::{Field, Input, Style, Told},
    geom::{pt, rect, Edges, Mat, Size},
    gfx::{pen, Cmd, Paint, Shape},
    layout::measure,
    node::{blank, column, draw, icon, row, stack, text, Drag, Id, Node, Pack, Place, Ring, Role, Side},
    stage::{Cx, Key, View},
    text::{Align, Face, Type},
};
use event::{Ask, Event, Phase, Speech, State, Voice, Who};
use run::{Line, Run};
use sphere::Sphere;
use words::{pick, say};

/// O co okno prosi program.
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// Polecenie (`agent_send`). Gdy się nie uda, program oddaje je przez `unsent`.
    Send(String),
    /// `agent_stop`.
    Stop,
    /// Nowa rozmowa (`agent_reset`).
    Reset,
    /// Odpowiedź człowieka na pytanie o zgodę (`agent_answer`).
    Answer { id: u64, yes: bool },
    /// Stan rozmowy (`agent_state`), odpowiedź wraca przez `load`.
    State,
    /// Czy jest czym słuchać (`voice_state`), odpowiedź wraca przez `speech`.
    Speech,
    /// `voice_talk`; błąd wraca przez `unheard`.
    Talk(bool),
    /// `voice_dictate`; błąd wraca przez `unheard`.
    Dictate { on: bool, keep: bool },
    /// Centrum Dockyard na dziale asystenta (`assistant_settings`), a z `voice` na jego głosie; błąd wraca przez `trouble`.
    Settings { voice: bool },
    /// `close_popup`.
    Close,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Type(Input),
    Send,
    Example(usize),
    Ball,
    Mic,
    Stop,
    Fresh,
    Settings,
    Retry,
    Close,
    Answer(bool),
    Fold(usize),
    Roll(Roll),
    /// Przewijanie pytania i kłopotu, gdy są długie.
    Read(Roll),
    Why(Roll),
    Choose(Drag),
}

const FRESH: &str = r#"<svg viewBox="0 0 20 20"><path d="M10.5 4H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h8a2 2 0 0 0 2-2V9.5M8.5 11.5l.5-2.3 6-6 1.8 1.8-6 6Z"/></svg>"#;
const TUNE: &str = r#"<svg viewBox="0 0 20 20"><path d="M3.5 6h7m4 0h2M3.5 14h2m4 0h7"/><circle cx="12.5" cy="6" r="2"/><circle cx="7.5" cy="14" r="2"/></svg>"#;
const CLOSE: &str = r#"<svg viewBox="0 0 20 20"><path d="m5.5 5.5 9 9m0-9-9 9"/></svg>"#;
const MIC: &str = r#"<svg viewBox="0 0 20 20"><rect x="7.5" y="3" width="5" height="9" rx="2.5"/><path d="M4.8 9.8a5.2 5.2 0 0 0 10.4 0M10 15v2.2"/></svg>"#;
const SEND: &str = r#"<svg viewBox="0 0 20 20"><path d="M10 16V4.5M5.2 9.2 10 4.4l4.8 4.8"/></svg>"#;

const FIELD: &str = "assistant-text";
const LOG: &str = "assistant-log";
const NO: &str = "assistant-no";
const YES: &str = "assistant-yes";
/// Kliknięcie wycelowane w coś innego nie może zatwierdzić świeżego pytania.
const GUARD: f64 = 400.0;
/// Inna aplikacja nie mówi, że skończyła, więc poznajemy to po ciszy.
const SILENCE: f64 = 12_000.0;
/// Tyle rozmowy nad i pod widoczną częścią jest gotowe, zanim ktoś do niej dojedzie.
const ASIDE: f32 = 700.0;

enum What {
    Said(Who, String),
    Run(Run),
}
struct Item {
    key: usize,
    what: What,
    born: f64,
    /// Szerokość rozmowy, długość tekstu i wysokość, którą wtedy zajął.
    high: Option<(f32, usize, f32)>,
}

/// Wypowiedź w polu, którą podmieni następne rozpoznanie: gdzie stoi, ile miała słów i ile z nich człowiek już wziął na siebie.
#[derive(Clone, Copy, Debug)]
struct Piece {
    start: usize,
    end: usize,
    words: usize,
    skip: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Want {
    Talk,
    Dictate,
}

pub struct Assistant {
    tell: Tell<Act>,
    frame: Frame,
    items: Vec<Item>,
    keys: usize,
    /// Dymek, do którego dopisuje się odpowiedź albo po którym zacznie się nowy.
    last: Option<usize>,
    /// Odpowiedź na bieżące polecenie; nowsza ją zastępuje.
    reply: Option<usize>,
    /// Trwająca praca.
    run: Option<usize>,
    busy: bool,
    /// Steruje inna aplikacja, a `active`: właśnie wykonuje polecenie.
    outside: bool,
    active: bool,
    quiet: Option<f64>,
    ready: bool,
    stopped: bool,
    /// Okno otwarto w trakcie pracy, więc jej początek znamy tylko z migawki.
    joined: bool,
    problem: Option<(String, f64)>,
    asked: Option<(Ask, f64)>,
    voice: Voice,
    /// Słowa, które właśnie słychać.
    heard: Option<String>,
    caption: Rolling,
    ball: Sphere,
    aurora: Aurora,
    want: Option<Want>,
    field: Field,
    piece: Option<Piece>,
    /// Treść pola po ostatniej zmianie.
    known: String,
    /// Po wysłaniu spóźniony tekst przepada.
    deaf: bool,
    /// Prosiliśmy o dyktowanie, a mikrofon jeszcze nie ruszył.
    starting: bool,
    choice: Select,
    reel: Reel,
    read: Reel,
    why: Reel,
    /// Następna klatka zaczyna od końca rozmowy.
    to_end: bool,
    /// Ile rozmowy widać.
    seen: f32,
    /// Ctrl+A czeka, aż będzie z czego zaznaczyć.
    all: bool,
}

impl Assistant {
    pub fn new(tell: Tell<Act>) -> Self {
        Assistant {
            tell, frame: Frame::default(), items: Vec::new(), keys: 0, last: None, reply: None, run: None, busy: false, outside: false, active: false, quiet: None, ready: false, stopped: false, joined: false,
            problem: None, asked: None, voice: Voice::default(), heard: None, caption: Rolling::new(""), ball: Sphere::new(176.0, 420), aurora: Aurora::default(), want: None,
            field: Field::many_lines().named(FIELD).most(20_000), piece: None, known: String::new(), deaf: false, starting: false, choice: Select::default(), reel: Reel::default(), read: Reel::default(), why: Reel::default(), to_end: true, seen: 0.0, all: false,
        }
    }

    /* ---- wiadomości ---- */

    fn put(&mut self, what: What, at: usize, now: f64) -> usize {
        self.keys += 1;
        self.items.insert(at, Item { key: self.keys, what, born: now, high: None });
        self.keys
    }
    fn add(&mut self, who: Who, words: String, now: f64) {
        let key = self.put(What::Said(who, words), self.items.len(), now);
        self.last = Some(key);
        match who {
            Who::User => {
                self.reply = None;
                self.to_end = true; // swoje polecenie każdy chce widzieć
            }
            Who::Assistant => self.reply = Some(key),
            _ => {}
        }
    }
    fn said(&mut self, key: Option<usize>) -> Option<(Who, &mut String)> {
        let key = key?;
        self.items.iter_mut().rev().find(|item| item.key == key).and_then(|item| match &mut item.what {
            What::Said(who, words) => Some((*who, words)),
            What::Run(_) => None,
        })
    }
    /// Dopisuje kawałek odpowiedzi.
    fn stream(&mut self, delta: &str, now: f64) {
        let last = self.last;
        if let Some((Who::Assistant, words)) = self.said(last) {
            words.push_str(delta);
        } else if !delta.trim().is_empty() {
            self.add(Who::Assistant, delta.into(), now);
        }
    }

    fn work(&mut self) -> Option<&mut Run> {
        let key = self.run?;
        self.items.iter_mut().rev().find(|item| item.key == key).and_then(|item| if let What::Run(run) = &mut item.what { Some(run) } else { None })
    }
    /// Zaczyna pracę: jeden blok kroków na jedno polecenie.
    fn begin(&mut self, label: Line, past: bool, now: f64) {
        self.finish(None, false, now);
        self.stopped = false;
        let run = Run::new(self.keys + 1, label, past, now);
        self.run = Some(self.put(What::Run(run), self.items.len(), now));
        self.last = None;
    }
    fn finish(&mut self, line: Option<Line>, broken: bool, now: f64) {
        if self.work().is_some_and(|run| !run.end(line.clone(), broken, now)) {
            let key = self.run;
            self.items.retain(|item| Some(item.key) != key);
        }
        self.run = None;
    }
    fn visit(&mut self, name: &str, now: f64) {
        self.outside = true;
        self.quiet = (!self.active).then_some(now + SILENCE);
        if self.run.is_none() {
            self.begin(Line::Visits(name.into()), false, now);
        }
    }
    fn leave(&mut self, now: f64) {
        (self.quiet, self.outside, self.active) = (None, false, false);
        if !self.busy {
            self.finish(None, false, now);
        }
    }
    /// To, na co przyszła pora, także wtedy, gdy schowane okno dawno się nie rysowało.
    fn tick(&mut self, now: f64) {
        if self.quiet.is_some_and(|at| now >= at) {
            self.leave(now);
        }
    }
    fn clear(&mut self) {
        self.items.clear();
        (self.run, self.last, self.reply, self.to_end) = (None, None, None, true);
        self.choice.clear();
    }

    /* ---- stan ---- */

    fn set_busy(&mut self, busy: bool) {
        self.busy = busy;
        self.heard = None;
    }
    fn set_problem(&mut self, words: Option<String>, now: f64) {
        self.why = Reel::default();
        self.problem = words.filter(|words| !words.is_empty()).map(|words| (words, now));
    }
    fn talking(&self) -> bool {
        self.voice.phase.talks()
    }
    fn recording(&self) -> bool {
        self.voice.phase == Phase::Dictating
    }
    /// Kliknięcie w kulę kończy rozmowę, w której nikt nie mówi i nic się nie robi.
    fn ends(&self) -> bool {
        matches!(self.voice.phase, Phase::Listening | Phase::Connecting)
    }
    fn stops(&self) -> bool {
        self.busy || self.outside || self.talking()
    }
    fn welcomes(&self) -> bool {
        self.items.is_empty() && self.problem.is_none()
    }
    fn set_voice(&mut self, voice: Voice, now: f64) {
        self.voice = voice;
        (self.starting, self.heard) = (false, None);
        self.ball.mood(bits::mood_of(self.voice.phase));
        self.pulse(0.0, now);
    }
    /// Głos porusza kulą i poświatą, a obwódką pola tylko wtedy, gdy to mówi człowiek.
    fn pulse(&mut self, level: f32, now: f64) {
        self.aurora.level.set(level, now);
        self.ball.level(level);
    }

    /// Odpowiedź na `agent_state`: po utworzeniu okna i po `Act::State`.
    pub fn load(&mut self, state: State, cx: &mut Cx) {
        let now = cx.now;
        self.clear();
        for line in state.messages {
            if line.who == Who::User {
                self.finish(None, false, now);
            }
            if line.who == Who::Step {
                if self.run.is_none() {
                    self.begin(Line::Works, true, now);
                }
                self.work().into_iter().for_each(|run| run.step(&line.text, f64::NEG_INFINITY));
            } else {
                self.add(line.who, line.text, f64::NEG_INFINITY);
            }
        }
        if !state.busy {
            self.finish(None, false, now);
        }
        (self.ready, self.joined) = (state.ready, state.busy);
        self.set_problem(state.problem, now);
        self.set_busy(state.busy);
        self.set_voice(state.voice.unwrap_or_default(), now);
        if state.ask.as_ref().map(|ask| ask.id) != self.asked.as_ref().map(|(ask, _)| ask.id) {
            self.show_ask(state.ask, cx);
        }
        cx.redraw();
    }

    /// Zdarzenie `agent`.
    pub fn hear(&mut self, event: Event, cx: &mut Cx) {
        let now = cx.now;
        self.tick(now);
        match event {
            Event::User { text, late: true } => {
                // Zapis pytania, który przyszedł po rozpoczęciu odpowiedzi, staje nad nią.
                let at = self.reply.and_then(|reply| self.items.iter().position(|item| item.key == reply)).unwrap_or(self.items.len());
                self.put(What::Said(Who::User, text), at, now);
            }
            Event::User { text, .. } => {
                self.set_problem(None, now);
                self.add(Who::User, text, now);
                self.begin(Line::Works, false, now);
                self.set_busy(true);
            }
            Event::Text { delta, fresh } => {
                if fresh {
                    self.last = None;
                }
                let last = self.last;
                if !delta.trim().is_empty() && !matches!(self.said(last), Some((Who::Assistant, _))) {
                    self.work().into_iter().for_each(|run| run.write(now));
                }
                self.stream(&delta, now);
            }
            // Odpowiedź podana z góry: pojawia się, gdy tylko udały się kroki.
            Event::Say { text } => {
                if let Some(old) = self.reply.take() {
                    self.items.retain(|item| item.key != old);
                }
                self.add(Who::Assistant, text, now);
            }
            Event::Step { text, by } => {
                self.last = None; // dalszy tekst to już nowy akapit pod krokami
                match &by {
                    Some(by) => self.visit(by, now),
                    None if self.run.is_none() => self.begin(Line::Works, false, now),
                    None => {}
                }
                let step = match by {
                    Some(by) if self.busy => format!("{by}: {text}"),
                    _ => text,
                };
                self.work().into_iter().for_each(|run| run.step(&step, now));
            }
            Event::Think => self.work().into_iter().for_each(|run| run.think(Line::Thinks, now)),
            Event::Stopped => {
                if !self.busy {
                    self.finish(Some(Line::Stopped(None)), true, now);
                }
                self.leave(now);
                // Wysłane, które nie zdążyło ruszyć (np. w trakcie łączenia), nie zostawia okna w pracy.
                if self.busy && self.run.is_none() {
                    self.set_busy(false);
                }
                self.stopped = self.busy;
            }
            Event::Outside { on, name } => {
                self.active = on;
                self.visit(&name, now);
                if !on && !self.busy {
                    self.work().into_iter().for_each(|run| run.think(Line::Waits, now));
                }
            }
            Event::Ask(ask) => self.show_ask(Some(ask), cx),
            Event::Answered { id } => {
                if self.asked.as_ref().is_some_and(|(ask, _)| ask.id == id) {
                    self.close_ask(cx);
                }
            }
            Event::Done { ms } => {
                self.close_ask(cx);
                let stopped = self.stopped;
                self.finish(Some(if stopped { Line::Stopped(Some(ms)) } else { Line::Done(ms) }), stopped, now);
                self.set_busy(false);
                if self.joined {
                    (self.tell)(Act::State);
                }
            }
            Event::Error { message, login } => {
                self.close_ask(cx);
                self.finish(Some(Line::Broken), true, now);
                if login || self.items.is_empty() {
                    self.set_problem(Some(message), now);
                } else {
                    self.add(Who::Error, message, now);
                }
                self.set_busy(false);
            }
            Event::Voice(voice) => self.set_voice(voice, now),
            Event::Level { level } if self.talking() || self.recording() => self.pulse(level, now),
            Event::Heard { text, done } => self.write(&text, done, cx),
            // Słowa człowieka, zanim skończy zdanie; gotowe przychodzi jako `user`.
            Event::Caption { who, text } if who == "user" && self.voice.phase == Phase::Listening && !text.is_empty() => self.heard = Some(text),
            // Schowane okno nie może dalej nagrywać.
            Event::Window { shown: false } if self.recording() => self.dictate(false, true),
            Event::Ready => {
                self.ready = true;
                self.set_problem(None, now);
            }
            Event::Reset => {
                self.clear();
                self.close_ask(cx);
                self.set_problem(None, now);
                self.ready = false;
                self.set_busy(false);
            }
            _ => return,
        }
        cx.redraw();
    }

    /// Odpowiedź na `Act::Speech`; `None`, gdy się nie udało zapytać.
    pub fn speech(&mut self, speech: Option<Speech>, cx: &mut Cx) {
        let Some(want) = self.want.take() else { return };
        if !speech.is_some_and(|speech| speech.hears(want == Want::Talk)) {
            // Gdy nie ma czym słuchać, prowadzimy do ustawień.
            return self.settings(true);
        }
        match want {
            Want::Talk => (self.tell)(Act::Talk(!self.ends())),
            Want::Dictate => {
                self.field.focus(cx);
                self.dictate(!self.recording(), true);
            }
        }
        cx.redraw();
    }
    /// Nie udało się wysłać polecenia. Powód pokazuje zdarzenie `error`.
    pub fn unsent(&mut self, words: &str, cx: &mut Cx) {
        if self.field.is_empty() {
            self.field.set(words);
            cx.redraw();
        }
    }
    /// Nie udała się rozmowa albo dyktowanie.
    pub fn unheard(&mut self, why: String, cx: &mut Cx) {
        self.set_voice(Voice { problem: Some(why), ..self.voice.clone() }, cx.now);
        cx.redraw();
    }
    /// Nie udało się otworzyć ustawień.
    pub fn trouble(&mut self, why: String, cx: &mut Cx) {
        self.set_problem(Some(why), cx.now);
        cx.redraw();
    }
    /// Zaczęte polecenie. Program oddaje je przez `recall`, gdy okno znikło z pamięci.
    pub fn draft(&self) -> &str {
        self.field.text()
    }
    pub fn recall(&mut self, draft: &str, cx: &mut Cx) {
        self.field.set(draft);
        cx.redraw();
    }

    /* ---- zgoda ---- */

    fn show_ask(&mut self, ask: Option<Ask>, cx: &mut Cx) {
        self.asked = ask.map(|ask| (ask, cx.now));
        self.read = Reel::default();
        if self.asked.is_some() {
            cx.focus(NO);
        }
    }
    fn close_ask(&mut self, cx: &mut Cx) {
        if self.asked.take().is_some() && (cx.focused(NO) || cx.focused(YES)) {
            self.field.focus(cx);
        }
    }
    fn answer(&mut self, yes: bool, cx: &mut Cx) {
        let Some((ask, shown)) = &self.asked else { return };
        if yes && cx.now - shown < GUARD {
            return;
        }
        (self.tell)(Act::Answer { id: ask.id, yes });
        self.close_ask(cx);
    }

    /* ---- pisanie i mikrofon ---- */

    fn send(&mut self, words: String) {
        if self.starting || self.recording() || self.piece.is_some() {
            self.dictate(false, false);
        }
        (self.piece, self.deaf) = (None, true);
        self.set_busy(true);
        (self.tell)(Act::Send(words));
    }
    fn submit(&mut self) {
        let words = self.field.text().trim().to_owned();
        if !words.is_empty() {
            self.field.set("");
            self.send(words);
        }
    }
    fn dictate(&mut self, on: bool, keep: bool) {
        self.starting = on;
        if on {
            (self.piece, self.deaf) = (None, false);
        }
        (self.tell)(Act::Dictate { on, keep });
    }
    fn settings(&mut self, voice: bool) {
        if self.recording() {
            self.dictate(false, true); // Centrum może zasłonić pole
        }
        (self.tell)(Act::Settings { voice });
    }

    /// Wpisuje wypowiedź za tym, co już jest w polu. Kursor zostaje tam, gdzie był.
    fn write(&mut self, speech: &str, done: bool, cx: &mut Cx) {
        if self.deaf {
            return;
        }
        let now = self.field.text();
        let piece = self.piece.unwrap_or(Piece { start: now.len(), end: now.len(), words: 0, skip: 0 });
        let words: Vec<&str> = speech.split_whitespace().collect();
        let mut added = words.get(piece.skip..).unwrap_or_default().join(" ");
        if !added.is_empty() {
            if now[..piece.start].chars().next_back().is_some_and(|c| !c.is_whitespace()) {
                added.insert(0, ' ');
            }
            if now[piece.end..].chars().next().is_some_and(char::is_alphanumeric) {
                added.push(' ');
            }
        }
        self.field.swap(piece.start..piece.end, &added, cx);
        self.piece = (!done).then_some(Piece { end: piece.start + added.len(), words: words.len(), ..piece });
        self.known = self.field.text().into();
    }

    /// Człowiek pisze w trakcie dyktowania. Słowa, które sam poprawił, są już jego i nie wrócą z następnym rozpoznaniem.
    fn edited(&mut self) {
        let Some(mut piece) = self.piece else { return };
        let (now, known) = (self.field.text().to_owned(), std::mem::take(&mut self.known));
        let caret = self.field.caret();
        let mut tail = now.len() - caret.0.max(caret.1); // zmiana kończy się na kursorze
        if tail > known.len() || known.as_bytes()[known.len() - tail..] != now.as_bytes()[now.len() - tail..] {
            tail = 0;
        }
        let to = known.len() - tail;
        let most = to.min(now.len() - tail);
        let from = known.bytes().zip(now.bytes()).take(most).take_while(|(a, b)| a == b).count();
        let shifted = |at: usize| (at + now.len()).saturating_sub(known.len());
        if to <= piece.start {
            (piece.start, piece.end) = (shifted(piece.start), shifted(piece.end));
        } else if from < piece.end {
            let at = shifted(to.max(piece.end));
            (piece.start, piece.end, piece.skip) = (at, at, piece.words);
        }
        self.piece = Some(piece);
        self.known = now;
    }

    /* ---- obraz ---- */

    fn header(&mut self, cx: &mut Cx) -> Node<Msg> {
        let theme = theme::now();
        let status = if self.recording() { pick("Zapisuję…", "Writing…") } else if self.busy || self.ready || self.problem.is_some() { "" } else { pick("Uruchamiam…", "Starting…") };
        let level = (self.voice.phase == Phase::Listening).then(|| self.aurora.level.is());
        let orb = Orb::chosen(&theme::look(), 20.0).working(self.busy).hearing(level).node_in(cx, "assistant-mark").when(self.busy || level.is_some(), |orb| orb.layer());
        row([
            bits::nudged(orb, 0.0, 9.0), text(pick("Asystent", "Assistant")).font(14.0, 600).line(18.9).shrink(0.0).role(Role::Heading, pick("Asystent", "Assistant")),
            text(status).font(12.0, 400).line(16.2).ink(theme.muted).flex().margin(Edges::sides(0.0, 8.0)).when(!status.is_empty(), |node| node.role(Role::Text, status)),
            bits::round(cx, "assistant-fresh", FRESH, pick("Nowa rozmowa", "New conversation"), Msg::Fresh), bits::round(cx, "assistant-tune", TUNE, pick("Ustawienia", "Settings"), Msg::Settings),
            bits::round(cx, "assistant-close", CLOSE, pick("Zamknij", "Close"), Msg::Close),
        ]).gap(2.0).pad(Edges::css(9.0, 8.0, 9.0, 16.0)).h(51.0).kid(blank().place(Place { l: Some(0.0), r: Some(0.0), b: Some(0.0), t: None }).h(1.0).fill(theme.line))
    }

    fn welcome(&self, cx: &mut Cx) -> Node<Msg> {
        let theme = theme::now();
        let rows = examples().into_iter().enumerate().map(|(at, words)| {
            let id = Id::from(("assistant-example", at));
            let near = cx.hovered(id);
            let near = cx.on(id.of("near"), near, over(120.0, PLAIN));
            column([text(words).font(13.0, 400).line(17.55).lines(0)]).pad(Edges::sides(12.0, 14.0)).fill(theme.raised.fade(near)).id(id).click(Msg::Example(at)).role(Role::Button, words).ring(Ring::Inside(theme.focus))
                .when(at < 2, |row| row.kid(blank().place(Place { l: Some(0.0), r: Some(0.0), b: Some(0.0), t: None }).h(1.0).fill(theme.line)))
        });
        let (title, more) = (pick("Co mam zrobić?", "What should I do?"), pick("Napisz lub powiedz, a ja to zrobię na Twoim komputerze.", "Type or say it, and I will do it on your computer."));
        column([
            text(title).font(20.0, 600).face(Face::Display).line(24.0).lines(0).role(Role::Heading, title), text(more).font(13.0, 400).line(17.55).lines(0).ink(theme.muted).margin(Edges::css(0.0, 0.0, 12.0, 0.0)).role(Role::Text, more),
            column(rows).round(14.0).fill(theme.shade).edge(1.0, theme.line).clip(),
        ]).gap(8.0).pad(Edges::css(22.0, 10.0, 0.0, 0.0))
    }

    fn log(&mut self, cx: &mut Cx, wide: f32) -> Node<Msg> {
        let (theme, look) = (theme::now(), theme::look());
        self.choice.begin();
        // Układa się tylko to, co widać, i trochę obok. Zaznaczenie musi znać całą treść.
        let whole = self.all || self.choice.is_on() || self.to_end;
        let (from, to, now) = (self.reel.at() - ASIDE, self.reel.at() + self.seen + ASIDE, cx.now);
        let mut top = 0.0;
        let choice = &mut self.choice;
        let rows: Vec<Node<Msg>> = self.items.iter_mut().filter(|item| !matches!(&item.what, What::Run(run) if !run.shown())).map(|item| {
            let id = Id::from(("assistant-said", item.key));
            let (long, rests) = match &item.what {
                What::Said(_, words) => (words.len(), true),
                What::Run(run) => (0, run.rests(now)),
            };
            if let Some((_, _, high)) = item.high.filter(|high| rests && !whole && (high.0, high.1) == (wide, long)) {
                let place = (top, top + high);
                if place.1 < from || place.0 > to {
                    top = place.1 + 10.0;
                    return blank().h(high);
                }
            }
            let node = match &mut item.what {
                What::Run(run) => run.node(cx, &look, wide, Msg::Fold(item.key)),
                What::Said(Who::User, words) => {
                    let inside = choice.piece(cx, id.of("tekst"), text(words.as_str()).font(14.0, 400).line(20.3).lines(0));
                    let node = column([inside]).pad(Edges::sides(8.0, 13.0)).corners([16.0, 16.0, 5.0, 16.0]).fill(theme.raised).role(Role::Item(false), words.as_str());
                    fit(cx, node, wide * 0.86).own(Side::End)
                }
                What::Said(Who::Error, words) => column([choice.piece(cx, id.of("tekst"), text(words.as_str()).font(14.0, 400).line(20.3).lines(0).ink(theme.danger))])
                    .pad(Edges::sides(9.0, 12.0)).round(12.0).fill(theme.danger_soft).role(Role::Item(false), words.as_str()),
                What::Said(_, words) => column(format::nodes(words, &format::LARGE, |at, node| choice.piece(cx, id.of(at), node))).gap(8.0).role(Role::Item(false), words.as_str()),
            };
            let node = if matches!(item.what, What::Run(_)) { node } else { arrive(cx, node.id(id), item.born, 320.0, 6.0) };
            let high = measure(&node, Some(wide), cx.words()).h;
            item.high = Some((wide, long, high));
            top += high + 10.0;
            node
        }).collect();
        if std::mem::take(&mut self.all) {
            self.choice.all();
        }
        column(rows).gap(10.0)
    }

    /// Kula stoi nad polem polecenia na powitanie i przez całą rozmowę, a przy pisaniu ustępuje miejsca.
    fn face(&mut self, cx: &mut Cx, wide: f32) -> Option<Node<Msg>> {
        let (theme, phase, talking) = (theme::now(), self.voice.phase, self.talking());
        let shown = talking || self.welcomes();
        let open = cx.on("assistant-face", shown, over(420.0, EASE));
        let bright = cx.on("assistant-face-light", shown, over(300.0, PLAIN));
        let name = {
            let mut letters = self.voice.phrase.chars();
            letters.next().map(|first| first.to_uppercase().chain(letters).collect::<String>()).unwrap_or_default()
        };
        let said = match phase {
            Phase::Connecting => pick("Łączę…", "Connecting…").into(),
            Phase::Listening => pick("Słucham…", "Listening…").into(),
            Phase::Dictating => pick("Zapisuję…", "Writing…").into(),
            Phase::Thinking => pick("Myślę", "Thinking").into(),
            Phase::Speaking => pick("Mówię", "Speaking").into(),
            Phase::Waiting => say!("Powiedz „{name}” albo kliknij", "Say “{name}” or click"),
            Phase::Off => pick("Kliknij i mów", "Click and talk").into(),
        };
        let words = self.heard.as_deref().map(tail_of);
        match &words {
            Some(words) => self.caption.put(words),
            None => self.caption.say(&said, cx.now),
        }
        if open <= 0.0 {
            return None;
        }
        let waits = words.is_none() && matches!(phase, Phase::Thinking | Phase::Connecting);
        let ink = if talking { theme.text } else { theme.muted };
        let caption = if words.is_some() {
            text(self.caption.text()).font(13.0, 400).line(18.2).lines(2).text_align(Align::Center).ink(ink).max_w(320.0)
        } else {
            self.caption.node(cx, |words| text(words).font(13.0, 500).line(17.55).ink(ink), waits.then_some(("assistant-shine".into(), wide)))
        };
        let caption = caption.margin(Edges::css(-6.0, 0.0, 14.0, 0.0)).role(Role::Text, self.caption.text());
        let id = Id::from("assistant-ball");
        let down = cx.pressed(id);
        let small = 1.0 - 0.04 * cx.on(id.of("down"), down, over(300.0, EASE));
        let does = if self.ends() { pick("Zakończ rozmowę", "End the conversation") } else if talking { pick("Przerwij i mów", "Interrupt and talk") } else { pick("Porozmawiaj", "Talk") };
        let ball = column([self.ball.node(cx)]).size(176.0, 176.0).round(88.0).mat(Mat::scale(small, small)).id(id).click(Msg::Ball).tip(does).role(Role::Button, does).ring(Ring::Inside(theme.focus)).layer();
        let inside = column([ball, caption]).align(Side::Center).w(wide).shrink(0.0);
        let high = measure(&inside, Some(wide), cx.words()).h;
        Some(if open >= 1.0 && bright >= 1.0 { inside } else { column([inside]).h(high * open).clip().opacity(bright.max(0.01)).layer().when(!shown, |node| node.off()) })
    }

    /// Karta z pytaniem albo kłopotem. Długi tekst przewija się w środku, a przyciski zostają na miejscu.
    #[allow(clippy::too_many_arguments)]
    fn card(cx: &mut Cx, reel: &mut Reel, id: &'static str, words: &str, born: f64, wide: f32, roll: fn(Roll) -> Msg, buttons: [Node<Msg>; 2]) -> Node<Msg> {
        let theme = theme::now();
        let id = Id::from(id);
        let words = text(words).font(14.0, 400).line(19.6).lines(0).role(Role::Text, words);
        let high = measure(&words, Some(wide - 52.0), cx.words()).h;
        let most = (cx.size.h * 0.3).floor();
        let words = if high > most { reel.node(cx, id.of("text"), column([words]), roll).h(most) } else { words };
        let node = column([words, row(buttons).gap(8.0).pack(Pack::End)]).gap(12.0).margin(Edges::css(0.0, 12.0, 10.0, 12.0)).pad(Edges::sides(12.0, 14.0)).round(16.0).fill(theme.shade).edge(1.0, theme.edge).id(id);
        arrive(cx, node, born, 320.0, 6.0)
    }

    fn compose(&mut self, cx: &mut Cx, wide: f32) -> Node<Msg> {
        let (theme, recording) = (theme::now(), self.recording());
        let hearing = recording || self.voice.phase == Phase::Listening;
        let hint = if recording { pick("Mów, zapisuję…", "Speak, I'm writing it down…") } else if self.busy { pick("Dopisz uwagę…", "Add a note…") } else { pick("Napisz, co zrobić", "Type what to do") };
        let style = Style { look: Type { size: 14.0, line: 20.0, ..Type::default() }, hint: hint.into(), faint: theme.muted, ..Style::default() };
        let field = self.field.node(cx, &style, Msg::Type).flex().pad(Edges::css(6.0, 4.0, 6.0, 12.0)).max_h(148.0).role(Role::Input, pick("Polecenie", "Request")).ring(Ring::Off);

        let quick = over(160.0, PLAIN);
        let level = if hearing { self.aurora.level.see(cx) } else { 0.0 };
        let mic = Id::from("assistant-mic");
        let name = if recording { pick("Zakończ dyktowanie", "End dictation") } else { pick("Dyktuj", "Dictate") };
        let near = cx.hovered(mic) || cx.ringed(mic);
        let near = cx.on(mic.of("near"), near, quick);
        let on = cx.on(mic.of("on"), recording, quick);
        let button = blank().id(mic).size(32.0, 32.0).round(16.0).fill(theme.raised.fade(near).mix(theme.danger, on)).ink(theme.muted.mix(theme.text, near).mix(theme.on_accent, on)).kid(icon(MIC, 18.0).at(7.0, 7.0))
            .click(Msg::Mic).tip(name).role(Role::Switch(recording), pick("Dyktuj", "Dictate")).ring(Ring::Off);
        let button = bits::sinks(cx, mic, button);
        // Pełny kolor mówi, że mikrofon działa, a krąg za przyciskiem rośnie od głosu.
        let mic = if recording {
            let (grown, bright) = if cx.still { (1.2, level * 0.4) } else { (1.0 + level * 0.45, 0.3) };
            stack([blank().size(32.0, 32.0).round(16.0).fill(theme.danger).opacity(bright).mat(Mat::scale(grown, grown)).layer(), button.layer()]).size(32.0, 32.0)
        } else {
            button
        };

        let (stops, empty) = (self.stops(), self.field.text().trim().is_empty());
        let main = |id: &'static str, inside: Node<Msg>, tip: &str, name: &str| blank().id(id).size(32.0, 32.0).round(16.0).kid(inside).tip(tip).role(Role::Button, name).ring(Ring::Outside(theme.focus));
        let stop = stops.then(|| {
            let node = main("assistant-stop", blank().at(11.0, 11.0).size(10.0, 10.0).round(2.5).fill(theme.on_primary), pick("Zatrzymaj (Esc)", "Stop (Esc)"), pick("Zatrzymaj", "Stop"));
            bits::sinks(cx, "assistant-stop".into(), node.fill(theme.primary).click(Msg::Stop))
        });
        let ready = cx.on("assistant-send-lit", !empty, quick);
        // W trakcie pracy przycisk wysyłania ustępuje miejsca Stop, dopóki nie ma czego dopisać.
        let send = (!empty || !stops).then(|| {
            let node = main("assistant-send", icon(SEND, 18.0).at(7.0, 7.0), pick("Wyślij (Enter)", "Send (Enter)"), pick("Wyślij", "Send"));
            bits::sinks(cx, "assistant-send".into(), node.fill(theme.raised.mix(theme.primary, ready)).ink(theme.muted.mix(theme.on_primary, ready)).when(!empty, |node| node.click(Msg::Send)))
        });

        let inside = ["assistant-mic", "assistant-stop", "assistant-send", FIELD].iter().any(|id| cx.focused(*id)) && cx.active();
        let focus = cx.on("assistant-composer", inside, quick);
        let bar = row([field, mic]).kids(stop).kids(send).gap(4.0).align(Side::End).pad(Edges::all(5.0)).round(22.0).fill(theme.shade);
        let high = measure(&bar, Some(wide - 24.0), cx.words()).h;
        let around = |by: f32| Place { l: Some(-by), t: Some(-by), r: Some(-by), b: Some(-by) };
        let tone = cx.on("assistant-hearing", hearing, over(160.0, Curve::Linear));
        let mut bar = bar.edge(1.0, theme.edge.mix(theme.focus, focus).fade(1.0 - tone));
        if focus > 0.0 && tone < 1.0 {
            bar = bar.kid(blank().place(around(3.0)).round(25.0).edge(3.0, theme.focus.fade(0.22 * focus * (1.0 - tone))).off());
        }
        if tone > 0.0 {
            // Gdy mówisz, obwódka pola nabiera barw poświaty i jaśnieje od głosu.
            let (hues, blur) = ([theme.glow_blue, theme.glow_violet, theme.glow_pink], 10.0 + level * 22.0);
            let line = draw(wide - 24.0, high, move |r, _| {
                let (sin, cos) = 100f32.to_radians().sin_cos();
                let half = (r.w * sin.abs() + r.h * cos.abs()) / 2.0;
                let c = r.center();
                let paint = Paint::Linear { from: pt(c.x - sin * half, c.y + cos * half), to: pt(c.x + sin * half, c.y - cos * half), stops: vec![(0.0, hues[0]), (0.52, hues[1]), (1.0, hues[2])] };
                vec![Cmd::Line(Shape::Box(rect(r.x + 0.75, r.y + 0.75, r.w - 1.5, r.h - 1.5), [21.25; 4]), paint, pen(1.5))]
            });
            bar = bar.shadow(0.0, 0.0, blur, theme.glow_violet.fade(0.34 * tone)).kid(line.at(0.0, 0.0).opacity(tone * (0.55 + 0.45 * level)).off().layer());
        }
        // Od głosu zmienia się w każdej klatce, więc wtedy nie może siedzieć na jednej warstwie z rozmową.
        let bar = bar.when(tone > 0.0, |bar| bar.layer());
        column([bar]).pad(Edges::css(0.0, 12.0, 12.0, 12.0))
    }
}

fn examples() -> [&'static str; 3] {
    [
        pick("Otwórz Kalkulator i policz 23% z 1450", "Open Calculator and work out 23% of 1450"), pick("Znajdź najnowszy PDF w Pobranych i go otwórz", "Find the newest PDF in Downloads and open it"),
        pick("Ustaw okna przeglądarki i Notatnika obok siebie", "Put the browser and Notepad side by side"),
    ]
}

/// Z długiej wypowiedzi widać koniec, bo to on właśnie powstaje.
fn tail_of(words: &str) -> String {
    let count = words.chars().count();
    if count <= 70 {
        return words.into();
    }
    let end: String = words.chars().skip(count - 70).collect();
    format!("…{}", end.split_once(char::is_whitespace).map_or(end.as_str(), |(_, rest)| rest))
}

impl Popup for Assistant {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
    fn opened(&mut self, cx: &mut Cx) {
        // Pytanie, które czekało w schowanym oknie, człowiek widzi dopiero teraz.
        match &mut self.asked {
            Some((_, shown)) => {
                *shown = cx.now;
                cx.focus(NO);
            }
            None => self.field.focus(cx),
        }
    }
    fn closed(&mut self, _cx: &mut Cx) {
        self.choice.clear();
    }
}

impl View for Assistant {
    type Msg = Msg;

    fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
        self.tick(cx.now);
        if let Some(at) = self.quiet {
            let left = at - cx.now;
            cx.later(left);
        }
        let theme = theme::now();
        cx.ring = theme.focus;
        let (wide, room) = (cx.size.w - 2.0 * ROOM.0 - 2.0, cx.size.h - 2.0 * ROOM.1 - 2.0);
        let lit = self.talking() || self.recording() || self.busy || self.welcomes();
        let shown = cx.on("assistant-lit", lit, over(600.0, OUT));
        let aurora = self.aurora.node(cx, Size { w: wide, h: room * 0.6 }, From::Window, shown, lit).round(theme.large - 1.0).place(Place { l: Some(0.0), b: Some(0.0), ..Place::default() });

        let header = self.header(cx);
        let mut below: Vec<Node<Msg>> = Vec::new();
        below.extend(self.face(cx, wide));
        if let Some((words, born)) = self.problem.clone() {
            let buttons = [bits::button(cx, "assistant-retry", pick("Sprawdź ponownie", "Check again"), Tone::Plain, Msg::Retry), bits::button(cx, "assistant-switch", pick("Wybierz konto", "Choose account"), Tone::Main, Msg::Settings)];
            below.push(Self::card(cx, &mut self.why, "assistant-problem", &words, born, wide, Msg::Why, buttons));
        }
        if let Some((ask, born)) = self.asked.clone() {
            let buttons = [bits::button(cx, NO, pick("Nie", "No"), Tone::Plain, Msg::Answer(false)).min_w(84.0), bits::button(cx, YES, pick("Zrób to", "Do it"), Tone::Main, Msg::Answer(true)).min_w(84.0)];
            below.push(Self::card(cx, &mut self.read, "assistant-ask", &ask.question, born, wide, Msg::Read, buttons));
        }
        if let Some(problem) = self.voice.problem.as_deref().filter(|problem| !problem.is_empty()) {
            below.push(text(problem).font(12.0, 400).line(16.2).lines(0).ink(theme.danger).margin(Edges::css(0.0, 24.0, 8.0, 24.0)).role(Role::Text, problem));
        }
        if self.field.is_full() {
            let note = pick("Tu mieści się najwyżej 20 000 znaków. Reszty wklejonego tekstu nie ma.", "At most 20,000 characters fit here. The rest of a pasted text is not here.");
            below.push(text(note).font(12.0, 400).line(16.2).lines(0).ink(theme.muted).margin(Edges::css(0.0, 24.0, 8.0, 24.0)).role(Role::Text, note));
        }
        below.push(self.compose(cx, wide));
        let below = column(below).shrink(0.0);

        // Wysokość liczy się od razu, żeby nowa wiadomość, karta i rosnące pole nie przesuwały rozmowy o klatkę za późno.
        let high = |node: &Node<Msg>| measure(node, Some(wide), cx.words()).h;
        let seen = (room - high(&header) - high(&below)).max(0.0);
        self.seen = seen;
        let list = if self.welcomes() { self.welcome(cx) } else { self.log(cx, wide - 32.0) };
        let list = column([list]).pad(Edges::css(14.0, 16.0, 14.0, 16.0));
        let all = measure(&list, Some(wide), cx.words()).h;
        self.reel.follow(seen, all, false);
        if std::mem::take(&mut self.to_end) {
            self.reel.end();
        }
        let list = self.reel.node(cx, LOG.into(), column([list]), Msg::Roll).h(seen).id("assistant-words").drag(Msg::Choose);
        let talk = column([header, list, below]).h(room).round(theme.large - 1.0).clip().layer();
        let kids = vec![aurora, self.frame.enter(cx, talk)];
        self.frame.node(cx, kids)
    }

    fn update(&mut self, message: Msg, cx: &mut Cx) {
        match message {
            Msg::Type(input) => match self.field.take(input, cx) {
                Told::Changed => self.edited(),
                Told::Enter => self.submit(),
                Told::Focused => self.choice.clear(),
                _ => {}
            },
            Msg::Send => {
                self.submit();
                self.field.focus(cx);
            }
            Msg::Example(at) => {
                self.send(examples()[at].into());
                self.field.focus(cx);
            }
            // Pytamy za każdym razem, bo w Centrum mogło się to właśnie zmienić.
            Msg::Ball => {
                self.want = Some(Want::Talk);
                (self.tell)(Act::Speech);
            }
            Msg::Mic if self.recording() => {
                self.field.focus(cx);
                self.dictate(false, true);
            }
            Msg::Mic => {
                self.want = Some(Want::Dictate);
                (self.tell)(Act::Speech);
            }
            Msg::Stop => {
                (self.tell)(Act::Stop);
                self.field.focus(cx);
            }
            Msg::Fresh => {
                (self.tell)(Act::Reset);
                self.field.focus(cx);
            }
            Msg::Retry => {
                self.set_problem(None, cx.now);
                self.set_busy(false);
                (self.tell)(Act::Reset);
                self.field.focus(cx);
            }
            Msg::Settings => self.settings(false),
            Msg::Close => (self.tell)(Act::Close),
            Msg::Answer(yes) => self.answer(yes, cx),
            Msg::Fold(key) => {
                if let Some(Item { what: What::Run(run), .. }) = self.items.iter_mut().find(|item| item.key == key) {
                    run.toggle(cx.now);
                }
            }
            Msg::Roll(roll) => self.reel.update(cx, LOG.into(), roll),
            Msg::Read(roll) => self.read.update(cx, Id::from("assistant-ask").of("text"), roll),
            Msg::Why(roll) => self.why.update(cx, Id::from("assistant-problem").of("text"), roll),
            Msg::Choose(drag) => self.choice.take(cx, drag),
        }
    }

    fn key(&mut self, key: Key, cx: &mut Cx) -> bool {
        if !matches!(key, Key::Down(key::ESCAPE, _)) {
            // Wiadomości spoza ekranu trzeba najpierw ułożyć.
            self.all |= matches!(key, Key::Down(0x41, mods) if mods.ctrl && !mods.alt && !cx.typing());
            return self.choice.key(&key, cx);
        }
        if self.stops() {
            (self.tell)(Act::Stop);
        } else if self.recording() {
            self.dictate(false, true);
        } else if self.field.is_empty() {
            (self.tell)(Act::Close); // zaczętego polecenia nie wyrzucamy
        }
        true
    }
    fn focused(&mut self, id: Id, _cx: &mut Cx) {
        self.reel.show(id);
    }
}

#[cfg(test)]
mod tests;
