//! Dział Program: start z Windows, język, aktualizacja i zamknięcie Dockyard.

use super::{
    bits::{self, line, Line, Sure, Tone, Turns, READ},
    desk::Desk,
    news::{self, News, Past, Story},
    parts::Part,
    Ask, Section,
};
use crate::{
    choice::{self, item, Choice},
    reel::{Reel, Roll},
    theme,
};
use canvas::{
    geom::Rect,
    node::{text, Id, Node, Role},
    stage::{Cx, Key},
};
use serde::Deserialize;
use words::{pick, say};

/// Prośby tylko tego działu.
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// Sprawdza, czy jest nowa wersja (`update_check`). Koniec, także udany, do `Window::answered`.
    Check,
    /// Pobiera i uruchamia nową wersję (`update_install`). Koniec do `Window::answered`.
    Install,
    /// Zmienia język (`language_set`: `system`, `pl`, `en`). Odmowa do `Window::answered`; po zmianie okno trzeba narysować od nowa.
    Language(String),
    /// Zamyka Dockyard (`quit`). Odmowa do `Window::answered`.
    Quit,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Point(bool),
    Autostart,
    Language(choice::Msg),
    Renew,
    About,
    Older,
    Notes(Roll),
    Leave,
    Away,
}

/// Bajty. Gdy `done` dojdzie do `total`, zostaje sprawdzenie pliku i podmiana.
#[derive(Clone, Copy, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Busy {
    pub done: f64,
    pub total: f64,
}

/// Stan aktualizacji (`update_state` i zdarzenie `update`).
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Edition {
    pub version: String,
    pub available: Option<News>,
    /// Od uruchomienia udało się choć raz sprawdzić.
    pub checked: bool,
    pub busy: Option<Busy>,
    pub trouble: Option<String>,
}

const NOTES: &str = "opis wydań";
const RENEW: &str = "aktualizuj";
const LEAVE: &str = "zamknij Dockyard";

pub struct Page {
    tongue: Choice,
    edition: Option<Edition>,
    turns: Turns,
    /// Kliknięte, a odpowiedzi jeszcze nie ma.
    waiting: bool,
    /// Co mówi guzik i od kiedy. Bez tego „Sprawdź” zmienia się w „Zaktualizuj” pod palcem.
    label: Option<(bool, f64)>,
    /// Opis jest rozwinięty.
    open: bool,
    older: bool,
    /// O których wersjach jest opis, o który już poproszono.
    told: Option<(String, Option<String>)>,
    stories: (Vec<Story>, Vec<Story>),
    offset: i64,
    reel: Reel,
    leave: Sure,
}

impl Default for Page {
    fn default() -> Self {
        let mut tongue = Choice::new(pick("Język", "Language"));
        tongue.fill(vec![item("system", pick("Jak w Windows", "Same as Windows")), item("pl", "Polski"), item("en", "English")]);
        Page { tongue, edition: None, turns: Turns::default(), waiting: false, label: None, open: false, older: false, told: None, stories: Default::default(), offset: 0, reel: Reel::default(), leave: Sure::default() }
    }
}

impl Page {
    /// Pokazuje, co nowego po aktualizacji.
    pub fn greet(&mut self) {
        self.open = true;
    }

    /// Odpowiedź na `Ask::Update`; `None`, gdy się nie udało. Starsza od ostatniego zdarzenia niczego już nie zmieni.
    pub fn edition(&mut self, edition: Option<Edition>) {
        if self.turns.answer() {
            self.edition = edition;
        }
    }
    /// Program sam powiedział o zmianie (`update`).
    pub fn told(&mut self, edition: Edition) {
        self.turns.event();
        self.edition = Some(edition);
    }
    /// Opisy zainstalowanych wydań (`update_history`); przy kłopocie pusta lista.
    pub fn history(&mut self, kept: Vec<Past>) {
        if let Some(edition) = &self.edition {
            self.stories = news::stories(edition.available.as_ref(), &edition.version, &kept, self.offset);
        }
    }
    /// Wybrany język: `system`, `pl` albo `en`.
    pub fn language(&mut self, chosen: &str) {
        self.tongue.set(chosen);
    }

    /// Pyta o aktualizację.
    pub(super) fn ask(&mut self, desk: &mut Desk) {
        self.turns.ask();
        desk.tell(super::Act::Ask(Ask::Update));
    }
    /// Czeka nowa wersja.
    pub(super) fn waits(&self) -> bool {
        self.edition.as_ref().is_some_and(|edition| edition.available.is_some())
    }

    fn renewal(&mut self, cx: &mut Cx, desk: &mut Desk) -> Option<Line<Msg>> {
        let edition = self.edition.clone().filter(|edition| !edition.version.is_empty())?;
        let Edition { version, available, checked, busy, trouble } = &edition;
        let status = match (busy, available) {
            (Some(busy), _) if busy.done < busy.total => format!("{} {}%", pick("Pobieram…", "Downloading…"), (100.0 * busy.done / busy.total).floor()),
            (Some(_), _) => pick("Uruchamiam nową wersję…", "Starting the new version…").into(),
            (None, Some(news)) => say!("Czeka wersja {}", "Version {} is waiting", news.version),
            _ if self.waiting => pick("Sprawdzam…", "Checking…").into(),
            _ if *checked && trouble.is_none() => say!("Masz najnowszą wersję {version}", "You have the latest version {version}"),
            _ => say!("Masz wersję {version}", "You have version {version}"),
        };
        let new = available.is_some();
        self.label = match self.label {
            Some((was, since)) if was == new => Some((was, since)),
            Some(_) => Some((new, cx.now)),
            None => Some((new, f64::NEG_INFINITY)),
        };
        let part = busy.map(|busy| (busy.done / if busy.total > 0.0 { busy.total } else { 1.0 }) as f32);
        let mut line = line("aktualizacja", r#"<path d="M10 3.5v8.7M6.4 8.8l3.6 3.6 3.6-3.6M4 16h12"/>"#, pick("Aktualizacja", "Update"), status).part(part);
        if busy.is_none() {
            let about = bits::button(cx, "co nowego", pick("Co nowego", "What's new"), Tone::Quiet, Some(Msg::About));
            let renew = bits::button(cx, RENEW, if new { pick("Zaktualizuj", "Update") } else { pick("Sprawdź", "Check") }, if new { Tone::Main } else { Tone::Quiet }, (!self.waiting).then_some(Msg::Renew));
            line = line.control(canvas::node::row([about, renew]).gap(6.0));
            if let Some(trouble) = trouble.as_ref().filter(|_| !self.waiting) {
                line = line.foot(text(trouble.clone()).font(11.5, 400).line(16.0).lines(0).ink(theme::now().danger).role(Role::Text, ""));
            }
        }
        if self.open {
            let about = (version.clone(), available.as_ref().map(|news| news.version.clone()));
            if self.told.as_ref() != Some(&about) {
                self.told = Some(about);
                desk.tell(super::Act::Ask(Ask::History));
            }
            let inside = news::node(cx, &self.stories, self.older, Msg::Older);
            line = line.foot(self.reel.node(cx, NOTES.into(), inside, Msg::Notes).max_h(295.0));
        }
        Some(line)
    }
}

impl Section for Page {
    type Msg = Msg;

    fn start(&mut self, desk: &mut Desk, _: &mut Cx) {
        desk.tell(super::Act::Ask(Ask::Language));
    }
    fn stop(&mut self, _: &mut Desk, _: &mut Cx) {
        self.leave.away();
        self.tongue.shut();
        self.label = None;
    }

    fn answered(&mut self, act: &super::Act, good: bool, desk: &mut Desk) {
        match act {
            super::Act::Program(Act::Check | Act::Install) => {
                self.waiting = false;
                self.ask(desk);
            }
            super::Act::Program(Act::Language(_)) if !good => desk.tell(super::Act::Ask(Ask::Language)),
            _ => {}
        }
    }

    fn update(&mut self, message: Msg, desk: &mut Desk, cx: &mut Cx) -> Option<super::Act> {
        let act = match message {
            Msg::Point(inside) => {
                desk.point(Part::Autostart, inside);
                return None;
            }
            Msg::Autostart => {
                desk.toggle(Part::Autostart);
                return None;
            }
            Msg::Language(message) => Act::Language(self.tongue.update(message, cx)?),
            Msg::Renew => {
                let (new, since) = self.label?;
                if self.waiting || cx.now - since < READ {
                    return None;
                }
                self.waiting = true;
                if new { Act::Install } else { Act::Check }
            }
            Msg::About => {
                self.open = !self.open;
                self.reel.top();
                return None;
            }
            Msg::Older => {
                self.older = !self.older;
                return None;
            }
            Msg::Notes(roll) => {
                self.reel.update(cx, NOTES.into(), roll);
                return None;
            }
            Msg::Leave => {
                if !self.leave.press(cx.now) {
                    return None;
                }
                Act::Quit
            }
            Msg::Away => {
                self.leave.away();
                return None;
            }
        };
        Some(super::Act::Program(act))
    }

    fn key(&mut self, key: &Key, desk: &mut Desk, cx: &mut Cx) -> bool {
        let told = self.tongue.key(key, cx);
        if let Some(language) = told.picked {
            desk.tell(super::Act::Program(Act::Language(language)));
        }
        told.used
    }
    fn focused(&mut self, id: Id, _: &mut Desk) {
        self.reel.show(id);
        if id != LEAVE.into() {
            self.leave.away();
        }
    }

    fn over(&mut self, cx: &mut Cx, _: &mut Desk, room: Rect) -> Option<Node<Msg>> {
        self.tongue.list(cx, room, Msg::Language)
    }

    fn node(&mut self, cx: &mut Cx, desk: &mut Desk, room: f32) -> Node<Msg> {
        self.offset = desk.offset;
        let autostart = desk.card(cx, Part::Autostart, Msg::Autostart, Msg::Point(true), Msg::Point(false));
        let tongue = self.tongue.button(cx, "lista języków", Msg::Language);
        let language = line("język", r#"<circle cx="10" cy="10" r="7"/><path d="M3 10h14M10 3c2.400 2 3.200 4.400 3.200 7s-.8 5-3.200 7c-2.400-2-3.200-4.400-3.200-7s.8-5 3.200-7Z"/>"#, pick("Język", "Language"), pick("Cały program, razem z asystentem", "The whole program, with the assistant")).control(tongue);
        let renewal = self.renewal(cx, desk);
        let sure = self.leave.asks();
        let about = if sure { pick("Na pewno? Kliknij jeszcze raz", "Are you sure? Click again") } else { pick("Wraca pasek Windows", "The Windows bar comes back") };
        let leave = line(LEAVE, bits::CROSS, pick("Zamknij Dockyard", "Close Dockyard"), about).press(Msg::Leave).sure(sure).watch(Msg::Away, Msg::Away);
        let all = [Some(autostart), Some(language), renewal, Some(leave)].into_iter().flatten().collect();
        bits::group(pick("Działanie", "Running"), bits::cards(cx, room, 340.0, all))
    }
}
