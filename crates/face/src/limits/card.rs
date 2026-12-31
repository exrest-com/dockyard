//! Okienko z limitami każdego konta: ile zostało, kiedy się odnowi i co zrobić, gdy nie ma liczb.

use super::{advice, moment, owner, remaining, renewal, spans, tone, why, Clock, Data, Maker, Source, Tone, Trouble, Usage, Window, SIGN};
use crate::{
    install::{balance, terms, Install, Offer, Program, State},
    keys,
    popup::{gear, Frame, Popup, ROOM},
    reel::{Reel, Roll},
    theme,
    Tell,
};
use canvas::{
    curve::{over, EASE, PLAIN},
    geom::{Edges, Mat},
    node::{blank, column, icon, row, text, Id, Len, Node, Role, Side},
    stage::{Cx, Key, View},
    text::{Align, Run},
};
use words::{english, pick};

const AGAIN: &str = r#"<svg viewBox="0 0 20 20"><path d="M16 10a6 6 0 1 1-1.8-4.3M16 3v3.4h-3.4"/></svg>"#;

/// O co człowiek prosi.
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// `limits_check`; `now` po kliknięciu, a bez niego przy otwarciu, gdy program sam wie, czy warto.
    Check { now: bool },
    /// Przy otwarciu: `install_state` i `install_check`.
    Programs,
    /// `install_start`. Po odmowie program woła [`Card::refused`].
    Install { id: String, stale: bool },
    /// `widget_settings` z nazwą `limits`.
    Settings,
    /// `close_popup`.
    Close,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Act(Act),
    Roll(Roll),
}

pub struct Card {
    frame: Frame,
    tell: Tell<Act>,
    reel: Reel,
    data: Option<Data>,
    /// Chwila okna, w której przyszły dane.
    since: f64,
    install: Install,
}

impl Maker {
    /// Nazwa w poleceniach programu.
    fn id(self) -> &'static str {
        match self {
            Maker::Claude => "claude",
            Maker::Codex => "codex",
            Maker::Gemini => "gemini",
        }
    }
}

/// Jedno okno limitu: nazwa, ile zostało, pasek i kiedy się odnowi. `calm` to kolor paska, dopóki limitu starcza.
fn limit(cx: &mut Cx, id: Id, name: &str, window: Option<Window>, usage: &Usage, clock: Clock, calm: canvas::color::Color) -> Node<Msg> {
    let (theme, en) = (theme::now(), english());
    let value = remaining(window, clock.now);
    let color = match tone(value, Some(usage)) {
        Tone::Calm => calm,
        Tone::Warm => theme.sun,
        Tone::Hot => theme.danger,
    };
    let color = cx.tint(id.of("tone"), color, over(400.0, PLAIN));
    let part = cx.ease(id.of("part"), value.unwrap_or(0.0) as f32 / 100.0, over(500.0, EASE));
    let number = value.map_or("–".into(), |value| format!("{}%", value.round()));
    let word = pick("zostało", "left");
    let strong = Run { from: 0, len: number.encode_utf16().count() as u32, weight: Some(600), size: Some(15.0), color: Some(theme.text), ..Run::default() };
    let count = text(&number).tabular().line(20.25).runs(vec![strong]).shrink(0.0).margin(Edges::css(0.75, 0.0, -0.75, 0.0));
    let word = text(word).line(17.55).ink(theme.muted).shrink(0.0).margin(Edges::css(0.0, 4.0, 0.5, 12.0));
    let head = row([text(name).font(13.0, 600).line(17.55).flex().margin(Edges::css(0.0, 0.0, 0.5, 0.0)), word, count]).align(Side::End);
    let bar = row([blank().w(Len::Part(part)).round(3.0).fill(color)]).align(Side::Stretch).h(6.0).round(3.0).clip().fill(theme.edge).margin(Edges::css(6.0, 0.0, 5.0, 0.0));
    let bar = bar.opacity(if value.is_some() { 1.0 } else { 0.5 }).role(Role::Meter, name).value(number);
    let bar = match value {
        Some(value) => bar.range(value as f32, 0.0, 100.0),
        None => bar,
    };
    column([head, bar, text(renewal(window, clock, en)).font(12.0, 400).line(16.2).ink(theme.muted)]).pad(Edges::sides(7.0, 0.0))
}

impl Card {
    pub fn new(tell: Tell<Act>) -> Self {
        Card { frame: Frame::hugging(), tell, reel: Reel::default(), data: None, since: 0.0, install: Install::default() }
    }

    /// `limits_state` i zdarzenie `limits`. Z `about` karta jest tylko o jednym koncie.
    pub fn set(&mut self, data: Data, now: f64) {
        (self.data, self.since) = (Some(data), now);
    }

    /// `install_state` i zdarzenie `install`.
    pub fn programs(&mut self, all: Vec<Program>, now: f64) {
        self.install.set(all, now);
    }

    pub fn refused(&mut self, id: &str, reason: String) {
        self.install.refused(id, reason);
    }

    /// `taken`: programy, które mają już guzik na którejś z pokazanych kart.
    fn source(&mut self, cx: &mut Cx, source: &Source, clock: Clock, brand: bool, wide: f32, taken: &mut Vec<Maker>) -> Node<Msg> {
        let (theme, en, kind) = (theme::now(), english(), source.kind);
        let id = Id::from(("source", &*source.id));
        let logo = icon(&format!(r#"<svg viewBox="0 0 24 24"><path d="{}"/></svg>"#, kind.logo()), 20.0).filled().ink(kind.own(&theme));
        let names = column([text(kind.names().0).font(14.0, 700).line(18.9), text(owner(source, en)).font(12.0, 400).line(16.2).ink(theme.muted)]).flex();
        let plan = source.usage.as_ref().and_then(|usage| usage.plan.as_ref()).filter(|plan| !plan.is_empty());
        let plan = plan.map(|plan| row([text(plan).font(12.0, 600).line(22.0)]).pad(Edges::sides(0.0, 10.0)).round(11.0).fill(theme.raised).shrink(0.0));
        let mut all = column([row([logo, names]).kids(plan).gap(10.0)]).pad(Edges::css(10.0, 12.0, 4.0, 12.0)).round(16.0).fill(theme.shade);

        if let Some(usage) = &source.usage {
            let calm = if brand { kind.own(&theme) } else { theme.accent };
            // Claude zawsze ma oba okna, więc brak jednego to brak odpowiedzi. U innych zależy to od planu.
            for (index, (_, full)) in spans(Some(usage), en).into_iter().enumerate() {
                let window = usage.window(index);
                if kind == Maker::Claude || window.is_some() {
                    all = all.kid(limit(cx, id.of(index), &full, window, usage, clock, calm));
                }
            }
            for model in &usage.models {
                let name = if kind == Maker::Claude { pick(format!("Tydzień, tylko {}", model.name), format!("Week, {} only", model.name)) } else { model.name.clone() };
                all = all.kid(limit(cx, id.of(&*model.name), &name, Some(model.window), usage, clock, calm));
            }
        }

        let (missing, name) = (source.trouble == Some(Trouble::Missing), kind.id());
        // Program jest jeden dla wszystkich kont, więc guzik stoi raz: przy pierwszym pokazanym, któremu się przyda.
        let free = !taken.contains(&kind);
        let button = self.install.dress(name, source.trouble == Some(Trouble::Unclear), false).filter(|_| free && (missing || self.install.step(name, false) != Some(Offer::Install)));
        let state = self.install.state(name);
        let here = button.is_some() || (state == Some(State::Done) && free); // po udanej instalacji guzika już nie ma
        if here {
            taken.push(kind);
        }
        let mut note = match source.trouble {
            Some(trouble) => Some(format!("{}. {}", why(source, trouble, en), advice(source, trouble, en))),
            None if source.usage.is_none() => Some(pick("Sprawdzam limity…", "Checking the limits…").to_owned()),
            None => None,
        };
        if let Some(note) = note.as_mut().filter(|_| missing && button.is_some() && state.is_none()) {
            *note = format!("{note} {}", terms());
        }
        let mut under = 0.0; // margines pod tym, co już stoi; następny się z nim nie dodaje
        if let Some(note) = note {
            all = all.kid(text(note).font(12.0, 400).line(16.8).lines(0).ink(theme.muted).margin(Edges::css(6.0, 0.0, 0.0, 0.0)));
            under = 8.0;
        }
        if let Some(going) = self.install.progress(cx, name, wide - 24.0, f32::max(under, 2.0), false).filter(|_| here) {
            all = all.kid(going);
            under = 10.0;
        }
        if let Some(dress) = button {
            let id = id.of("get");
            let hovered = cx.hovered(id) && !dress.busy;
            let fill = cx.tint(id.of("fill"), if hovered { theme.edge } else { theme.raised }, over(140.0, PLAIN));
            let node = row([text(&dress.words).font(13.0, 600).line(17.55)]).pad(Edges::sides(6.0, 14.0)).round(15.0).fill(fill).own(Side::Start).margin(Edges::css(under + 2.0, 0.0, 0.0, 0.0));
            let node = node.id(id).tip(&dress.tip).role(Role::Button, &dress.name);
            let act = Msg::Act(Act::Install { id: name.into(), stale: dress.stale });
            all = all.kid(if dress.busy { node.opacity(0.55) } else { node.click(act) });
            under = 10.0;
        }
        all.kid(blank().h(under)).id(id)
    }

    /// Nie ma żadnego programu, więc całe okienko mówi, skąd go wziąć.
    fn empty(&mut self, cx: &mut Cx, source: &Source, wide: f32) -> Node<Msg> {
        let (theme, en, name) = (theme::now(), english(), source.kind.id());
        let state = self.install.state(name);
        let button = self.install.dress(name, false, false);
        let mut all = column([]).pad(Edges::css(14.0, 24.0, 20.0, 24.0));
        // „Brak programu” już nie jest prawdą, gdy właśnie się zainstalował.
        if let Some(trouble) = source.trouble.filter(|_| state != Some(State::Done)) {
            let advice = text(advice(source, trouble, en)).line(18.85).lines(0).text_align(Align::Center).ink(theme.muted);
            all = all.kid(text(why(source, trouble, en)).font(14.0, 600).line(18.9).lines(0).text_align(Align::Center)).kid(balance(cx, advice, wide).margin(Edges::css(5.0, 0.0, 0.0, 0.0)));
        }
        all = all.kids(self.install.progress(cx, name, wide, 14.0, true));
        if let Some(dress) = button {
            let id = Id::from("get");
            let hovered = !dress.busy && cx.hovered(id);
            let near = cx.on(id.of("near"), hovered, over(140.0, PLAIN));
            let node = row([text(&dress.words).font(13.0, 600).line(17.55)]).pad(Edges::sides(8.0, 16.0)).round(17.0).fill(theme.primary).ink(theme.on_primary).own(Side::Center).margin(Edges::css(14.0, 0.0, 0.0, 0.0));
            let node = node.id(id).opacity(if dress.busy { 0.55 } else { 1.0 - 0.12 * near }).tip(&dress.tip).role(Role::Button, &dress.name);
            all = all.kid(node.when(!dress.busy, |node| node.click(Msg::Act(Act::Install { id: name.into(), stale: dress.stale }))));
            if state.is_none() {
                all = all.kid(text(terms()).font(11.5, 400).line(16.1).lines(0).text_align(Align::Center).ink(theme.muted).margin(Edges::css(10.0, 0.0, 0.0, 0.0)));
            }
        }
        all
    }

    fn header(&self, cx: &mut Cx, seen: Option<String>, busy: bool) -> Node<Msg> {
        let theme = theme::now();
        let mut names = column([text(pick("Limity", "Limits")).font(15.0, 600).line(18.75)]).flex();
        if let Some(seen) = seen {
            names = names.kid(text(seen).font(12.0, 400).line(16.2).ink(theme.muted));
        }
        let id = Id::from("check");
        let hovered = cx.hovered(id);
        let near = cx.on(id.of("near"), hovered, over(140.0, PLAIN));
        let turn = if busy { 360.0 * cx.round(900.0, 0.0) } else { 70.0 * cx.on(id.of("turn"), hovered, over(500.0, EASE)) };
        let name = pick("Odśwież", "Refresh");
        let sign = icon(AGAIN, 18.0).stroke(1.6).mat(Mat::turn(turn)).at(5.0, 5.0).when(busy, |sign| sign.layer());
        let node = blank().id(id).size(28.0, 28.0).margin(Edges::css(-5.0, -5.0, -5.0, 0.0)).round(14.0).fill(theme.raised.fade(near)).ink(theme.muted.mix(theme.text, near)).kid(sign).tip(name).role(Role::Button, name);
        let check = if busy { node.opacity(0.6) } else { node.click(Msg::Act(Act::Check { now: true })) };
        let setup = gear(cx, "setup", pick("Ustawienia widgetu", "Widget settings"), Msg::Act(Act::Settings));
        row([icon(SIGN, 20.0).stroke(1.5), names, check, setup]).gap(9.0).pad(Edges::css(14.0, 16.0, 6.0, 16.0))
    }
}

impl Popup for Card {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
    fn opened(&mut self, _: &mut Cx) {
        self.reel.top();
        (self.tell)(Act::Check { now: false });
        (self.tell)(Act::Programs);
    }
    fn closed(&mut self, _: &mut Cx) {}
}

impl View for Card {
    type Msg = Msg;

    fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
        cx.ink = theme::now().text;
        self.install.tick(cx);
        let Some(data) = self.data.clone() else { return self.frame.node(cx, Vec::new()) };
        // „za 2 godz. 5 min” się starzeje, ale tylko wtedy, gdy ktoś patrzy.
        if self.frame.is_open() {
            cx.later(20_000.0);
        }
        let en = english();
        let clock = Clock { now: data.now + ((cx.now - self.since).max(0.0) / 1000.0) as u64, offset: data.offset, shift: data.shift };
        let one: Vec<&Source> = data.sources.iter().filter(|source| Some(&source.id) == data.about.as_ref()).collect();
        let sources = if one.is_empty() { data.sources.iter().collect() } else { one };
        // Program, którego nie ma, nie zajmuje miejsca. Chyba że nie ma żadnego.
        let there: Vec<&Source> = sources.iter().copied().filter(|source| source.trouble != Some(Trouble::Missing) || (source.chosen && source.on)).collect();
        let busy = sources.iter().any(|source| source.busy);

        // Najstarsza z pokazanych odpowiedzi, żeby żadna liczba nie udawała świeższej.
        let seen = there.iter().filter(|source| source.usage.is_some()).filter_map(|source| source.seen).min();
        let seen = match seen {
            _ if busy => Some(pick("Sprawdzam…", "Checking…").to_owned()),
            Some(seen) if clock.now.saturating_sub(seen) < 60 => Some(pick("Sprawdzono przed chwilą", "Checked just now").to_owned()),
            Some(seen) => Some(format!("{} {}", pick("Sprawdzono", "Checked"), moment(seen, clock, en))),
            None => None,
        };
        let mut all = vec![self.header(cx, seen, busy)];
        let wide = cx.size.w - 2.0 * ROOM.0 - 2.0;
        if there.is_empty() {
            if let Some(source) = sources.first() {
                all.push(self.empty(cx, source, wide - 48.0));
            }
        } else {
            let mut taken = Vec::new();
            let cards: Vec<_> = there.iter().map(|source| self.source(cx, source, clock, data.options.brand, wide - 24.0, &mut taken)).collect();
            all.push(self.reel.node(cx, "list".into(), column(cards).gap(8.0).pad(Edges::css(8.0, 12.0, 14.0, 12.0)), Msg::Roll));
        }
        let all = all.into_iter().map(|kid| self.frame.enter(cx, kid)).collect();
        self.frame.node(cx, all)
    }

    fn update(&mut self, message: Msg, cx: &mut Cx) {
        match message {
            Msg::Act(act) => (self.tell)(act),
            Msg::Roll(roll) => self.reel.update(cx, "list".into(), roll),
        }
    }

    fn key(&mut self, key: Key, _: &mut Cx) -> bool {
        let used = matches!(key, Key::Down(keys::ESCAPE, _));
        if used {
            (self.tell)(Act::Close);
        }
        used
    }

    fn focused(&mut self, id: Id, _: &mut Cx) {
        self.reel.show(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas::{geom::{pt, Size}, gfx::Gfx, stage::{Mods, Pointer, Stage}};
    use serde_json::{json, Value};
    use std::{cell::RefCell, rc::Rc};

    /// Środa, 23 grudnia 2026, kwadrans po dziewiątej w Polsce.
    const NOW: u64 = 1_798_013_700;

    fn at(day: u64, hour: u64, minute: u64) -> u64 {
        NOW + (day - 23) * 86400 + hour * 3600 + minute * 60 - 9 * 3600 - 15 * 60
    }

    fn with(mut all: Value, more: Value) -> Value {
        all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        all
    }
    fn usage(session: u64, week: u64, more: Value) -> Value {
        with(json!({ "plan": "Max", "session": { "used": session, "resets": at(23, 11, 20) }, "week": { "used": week, "resets": at(26, 4, 0) }, "hours": 5, "days": 7, "warning": 75, "critical": 90 }), more)
    }
    fn source(id: &str, more: Value) -> Value {
        with(json!({ "id": id, "kind": id.split('-').next(), "on": true }), more)
    }
    /// Jedno konto Claude i dwa programy, których nie ma.
    fn alone(more: Value) -> Value {
        json!([source("claude", with(json!({ "who": "ania@example.com" }), more)), source("codex", json!({ "trouble": "missing" })), source("gemini", json!({ "trouble": "missing" }))])
    }
    fn several() -> Value {
        json!([source("claude", json!({ "who": "ania@example.com", "usage": usage(41, 78, json!({})), "seen": NOW - 20 })), source("claude-1", json!({ "who": "praca@example.com", "usage": usage(12, 9, json!({ "plan": "Team" })), "seen": NOW - 900 })),
            source("codex", json!({ "who": "ania@example.com", "seen": NOW, "usage": usage(2, 6, json!({ "plan": "Free", "session": null, "days": 30, "models": [{ "name": "Mini", "used": 3, "resets": at(26, 4, 0) }] })) })), source("gemini", json!({ "trouble": "signedOut" }))])
    }

    struct Play {
        stage: Stage<Card>,
        acts: Rc<RefCell<Vec<Act>>>,
        now: f64,
    }

    impl Play {
        fn open(sources: Value) -> Play {
            let acts: Rc<RefCell<Vec<Act>>> = Rc::default();
            let heard = acts.clone();
            let card = Card::new(Rc::new(move |act| heard.borrow_mut().push(act)));
            let mut play = Play { stage: Stage::new(card, Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 356.0, h: 580.0 }, 1.0)), acts, now: 0.0 };
            play.stage.view.frame().open(None, &mut play.stage.cx);
            play.stage.view.opened(&mut play.stage.cx);
            assert_eq!(play.sent(), [Act::Check { now: false }, Act::Programs]);
            play.programs("", json!({}));
            play.limits(sources);
            play.wait(500.0);
            play
        }
        fn limits(&mut self, sources: Value) {
            self.about(sources, None);
        }
        fn about(&mut self, sources: Value, about: Option<&str>) {
            self.stage.view.set(serde_json::from_value(json!({ "sources": sources, "about": about, "now": NOW, "offset": 60 })).unwrap(), self.now);
            self.wait(1.0);
        }
        fn programs(&mut self, id: &str, more: Value) {
            let all: Vec<Value> = ["claude", "codex", "gemini"].map(|one| with(json!({ "id": one, "there": true, "can": true }), if one == id { more.clone() } else { json!({}) })).into();
            self.stage.view.programs(serde_json::from_value(json!(all)).unwrap(), self.now);
            self.wait(1.0);
        }
        /// Instalowanie, krok po kroku.
        fn going(&mut self, id: &str, more: Value) {
            self.programs(id, with(json!({ "there": false, "can": false, "busy": true, "stage": "waiting" }), more));
        }
        fn wait(&mut self, ms: f64) {
            self.now += ms;
            self.stage.cx.redraw();
            self.stage.frame(self.now);
            self.stage.cx.redraw();
            self.stage.frame(self.now);
        }
        fn sent(&self) -> Vec<Act> {
            self.acts.borrow_mut().drain(..).collect()
        }
        fn says(&self, words: &str) -> bool {
            self.stage.said().any(|said| said == words)
        }
        /// Napisy, które się zaczynają od tych słów.
        fn count(&self, words: &str) -> usize {
            self.stage.said().filter(|said| said.starts_with(words)).count()
        }
        fn press(&mut self, id: impl Into<Id>) -> bool {
            self.stage.press(id.into(), self.now)
        }
    }
    fn get(account: &str) -> Id {
        Id::from(("source", account)).of("get")
    }
    fn install(id: &str, stale: bool) -> Act {
        Act::Install { id: id.into(), stale }
    }

    #[test]
    fn it_shows_what_is_left() {
        let models = json!({ "models": [{ "name": "Fable", "used": 96, "resets": at(26, 4, 0) }] });
        let play = Play::open(alone(json!({ "usage": usage(41, 78, models), "seen": NOW - 20 })));
        for words in ["5 godzin", "59%", "Odnowi się o 11:20, za 2 godz. 5 min", "Tydzień", "22%", "Tydzień, tylko Fable", "4%", "Odnowi się w sobotę o 4:00", "Max", "Sprawdzono przed chwilą", "ania@example.com"] {
            assert!(play.says(words), "{words}");
        }
        assert!(!play.says("41%") && !play.says("78%") && play.count("Brak programu") == 0);
        let card = play.stage.cx.place("card").unwrap();
        assert!(card.bottom() == 570.0 && card.h < 400.0, "okienko ma tylko taką wysokość, jakiej potrzebuje: {card:?}");
        assert!(play.stage.due().is_some_and(|due| due - play.now > 10_000.0), "otwarte budzi się rzadko");
    }

    #[test]
    fn a_closed_card_sleeps() {
        let mut play = Play::open(several());
        play.stage.view.frame().close(&mut play.stage.cx);
        play.stage.view.closed(&mut play.stage.cx);
        play.wait(1000.0);
        play.wait(1000.0);
        assert_eq!(play.stage.due(), None);
    }

    #[test]
    fn numbers_from_before_the_renewal_are_not_shown() {
        let mut play = Play::open(alone(json!({ "usage": usage(1, 9, json!({ "session": null, "plan": null })), "seen": at(23, 9, 2) })));
        assert!(play.says("Program nie podaje tego limitu") && play.says("–") && play.says("Sprawdzono o 9:02") && !play.says("Max"));
        play.limits(alone(json!({ "usage": usage(41, 9, json!({})), "seen": NOW })));
        play.wait(3.0 * 3_600_000.0);
        assert!(play.says("Limit odnowił się o 11:20") && play.says("–") && play.says("91%") && play.says("Sprawdzono o 9:15"));
    }

    #[test]
    fn several_accounts_and_only_one() {
        let mut play = Play::open(several());
        assert!(["Max", "Team", "30 dni", "Sprawdzono o 9:00"].iter().all(|words| play.says(words)));
        assert!(play.press("setup"));
        assert_eq!(play.sent(), [Act::Settings]);
        play.about(several(), Some("codex"));
        assert!(play.says("Codex") && play.says("Mini") && play.says("97%") && !play.says("5 godzin") && play.count("Claude") == 0 && play.says("Sprawdzono przed chwilą"));
        play.about(several(), Some("claude-1"));
        assert!(play.says("praca@example.com") && !play.says("ania@example.com"));
        play.about(several(), Some("claude-7"));
        assert!(play.says("praca@example.com") && play.says("ania@example.com"), "konto, którego już nie ma, nie zostawia pustki");
    }

    #[test]
    fn one_program_has_one_button() {
        let mut sources = several();
        sources[1] = source("claude-1", json!({ "who": "praca@example.com", "trouble": "unclear" }));
        let mut play = Play::open(sources);
        assert!(!play.press(get("claude")) && play.press(get("claude-1")));
        assert_eq!(play.sent(), [install("claude", true)], "program dowiaduje się, po co");
        play.programs("claude", json!({ "newer": "9.0" }));
        assert!(play.press(get("claude")) && !play.press(get("claude-1")));
        assert_eq!(play.sent(), [install("claude", false)]);
        let update = json!({ "there": true, "can": true, "newer": "9.0", "stage": "downloading", "share": 0.2, "done": 59, "all": 231 });
        play.going("claude", update);
        assert_eq!((play.count("Pobieram: 59 z 231 MB"), play.count("Aktualizuję…")), (1, 1));
        play.going("claude", json!({ "there": true, "can": true, "newer": "9.0", "stage": "installing" }));
        assert_eq!(play.count("Aktualizuję, to może potrwać minutę"), 1);
        play.going("claude", json!({ "there": true, "can": true, "busy": false, "ended": { "what": "updated", "version": "9.0" }, "left": 60000 }));
        assert_eq!((play.count("Zaktualizowano, wersja 9.0"), play.count("Zaktualizuj Claude")), (1, 0));
    }

    #[test]
    fn it_says_why_there_are_no_numbers() {
        for (trouble, title) in [("signedOut", "Claude Code czeka na logowanie. Uruchom"), ("noLimits", "To konto nie ma limitów. Limity"), ("offline", "Brak połączenia. Nie udało się"), ("silent", "Claude Code nie odpowiada. Spróbuj"), ("unclear", "Nie da się odczytać limitów. Zaktualizuj"), ("cos nowego", "Nie da się odczytać limitów. Zaktualizuj")] {
            let play = Play::open(alone(json!({ "trouble": trouble })));
            assert_eq!(play.count(title), 1, "{trouble}");
            assert_eq!(play.count("Zaktualizuj Claude Code"), usize::from(title.contains("Zaktualizuj")), "{trouble}");
            assert!(play.stage.cx.place("card").unwrap().h < 300.0);
        }
    }

    #[test]
    fn without_any_program_it_offers_to_install_one() {
        let mut play = Play::open(alone(json!({ "trouble": "missing", "who": null })));
        play.programs("claude", json!({ "there": false, "can": false }));
        assert!(play.says("Brak programu Claude Code") && play.says("Zainstaluj Claude Code") && play.says(terms()) && play.count("Sprawdzono") == 0);
        assert!(play.press("get"));
        assert_eq!(play.sent(), [install("claude", false)]);
        for (more, words) in [
            (json!({}), "Przygotowuję…"), (json!({ "stage": "downloading" }), "Pobieram…"), (json!({ "stage": "downloading", "done": 12 }), "Pobieram: 12 MB"), (json!({ "stage": "downloading", "share": 0.25, "done": 12, "all": 48 }), "Pobieram: 12 z 48 MB"),
            (json!({ "stage": "downloading", "share": 0.5, "done": 1.3, "all": 2.6 }), "Pobieram: 1,3 z 2,6 MB"), (json!({ "stage": "checking" }), "Sprawdzam pobrany plik…"), (json!({ "stage": "installing" }), "Instaluję, to może potrwać minutę"), (json!({ "stage": "finishing" }), "Kończę…"),
            (json!({ "stage": "installing", "trouble": "Trwa to dłużej niż zwykle." }), "Trwa to dłużej niż zwykle."),
        ] {
            play.going("claude", more);
            assert!(play.says(words) && play.says("Instaluję…") && !play.says(terms()), "{words}");
            assert!(!play.press("get"), "drugi raz się nie da");
        }
        play.going("claude", json!({ "busy": false, "trouble": "Nie ma internetu." }));
        assert!(play.says("Nie ma internetu.") && play.says("Spróbuj ponownie") && !play.says(terms()) && play.press("get"));
        play.going("claude", json!({ "busy": false, "there": true, "can": true, "ended": { "what": "installed", "version": "2.1.356" }, "left": 1500 }));
        assert!(play.says("Zainstalowano, wersja 2.1.356") && play.count("Brak programu") == 0 && !play.press("get"));
        play.limits(alone(json!({ "usage": usage(41, 9, json!({})), "seen": NOW })));
        assert!(play.says("Zainstalowano, wersja 2.1.356"), "zostaje, gdy przyjdą liczby");
        play.wait(1600.0);
        assert_eq!(play.count("Zainstalowano"), 0);
        play.going("claude", json!({ "busy": false, "there": true, "can": true, "ended": { "what": "installed", "version": "2.1.356" }, "left": 300 }));
        assert_eq!(play.count("Zainstalowano"), 0, "spóźniona lista nie przynosi jej drugi raz");
    }

    #[test]
    fn windows_may_ask_and_a_refusal_is_said() {
        let mut play = Play::open(json!([source("codex", json!({ "trouble": "missing" }))]));
        play.going("codex", json!({ "stage": "installing" }));
        assert!(play.says("Instaluję, to może potrwać minutę. Windows może zapytać o zgodę"));
        play.programs("codex", json!({ "there": false, "can": false }));
        assert!(play.says("Brak programu Codex") && play.says("Zainstaluj Codex"));
        play.stage.view.refused("codex", "Coś się już instaluje.".into());
        play.wait(1.0);
        assert!(play.says("Coś się już instaluje.") && play.says("Spróbuj ponownie"));
    }

    #[test]
    fn checking_again() {
        let mut play = Play::open(alone(json!({ "busy": true })));
        assert!(play.says("Sprawdzam limity…") && play.says("Sprawdzam…") && !play.press("check"));
        play.limits(alone(json!({ "usage": usage(41, 9, json!({})), "seen": NOW })));
        assert!(play.count("Sprawdzam") == 0 && play.press("check"));
        assert_eq!(play.sent(), [Act::Check { now: true }]);
        play.limits(alone(json!({ "usage": usage(41, 9, json!({})), "seen": NOW - 900, "trouble": "offline" })));
        assert!(play.says("59%") && play.count("Brak połączenia.") == 1 && play.says("Sprawdzono o 9:00"), "ostatnie liczby zostają z dopiskiem");
        play.stage.key(Key::Down(keys::ESCAPE, Mods::default()), play.now);
        assert_eq!(play.sent(), [Act::Close]);
    }

    #[test]
    fn a_long_list_stays_in_the_window_and_the_keyboard_scrolls_it() {
        let mut sources = several();
        sources[3] = source("gemini", json!({ "trouble": "unclear" }));
        let mut play = Play::open(sources);
        let card = play.stage.cx.place("card").unwrap();
        assert!(card.h == 560.0 && card.y == 10.0);
        play.stage.pointer(Pointer::Wheel(-1.0, pt(150.0, 300.0)), play.now);
        assert_eq!(play.stage.view.reel.at(), 100.0);
        for _ in 0..3 {
            play.stage.key(Key::Down(keys::TAB, Mods::default()), play.now);
            play.wait(1.0);
        }
        assert!(play.stage.cx.ringed(get("gemini")));
        play.wait(300.0);
        let button = play.stage.cx.place(get("gemini")).unwrap();
        assert!(button.bottom() <= card.bottom() && button.y > card.y + 40.0, "{button:?}");
        play.stage.key(Key::Down(keys::ENTER, Mods::default()), play.now);
        assert_eq!(play.sent().pop(), Some(install("gemini", true)));
    }
}
