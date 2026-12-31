//! Okienko OpenBota: czy działa, co planują jego agenci, rozmowa z agentem z serwera i co zrobić, gdy
//! nikogo nie widać.

use super::{
    life::{Crew, Who},
    talk::{self, hint, pretty, By, Talk, Whole},
    words::{self, Plan, SIGN},
    Bot, Status, Trouble,
};
use crate::{
    install::{terms, Install, Offer, Program},
    popup::{gear, Frame, Popup, ROOM},
    reel::{Reel, Roll},
    theme, Tell,
};
use canvas::{
    curve::{keys, over, EASE, PLAIN},
    geom::{Edges, Mat},
    gfx::Picture,
    node::{blank, column, icon, part, picture, row, text, Id, Node, Place, Role, Side},
    stage::{Cx, Key, View},
    text::Align,
};
use serde::Deserialize;
use std::collections::HashMap;
use ::words::{pick, plural};

pub const HOME: &str = "https://github.com/openbot-hub/openbot";
const ESCAPE: u16 = 0x1b;
const LIST: &str = "openbot-list";
/// Nazwa programu w `src/install.rs`.
const NAME: &str = "openbot";

/// O co człowiek prosi.
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// `openbot_check`, przy każdym otwarciu.
    Check,
    /// `openbot_about`, przy każdym otwarciu: na kim się otworzyć. Odpowiedź wraca do [`Card::about`].
    About,
    /// `openbot_faces`, przy każdym otwarciu, bo w folderze z obrazkami mogło się coś zmienić. Odpowiedź idzie do `faces::show`.
    Faces,
    /// `install_state`, przy każdym otwarciu. Odpowiedź wraca do [`Card::programs`].
    Programs,
    /// `openbot_icon`, gdy na komputerze jest inna wersja OpenBota niż przedtem. Odpowiedź wraca do [`Card::icon`].
    Icon,
    /// `openbot_turn`: rozmowa z tym agentem albo z nikim, żeby pasek wiedział, o kim jest okienko.
    Turn(Option<String>),
    /// `openbot_talk` z `seen: true`. Odpowiedź wraca do [`Card::talk`] z tym samym numerem.
    Talk { agent: String, turn: u32 },
    /// `openbot_say`. O tym, jak się skończyło to i trzy następne, mówi [`Card::answer`].
    Say { agent: String, text: String },
    /// `openbot_say_again`
    Again { agent: String, request: String },
    /// `openbot_talk_end`
    End { agent: String },
    /// `openbot_older`
    Older { agent: String },
    /// `install_start` z nazwą `openbot`, bez `stale`. O odmowie mówi [`Card::answer`].
    Install,
    /// `openbot_open`
    Open,
    /// `open_from_popup` z adresem `HOME`.
    Home,
    /// `widget_settings` z nazwą `openbot`.
    Settings,
    /// `close_popup`
    Close,
}

/// Dla listy agentów: czy rozmowy są dostępne i kto co ostatnio powiedział. `Overview` z `src/openbot/chats.rs`.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Chats {
    /// `None`: jeszcze nie wiadomo.
    pub allowed: Option<bool>,
    pub lasts: HashMap<String, Last>,
}

#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct Last {
    pub by: By,
    pub text: String,
    pub at: i64,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Act(Act),
    /// Rozmowa z agentem z listy.
    Agent(String),
    Roll(Roll),
    Talk(talk::Msg),
}

/// To, z czego powstaje lista.
#[derive(Clone, Default)]
struct Shown {
    list: Vec<Plan>,
    unread: Vec<String>,
    chats: Chats,
    server: bool,
    now: i64,
}

pub struct Card {
    frame: Frame,
    tell: Tell<Act>,
    bot: Option<Bot>,
    unread: Vec<String>,
    chats: Chats,
    install: Install,
    /// Ikona OpenBota i wersja, dla której ją wzięto.
    logo: Option<Picture>,
    logo_of: Option<Option<String>>,
    talk: Talk,
    crew: Crew,
    reel: Reel,
    shown: Shown,
    /// Tyle klatek jeszcze, bo miejsca elementów są znane dopiero po ułożeniu.
    settle: u8,
    /// Sekundy od 1970 roku; próby podają tu swój czas.
    pub clock: fn() -> i64,
}

/// Dlaczego nie ma agentów: krótko, co można zrobić i o czym trzeba wiedzieć.
struct Why {
    title: &'static str,
    text: String,
    risk: bool,
}

fn risk() -> &'static str {
    pick(
        "Zanim to włączysz: od tej chwili temu agentowi może wydawać polecenia każdy program uruchomiony na Twoim koncie na tym komputerze, nie tylko Dockyard. Wybór należy do Ciebie, a bez tego widget nadal pokazuje, czy OpenBot działa.",
        "Before you turn it on: from then on every program running under your account on this computer can give orders to that agent, not only Dockyard. The choice is yours, and without it the widget still shows whether OpenBot is running.",
    )
}

fn why(bot: &Bot) -> Option<Why> {
    let say = |title, text: &str| Some(Why { title, text: text.into(), risk: false });
    if bot.server {
        return distant(bot);
    }
    if !bot.installed {
        return say(pick("Nie ma go na tym komputerze", "It is not on this computer"), pick("OpenBot to osobny program z zespołem agentów AI. Gdy go zainstalujesz, zobaczysz tu, czy działa i co jego agenci mają w planach.", "OpenBot is a separate program with a team of AI agents. Once you install it, you will see here whether it is running and what its agents have planned."));
    }
    if !bot.running {
        return say("", pick("Jego agenci czekają, aż go uruchomisz.", "Its agents are waiting for you to start it."));
    }
    if !bot.scripts || bot.trouble == Some(Trouble::NotAllowed) {
        return Some(Why { title: pick("OpenBot nie pokazuje swoich agentów", "OpenBot does not show its agents"), text: words::how().into(), risk: true });
    }
    match bot.trouble {
        Some(Trouble::NoNode) => say(pick("Lista agentów wymaga Node.js", "The list of agents needs Node.js"), pick("OpenBot podaje ją poleceniem, które działa tylko z Node.js 18 lub nowszym. Zainstaluj go ze strony nodejs.org i uruchom Dockyard jeszcze raz.", "OpenBot gives it through a command that works only with Node.js 18 or newer. Install it from nodejs.org and start Dockyard again.")),
        Some(Trouble::Closed) => Some(Why {
            title: pick("OpenBot nie podaje teraz listy agentów", "OpenBot is not giving its list of agents now"),
            text: format!("{} {}", pick("Może dopiero się uruchamia, a może żaden agent na to nie pozwala.", "It may still be starting, or no agent allows it."), words::how()), risk: true,
        }),
        Some(Trouble::Silent) => say(pick("OpenBot nie odpowiedział na czas", "OpenBot did not answer in time"), pick("Dockyard zapyta jeszcze raz.", "Dockyard will ask again.")),
        Some(Trouble::Unclear) => say(pick("Nie da się odczytać listy agentów", "The list of agents cannot be read"), pick("Zaktualizuj OpenBota i Node.js. Jeśli to nie pomoże, trzeba poczekać na nowszy Dockyard.", "Update OpenBot and Node.js. If that does not help, wait for a newer Dockyard.")),
        _ if bot.agents.is_some() => None,
        _ => say("", pick("Sprawdzam agentów…", "Checking the agents…")),
    }
}

/// To samo o OpenBocie na serwerze.
fn distant(bot: &Bot) -> Option<Why> {
    let say = |title, text: String| Some(Why { title, text, risk: false });
    let again = pick("W ustawieniach widgetu, pod zębatką, rozłącz serwer i wklej nowy adres i klucz.", "In the widget settings, under the gear, disconnect the server and paste a new address and key.");
    match bot.trouble {
        Some(Trouble::Refused) => say(pick("Serwer nie przyjmuje klucza", "The server does not accept the key"), format!("{} {again}", pick("Pewnie ktoś go unieważnił w OpenBocie.", "Someone probably revoked it in OpenBot."))),
        Some(Trouble::NotAllowed) => say(pick("Klucz nie obejmuje już żadnego agenta", "The key no longer covers any agent"), format!("{} {again}", pick("Utwórz w OpenBocie nowe połączenie i zaznacz agentów.", "Make a new connection in OpenBot and select the agents."))),
        Some(Trouble::Away) => say(pick("Serwer nie odpowiada", "The server does not answer"), pick("Może jest wyłączony albo nie ma internetu. Dockyard zapyta jeszcze raz.", "It may be off, or there is no internet. Dockyard will ask again.").into()),
        Some(_) => say(pick("Nie da się odczytać listy agentów", "The list of agents cannot be read"), pick("Sprawdź w OpenBocie, czy połączenie ma uprawnienie „Tasks”, i zaktualizuj OpenBota na serwerze.", "Check in OpenBot that the connection has the Tasks permission, and update OpenBot on the server.").into()),
        None if bot.agents.is_some() => None,
        None => say("", pick("Łączę z serwerem…", "Connecting to the server…").into()),
    }
}

fn agent_id(id: &str) -> Id {
    ("openbot-agent", id).into()
}

/// Szerokość karty bez krawędzi.
fn inner(cx: &Cx) -> f32 {
    cx.size.w - 2.0 * ROOM.0 - 2.0
}

/// Zdanie pod listą.
fn note(cx: &Cx, words: &str) -> Node<Msg> {
    column([pretty(cx, text(words).font(12.0, 400).line(16.8).lines(0).ink(theme::now().muted), inner(cx) - 36.0)]).pad(Edges::css(2.0, 18.0, 4.0, 18.0)).role(Role::Item(false), words)
}

fn small(words: String) -> Node<Msg> {
    text(words).font(12.0, 400).line(16.2).ink(theme::now().muted).margin(Edges::css(2.0, 0.0, 0.0, 0.0))
}

impl Card {
    /// Zaraz potem program podaje to, co już wie: `set`, `unread`, `chats` i `programs`.
    pub fn new(tell: Tell<Act>) -> Self {
        Card {
            frame: Frame::hugging(), tell, bot: None, unread: Vec::new(), chats: Chats::default(), install: Install::default(), logo: None, logo_of: None, talk: Talk::default(), crew: Crew::default(), reel: Reel::default(),
            shown: Shown::default(), settle: 2, clock: words::now,
        }
    }

    /// Niewysłane wiadomości, żeby okienko zrobione od nowa mogło je przejąć.
    pub fn drafts(&mut self) -> HashMap<String, String> {
        self.talk.drafts()
    }
    pub fn with(self, drafts: HashMap<String, String>) -> Self {
        Card { talk: self.talk.with(drafts), ..self }
    }

    fn act(&self, act: Act) {
        (self.tell)(act);
    }
    fn renew(&mut self, cx: &mut Cx) {
        self.settle = 2;
        cx.redraw();
    }

    /* ---- co mówi program ---- */

    /// `openbot_state` i zdarzenie `openbot`. `None`: jeszcze nic nie wiadomo.
    pub fn set(&mut self, bot: Option<Bot>, cx: &mut Cx) {
        self.bot = bot;
        if let Some(bot) = &self.bot {
            let version = bot.installed.then(|| bot.version.clone().unwrap_or_default());
            if self.logo_of.as_ref() != Some(&version) {
                self.logo = None;
                if version.is_some() {
                    self.act(Act::Icon);
                }
                self.logo_of = Some(version);
            }
            if !bot.server {
                self.back(cx); // rozłączono serwer
            }
        }
        self.renew(cx);
    }
    /// `openbot_unread` i zdarzenie `openbot-unread`: kto odpowiedział, a nikt tego jeszcze nie widział.
    pub fn unread(&mut self, unread: Vec<String>, cx: &mut Cx) {
        self.unread = unread;
        self.renew(cx);
    }
    /// `openbot_chats` i zdarzenie `openbot-chats`.
    pub fn chats(&mut self, chats: Chats, cx: &mut Cx) {
        self.chats = chats;
        self.renew(cx);
    }
    /// `install_state` i zdarzenie `install`.
    pub fn programs(&mut self, all: Vec<Program>, cx: &mut Cx) {
        self.install.set(all, cx.now);
        self.renew(cx);
    }
    /// Odpowiedź na `openbot_about`: pasek i karteczka otwierają okienko od razu na rozmowie.
    pub fn about(&mut self, id: Option<String>, cx: &mut Cx) {
        if !self.frame.is_open() {
            return;
        }
        match id.filter(|_| self.bot.as_ref().is_some_and(|bot| bot.server)) {
            Some(id) => self.talk.open(&id, true, cx, &self.tell),
            None => self.back(cx),
        }
        self.renew(cx);
    }
    /// Odpowiedź na `openbot_icon`. Bez niej zostaje nasz rysunek.
    pub fn icon(&mut self, icon: Option<Picture>, cx: &mut Cx) {
        self.logo = icon.filter(|_| matches!(self.logo_of, Some(Some(_))));
        cx.redraw();
    }
    /// Zdarzenie `openbot-talk`: zmieniła się rozmowa z tym agentem, a z pustym napisem każda.
    pub fn changed(&mut self, agent: &str) {
        if self.frame.is_open() && (agent.is_empty() || self.talk.agent() == Some(agent)) {
            self.talk.read(&self.tell);
        }
    }
    /// Odpowiedź na `Act::Talk` z tym numerem.
    pub fn talk(&mut self, turn: u32, whole: Whole, cx: &mut Cx) {
        self.talk.set(turn, whole);
        self.renew(cx);
    }
    /// Jak skończyło się polecenie. Słowa odmowy są takie, jakie podał program.
    pub fn answer(&mut self, act: &Act, result: Result<(), String>, cx: &mut Cx) {
        match (act, result) {
            (Act::Install, Err(why)) => self.install.refused(NAME, why),
            (_, result) => self.talk.answer(act, result),
        }
        self.renew(cx);
    }

    /// Zamyka rozmowę i oddaje klawiaturę karcie tego agenta na liście.
    fn back(&mut self, cx: &mut Cx) {
        if let Some(id) = self.talk.close(&self.tell) {
            cx.focus(agent_id(&id));
        }
    }

    /* ---- obraz ---- */

    fn header(&mut self, cx: &mut Cx) -> Node<Msg> {
        let (theme, bot) = (theme::now(), self.bot.as_ref());
        let alive = words::alive(bot);
        let over_all = cx.hovered("openbot-head");
        let gone = cx.since("openbot-wave", usize::from(over_all)).filter(|gone| over_all && *gone < 800.0 && !cx.still);
        let lit = 0.5 + 0.5 * cx.on("openbot-running", alive, over(200.0, PLAIN));
        let sign = match &self.logo {
            Some(logo) => {
                let near = cx.on("openbot-lean", over_all, over(300.0, EASE));
                let image = blank().size(42.0, 42.0).round(13.0).clip().kid(picture(logo.clone(), 42.0, 42.0).at(0.0, 0.0));
                blank().size(42.0, 42.0).kid(image.at(0.0, 0.0).mat(Mat::turn(-6.0 * near).then(&Mat::scale(1.0 + 0.06 * near, 1.0 + 0.06 * near))).layer())
            }
            None => {
                let mut robot = icon(SIGN, 27.0).stroke(1.35).at(7.5, 7.5).opacity(lit).layer();
                if let Some(gone) = gone {
                    cx.soon();
                    let gone = gone as f32;
                    let lid = keys((gone - 100.0) / 700.0, &[(0.2, 0.1), (0.4, 1.0), (0.6, 0.1)], PLAIN, 1.0);
                    let nod = keys(gone / 600.0, &[(0.4, -1.3)], EASE, 0.0);
                    robot = robot.part(part("eyes").mat(Mat::scale(1.0, lid).around(canvas::geom::pt(10.0, 11.05)))).part(part("mast").mat(Mat::shift(0.0, nod)));
                }
                blank().size(42.0, 42.0).round(13.0).fill(theme.raised).kid(robot)
            }
        };
        // Ta sama kropka co na pasku.
        let dot = alive.then(|| blank().size(16.0, 16.0).round(8.0).fill(theme.solid).place(Place { r: Some(-4.5), b: Some(-4.5), ..Place::default() }).kid(blank().size(11.0, 11.0).round(5.5).fill(theme.accent).at(2.5, 2.5)).layer());
        let count = bot.map_or(0, |bot| bot.agents().len());
        let state = [words::status(bot).to_owned(), if count > 0 { words::crew(count) } else { String::new() }].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", ");
        let names = column([text("OpenBot").font(15.0, 600).line(20.25), text(&state).font(12.0, 400).line(16.2).ink(theme.muted)]).flex().role(Role::Heading, format!("OpenBot, {state}").trim_end_matches(", "));
        let version = bot.filter(|bot| !bot.server).and_then(|bot| bot.version.as_deref()).filter(|version| !version.is_empty());
        let version = version.map(|version| row([text(version).font(12.0, 400).line(21.0).tabular().ink(theme.muted)]).pad(Edges::sides(0.0, 9.0)).round(10.5).fill(theme.raised).shrink(0.0).own(Side::Start).margin(Edges::css(1.0, 0.0, 0.0, 0.0)));
        let setup = gear(cx, "openbot-setup", pick("Ustawienia widgetu", "Widget settings"), Msg::Act(Act::Settings));
        row([sign.kids(dot), names]).kids(version).kid(setup).gap(12.0).pad(Edges::css(16.0, 16.0, 10.0, 16.0)).id("openbot-head")
    }

    /// Agent na liście. `first`: jego zadanie ruszy najwcześniej ze wszystkich.
    fn agent(&mut self, cx: &mut Cx, plan: &Plan, first: bool) -> Node<Msg> {
        let (theme, shown) = (theme::now(), &self.shown);
        let (id, now, server) = (agent_id(&plan.id), shown.now, shown.server);
        let news = shown.unread.contains(&plan.id);
        let does = if news { pick("nowa odpowiedź", "new answer").into() } else if server { words::state(plan.status, plan.since, now) } else { words::doing(plan.status, plan.since, now) };
        let loud = news || plan.status == Some(Status::NeedsPerson);
        let mut said = vec![plan.name.clone(), does.clone()];
        let face = self.crew.face(cx, id.of("face"), &Who { id: &plan.id, status: plan.status, dot: loud, hop: 0.0 }, 24.0, self.frame.is_open());
        // Także pusty odsuwa nazwę od brzegu.
        let does = text(does).font(12.0, if loud { 600 } else { 400 }).line(16.2).tabular().ink(if loud { theme.accent } else { theme.muted }).shrink(0.0);
        let head = row([face, text(&plan.name).font(14.0, 600).line(18.9).flex().id(id.of("name")).tip(&plan.name), does]).gap(9.0).margin(Edges { b: if server { 0.0 } else { 4.0 }, ..Edges::default() });
        let mut all = column([head]).pad(Edges::sides(10.0, 12.0)).round(16.0);
        for (at, (name, next)) in plan.active.iter().enumerate() {
            let time = next.map(|next| words::moment(next, now)).unwrap_or_default();
            said.push(format!("{name} {time}"));
            let near = first && at == 0 && next.is_some();
            let time = text(time).tabular().ink(if near { theme.accent } else { theme.muted }).shrink(0.0);
            all = all.kid(row([text(name).flex().id(id.of(at)).tip(name), time]).gap(12.0).pad(Edges::sides(3.0, 0.0)));
        }
        let mut under = Vec::new();
        if plan.unsure {
            under.push(pick("Nie udało się sprawdzić godzin", "The times could not be checked").to_owned());
        }
        if plan.paused > 0 {
            under.push(format!("{} {}", plan.paused, plural(plan.paused as u64, ["wstrzymane zadanie", "wstrzymane zadania", "wstrzymanych zadań"], ["paused routine", "paused routines"])));
        } else if plan.active.is_empty() && !server {
            under.push(pick("Nie ma zaplanowanych zadań", "No routines planned").to_owned());
        }
        said.extend(under.iter().cloned());
        all = all.kids(under.into_iter().map(small));
        if let Some(last) = shown.chats.lasts.get(&plan.id).filter(|_| server) {
            let words = if last.by == By::Person { format!("{}: {}", pick("Ty", "You"), last.text) } else { last.text.clone() };
            said.push(words.clone());
            // Lista pokazuje dwa wiersze, więc podział na akapity tylko by je zmarnował.
            let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
            let time = text(words::ago(last.at, now)).font(11.5, 400).line(16.1).tabular().ink(theme.muted).shrink(0.0);
            all = all.kid(row([text(words).font(12.5, 400).line(17.5).lines(2).ink(theme.muted).flex(), time]).align(Side::End).gap(12.0).margin(Edges::css(3.0, 0.0, 0.0, 0.0)).pad(Edges { b: 1.0, ..Edges::default() }));
        }
        let name = said.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", ");
        // Agent z serwera przyjmuje stąd polecenia, więc cała karta jest przyciskiem.
        if server {
            let hovered = cx.hovered(id);
            all.fill(cx.tint(id.of("fill"), if hovered { theme.raised } else { theme.shade }, over(140.0, PLAIN))).id(id).click(Msg::Agent(plan.id.clone())).role(Role::Button, name)
        } else {
            all.fill(theme.shade).id(id).role(Role::Item(false), name)
        }
    }

    fn list(&mut self, cx: &mut Cx) -> Node<Msg> {
        let over_all = cx.hovered(LIST);
        self.crew.begin(cx, over_all);
        let list = std::mem::take(&mut self.shown.list);
        // Wyróżniony jest najbliższy termin, a na górze stoją ci, co czekają albo pracują.
        let nearest = words::is_sure(&list).then(|| list[0].id.clone());
        let cards: Vec<_> = words::by_urgency(list.clone()).iter().map(|plan| self.agent(cx, plan, nearest.as_ref() == Some(&plan.id))).collect();
        self.shown.list = list;
        self.reel.node(cx, LIST.into(), column([column(cards).gap(8.0).pad(Edges::css(0.0, 12.0, 12.0, 12.0))]).follow(), Msg::Roll)
    }

    fn reason(&self, cx: &Cx, why: Why) -> Node<Msg> {
        let theme = theme::now();
        let mut all = column([]).pad(Edges::css(2.0, 18.0, 6.0, 18.0));
        if !why.title.is_empty() {
            all = all.kid(text(why.title).font(13.0, 600).line(17.55).lines(0));
        }
        all = all.kid(pretty(cx, text(&why.text).line(18.85).lines(0).ink(theme.muted), inner(cx) - 36.0).margin(Edges::css(4.0, 0.0, 0.0, 0.0)));
        if why.risk {
            all = all.kid(column([pretty(cx, text(risk()).line(18.85).lines(0), inner(cx) - 48.0)]).pad(Edges::sides(10.0, 12.0)).margin(Edges::css(11.0, -6.0, 4.0, -6.0)).round(14.0).fill(theme.shade));
        }
        all.role(Role::Item(false), [why.title, &why.text, if why.risk { risk() } else { "" }].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(". "))
    }

    /// Szeroki guzik na dole.
    fn wide(cx: &mut Cx, id: &str, words: &str, name: &str, main: bool, click: Option<Msg>) -> Node<Msg> {
        let (id, theme) = (Id::from(id), theme::now());
        let hovered = click.is_some() && cx.hovered(id);
        let near = cx.on(id.of("near"), hovered, over(140.0, PLAIN));
        let (fill, ink) = if main { (theme.primary, theme.on_primary) } else { (theme.raised, theme.text) };
        let words = text(words).font(13.0, if main { 600 } else { 400 }).line(17.55).text_align(Align::Center).flex();
        row([words]).pad(Edges::sides(9.0, 16.0)).round(18.0).fill(fill).ink(ink).id(id).opacity(if click.is_some() { 1.0 - 0.12 * near } else { 0.55 }).role(Role::Button, name).with(click, |node, click| node.click(click))
    }

    /// Wszystko poza rozmową. Bez stanu programu niczego się nie twierdzi.
    fn body(&mut self, cx: &mut Cx) -> Vec<Node<Msg>> {
        let mut all = vec![self.header(cx)];
        let Some(bot) = self.bot.clone() else {
            all.push(blank().h(20.0));
            return all;
        };
        let some = !bot.agents().is_empty();
        if some {
            all.push(self.list(cx));
            if bot.server && self.chats.allowed == Some(false) {
                all.push(column([hint(cx, inner(cx) - 24.0, Msg::Act(Act::Settings))]).pad(Edges::css(0.0, 12.0, 4.0, 12.0)));
            } else if bot.server {
                all.push(note(cx, pick("Kliknij agenta, żeby do niego napisać. Serwer mówi tylko, kto pracuje, a nie co jest w planach.", "Click an agent to write to it. The server tells only who is working, not what is planned.")));
            } else {
                all.push(note(cx, pick("Widać tu tylko agentów z włączonymi „Lokalnymi skryptami”.", "Only agents with Local scripts turned on are shown here.")));
                if bot.trouble.is_none() && bot.agents().iter().all(|agent| agent.status.is_none()) {
                    all.push(note(cx, pick("Co każdy z nich teraz robi, mówi OpenBot 0.96.6 lub nowszy.", "What each of them is doing now is told by OpenBot 0.96.6 or newer.")));
                }
            }
        }
        all.extend(why(&bot).map(|why| self.reason(cx, why)));
        let wide = inner(cx) - 36.0;
        all.extend(self.install.progress(cx, NAME, wide, 0.0, false).map(|going| column([going]).pad(Edges::css(4.0, 18.0, 6.0, 18.0))));
        let wanted = !bot.installed && !bot.server && self.install.step(NAME, false) == Some(Offer::Install);
        let get = wanted.then(|| self.install.dress(NAME, false, false)).flatten();
        let state = self.install.state(NAME);
        if get.is_some() && state.is_none() {
            all.push(column([text(terms()).font(11.5, 400).line(16.1).lines(0).text_align(Align::Center).ink(theme::now().muted)]).pad(Edges::css(0.0, 20.0, 4.0, 20.0)).role(Role::Item(false), terms()));
        }
        // Na serwer nie da się stąd wejść.
        let main = (bot.installed || !bot.server).then(|| {
            let (words, act) = if bot.installed { (pick("Otwórz OpenBota", "Open OpenBot"), Act::Open) } else { (pick("Zobacz OpenBota na GitHubie", "See OpenBot on GitHub"), Act::Home) };
            Self::wide(cx, "openbot-main", words, words, get.is_none(), Some(Msg::Act(act)))
        });
        let get = get.map(|get| Self::wide(cx, "openbot-get", &get.words, &get.name, true, (!get.busy).then_some(Msg::Act(Act::Install))).tip(get.tip));
        all.push(column(get.into_iter().chain(main)).gap(7.0).pad(Edges::css(8.0, 12.0, 12.0, 12.0)));
        all
    }
}

impl Popup for Card {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
    fn opened(&mut self, cx: &mut Cx) {
        self.reel.top();
        self.act(Act::About);
        self.act(Act::Faces);
        self.act(Act::Check);
        self.act(Act::Programs);
        self.renew(cx);
    }
    fn closed(&mut self, _: &mut Cx) {
        self.crew.sleep();
        self.talk.sleep();
    }
}

impl View for Card {
    type Msg = Msg;

    fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
        cx.ink = theme::now().text;
        self.install.tick(cx);
        if self.settle > 0 {
            self.settle -= 1;
            cx.soon();
        }
        let now = (self.clock)();
        // Terminy mijają, ale tylko wtedy, gdy ktoś patrzy.
        if self.frame.is_open() && self.bot.is_some() {
            cx.later(20_000.0);
        }
        // Lista nie zmienia się pod wciśniętym przyciskiem, bo kliknięcie by przepadło.
        if !self.shown.list.iter().any(|plan| cx.held(agent_id(&plan.id))) || self.bot.as_ref().is_none_or(|bot| bot.agents().is_empty()) {
            self.shown = Shown { list: words::plans(self.bot.as_ref(), now), unread: self.unread.clone(), chats: self.chats.clone(), server: self.bot.as_ref().is_some_and(|bot| bot.server), now };
        }
        let agent = self.talk.agent().and_then(|id| self.bot.as_ref()?.agents().iter().find(|agent| agent.id == id)).cloned();
        let talk = self.talk.node(cx, agent.as_ref(), now, self.frame.is_open());
        // Rozmowa zajmuje całe okno, a reszta tylko tyle, ile potrzebuje.
        self.frame.hug = talk.is_none();
        let all = match talk {
            Some(talk) => vec![talk.map(Msg::Talk)],
            None => self.body(cx),
        };
        let all = all.into_iter().map(|kid| self.frame.enter(cx, kid)).collect();
        self.frame.node(cx, all)
    }

    fn update(&mut self, message: Msg, cx: &mut Cx) {
        match message {
            Msg::Act(act) => self.act(act),
            Msg::Agent(id) => self.talk.open(&id, false, cx, &self.tell),
            Msg::Roll(roll) => return self.reel.update(cx, LIST.into(), roll),
            Msg::Talk(talk::Msg::Back) => self.back(cx),
            Msg::Talk(message) => self.talk.update(message, cx, &self.tell),
        }
        self.settle = 2;
    }

    fn key(&mut self, key: Key, cx: &mut Cx) -> bool {
        if let Key::Down(ESCAPE, _) = key {
            if self.talk.escapes() { self.back(cx) } else { self.act(Act::Close) }
            self.renew(cx);
            return true;
        }
        self.talk.key(&key, cx)
    }

    fn focused(&mut self, id: Id, _: &mut Cx) {
        if self.talk.agent().is_some() { self.talk.focused(id) } else { self.reel.show(id) }
    }
}

#[cfg(test)]
mod tests;
