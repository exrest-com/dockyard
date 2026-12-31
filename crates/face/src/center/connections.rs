//! Dział Połączenia: z czym Dockyard wymienia dane. Kalendarz ma tu całą stronę, a pozostałe, które mają już swoją w Widgetach, mówią
//! tylko, jak jest, i prowadzą do niej.

pub mod calendars;

use super::{
    bits::{self, line},
    desk::Desk,
    follow::Secret,
    pages::{small, Pages},
    parts::Part,
    widgets::Music,
    Chapter, Section,
};
use crate::{
    limits::{Data, Maker},
    news,
    openbot::Bot,
};
use canvas::{
    node::{Id, Node, Role},
    stage::{Cx, Key},
};
use words::{pick, say};

/// O co dział pyta. Obok polecenia stoi to, w czym przychodzi odpowiedź; `None` w niej znaczy, że programu nie udało się zapytać.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Ask {
    /// `calendars_state`: `Said::Calendars` z tym samym numerem, także zdarzenie `calendars`, z zerem.
    Calendars,
    /// `openbot_server`: `Said::Server`.
    Server,
    /// `openbot_state`: `Said::Bot`.
    Bot,
    /// `github_news`: `Said::Github`.
    Github,
    /// `limits_state`: `Said::Limits`.
    Limits,
    /// `music_state`: `Said::Music`.
    Music,
}

/// Prośby tylko tego działu. Bez dopisku kończą się w `Window::answered`.
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    Ask(Ask, u32),
    /// Wczytuje wydarzenia, jeśli warto (`calendars_check`).
    Check,
    /// Łączy kalendarz (`calendars_add`, `address`). Adres jest jak hasło: nie wolno go zapisać ani wypisać. Odpowiedź: `Said::Added`.
    Add(Secret),
    /// Zmienia nazwę, kolor albo widoczność (`calendars_change`).
    Change { id: u8, change: calendars::Change },
    /// Odłącza kalendarz (`calendars_remove`).
    Remove(u8),
    /// Zaczyna logowanie w przeglądarce (`calendars_sign_in`).
    SignIn,
    /// Przerywa logowanie albo chowa wiadomość o nim (`calendars_sign_in_cancel`).
    CancelSignIn,
    /// Wylogowuje z Google (`calendars_sign_out`). Odpowiedź: `Said::SignedOut`.
    SignOut,
    /// Otwiera ustawienia Kalendarza Google (`calendars_google`).
    Google,
}

/// Co program mówi temu działowi.
#[derive(Clone, PartialEq, Debug)]
pub enum Said {
    Calendars(u32, Option<calendars::View>),
    /// Numer połączonego kalendarza albo powód odmowy.
    Added(Result<u8, String>),
    /// Czy Google potwierdził wylogowanie.
    SignedOut(Result<bool, String>),
    Server(Option<String>),
    Bot(Option<Bot>),
    Github(Option<news::Data>),
    Limits(Option<Data>),
    Music(Option<Music>),
}

/// Te, które mają stronę w Widgetach, i nazwa, pod którą ta strona się otwiera.
const LINKS: [(Part, &str); 4] = [(Part::Openbot, "openbot"), (Part::Github, "github"), (Part::Limits, "limits"), (Part::Music, "music")];

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Tab(usize),
    Hover(Option<usize>),
    Go(&'static str),
    Calendars(calendars::Msg),
}

/// Czy jest połączenie i jedno zdanie o nim.
type State = (bool, String);

#[derive(Default)]
pub struct Page {
    pages: Pages,
    calendars: calendars::Calendars,
    server: Option<Option<String>>,
    bot: Option<Option<Bot>>,
    github: Option<State>,
    limits: Option<State>,
    music: Option<State>,
    /// Kiedy przyprowadziła zębatka.
    led: Option<f64>,
}

fn name(at: usize) -> &'static str {
    match at {
        0 => "OpenBot",
        1 => "GitHub",
        2 => pick("Konta AI", "AI accounts"),
        _ => pick("Odtwarzacz", "Player"),
    }
}

fn about(at: usize) -> &'static str {
    match at {
        0 => pick("Agenci na pasku: co robią, rozmowa z nimi i karteczki", "Agents on the bar: what they do, talking to them and notes"),
        1 => pick("Zmiany w Twoich repozytoriach, tylko do odczytu", "Changes in your repositories, read only"),
        2 => pick("Ile zostało z limitów Claude, Codex i Gemini", "How much is left of the Claude, Codex and Gemini limits"),
        _ => pick("Utwór na pasku i sterowanie muzyką", "The track on the bar and music controls"),
    }
}

fn github(news: Option<news::Data>) -> State {
    let Some(news) = news.filter(|news| news.on) else { return (false, pick("Widget jest wyłączony", "The widget is off").into()) };
    match news.trouble {
        Some(trouble) => (false, match &*trouble.kind {
            "missing" => pick("Brak programu GitHub CLI", "GitHub CLI is missing").into(),
            "signedOut" => pick("GitHub CLI czeka na logowanie", "GitHub CLI is waiting to sign in").into(),
            "offline" => pick("Brak połączenia", "No connection").into(),
            _ => trouble.message,
        }),
        None if news.ready => (true, pick("Połączono przez GitHub CLI", "Connected through GitHub CLI").into()),
        None => (false, pick("Sprawdzam…", "Checking…").into()),
    }
}

fn accounts(data: Option<Data>) -> State {
    let there: Vec<Maker> = data.into_iter().flat_map(|data| data.sources).filter(|one| one.who.is_some() || one.usage.is_some()).map(|one| one.kind).collect();
    let all: Vec<String> = [Maker::Claude, Maker::Codex, Maker::Gemini].into_iter().filter_map(|kind| {
        let name = kind.names().0;
        match there.iter().filter(|one| **one == kind).count() {
            0 => None,
            1 => Some(name.into()),
            count => Some(format!("{name} ({count})")),
        }
    }).collect();
    if all.is_empty() { (false, pick("Nie połączono żadnego konta", "No account is connected").into()) } else { (true, format!("{}: {}", pick("Połączono", "Connected"), all.join(", "))) }
}

fn player(music: Option<Music>) -> State {
    match music.and_then(|music| music.places.into_iter().find(|place| place.id == music.place)) {
        Some(place) => (place.id == "aeri", format!("YouTube Music: {}", place.name)),
        None => (false, pick("Nie wybrano odtwarzacza", "No player is chosen").into()),
    }
}

impl Page {
    /// Odpowiedź programu albo zdarzenie.
    pub fn hear(&mut self, said: Said, desk: &mut Desk, cx: &mut Cx) {
        match said {
            Said::Calendars(turn, view) => self.calendars.hear(turn, view, desk, cx),
            Said::Added(answer) => self.calendars.added(answer, desk),
            Said::SignedOut(answer) => self.calendars.signed_out(answer, desk),
            Said::Server(host) => self.server = Some(host),
            Said::Bot(bot) => self.bot = Some(bot),
            Said::Github(news) => self.github = Some(github(news)),
            Said::Limits(data) => self.limits = Some(accounts(data)),
            Said::Music(music) => self.music = Some(player(music)),
        }
    }

    fn openbot(&self) -> Option<State> {
        let (server, bot) = (self.server.as_ref()?, self.bot.as_ref()?);
        Some(match server {
            Some(host) => (true, say!("Połączono z serwerem: {host}", "Connected to a server: {host}")),
            None if bot.as_ref().is_some_and(|bot| bot.installed) => (true, pick("OpenBot z tego komputera", "OpenBot from this computer").into()),
            None => (false, pick("Nie połączono", "Not connected").into()),
        })
    }
    fn states(&self) -> [Option<State>; 4] {
        [self.openbot(), self.github.clone(), self.limits.clone(), self.music.clone()]
    }
}

impl Section for Page {
    type Msg = Msg;

    fn start(&mut self, desk: &mut Desk, _: &mut Cx) {
        self.calendars.start(desk);
        for what in [Ask::Server, Ask::Bot, Ask::Github, Ask::Limits, Ask::Music] {
            desk.tell(super::Act::Connections(Act::Ask(what, 0)));
        }
    }
    fn stop(&mut self, desk: &mut Desk, _: &mut Cx) {
        self.calendars.stop(desk);
    }
    fn flush(&mut self, desk: &mut Desk, _: f64) {
        self.calendars.flush(desk);
    }
    fn answered(&mut self, act: &super::Act, good: bool, desk: &mut Desk) {
        if let super::Act::Connections(act) = act {
            self.calendars.answered(act, good, desk);
        }
    }

    fn node(&mut self, cx: &mut Cx, desk: &mut Desk, room: f32) -> Node<Msg> {
        let states = self.states();
        let page = match self.pages.at() {
            0 => {
                let called = self.led.is_some_and(|since| cx.now - since < bits::CALLED as f64);
                vec![self.calendars.node(cx, desk, room, called).map(Msg::Calendars)]
            }
            at => {
                let at = at - 1;
                let (part, to) = LINKS[at];
                let words = pick("Ustawienia", "Settings");
                let button = bits::button(cx, ("ustawienia połączenia", to), words, bits::Tone::Quiet, Some(Msg::Go(to))).role(Role::Button, format!("{words}: {}", name(at)));
                let state = states[at].as_ref().map_or(String::new(), |(_, words)| words.clone());
                vec![line(("połączenie", to), part.icon(), name(at), state).control(button).tile(cx), small(about(at), 7.0)]
            }
        };
        let mut tabs = vec![bits::Tab { name: pick("Kalendarz", "Calendar"), svg: Part::Calendar.icon(), on: self.calendars.some() }];
        tabs.extend(LINKS.iter().enumerate().map(|(at, (part, _))| bits::Tab { name: name(at), svg: part.icon(), on: states[at].as_ref().is_some_and(|(on, _)| *on) }));
        self.pages.node(cx, "połączenia", room, &tabs, page, Msg::Tab, Msg::Hover)
    }

    fn update(&mut self, message: Msg, desk: &mut Desk, cx: &mut Cx) -> Option<super::Act> {
        match message {
            Msg::Tab(at) => self.pages.open(at),
            Msg::Hover(at) => desk.hot = at.map(|at| if at == 0 { Part::Calendar } else { LINKS[at - 1].0 }),
            Msg::Go(to) => desk.go(Chapter::Widgets, to),
            Msg::Calendars(message) => self.calendars.update(message, desk, cx),
        }
        None
    }

    fn key(&mut self, key: &Key, desk: &mut Desk, cx: &mut Cx) -> bool {
        self.pages.key(key, cx) || self.pages.at() == 0 && self.calendars.key(key, desk, cx)
    }
    fn focused(&mut self, id: Id, _: &mut Desk) {
        self.calendars.away(Some(id));
    }

    fn lead(&mut self, at: &str, _: &mut Desk, cx: &mut Cx) -> Option<Id> {
        if at != "calendar" {
            return None;
        }
        self.pages.open(0);
        cx.focus_unseen(Id::from("połączenia").of(0usize));
        self.led = Some(cx.now);
        Some(self.calendars.spot())
    }
}

#[cfg(test)]
mod tests;

