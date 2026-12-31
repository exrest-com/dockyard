//! Centrum Dockyard: menu z działami, belka okna, podgląd pulpitu i strona wybranego działu.
//!
//! # Jak dołącza się dział
//!
//! Każdy dział to osobny plik w `center/` z trzema rzeczami:
//! * `Page` ze stanem działu; stoi w `Window` jako publiczne pole (`window.widgets`) i ma `Default`,
//! * `Msg`, czyli to, co się dzieje na jego elementach,
//! * `Act`, czyli prośby tylko tego działu, po jednej na polecenie programu; idą na zewnątrz jako `Act::Widgets(widgets::Act)`.
//!   Prośby wspólne (przełączniki, styl, notatka) są w `Act` tutaj.
//!
//! `Page` spełnia `Section`: `node` układa stronę szeroką na `room`, `update` odpowiada na wiadomość i może oddać jedną prośbę, a gdy
//! prośb jest więcej albo wychodzą z innego miejsca, dział woła `desk.tell`. Reszta metod ma puste treści.
//!
//! * **Stan z programu** przychodzi metodami `Page`, wołanymi wprost: `window.widgets.limits(...)`. Dział pyta o niego w `start`, czyli gdy
//!   ktoś zaczyna na niego patrzeć, a `stop` to koniec patrzenia (inny dział, okno zamknięte albo zminimalizowane).
//! * **Wspólny stan** jest w `Desk`: które części są włączone, na co ktoś wskazuje, styl i dopisek o kłopocie (`desk.note`). Karta części
//!   z przełącznikiem to `desk.card(cx, part, flip, enter, leave)`.
//! * **Kafelki, które prowadzą do stron**: `bits::tabs` rysuje rząd, `Page` pamięta wybrany, a pod rzędem stawia jego stronę w `bits::come`.
//!   Strzałki liczy `bits::tab_step`, a najechanie na kafelek ustawia `desk.hot`.
//! * **Zębatka z okienka** woła `lead("limits")`: dział otwiera swój kafelek i oddaje element, do którego trzeba przewinąć. Podświetla go
//!   `Line::called` albo `bits::calling`. Z jednego działu do drugiego prowadzi `desk.go(Chapter::Widgets, "github")`.
//! * **Listy i karty nad oknem** (`choice::Choice::list`) zwraca się w `over`, w pikselach okna.
//! * Przewijanie, tytuł na belce, podgląd, wejście strony i menu robi szkielet. Do elementu przewija `desk.show(id)`.
//!
//! Klocki do budowania stron są w `bits`, części i ich nazwy w `parts`, a lista rozwijana w `crate::choice`.
//!
//! # Co musi robić program
//!
//! Po utworzeniu okna oddaje `left` (to, co zostało w notatce), zanim je pokaże. O tym, czy ktoś okno widzi, mówi silnik (`watched`), także
//! tuż przed zamknięciem: wychodzi wtedy wszystko, co czekało na zapis.

pub mod assistant;
pub mod bits;
pub mod board;
pub mod connections;
pub mod desk;
pub mod fans;
pub mod follow;
pub mod hue;
pub mod look;
pub mod news;
pub mod overlays;
pub mod pages;
pub mod pad;
pub mod parts;
pub mod plan;
pub mod preview;
pub mod program;
pub mod sketch;
pub mod start;
pub mod style;
pub mod talk;
#[cfg(test)]
mod trial;
pub mod widgets;

use crate::{
    frame, keys,
    dock::{Group, Pin},
    launchpad::Grid,
    music::Track,
    reel::{Reel, Roll},
    sky::Weather,
    theme,
    time::Local,
    Tell,
};
use canvas::{
    color::{rgb, white},
    curve::{over, Curve, EASE, PLAIN},
    geom::{pt, Edges, Mat, Rect},
    gfx::Picture,
    node::{blank, column, icon, part, row, stack, text, Id, Node, Ring, Role},
    stage::{Cx, Key, View},
};
use desk::Desk;
use parts::{Part, Parts};
use serde::Deserialize;
use words::pick;

/// O co okno pyta, gdy ktoś zaczyna na nie patrzeć. Odpowiedź przychodzi do metody w nawiasie.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Ask {
    /// Które części są włączone: `center_state` (`parts`, także zdarzenie `parts`).
    Parts,
    /// Tapeta pod podgląd: `backdrop` (`backdrop`).
    Backdrop,
    /// Pogoda: `weather` (`weather`).
    Weather,
    /// Które zegary obciążenia widać: `gauges_state` (`gauges`).
    Gauges,
    /// Odtwarzacz: `music_state` (`music`, także zdarzenie `music`).
    Music,
    /// Zmiany w repozytoriach: `github_news` (`repo`, także zdarzenie `github-news`).
    News,
    /// Skróty na półce: `items` (`items`, także zdarzenie `items`).
    Items,
    /// Otwarte programy: `groups` (`groups`, także zdarzenie `groups`).
    Groups,
    /// Czy w Koszu coś jest: `trash_state` (`bin`, także zdarzenie `trash`).
    Trash,
    /// Co zostawiono na powrót okna: `left_note` (`left`).
    Left,
    /// Aktualizacja: `update_state` (`program.edition`, a zdarzenie `update` do `program.told`).
    Update,
    /// Opisy zainstalowanych wydań: `update_history` (`program.history`).
    History,
    /// Siatka Launchpada i miejsce zajęte przy krawędziach: `launchpad_grid_kept` (`pad::Pad::kept`).
    Grid,
    /// Wybrany język: `language_state` (`program.language`).
    Language,
}

/// Notatka na powrót okna (`leave_note`).
#[derive(Clone, PartialEq, Debug)]
pub enum Note {
    /// Otwarty dział: `{ section }`.
    Section(usize),
    /// Zębatka zaprowadziła już na miejsce: `{ at: null }`.
    Led,
    /// Nowości już pokazano: `{ news: false }`.
    Greeted,
}

/// Prośba do programu.
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    Ask(Ask),
    /// Włącza albo wyłącza część (`center_set`). Wynik do `Window::answered`.
    Set { part: Part, on: bool },
    /// Polecenie o stylach (`talk::Order` mówi, które). Odpowiedź, także odmowa, do `Window::styles`, w tej samej kolejności.
    Styles(talk::Order),
    /// Otwiera folder ze stylami (`styles_folder`).
    StylesFolder,
    /// Znak na przycisku Start (`start_sign`).
    Mark(&'static str),
    /// Program pyta o plik z obrazkiem, pomniejsza go przez `start::shrink` i zapisuje (`start_own`).
    OwnMark,
    /// Zapisuje siatkę Launchpada (`launchpad_grid`). Wynik do `pad::Pad::saved`.
    Grid(Grid),
    /// Zostawia notatkę (`leave_note`).
    Note(Note),
    Overlays(overlays::Act),
    Widgets(widgets::Act),
    Connections(connections::Act),
    Fans(fans::Act),
    Assistant(assistant::Act),
    Program(program::Act),
}

/// Co program mówi działowi: odpowiedzi na jego prośby i zdarzenia.
#[derive(Clone, PartialEq, Debug)]
pub enum Said {
    Widgets(widgets::Said),
    Connections(connections::Said),
    Fans(fans::Said),
    Assistant(assistant::Said),
}

/// Dział. Kolejność jest też jego numerem w notatce i w zdarzeniu `center-section`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Chapter {
    Look,
    Overlays,
    Widgets,
    Connections,
    Fans,
    Assistant,
    Program,
}

impl Chapter {
    pub const ALL: [Chapter; 7] = [Chapter::Look, Chapter::Overlays, Chapter::Widgets, Chapter::Connections, Chapter::Fans, Chapter::Assistant, Chapter::Program];

    pub fn name(self) -> &'static str {
        match self {
            Chapter::Look => pick("Wygląd", "Look"),
            Chapter::Overlays => pick("Nakładki", "Overlays"),
            Chapter::Widgets => pick("Widgety", "Widgets"),
            Chapter::Connections => pick("Połączenia", "Connections"),
            Chapter::Fans => pick("Wentylatory", "Fans"),
            Chapter::Assistant => pick("Asystent", "Assistant"),
            Chapter::Program => "Program",
        }
    }
    fn icon(self) -> &'static str {
        match self {
            Chapter::Look => r#"<path d="M10 3a7 7 0 1 0 0 14c1.4 0 1.9-.9 1.5-1.9-.5-1.3.2-2.4 1.6-2.4h1.5c1.5 0 2.4-1 2.4-2.6C17 6.1 13.9 3 10 3Z"/><circle cx="6.7" cy="9.8" r="1.1" fill="currentColor" stroke="none"/><circle cx="9.3" cy="6.5" r="1.1" fill="currentColor" stroke="none"/><circle cx="13" cy="7.5" r="1.1" fill="currentColor" stroke="none"/>"#,
            Chapter::Overlays => r#"<rect x="2.8" y="3.5" width="14.4" height="13" rx="2.4"/><path d="M6 13.3h8"/>"#,
            Chapter::Widgets => r#"<rect x="3" y="3" width="6" height="8" rx="1.7"/><rect x="11" y="3" width="6" height="4.6" rx="1.7"/><rect x="3" y="13" width="6" height="4" rx="1.7"/><rect x="11" y="9.6" width="6" height="7.4" rx="1.7"/>"#,
            Chapter::Connections => r#"<path d="M8.400 11.600a3.300 3.300 0 0 0 4.700 0l2.500-2.500a3.300 3.300 0 0 0-4.700-4.700l-1.300 1.300"/><path d="M11.600 8.400a3.300 3.300 0 0 0-4.700 0l-2.500 2.500a3.300 3.300 0 0 0 4.700 4.700l1.300-1.300"/>"#,
            Chapter::Fans => r#"<circle cx="10" cy="10" r="1.6"/><path d="M10 8.4c-1.6-1.7-1.7-5 .6-5.3 2.500-.3 2.800 3.300.9 5.600M11.400 10.800c2.300-.5 5.100 1.100 4.200 3.200-1 2.300-4.300.8-5.300-2M8.600 10.800c-.7 2.200-3.500 3.900-4.900 2.100-1.500-2 1.400-4.100 4.300-3.500"/>"#,
            Chapter::Assistant => Part::Assistant.icon(),
            Chapter::Program => Part::Autostart.icon(),
        }
    }
    /// Stoi nad nim podgląd pulpitu.
    fn stage(self) -> bool {
        !matches!(self, Chapter::Fans | Chapter::Assistant)
    }
    /// Gdzie są ustawienia tego, z czego okienka przyszła zębatka.
    pub fn home(at: &str) -> Option<Chapter> {
        match at {
            "calendar" => Some(Chapter::Connections),
            "voice" => Some(Chapter::Assistant),
            "github" | "music" | "limits" | "openbot" | "notices" => Some(Chapter::Widgets),
            _ => None,
        }
    }
    fn button(self) -> Id {
        Id::from("dział").of(self as usize)
    }
}

/// Strona działu.
#[allow(unused_variables)]
pub trait Section {
    type Msg: Clone + 'static;
    /// Treść strony szerokiej na `room`. Wołane w każdej klatce, w której dział widać.
    fn node(&mut self, cx: &mut Cx, desk: &mut Desk, room: f32) -> Node<Self::Msg>;
    fn update(&mut self, message: Self::Msg, desk: &mut Desk, cx: &mut Cx) -> Option<Act>;
    /// To, co leży nad całym oknem, na przykład rozwinięta lista. `room` to miejsce na nią w pikselach okna.
    fn over(&mut self, cx: &mut Cx, desk: &mut Desk, room: Rect) -> Option<Node<Self::Msg>> {
        None
    }
    /// Klawisz, zanim dostaną go Tab, Enter i podgląd. Zwraca, czy coś z nim zrobiono.
    fn key(&mut self, key: &Key, desk: &mut Desk, cx: &mut Cx) -> bool {
        false
    }
    /// Klawiatura doszła do tego elementu. Lista przewija się do niego sama.
    fn focused(&mut self, id: Id, desk: &mut Desk) {}
    /// Zębatka z okienka: otwiera stronę `at` i oddaje element, który trzeba pokazać.
    fn lead(&mut self, at: &str, desk: &mut Desk, cx: &mut Cx) -> Option<Id> {
        None
    }
    /// Ktoś zaczyna patrzeć: pora zapytać program o stan.
    fn start(&mut self, desk: &mut Desk, cx: &mut Cx) {}
    /// Nikt już nie patrzy.
    fn stop(&mut self, desk: &mut Desk, cx: &mut Cx) {}
    /// Pokazuje się inny dział; woła się po `stop`.
    fn leave(&mut self, desk: &mut Desk, cx: &mut Cx) {}
    /// Ktoś wybrał w menu ten dział jeszcze raz.
    fn again(&mut self, desk: &mut Desk, cx: &mut Cx) {}
    /// Wysyła od razu to, co czeka na swoją porę: okno zaraz może zniknąć.
    fn flush(&mut self, desk: &mut Desk, now: f64) {}
    /// Jak poszła prośba tego działu: program podaje to w `Window::answered`. Dopisek o odmowie stoi już w `desk.note`.
    fn answered(&mut self, act: &Act, good: bool, desk: &mut Desk) {}
    /// Styl zmienił ktoś inny, na przykład asystent.
    fn outrun(&mut self, desk: &mut Desk, cx: &mut Cx) {}
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Go(Chapter),
    Frame(frame::Act),
    Roll(Roll),
    Stage(preview::Msg),
    Look(look::Msg),
    Overlays(overlays::Msg),
    Widgets(widgets::Msg),
    Connections(connections::Msg),
    Fans(fans::Msg),
    Assistant(assistant::Msg),
    Program(program::Msg),
}

/// To, co zostało w notatce okna (`left_note`).
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Left {
    pub section: Option<usize>,
    /// Czyje ustawienia pokazać.
    pub at: Option<String>,
    /// Po aktualizacji: pokazać, co nowego.
    pub news: bool,
}

const LIST: &str = "strona działu";
/// Szerokość menu.
const MENU: f32 = 206.0;

pub struct Window {
    tell: Tell<Act>,
    clock: fn() -> (i64, i64),
    chapter: Chapter,
    desk: Desk,
    preview: preview::Preview,
    reel: Reel,
    /// Notatka już przyszła, więc wiadomo, który dział otworzyć.
    met: bool,
    pub look: look::Page,
    pub overlays: overlays::Page,
    pub widgets: widgets::Page,
    pub connections: connections::Page,
    pub fans: fans::Page,
    pub assistant: assistant::Page,
    pub program: program::Page,
}

/// To samo dla strony wybranego działu.
macro_rules! section {
    ($self:ident, $chapter:expr, |$page:ident, $wrap:ident| $body:expr) => {
        match $chapter {
            Chapter::Look => { let ($page, $wrap) = (&mut $self.look, Msg::Look); let _ = &$wrap; $body }
            Chapter::Overlays => { let ($page, $wrap) = (&mut $self.overlays, Msg::Overlays); let _ = &$wrap; $body }
            Chapter::Widgets => { let ($page, $wrap) = (&mut $self.widgets, Msg::Widgets); let _ = &$wrap; $body }
            Chapter::Connections => { let ($page, $wrap) = (&mut $self.connections, Msg::Connections); let _ = &$wrap; $body }
            Chapter::Fans => { let ($page, $wrap) = (&mut $self.fans, Msg::Fans); let _ = &$wrap; $body }
            Chapter::Assistant => { let ($page, $wrap) = (&mut $self.assistant, Msg::Assistant); let _ = &$wrap; $body }
            Chapter::Program => { let ($page, $wrap) = (&mut $self.program, Msg::Program); let _ = &$wrap; $body }
        }
    };
}

impl Window {
    /// `clock`: milisekundy od 1970 i przesunięcie strefy w minutach.
    pub fn new(tell: Tell<Act>, clock: fn() -> (i64, i64)) -> Self {
        Window {
            tell, clock, chapter: Chapter::Look, desk: Desk::default(), preview: Default::default(), reel: Reel::default(), met: false, look: Default::default(), overlays: Default::default(), widgets: Default::default(),
            connections: Default::default(), fans: Default::default(), assistant: Default::default(), program: Default::default(),
        }
    }

    /// Otwarty dział.
    pub fn chapter(&self) -> Chapter {
        self.chapter
    }

    fn send(&mut self) {
        for act in self.desk.take() {
            (self.tell)(act);
        }
    }

    /* ---- to, co mówi program ---- */

    /// Notatka tego okna: który dział otworzyć i czyje ustawienia pokazać.
    pub fn left(&mut self, left: Left, cx: &mut Cx) {
        if !std::mem::replace(&mut self.met, true) {
            // Kto przyszedł zębatką, trafia tam, gdzie chciał, a lista zmian poczeka na następny raz.
            if left.news && left.at.is_none() {
                self.visit(Chapter::Program, cx);
                self.program.greet();
                self.desk.tell(Act::Note(Note::Greeted));
            } else if let Some(chapter) = left.section.and_then(|at| Chapter::ALL.get(at)) {
                self.visit(*chapter, cx);
            }
        }
        if let Some(chapter) = left.at.as_deref().and_then(Chapter::home).filter(|_| self.desk.open) {
            self.desk.tell(Act::Note(Note::Led));
            self.lead(chapter, &left.at.unwrap_or_default(), cx);
        }
        self.send();
    }

    /// Ktoś chce zobaczyć ten dział (`center-section`).
    pub fn section(&mut self, at: usize, cx: &mut Cx) {
        if let Some(chapter) = Chapter::ALL.get(at) {
            self.visit(*chapter, cx);
        }
        if self.desk.open {
            self.desk.tell(Act::Ask(Ask::Left)); // zminimalizowane zapyta po powrocie
        }
        self.send();
    }

    /// Okno stoi na ekranie: otworzyło się albo wróciło z paska.
    pub fn wake(&mut self, cx: &mut Cx) {
        if std::mem::replace(&mut self.desk.open, true) {
            return;
        }
        section!(self, self.chapter, |page, wrap| page.start(&mut self.desk, cx));
        self.refresh();
        self.desk.talk.ask(); // do folderu ze stylami mogło coś trafić
        self.desk.tell(Act::Ask(Ask::Left));
        self.send();
        cx.redraw();
    }
    /// Nikt go już nie widzi, więc o nic nie pyta i nie trzyma obrazków.
    pub fn rest(&mut self, cx: &mut Cx) {
        if !std::mem::replace(&mut self.desk.open, false) {
            return;
        }
        self.preview.stop(&mut self.desk, cx);
        self.preview.forget();
        section!(self, self.chapter, |page, wrap| page.stop(&mut self.desk, cx));
        self.flush(cx);
    }
    /// Zaraz się zamknie, także przez Alt+F4 i menu na pasku.
    pub fn leaving(&mut self, cx: &mut Cx) {
        self.rest(cx);
        self.flush(cx);
    }
    fn flush(&mut self, cx: &mut Cx) {
        self.desk.talk.flush(cx.now);
        section!(self, self.chapter, |page, wrap| page.flush(&mut self.desk, cx.now));
        self.send();
    }

    fn refresh(&mut self) {
        self.desk.tell(Act::Ask(Ask::Parts)); // autostart można zmienić też w Menedżerze zadań
        if self.chapter.stage() {
            self.desk.tell(Act::Ask(Ask::Backdrop));
        }
        for ask in [Ask::Weather, Ask::Gauges, Ask::Music, Ask::News, Ask::Items, Ask::Groups, Ask::Trash] {
            self.desk.tell(Act::Ask(ask));
        }
        self.program.ask(&mut self.desk);
    }

    /// Odpowiedź na `Act::Styles` albo powód, dla którego się nie udało.
    pub fn styles(&mut self, said: Result<style::State, String>, cx: &mut Cx) {
        if let Some(note) = self.desk.talk.answer(said) {
            self.desk.note = note;
        }
        self.send();
        cx.redraw();
    }
    /// Styl, który program ogłosił wszystkim (`look`).
    pub fn told(&mut self, style: style::Style, cx: &mut Cx) {
        let bar = self.desk.on(Part::Bar);
        if self.desk.talk.told(style, bar) {
            self.preview.outrun();
            section!(self, self.chapter, |page, wrap| page.outrun(&mut self.desk, cx));
        }
        self.send();
        cx.redraw();
    }
    pub fn parts(&mut self, parts: Parts) {
        self.desk.parts = parts;
    }
    /// Jak poszła prośba, na którą nie ma innej odpowiedzi. Odmowa cofa przełącznik i zostawia dopisek pod podglądem.
    pub fn answered(&mut self, act: &Act, said: Result<(), String>) {
        if let (Act::Set { part, on }, true) = (act, said.is_err()) {
            self.desk.parts.set(*part, !on);
        }
        let good = said.is_ok();
        self.desk.note = said.err().unwrap_or_default();
        match act {
            Act::Overlays(_) => self.overlays.answered(act, good, &mut self.desk),
            Act::Widgets(_) => self.widgets.answered(act, good, &mut self.desk),
            Act::Connections(_) => self.connections.answered(act, good, &mut self.desk),
            Act::Fans(_) => self.fans.answered(act, good, &mut self.desk),
            Act::Assistant(_) => self.assistant.answered(act, good, &mut self.desk),
            Act::Program(_) => self.program.answered(act, good, &mut self.desk),
            _ => {}
        }
        self.send();
    }

    /// Odpowiedź albo zdarzenie dla jednego działu, także gdy teraz go nie widać.
    pub fn hear(&mut self, said: Said, cx: &mut Cx) {
        match said {
            Said::Widgets(said) => self.widgets.hear(said, &mut self.desk, cx),
            Said::Connections(said) => self.connections.hear(said, &mut self.desk, cx),
            Said::Fans(said) => self.fans.hear(said, &mut self.desk, cx),
            Said::Assistant(said) => self.assistant.hear(said, &mut self.desk, cx),
        }
        self.send();
        cx.redraw();
    }

    pub fn backdrop(&mut self, wall: Option<Picture>) {
        self.preview.backdrop(wall.filter(|_| self.desk.open && self.chapter.stage()));
    }
    pub fn weather(&mut self, weather: Option<Weather>) {
        self.preview.weather(weather);
    }
    /// Procesor, karta i pamięć: które zegary widać na pasku.
    pub fn gauges(&mut self, shown: [bool; 3]) {
        self.preview.gauges(shown);
    }
    /// Limity mają na pasku osobne pole dla każdego konta.
    pub fn apart(&mut self, apart: bool) {
        self.preview.apart(apart);
    }
    pub fn music(&mut self, track: Option<&Track>) {
        self.preview.music(track);
    }
    /// Repozytorium z ostatnią zmianą, bez właściciela.
    pub fn repo(&mut self, repo: Option<String>) {
        self.preview.repo(repo);
    }
    pub fn items(&mut self, items: Vec<Pin>) {
        self.preview.items(items);
    }
    pub fn groups(&mut self, groups: Vec<Group>) {
        self.preview.groups(groups);
    }
    pub fn bin(&mut self, full: bool) {
        self.preview.bin(full);
    }

    /* ---- chodzenie po działach ---- */

    fn visit(&mut self, chapter: Chapter, cx: &mut Cx) {
        if chapter == self.chapter {
            section!(self, chapter, |page, wrap| page.again(&mut self.desk, cx));
            return;
        }
        let was = self.chapter;
        self.preview.stop(&mut self.desk, cx);
        section!(self, was, |page, wrap| {
            page.stop(&mut self.desk, cx);
            page.leave(&mut self.desk, cx);
        });
        self.chapter = chapter;
        self.desk.leave();
        self.reel.top();
        if !chapter.stage() {
            self.preview.forget();
        }
        if self.desk.open {
            if chapter.stage() && !was.stage() {
                self.desk.tell(Act::Ask(Ask::Backdrop));
            }
            section!(self, chapter, |page, wrap| page.start(&mut self.desk, cx));
        }
        self.desk.tell(Act::Note(Note::Section(chapter as usize))); // zamknięte okno znika z pamięci, a ma wrócić w to samo miejsce
        cx.redraw();
    }

    fn lead(&mut self, chapter: Chapter, at: &str, cx: &mut Cx) {
        self.visit(chapter, cx);
        let target = section!(self, chapter, |page, wrap| page.lead(at, &mut self.desk, cx));
        if let Some(target) = target {
            self.desk.show(target);
        }
        cx.redraw();
    }

    fn after(&mut self, act: Option<Act>, cx: &mut Cx) {
        if let Some(act) = act {
            self.desk.tell(act);
        }
        if let Some((chapter, at)) = self.desk.goes.take() {
            self.lead(chapter, &at, cx);
        }
        self.send();
    }

    /* ---- obraz ---- */

    fn menu(&mut self, cx: &mut Cx, mac: bool) -> Node<Msg> {
        let theme = theme::now();
        let head = row([logo(cx, theme.text), text("Dockyard").font(19.0, 600).face(canvas::text::Face::Display).line(25.0)]).gap(10.0).pad(Edges::css(if mac { 54.0 } else { 17.0 }, 20.0, 16.0, 20.0)).grip();
        let all: Vec<_> = Chapter::ALL.iter().map(|chapter| {
            let (id, on) = (chapter.button(), *chapter == self.chapter);
            let near = cx.hovered(id) || cx.ringed(id) || on;
            let fill = cx.tint(id.of("tło"), if near { theme.raised } else { theme.raised.alpha(0.0) }, over(150.0, PLAIN));
            let ink = cx.tint(id.of("napis"), if near { theme.text } else { theme.muted }, over(150.0, PLAIN));
            let bar = cx.on(id.of("pasek"), on, over(250.0, EASE));
            let news = *chapter == Chapter::Program && self.desk.waiting;
            row([bits::sign(cx, id, chapter.icon(), 20.0), text(chapter.name()).font(13.0, if on { 600 } else { 400 }).flex()])
                .when(news, |node| node.kid(blank().id(id.of("nowa")).size(7.0, 7.0).round(3.5).fill(theme.accent)).tip(pick("Czeka nowa wersja", "New version waiting")))
                .kid(blank().at(0.0, 12.0).size(3.0, 16.0).round(2.0).fill(theme.accent).mat(Mat::scale(1.0, bar)).opacity(if bar > 0.0 { 1.0 } else { 0.0 }).off())
                .gap(11.0).pad(Edges::css(0.0, 12.0, 0.0, 12.0)).h(40.0).round(12.0).fill(fill).ink(ink).id(id).ring(Ring::Usual).click(Msg::Go(*chapter)).role(Role::Item(on), chapter.name())
        }).collect();
        let list = column(all).gap(3.0).pad(Edges::css(0.0, 10.0, 12.0, 10.0)).role(Role::None, pick("Działy", "Sections"));
        column([head, list]).w(MENU).fill(theme.shade).kid(blank().w(1.0).fill(theme.line).place(canvas::node::Place { t: Some(0.0), b: Some(0.0), r: Some(0.0), l: None }))
    }
}

/// Kontenery na barce. Wyrastają, gdy okno się pokazuje.
fn logo(cx: &mut Cx, ink: canvas::color::Color) -> Node<Msg> {
    const DRAWING: &str = r#"<svg viewBox="0 0 24 24" fill="currentColor" stroke="none"><rect class="a" x="3" y="7" width="5" height="9" rx="1.6"/><rect class="b" x="9.5" y="3.5" width="5" height="12.5" rx="1.6"/><rect class="c" x="16" y="9" width="5" height="7" rx="1.6"/><rect x="1.5" y="18.2" width="21" height="3" rx="1.5"/></svg>"#;
    let grown = over(600.0, Curve::Bezier(0.3, 1.5, 0.5, 1.0));
    let all = [("a", 0xf2b84b, 0.0), ("b", 0x5fb3a3, 70.0), ("c", 0xe8705a, 140.0)];
    let mut node = icon(DRAWING, 24.0).ink(ink);
    for (at, (name, color, late)) in all.into_iter().enumerate() {
        let high = cx.enter(Id::from("znak Dockyard").of(at), 0.0, 1.0, grown.after(late));
        node = node.part(part(name).ink(rgb(color)).mat(Mat::scale(1.0, high).around(pt(12.0, 16.0))));
    }
    node
}

impl View for Window {
    type Msg = Msg;

    fn watched(&mut self, on: bool, cx: &mut Cx) {
        if on { self.wake(cx) } else { self.rest(cx) }
    }

    fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
        let (theme, mac, chapter) = (theme::now(), bits::mac(), self.chapter);
        self.desk.talk.tick(cx);
        let wide = cx.size.w - MENU;
        let sides = if cx.size.w < 900.0 { 18.0 } else { ((wide - if mac { 1000.0 } else { 1240.0 }) / 2.0).max(28.0) };
        let room = wide - 2.0 * sides;
        if self.desk.open && chapter.stage() {
            let (unix, offset) = (self.clock)();
            let now = Local::new(unix, offset);
            cx.later(now.to_minute());
            self.preview.clock(now);
        }

        let (unix, offset) = (self.clock)();
        (self.desk.unix, self.desk.offset) = (unix / 1000, offset);
        self.desk.waiting = self.program.waits();
        self.desk.rolled = self.reel.at();
        let page = section!(self, chapter, |page, wrap| page.node(cx, &mut self.desk, room).map(wrap));
        let stage = chapter.stage().then(|| self.preview.node(cx, &mut self.desk, room, cx.size.h, chapter == Chapter::Look).map(Msg::Stage));
        if std::mem::take(&mut self.desk.top) {
            self.reel.top();
        }
        if let Some(at) = self.desk.roll.take() {
            self.reel.put(at);
        }
        if let Some(target) = self.desk.target {
            // Dopóki strona się nie ułoży, nie ma dokąd przewinąć.
            if cx.place(LIST).is_some() && page.holds(target) {
                self.reel.show(target);
                self.desk.target = None;
            } else {
                cx.soon();
            }
        }

        let title = text(chapter.name()).font(if mac { 15.0 } else { 22.0 }, 600).face(canvas::text::Face::Display).flex().role(Role::Heading, chapter.name());
        let buttons = frame::buttons(cx, "frame", mac, (34.0, 17.0), Msg::Frame);
        let (inside, outside) = if mac { (None, Some(buttons.at(14.0, 15.0))) } else { (Some(buttons), None) };
        let top = row([title]).kids(inside).gap(12.0).h(if mac { 52.0 } else { 58.0 }).pad(Edges::css(0.0, 12.0, 0.0, sides)).grip();
        let note = (!self.desk.note.is_empty()).then(|| text(self.desk.note.clone()).font(13.0, 400).lines(0).ink(theme.danger).margin(Edges::css(10.0, sides + 6.0, 0.0, sides + 6.0)).role(Role::Text, "").id("kłopot w Centrum"));
        let come = cx.enter(("wejście działu", chapter as usize), 0.0, 1.0, over(280.0, EASE));
        let page = column([page]).opacity(come).mat(Mat::shift(0.0, 6.0 * (1.0 - come))).layer();
        let page = column([page]).pad(Edges::css(2.0, sides, 28.0, sides));
        let list = self.reel.node(cx, LIST.into(), page, Msg::Roll).grow(1.0);
        let pane = if theme.light { white(0.58) } else { rgb(0x101013).fade(0.52) };
        let main = column([top]).kids(stage.map(|stage| stage.margin(Edges::css(0.0, sides, 0.0, sides)))).kids(note).kid(list).w(wide).when(mac, |node| node.fill(pane));

        let menu = self.menu(cx, mac);
        let all = Rect { x: 0.0, y: 0.0, w: cx.size.w, h: cx.size.h };
        let above = section!(self, chapter, |page, wrap| page.over(cx, &mut self.desk, all).map(|node| node.map(wrap)));
        self.send();
        stack([frame::back(&theme), row([menu, main]).align(canvas::node::Side::Stretch).full()]).align(canvas::node::Side::Start).full().ink(theme.text).kids(outside).kids(above)
    }

    fn update(&mut self, message: Msg, cx: &mut Cx) {
        let desk = &mut self.desk;
        let act = match message {
            Msg::Go(chapter) => {
                self.visit(chapter, cx);
                None
            }
            Msg::Frame(act) => {
                if act == frame::Act::Close {
                    self.leaving(cx);
                }
                frame::obey(act, cx);
                None
            }
            Msg::Roll(roll) => {
                self.reel.update(cx, LIST.into(), roll);
                None
            }
            Msg::Stage(message) => {
                self.preview.update(message, desk, cx);
                None
            }
            Msg::Look(message) => self.look.update(message, desk, cx),
            Msg::Overlays(message) => self.overlays.update(message, desk, cx),
            Msg::Widgets(message) => self.widgets.update(message, desk, cx),
            Msg::Connections(message) => self.connections.update(message, desk, cx),
            Msg::Fans(message) => self.fans.update(message, desk, cx),
            Msg::Assistant(message) => self.assistant.update(message, desk, cx),
            Msg::Program(message) => self.program.update(message, desk, cx),
        };
        self.after(act, cx);
    }

    fn key(&mut self, key: Key, cx: &mut Cx) -> bool {
        let done = match &key {
            Key::Down(keys::ALT, _) => {
                self.flush(cx); // zaraz może przyjść Alt+F4
                false
            }
            Key::Down(keys::ESCAPE, _) if self.preview.busy() => {
                self.preview.cancel(&mut self.desk, cx);
                true
            }
            _ => {
                section!(self, self.chapter, |page, wrap| page.key(&key, &mut self.desk, cx))
                    || self.chapter == Chapter::Look && matches!(key, Key::Down(code, mods) if !mods.ctrl && !mods.alt && self.preview.key(code, mods.shift, &mut self.desk, cx))
            }
        };
        self.after(None, cx);
        done
    }

    fn focused(&mut self, id: Id, _: &mut Cx) {
        self.reel.show(id);
        self.desk.focused(id);
        section!(self, self.chapter, |page, wrap| page.focused(id, &mut self.desk));
        self.send();
    }

    fn focus(&mut self, has: bool, cx: &mut Cx) {
        if !has {
            self.flush(cx);
        } else if self.desk.open {
            self.refresh();
            self.desk.talk.ask(); // w tym czasie plik mógł trafić do folderu ze stylami
            self.send();
        }
    }
}


#[cfg(test)]
mod tests;
