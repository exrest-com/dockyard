//! Rozmowa z jednym agentem OpenBota na serwerze, w okienku. Treść trzyma i wysyła src/openbot/talks.rs,
//! a całą rozmowę z OpenBota, jeśli połączenie na nią pozwala, składa src/openbot/chats.rs. Tu jest tylko w pamięci i na ekranie.

use super::{
    card::Act,
    life::{Crew, Who},
    words, Agent, Status,
};
use crate::{format::{self, fit}, popup::ROOM, reel::{Reel, Roll}, select::Select, theme, Tell};
use canvas::{
    curve::{over, BOTH, PLAIN},
    field::{Field, Input, Style, Told},
    geom::{pt, Edges},
    layout::measure,
    node::{blank, column, icon, row, spring, text, Drag, Id, Kind, Node, Place, Ring, Role, Side},
    stage::{Cx, Key},
    text::{Align, Run, Type},
};
use ::words::pick;
use serde::Deserialize;
use std::collections::HashMap;

/// Odpowiedź na `openbot_talk`: `Whole` z `src/openbot/talks.rs`.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Whole {
    /// Polecenia wysłane stąd.
    pub said: Vec<Said>,
    /// Czy połączenie pozwala na rozmowy z OpenBota. `None`: jeszcze nie wiadomo.
    pub allowed: Option<bool>,
    /// Cała rozmowa z OpenBota.
    pub chat: Option<Chat>,
}

#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct Said {
    pub request: String,
    pub text: String,
    pub at: i64,
    pub state: State,
    #[serde(default)]
    pub answer: Option<String>,
    #[serde(default)]
    pub ended: Option<i64>,
    /// Powód kłopotu, jednym słowem.
    #[serde(default)]
    pub why: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    Sending,
    /// Nie dotarło albo nie wiadomo, czy dotarło. Można wysłać jeszcze raz.
    Unsent,
    Going,
    NeedsPerson,
    Done,
    Failed,
}

/// `View` z `src/openbot/chats.rs`.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Chat {
    pub lines: Vec<Line>,
    pub more: bool,
    /// Jeszcze nie było odpowiedzi na pierwsze pytanie.
    pub loading: bool,
    pub trouble: Option<String>,
}

#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct Line {
    pub id: String,
    pub by: By,
    pub text: String,
    pub at: i64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum By {
    Person,
    Agent,
    /// Inny agent.
    Other,
    System,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Back,
    /// Zacząć nową rozmowę.
    Fresh,
    /// Wcześniejsze wiadomości.
    Older,
    /// Wysłać jeszcze raz polecenie o tym numerze.
    Again(String),
    Send,
    Help,
    Type(Input),
    Roll(Roll),
    Choose(Drag),
}

const BACK: &str = r#"<svg viewBox="0 0 20 20"><path d="M12 4.5 6.5 10l5.500 5.5"/></svg>"#;
const PLUS: &str = r#"<svg viewBox="0 0 20 20"><path d="M10 4.5v11M4.500 10h11"/></svg>"#;
const SEND: &str = r#"<svg viewBox="0 0 20 20"><path d="M10 16V4.5M5.200 9.200 10 4.400l4.800 4.800"/></svg>"#;
/// Po takiej przerwie w rozmowie znów widać godzinę.
const PAUSE: i64 = 60 * 60;
const LOG: &str = "openbot-log";
const FIELD: &str = "openbot-text";

#[derive(Default)]
struct Page {
    /// Bez pierwszej odpowiedzi nie wiadomo, czy rozmowa jest pusta.
    known: bool,
    said: Vec<Said>,
    chat: Option<Chat>,
    allowed: Option<bool>,
}

pub struct Talk {
    agent: Option<String>,
    /// Prosto z paska albo z karteczki, a nie z listy.
    direct: bool,
    page: Page,
    /// Numer ostatniego pytania o rozmowę. Spóźniona odpowiedź niczego nie zmienia.
    turn: u32,
    /// Czego nie dało się zrobić, słowami programu.
    wrong: String,
    /// Wcześniejsze wiadomości są w drodze.
    fetching: bool,
    drafts: HashMap<String, String>,
    field: Field,
    reel: Reel,
    choice: Select,
    crew: Crew,
    /// Najstarsza pokazana wiadomość i to, że przybyły jeszcze starsze.
    first: String,
    older: bool,
    /// Rozmowa pokazuje się od nowa, więc od końca.
    fresh: bool,
    /// Ktoś na nią patrzy.
    awake: bool,
}

/// Powody z OpenBota i z połączenia zamienione na zdania.
fn reason(why: Option<&str>) -> &'static str {
    match why.unwrap_or_default() {
        "away" => pick("Serwer nie odpowiedział. Nie wiadomo, czy wiadomość dotarła, ale ponowne wysłanie nie zrobi z niej dwóch.", "The server did not answer. The message may have arrived, but sending it again will not make two of it."),
        "refused" | "access_denied" => pick("Serwer nie przyjmuje już klucza. Połącz go od nowa w ustawieniach widgetu, pod zębatką.", "The server no longer accepts the key. Connect it again in the widget settings, under the gear."),
        "rate_limited" => pick("To połączenie wykorzystało limit zadań na godzinę ustawiony w OpenBocie.", "This connection has used the hourly limit of tasks set in OpenBot."),
        "concurrency_limited" => pick("To połączenie ma już tyle zadań naraz, na ile pozwala OpenBot. Poczekaj, aż któreś się skończy.", "This connection already has as many tasks at once as OpenBot allows. Wait until one ends."),
        "budget_limited" => pick("To połączenie wykorzystało budżet ustawiony w OpenBocie.", "This connection has used the budget set in OpenBot."),
        "waiting_for_person" => pick("Agent czeka na Twoją zgodę albo odpowiedź w OpenBocie. Dopiero potem przyjmie następną wiadomość.", "The agent waits for your approval or answer in OpenBot. It takes the next message only after that."),
        "provider_unavailable" => pick("Model tego agenta nie działa teraz na serwerze.", "This agent's model does not work on the server now."),
        "not_found" => pick("Klucz nie obejmuje już tego agenta.", "The key no longer covers this agent."),
        _ => pick("OpenBot nie przyjął tej wiadomości.", "OpenBot did not take this message."),
    }
}

/// Guzik z napisem w rozmowie i w ramce o uprawnieniu.
fn button<M: Clone + 'static>(cx: &mut Cx, id: Id, words: &str, line: f32, click: Option<M>) -> Node<M> {
    let theme = theme::now();
    let hovered = cx.hovered(id);
    let fill = cx.tint(id.of("fill"), if hovered { theme.edge } else { theme.raised }, over(140.0, PLAIN));
    row([text(words).font(12.5, 400).line(line)]).pad(Edges::sides(6.0, 13.0)).round(15.0).fill(fill).id(id).role(Role::Button, words).with(click, |node, click| node.click(click))
}

/// Czemu nie widać całej rozmowy i gdzie to zmienić.
pub fn hint<M: Clone + 'static>(cx: &mut Cx, wide: f32, click: M) -> Node<M> {
    let words = pick("Rozmów z OpenBota tu nie widać, bo połączenie nie ma uprawnienia „Chats”.", "The chats from OpenBot are not shown here, because the connection does not have the Chats permission.");
    let show = button(cx, "openbot-help".into(), pick("Pokaż, jak to włączyć", "Show how to turn it on"), 17.5, Some(click));
    column([pretty(cx, text(words).font(12.5, 400).line(17.5).lines(0), wide - 26.0), show.own(Side::Start)]).gap(9.0).pad(Edges::sides(11.0, 13.0)).round(15.0).fill(theme::now().shade).role(Role::Item(false), words)
}

/// Ostatni wiersz akapitu nie zostaje z jednym słowem (`text-wrap: pretty`), o ile nie przybywa przez to wierszy.
pub(super) fn pretty<M>(cx: &Cx, node: Node<M>, wide: f32) -> Node<M> {
    let Kind::Text(text) = &node.kind else { return node };
    let lay = |wide| cx.words().block(text, Some(wide));
    let block = lay(wide);
    let last = block.index(pt(0.0, block.size.h - 1.0));
    let units: Vec<u16> = text.words.encode_utf16().collect();
    if block.lines < 2 || last < 2 || last >= units.len() || units[last - 1] != b' ' as u16 || units[last..].contains(&(b' ' as u16)) {
        return node;
    }
    // Odrobinę węziej niż przedostatni wiersz, więc jego ostatnie słowo schodzi niżej.
    let less = block.caret(last - 1).x - 1.0;
    let (own, fits) = (node.lay.own.unwrap_or(Side::Start), lay(less).lines == block.lines);
    if fits { node.w(less).own(own) } else { node }
}

fn state<M>(words: &str) -> Node<M> {
    text(words).font(12.0, 400).line(17.4).lines(0).ink(theme::now().muted)
}

/// Krycie tego, co jeszcze trwa: spokojnie oddycha.
fn breath(cx: &mut Cx, awake: bool) -> f32 {
    let near = if cx.still || !awake { 0.0 } else { 1.0 - (2.0 * cx.round(3200.0, 60.0) - 1.0).abs() };
    1.0 - 0.45 * BOTH.at(near)
}

/// Rząd rozmowy i to, czy nad nim albo pod nim zbiera się wolne miejsce (`margin: auto`).
struct Row {
    node: Node<Msg>,
    above: bool,
    below: bool,
    more: f32,
}

impl From<Node<Msg>> for Row {
    fn from(node: Node<Msg>) -> Self {
        Row { node, above: false, below: false, more: 0.0 }
    }
}

impl Default for Talk {
    fn default() -> Self {
        Talk {
            agent: None, direct: false, page: Page::default(), turn: 0, wrong: String::new(), fetching: false, drafts: HashMap::new(), field: Field::many_lines().most(8000).named(FIELD), reel: Reel::default(), choice: Select::default(),
            crew: Crew::default(), first: String::new(), older: false, fresh: true, awake: false,
        }
    }
}

impl Talk {
    /// Z kim jest teraz rozmowa.
    pub fn agent(&self) -> Option<&str> {
        self.agent.as_deref()
    }

    /* ---- co mówi program ---- */

    /// Odpowiedź na `Act::Talk` z tym numerem.
    pub fn set(&mut self, turn: u32, whole: Whole) {
        if turn != self.turn || self.agent.is_none() {
            return;
        }
        let lines = whole.chat.as_ref().map(|chat| &chat.lines[..]).unwrap_or_default();
        let first = lines.first().map(|line| line.id.clone()).unwrap_or_default();
        self.older |= !self.first.is_empty() && first != self.first && lines.iter().any(|line| line.id == self.first);
        self.first = first;
        self.page = Page { known: true, said: whole.said, chat: whole.chat, allowed: whole.allowed };
    }

    pub fn read(&mut self, tell: &Tell<Act>) {
        if let Some(agent) = &self.agent {
            self.turn += 1;
            tell(Act::Talk { agent: agent.clone(), turn: self.turn });
        }
    }

    /// Jak skończyło się polecenie, o które prosiła rozmowa.
    pub fn answer(&mut self, act: &Act, result: Result<(), String>) {
        let (Act::Say { agent, .. } | Act::Again { agent, .. } | Act::End { agent } | Act::Older { agent }) = act else { return };
        let here = self.agent.as_ref() == Some(agent);
        if here && matches!(act, Act::Older { .. }) {
            self.fetching = false;
        }
        let Err(why) = result else { return };
        if here {
            self.wrong = why;
        }
        if let Act::Say { text, .. } = act {
            // Nie zapisało się nawet w programie, więc tekst wraca, o ile nikt nie zaczął pisać następnego.
            if here && !self.field.is_empty() {
                return;
            }
            self.drafts.insert(agent.clone(), text.clone());
            if here {
                self.field.set(text);
            }
        }
    }

    /* ---- otwieranie i zamykanie ---- */

    /// To, czego człowiek jeszcze nie wysłał, po numerach agentów: na czas robienia okienka od nowa.
    pub fn drafts(&mut self) -> HashMap<String, String> {
        self.keep();
        self.drafts.clone()
    }
    pub fn with(mut self, drafts: HashMap<String, String>) -> Self {
        self.drafts = drafts;
        self
    }

    fn keep(&mut self) {
        let Some(agent) = &self.agent else { return };
        if self.field.text().trim().is_empty() {
            self.drafts.remove(agent);
        } else {
            self.drafts.insert(agent.clone(), self.field.text().to_owned());
        }
    }

    pub fn open(&mut self, id: &str, straight: bool, cx: &mut Cx, tell: &Tell<Act>) {
        self.direct = straight;
        if self.agent.as_deref() != Some(id) {
            self.keep();
            // Cudza rozmowa nie może tu mignąć.
            (self.agent, self.page, self.first, self.older, self.fresh, self.fetching) = (Some(id.to_owned()), Page::default(), String::new(), false, true, false);
            self.wrong.clear();
            self.choice.clear();
            self.crew.sleep();
            self.field.set(self.drafts.get(id).map_or("", String::as_str));
            if !straight {
                tell(Act::Turn(Some(id.to_owned())));
            }
        }
        self.read(tell);
        self.field.focus(cx);
    }

    /// Wraca do listy. Zwraca, z kim była rozmowa.
    pub fn close(&mut self, tell: &Tell<Act>) -> Option<String> {
        self.keep();
        let id = self.agent.take()?;
        self.turn += 1;
        self.page = Page::default();
        self.choice.clear();
        tell(Act::Turn(None));
        Some(id)
    }

    /// Escape wraca do listy, o ile rozmowa się z niej otworzyła.
    pub fn escapes(&self) -> bool {
        self.agent.is_some() && !self.direct
    }

    /// Niewysłane wiadomości.
    /// Okienko się zamknęło.
    pub fn sleep(&mut self) {
        self.choice.clear();
        self.crew.sleep();
    }

    /* ---- co robi człowiek ---- */

    fn send(&mut self, cx: &mut Cx, tell: &Tell<Act>) {
        self.field.focus(cx);
        let words = self.field.text().trim().to_owned();
        let Some(agent) = self.agent.clone().filter(|_| !words.is_empty()) else { return };
        self.field.set("");
        self.drafts.remove(&agent);
        self.wrong.clear();
        self.reel.end(); // swoją wiadomość każdy chce widzieć
        tell(Act::Say { agent, text: words });
    }

    /// `Msg::Back` obsługuje okienko, bo wraca wtedy lista.
    pub fn update(&mut self, message: Msg, cx: &mut Cx, tell: &Tell<Act>) {
        let Some(agent) = self.agent.clone() else { return };
        match message {
            Msg::Back => {}
            Msg::Help => tell(Act::Settings),
            Msg::Fresh => {
                self.wrong.clear();
                self.field.focus(cx);
                tell(Act::End { agent });
            }
            Msg::Again(request) => {
                self.wrong.clear();
                self.field.focus(cx);
                tell(Act::Again { agent, request });
            }
            Msg::Older => {
                if !std::mem::replace(&mut self.fetching, true) {
                    self.wrong.clear();
                    tell(Act::Older { agent });
                }
            }
            Msg::Send => self.send(cx, tell),
            Msg::Type(input) => match self.field.take(input, cx) {
                Told::Enter => self.send(cx, tell),
                Told::Focused => self.choice.clear(),
                _ => {}
            },
            Msg::Roll(roll) => self.reel.update(cx, LOG.into(), roll),
            Msg::Choose(drag) => self.choice.take(cx, drag),
        }
    }

    /// Kopiowanie zaznaczonej rozmowy, gdy nikt nie pisze w polu.
    pub fn key(&mut self, key: &Key, cx: &mut Cx) -> bool {
        self.agent.is_some() && self.choice.key(key, cx)
    }

    /// Klawiatura doszła do czegoś w rozmowie.
    pub fn focused(&mut self, id: Id) {
        self.reel.show(id);
    }

    /* ---- obraz ---- */

    /// Wiadomość człowieka po prawej.
    fn mine(&mut self, cx: &Cx, id: Id, words: &str, tip: String, wide: f32) -> Node<Msg> {
        let inside = self.choice.piece(cx, id.of("tekst"), text(words).line(18.85).lines(0));
        let node = column([inside]).pad(Edges::sides(8.0, 12.0)).corners([16.0, 16.0, 5.0, 16.0]).fill(theme::now().raised);
        fit(cx, node, wide * 0.86).own(Side::End).id(id).tip(tip).role(Role::Item(false), words)
    }

    /// Odpowiedź agenta po lewej. `other`: napisał ją inny agent.
    fn theirs(&mut self, cx: &Cx, id: Id, words: Option<&str>, tip: String, other: bool, wide: f32) -> Node<Msg> {
        let theme = theme::now();
        let choice = &mut self.choice;
        let mut all: Vec<Node<Msg>> = Vec::new();
        if other {
            all.push(choice.piece(cx, id.of("kto"), state(pick("Od innego agenta", "From another agent"))));
        }
        match words {
            Some(words) => all.extend(format::nodes(words, &format::SMALL, |at, node| choice.piece(cx, id.of(at), node))),
            None => all.push(choice.piece(cx, id.of("kto"), state(pick("Gotowe, bez odpowiedzi.", "Done, without an answer.")))),
        }
        let node = column(all).gap(7.0).pad(Edges::sides(8.0, 12.0)).corners([16.0, 16.0, 16.0, 5.0]);
        let node = if other { node.edge(1.0, theme.edge) } else { node.fill(theme.shade) };
        fit(cx, node, wide).own(Side::Start).id(id).when(!tip.is_empty(), |node| node.tip(tip)).role(Role::Item(false), words.unwrap_or(pick("Gotowe, bez odpowiedzi.", "Done, without an answer.")))
    }

    /// Zdanie o tym, co się dzieje.
    fn line(&mut self, cx: &Cx, id: Id, words: &str, wide: f32) -> Node<Msg> {
        self.choice.piece(cx, id, pretty(cx, state(words), wide)).role(Role::Item(false), words)
    }

    /// To samo, ale jeszcze trwa.
    fn going(&mut self, cx: &mut Cx, id: Id, words: &str, wide: f32) -> Node<Msg> {
        let breath = breath(cx, self.awake);
        self.line(cx, id, words, wide).opacity(breath).layer()
    }

    /// Polecenie wysłane stąd i to, co się z nim dzieje.
    fn bubble(&mut self, cx: &mut Cx, one: &Said, now: i64, wide: f32) -> Vec<Row> {
        let id = Id::from(("openbot-said", &*one.request));
        let below = id.of("stan");
        let mut all: Vec<Row> = vec![self.mine(cx, id, &one.text, words::when(one.at, now), wide).into()];
        all.push(match one.state {
            State::Sending => self.going(cx, below, pick("Wysyłam…", "Sending…"), wide),
            State::Going if one.why.is_some() => self.line(cx, below, reason(one.why.as_deref()), wide),
            State::Going => self.going(cx, below, pick("Agent pracuje nad tym…", "The agent is working on it…"), wide),
            State::NeedsPerson => {
                let words = pick("Agent czeka na Twoją zgodę albo odpowiedź. Dasz ją tylko w OpenBocie.", "The agent waits for your approval or answer. You can give it only in OpenBot.");
                self.choice.piece(cx, below, pretty(cx, state(words).font(12.0, 600).ink(theme::now().accent), wide)).role(Role::Item(false), words)
            }
            State::Failed => self.line(cx, below, pick("Agent nie skończył tego zadania. Szczegóły są w OpenBocie.", "The agent did not finish this task. The details are in OpenBot."), wide),
            State::Done => {
                let tip = one.ended.filter(|at| *at > 0).map_or(String::new(), |at| words::when(at, now));
                self.theirs(cx, below, one.answer.as_deref().filter(|answer| !answer.is_empty()), tip, false, wide)
            }
            State::Unsent => self.line(cx, below, reason(one.why.as_deref()), wide),
        }.into());
        if one.state == State::Unsent {
            all.push(button(cx, id.of("again"), pick("Wyślij jeszcze raz", "Send again"), 18.125, Some(Msg::Again(one.request.clone()))).own(Side::Start).into());
        }
        all
    }

    /// Napis na środku pustej rozmowy. Nie da się go zaznaczyć, bo nie ma w nim nic do skopiowania.
    fn empty(&mut self, cx: &mut Cx, words: &str, coming: bool, wide: f32) -> Row {
        let node = if coming { state(words).opacity(breath(cx, self.awake)).layer() } else { text(words).line(18.85).lines(0).ink(theme::now().muted) };
        let node = pretty(cx, node.text_align(Align::Center).own(Side::Center), wide - 24.0).role(Role::Item(false), words);
        Row { node: node.margin(Edges::sides(0.0, 12.0)), above: true, below: true, more: 0.0 }
    }

    /// Rozmowa z OpenBota, a pod nią to, czego jeszcze w niej nie widać.
    fn whole(&mut self, cx: &mut Cx, chat: &Chat, said: &[Said], busy: bool, now: i64, wide: f32) -> Vec<Row> {
        let mut all: Vec<Row> = Vec::new();
        if chat.more {
            let words = if self.fetching { pick("Pobieram…", "Fetching…") } else { pick("Wcześniejsze wiadomości", "Earlier messages") };
            all.push(button(cx, "openbot-older".into(), words, 18.125, Some(Msg::Older)).own(Side::Center).into());
        }
        let mut last: Option<i64> = None;
        for line in &chat.lines {
            if last.is_none_or(|last| line.at - last > PAUSE || !words::same_day(line.at, last)) {
                let words = words::caption(line.at, now);
                all.push(Row { more: 8.0, ..text(&words).font(11.5, 400).line(16.675).lines(0).text_align(Align::Center).ink(theme::now().muted).role(Role::Item(false), words).into() });
            }
            last = Some(line.at);
            let (id, tip) = (Id::from(("openbot-line", &*line.id)), words::when(line.at, now));
            all.push(match line.by {
                By::Person => self.mine(cx, id, &line.text, tip, wide),
                By::System => self.line(cx, id, &line.text, wide).tip(tip),
                By::Other => self.theirs(cx, id, Some(&line.text), tip, true, wide),
                // Po odpowiedzi agenta jest trochę więcej miejsca.
                By::Agent => self.theirs(cx, id, Some(&line.text), tip, false, wide).margin(Edges::css(0.0, 0.0, 8.0, 0.0)),
            }.into());
        }
        for one in said {
            all.extend(self.bubble(cx, one, now, wide));
        }
        if let Some(why) = chat.trouble.as_deref() {
            let known = matches!(why, "refused" | "access_denied" | "not_found");
            all.push(self.line(cx, "openbot-trouble".into(), if known { reason(Some(why)) } else { pick("Nie udało się pobrać nowych wiadomości z OpenBota. Dockyard spróbuje jeszcze raz.", "The new messages could not be fetched from OpenBot. Dockyard will try again.") }, wide).into());
        } else if busy && said.is_empty() {
            all.push(self.going(cx, "openbot-busy".into(), pick("Agent pracuje…", "The agent is working…"), wide).into());
        }
        if all.is_empty() {
            let words = if chat.loading { pick("Pobieram rozmowę z OpenBota…", "Fetching the chat from OpenBot…") } else { pick("Nie ma tu jeszcze żadnej wiadomości. Napisz pierwszą, a zobaczysz ją też w OpenBocie.", "There are no messages here yet. Write the first one, and you will see it in OpenBot as well.") };
            all.push(self.empty(cx, words, chat.loading, wide));
        }
        all
    }

    /// Wszystkie wiadomości, dosunięte do dołu, gdy jest ich mało.
    fn log(&mut self, cx: &mut Cx, busy: bool, now: i64, wide: f32, high: f32) -> Node<Msg> {
        self.choice.begin();
        let page = std::mem::take(&mut self.page);
        let mut all: Vec<Row> = Vec::new();
        if page.allowed == Some(false) {
            all.push(Row { below: true, ..hint(cx, wide, Msg::Help).into() });
        }
        match &page.chat {
            Some(chat) => all.extend(self.whole(cx, chat, &page.said, busy, now, wide)),
            None if !page.known => {}
            None if page.said.is_empty() => {
                let words = pick("Napisz, co agent ma zrobić. Zajmie się tym jako osobnym zadaniem, a odpowiedź pojawi się tutaj.", "Write what the agent should do. It takes it as a separate task, and the answer appears here.");
                all.push(self.empty(cx, words, false, wide));
            }
            None => {
                for one in &page.said {
                    all.extend(self.bubble(cx, one, now, wide));
                }
            }
        }
        self.page = page;
        let mut list = column([]).pad(Edges::css(4.0, 14.0, 8.0, 14.0)).min_h(high);
        for (at, row) in all.into_iter().enumerate() {
            let margin = row.node.lay.margin;
            let above = if at == 0 { 0.0 } else { 8.0 + row.more };
            list = list.kids((at == 0 || row.above).then(spring)).kid(row.node.margin(Edges { t: above, ..margin })).kids(row.below.then(spring));
        }
        list
    }

    fn header(&mut self, cx: &mut Cx, agent: &str, now: Option<&Agent>, clock: i64) -> Node<Msg> {
        let theme = theme::now();
        let round = |cx: &mut Cx, id: &str, svg: &str, name: &str, click: Msg| {
            let id = Id::from(id);
            let near = cx.hovered(id) || cx.ringed(id);
            let near = cx.on(id.of("near"), near, over(140.0, PLAIN));
            blank().id(id).size(30.0, 30.0).round(15.0).fill(theme.raised.fade(near)).ink(theme.muted.mix(theme.text, near)).kid(icon(svg, 18.0).stroke(1.6).at(6.0, 6.0)).click(click).tip(name).role(Role::Button, name)
        };
        let status = now.and_then(|agent| agent.status);
        let name = now.and_then(|agent| agent.name.clone()).unwrap_or_else(|| pick("Agent", "Agent").into());
        let does = now.map_or_else(|| pick("nie ma go teraz na liście", "not on the list now").into(), |agent| words::state(agent.status, agent.since, clock));
        let over_face = cx.hovered("openbot-whom");
        self.crew.begin(cx, over_face);
        let face = self.crew.face(cx, "openbot-face", &Who { id: agent, status, dot: status == Some(Status::NeedsPerson), hop: 0.0 }, 30.0, self.awake);
        let said = [name.as_str(), &does].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", ");
        let names = column([text(&name).font(14.0, 600).line(18.9).id("openbot-name").tip(&name), text(does).font(12.0, 400).line(16.2).min_h(16.2).ink(theme.muted)]).flex().role(Role::Heading, said);
        let said = &self.page.said;
        let waits = |one: &Said| matches!(one.state, State::Sending | State::Going | State::NeedsPerson);
        // To, na co jeszcze czekamy, zostaje także w nowej rozmowie, więc bez niczego skończonego nie ma co zaczynać.
        let fresh = self.page.chat.is_none() && !said.iter().all(waits) && !said.iter().any(|one| one.state == State::Sending);
        let back = round(cx, "openbot-back", BACK, pick("Wszyscy agenci", "All agents"), Msg::Back);
        let fresh = fresh.then(|| round(cx, "openbot-fresh", PLUS, pick("Zacznij nową rozmowę", "Start a new conversation"), Msg::Fresh));
        row([back, blank().size(30.0, 30.0).id("openbot-whom").follow().kid(face), names]).kids(fresh).gap(10.0).pad(Edges::css(12.0, 12.0, 10.0, 8.0))
    }

    fn compose(&mut self, cx: &mut Cx) -> Node<Msg> {
        let theme = theme::now();
        let ready = !self.field.text().trim().is_empty();
        let style = Style { look: Type { line: 20.0, ..Type::default() }, hint: pick("Napisz do agenta", "Write to the agent").into(), faint: theme.muted, ..Style::default() };
        let field = self.field.node(cx, &style, Msg::Type).flex().pad(Edges::sides(6.0, 0.0)).max_h(120.0).role(Role::Input, pick("Wiadomość do agenta", "Message to the agent")).ring(Ring::Off);
        let lit = cx.on("openbot-send-lit", ready, over(140.0, PLAIN));
        let send = blank().id("openbot-send").size(32.0, 32.0).round(16.0).fill(theme.primary).ink(theme.on_primary).kid(icon(SEND, 18.0).stroke(1.6).at(7.0, 7.0)).opacity(0.35 + 0.65 * lit).tip(pick("Wyślij (Enter)", "Send (Enter)")).role(Role::Button, pick("Wyślij", "Send")).when(ready, |node| node.click(Msg::Send));
        let edge = cx.focused(FIELD).then(|| blank().place(Place { l: Some(-2.0), t: Some(-2.0), r: Some(-2.0), b: Some(-2.0) }).round(23.0).edge(2.0, theme.focus).off());
        let bar = row([field, send]).gap(6.0).align(Side::End).pad(Edges::css(5.0, 5.0, 5.0, 14.0)).round(21.0).fill(theme.raised).kids(edge);
        column([bar]).pad(Edges::css(0.0, 12.0, 12.0, 12.0))
    }

    /// Cała rozmowa. Zajmuje całą kartę, a przewijają się tylko wiadomości. `awake`: ktoś na nią patrzy.
    pub fn node(&mut self, cx: &mut Cx, now: Option<&Agent>, clock: i64, awake: bool) -> Option<Node<Msg>> {
        self.awake = awake;
        let agent = self.agent.clone()?;
        let (wide, room) = (cx.size.w - 2.0 * ROOM.0 - 2.0, cx.size.h - 2.0 * ROOM.1 - 2.0);
        let busy = now.is_some_and(|agent| agent.status == Some(Status::Working));
        let header = self.header(cx, &agent, now, clock);
        let full = if self.field.is_full() { pick("Tu mieści się najwyżej 8000 znaków. Reszty wklejonego tekstu nie ma.", "At most 8,000 characters fit here. The rest of a pasted text is not here.") } else { "" };
        let note = [(self.wrong.as_str(), theme::now().danger), (full, theme::now().muted)].into_iter().find(|(words, _)| !words.is_empty());
        let wrong = note.map(|(said, ink)| {
            let words = Run { len: said.encode_utf16().count() as u32, ..Run::default() };
            column([text(said).font(12.0, 400).line(16.2).lines(0).runs(vec![words]).ink(ink)]).pad(Edges::css(0.0, 18.0, 6.0, 18.0)).role(Role::Item(false), said)
        });
        let compose = self.compose(cx);
        // Wysokość liczy się od razu, żeby nowa wiadomość i rosnące pole nie przesuwały rozmowy o klatkę za późno.
        let high = |node: &Node<Msg>| measure(node, Some(wide), cx.words()).h;
        let seen = (room - high(&header) - wrong.as_ref().map_or(0.0, high) - high(&compose)).max(0.0);
        let log = self.log(cx, busy, clock, wide - 28.0, seen);
        let all = measure(&log, Some(wide), cx.words()).h;
        self.reel.follow(seen, all, std::mem::take(&mut self.older));
        if std::mem::take(&mut self.fresh) {
            self.reel.end();
        }
        let log = self.reel.node(cx, LOG.into(), column([log]), Msg::Roll).h(seen).id("openbot-words").drag(Msg::Choose);
        Some(column([header, log]).kids(wrong).kid(compose).h(room))
    }
}
