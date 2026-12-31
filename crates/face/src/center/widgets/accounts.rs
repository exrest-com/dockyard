//! Konta z limitami w dziale Widgety: czyje są, które widać na pasku, a pod nimi dodawanie następnych i usuwanie dodanych.
//! Loguje oficjalny program w przeglądarce, a pilnuje tego src/accounts.rs, więc okno można w tym czasie zamknąć.

use super::{get, Act};
use crate::{
    center::{
        bits::{self, extra, line, Line, Sure, Tone},
        desk::Desk,
        follow::Secret,
        pages::small,
        Act as Order,
    },
    install::{terms, Install, Offer},
    limits::{owner, why, Maker, Source, Trouble},
    theme,
};
use canvas::{
    curve::{over, PLAIN, SPRING},
    geom::{Edges, Mat},
    node::{column, icon, row, text, Id, Node, Pack, Role},
    stage::Cx,
    text::Face,
};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use words::{english, pick, say};

/// Programy, które pozwalają na kilka kont. Antigravity CLI pamięta jedno naraz i nie ma opisanego sposobu na więcej.
const MANY: [Maker; 2] = [Maker::Claude, Maker::Codex];
const PERSON: &str = r#"<circle cx="8.500" cy="7" r="3"/><path d="M3 16.500c.6-3 2.600-4.500 5.500-4.500 1.400 0 2.600.4 3.500 1.100"/><path d="M15 12v5M12.500 14.500h5"/>"#;
const OUT: &str = r#"<path d="M4.500 6h11M8 6V4.300h4V6M6 6l.7 9.700h6.600L14 6"/>"#;
/// Tyle stoi „Skopiowano”.
const COPIED: f64 = 1600.0;

/// Przebieg jednego logowania. Kod i link widać tylko na stronie, więc nie wypisują się nigdzie indziej.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Course {
    pub on: bool,
    pub leaving: bool,
    pub link: Option<Secret>,
    pub code: Option<Secret>,
    pub trouble: Option<String>,
    /// Numer dodanego konta.
    pub added: Option<String>,
}

/// Co program mówi o logowaniach (`accounts_state` i zdarzenie `accounts`).
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Courses {
    pub courses: HashMap<String, Option<Course>>,
    /// Wieści wychodzą z kilku wątków, więc starsze mogą dojść po nowszych.
    pub turn: u64,
}

/// Guziki pod logowaniem.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Cancel,
    Code,
    Link,
    Open,
    Again,
    Close,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Flip(String),
    Remove(String),
    Away,
    Add(Maker),
    Tool(Maker, Tool),
    Install(&'static str, bool),
}

fn name(kind: Maker) -> &'static str {
    match kind {
        Maker::Claude => "claude",
        Maker::Codex => "codex",
        Maker::Gemini => "gemini",
    }
}

fn logo<M: 'static>(kind: Maker, size: f32) -> Node<M> {
    icon(&format!(r#"<svg viewBox="0 0 24 24"><path d="{}"/></svg>"#, kind.logo()), size).filled().ink(kind.own(&theme::now()))
}

fn tile(id: &str) -> Id {
    Id::from("konto").of(id)
}
fn adder(kind: Maker) -> Id {
    Id::from("dodaj konto").of(name(kind))
}
fn button(kind: Maker, tool: Tool) -> Id {
    Id::from("logowanie").of(name(kind)).of(tool as usize)
}

/// Konto dodane w Dockyard ma numer na końcu (`claude-2`), więc da się je usunąć.
fn added(id: &str) -> bool {
    id.rsplit_once('-').is_some_and(|(_, number)| !number.is_empty() && number.bytes().all(|c| c.is_ascii_digit()))
}

#[derive(Default)]
pub struct Accounts {
    sources: Vec<Source>,
    /// Co ktoś właśnie wybrał, dopóki program tego nie zapisze.
    flipping: HashMap<String, bool>,
    /// Konta, które się wylogowują.
    leaving: HashSet<String>,
    /// O które konto pada pytanie, czy na pewno je usunąć.
    doubt: Option<String>,
    sure: Sure,
    courses: HashMap<String, Course>,
    turn: u64,
    /// Kliknięte, zanim program odpowiedział.
    starting: HashSet<String>,
    copied: Option<(Maker, Tool, f64)>,
    /// Wiersze i guziki z ostatniej klatki: gdy zniknie ten, który ma klawiaturę, dostaje ją następny.
    rows: Vec<String>,
    tools: Vec<(Maker, Tool)>,
    /// Klawiatura ma trafić do guzika „Anuluj”, gdy tylko się pojawi.
    owed: Option<Maker>,
}

impl Accounts {
    pub fn limits(&mut self, sources: &[Source]) {
        self.sources = sources.to_vec();
        self.leaving.retain(|id| sources.iter().any(|source| source.id == *id));
    }

    pub fn courses(&mut self, view: Courses) {
        if view.turn < self.turn {
            return;
        }
        self.turn = view.turn;
        let mut next: HashMap<String, Course> = view.courses.into_iter().filter_map(|(kind, course)| Some((kind, course?))).collect();
        // Odpowiedź sprzed kliknięcia jeszcze nie wie o tym logowaniu.
        for kind in &self.starting {
            if let Some(course) = self.courses.get(kind).filter(|_| !next.get(kind).is_some_and(|course| course.on)) {
                next.insert(kind.clone(), course.clone());
            }
        }
        self.courses = next;
    }

    /* ---- odpowiedzi na prośby ---- */

    /// `limits_show` zapisane albo odrzucone.
    pub fn shown(&mut self, id: &str, on: bool, good: bool) {
        if self.flipping.get(id) != Some(&on) {
            return; // ktoś zdążył kliknąć jeszcze raz
        }
        self.flipping.remove(id);
        if let Some(source) = self.sources.iter_mut().find(|source| source.id == id && good) {
            source.on = on;
        }
    }
    /// Udane usuwanie kończy się dopiero wtedy, gdy konta nie ma już na liście.
    pub fn forgot(&mut self, id: &str, good: bool) {
        if !good {
            self.leaving.remove(id);
        }
    }
    /// `accounts_add` ruszyło albo odmówiło. Zaraz potem trzeba zapytać o stan.
    pub fn started(&mut self, kind: &str, good: bool) {
        self.starting.remove(kind);
        if !good {
            self.courses.remove(kind);
        }
    }

    /* ---- kliknięcia ---- */

    /// Klawiatura poszła do `id` (albo kursor zszedł z guzika), więc pytanie znika.
    pub fn away(&mut self, id: Option<Id>) {
        if id.is_none() || self.doubt.as_ref().is_some_and(|doubt| id != Some(tile(doubt).of("usuń"))) {
            (self.doubt, self.sure) = (None, Sure::default());
        }
    }

    pub fn update(&mut self, message: Msg, desk: &mut Desk, cx: &mut Cx) {
        let mut tell = |act| {
            desk.note.clear();
            desk.tell(Order::Widgets(act));
        };
        match message {
            Msg::Flip(id) => {
                let Some(source) = self.sources.iter().find(|source| source.id == id) else { return };
                let on = !self.flipping.get(&id).copied().unwrap_or(source.on);
                self.flipping.insert(id.clone(), on);
                tell(Act::ShowAccount { id, on });
            }
            Msg::Remove(id) => {
                if self.leaving.contains(&id) {
                    return;
                }
                if self.doubt.as_ref() != Some(&id) {
                    (self.doubt, self.sure) = (Some(id), Sure::default());
                    self.sure.press(cx.now);
                } else if self.sure.press(cx.now) {
                    self.away(None);
                    self.leaving.insert(id.clone());
                    tell(Act::Forget(id));
                }
            }
            Msg::Away => self.away(None),
            Msg::Add(kind) | Msg::Tool(kind, Tool::Again) => {
                self.starting.insert(name(kind).into());
                self.courses.insert(name(kind).into(), Course { on: true, ..Course::default() });
                self.owed = Some(kind);
                tell(Act::AddAccount(name(kind)));
            }
            Msg::Tool(kind, Tool::Cancel | Tool::Close) => tell(Act::CancelAccount(name(kind))),
            Msg::Tool(kind, Tool::Open) => tell(Act::OpenAccount(name(kind))),
            Msg::Tool(kind, tool) => {
                let course = self.courses.get(name(kind));
                if let Some(Secret(words)) = course.and_then(|course| if tool == Tool::Code { course.code.as_ref() } else { course.link.as_ref() }) {
                    cx.clip.write(words);
                    self.copied = Some((kind, tool, cx.now + COPIED));
                }
            }
            Msg::Install(id, stale) => tell(Act::Install { id: id.into(), stale }),
        }
    }

    /* ---- obraz ---- */

    /// W przeglądarce łatwo zalogować się jeszcze raz na to samo konto.
    fn twin(&self, source: &Source) -> bool {
        source.who.is_some() && self.sources.iter().take_while(|one| one.id != source.id).any(|one| one.kind == source.kind && one.who == source.who)
    }

    fn about(&self, source: &Source) -> String {
        if self.leaving.contains(&source.id) {
            return pick("Wylogowuję…", "Signing out…").into();
        }
        if self.doubt.as_ref() == Some(&source.id) {
            return if source.kind == Maker::Claude { pick("Zniknie też u asystenta. Na pewno? Kliknij jeszcze raz", "It also leaves the assistant. Are you sure? Click again") } else { pick("Na pewno? Kliknij jeszcze raz", "Are you sure? Click again") }.into();
        }
        match source.trouble.filter(|_| source.usage.is_none()) {
            Some(trouble) => why(source, trouble, english()),
            None if self.twin(source) => format!("{}, {}", owner(source, english()), pick("ten sam adres co wyżej", "the same address as above")),
            None => owner(source, english()),
        }
    }

    /// `first`: przy pierwszym koncie programu stoi jego guzik „Zainstaluj” albo „Zaktualizuj”.
    fn source(&self, cx: &mut Cx, source: &Source, first: bool, install: &mut Install, wide: f32) -> Line<Msg> {
        let (id, kind) = (tile(&source.id), source.kind);
        let (leaving, sure) = (self.leaving.contains(&source.id), self.doubt.as_ref() == Some(&source.id));
        let on = self.flipping.get(&source.id).copied().unwrap_or(source.on);
        let whose = format!("{}, {}", kind.names().0, owner(source, english()));
        let mut one = line(id, "", kind.names().0, self.about(source)).picture(logo(kind, 20.0)).sure(sure).aloud(format!("{}: {whose}", pick("Pokazuj na pasku", "Show on the bar"))).stuck(leaving).switch(cx, Some(on), Msg::Flip(source.id.clone()));
        let stale = source.trouble == Some(Trouble::Unclear);
        if let Some(button) = get(cx, install, id.of("get"), name(kind), stale, |stale| Msg::Install(name(kind), stale)).filter(|_| first) {
            one = one.before(button);
        }
        if added(&source.id) {
            let out = extra(cx, id.of("usuń"), OUT, pick("Wyloguj i usuń z Dockyard", "Sign out and remove from Dockyard"), 30.0, Msg::Remove(source.id.clone()));
            let out = out.leave(Msg::Away).role(Role::Button, format!("{}: {whose}", pick("Usuń konto", "Remove the account"))).opacity(if leaving { 0.4 } else { 1.0 }).margin(Edges::css(0.0, -4.0, 0.0, -5.0));
            one = one.before(out);
        }
        match install.progress(cx, name(kind), wide - 59.0, 0.0, false).filter(|_| first) {
            Some(going) => one.foot(going),
            None => one,
        }
    }

    /// Tytuł, zdanie pod nim i guziki na teraz.
    fn stage(&self, kind: Maker, course: &Course) -> (String, String, Vec<Tool>) {
        let name = kind.names().0;
        if course.leaving {
            return (say!("Przerywam logowanie do {name}", "Stopping the {name} sign-in"), pick("Sprzątam po nim, to potrwa chwilę.", "Cleaning up after it, this takes a moment.").into(), vec![]);
        }
        if course.on && course.code.is_some() {
            let about = pick("Strona otworzyła się w przeglądarce. Jeśli nie przyjmuje kodu, włącz logowanie kodem w zabezpieczeniach swojego konta ChatGPT.", "The page has opened in the browser. If it does not take the code, turn on sign-in with a code in the security settings of your ChatGPT account.");
            return (pick("Przepisz ten kod na stronie logowania", "Type this code on the sign-in page").into(), about.into(), vec![Tool::Cancel, Tool::Code, Tool::Link, Tool::Open]);
        }
        if course.on && course.link.is_some() {
            let about = pick("Jeśli otworzyło się nie to konto, przełącz je na tamtej stronie albo skopiuj link i otwórz go w innej przeglądarce.", "If the wrong account opened, switch it on that page, or copy the link and open it in another browser.");
            return (pick("Dokończ logowanie w przeglądarce", "Finish signing in in the browser").into(), about.into(), vec![Tool::Cancel, Tool::Link, Tool::Open]);
        }
        if course.on {
            return (say!("Przygotowuję logowanie do {name}", "Getting the {name} sign-in ready"), pick("Za chwilę otworzy się przeglądarka.", "The browser will open in a moment.").into(), vec![Tool::Cancel]);
        }
        if let Some(trouble) = &course.trouble {
            return (say!("Nie udało się dodać konta {name}", "Could not add the {name} account"), trouble.clone(), vec![Tool::Again, Tool::Close]);
        }
        let source = self.sources.iter().find(|source| Some(&source.id) == course.added.as_ref());
        if source.is_some_and(|source| self.twin(source)) {
            let about = pick("Jeśli to inna organizacja pod tym samym adresem, wszystko się zgadza. Jeśli miało być inne konto, usuń to i dodaj jeszcze raz, przełączając konto na stronie logowania.", "If it is another organization under the same address, all is well. If you wanted a different account, remove this one and add it again, switching the account on the sign-in page.");
            return (pick("Ten adres jest już na liście", "This address is already on the list").into(), about.into(), vec![Tool::Close]);
        }
        let whose = source.and_then(|source| source.who.clone()).unwrap_or_else(|| pick("Jest już na liście powyżej.", "It is on the list above.").into());
        (say!("Dodano konto {name}", "{name} account added"), whose, vec![Tool::Close])
    }

    fn course(&self, cx: &mut Cx, kind: Maker, course: &Course) -> (Line<Msg>, Vec<Tool>) {
        let theme = theme::now();
        let (title, about, tools) = self.stage(kind, course);
        let mut one = line(("logowanie", name(kind)), "", title, about).picture(logo(kind, 20.0)).fault(course.trouble.is_some());
        if let Some(Secret(code)) = course.code.as_ref().filter(|_| course.on && !course.leaving) {
            // Czytnik ekranu ma go przeczytać, bo trzeba go przepisać.
            let words = text(&**code).font(21.0, 600).face(Face::Mono).line(25.0).spacing(1.5 / 21.0).role(Role::Text, pick("Kod do przepisania", "Code to type in")).value(&**code);
            one = one.foot(row([words]).pack(Pack::Center).pad(Edges::sides(9.0, 14.0)).round(14.0).fill(theme.raised));
        }
        if !tools.is_empty() {
            let all = tools.iter().map(|tool| {
                let done = self.copied.is_some_and(|(whose, what, until)| (whose, what) == (kind, *tool) && until > cx.now);
                let words = match tool {
                    _ if done => pick("Skopiowano", "Copied"),
                    Tool::Cancel => pick("Anuluj", "Cancel"),
                    Tool::Code => pick("Kopiuj kod", "Copy code"),
                    Tool::Link => pick("Kopiuj link", "Copy link"),
                    Tool::Open => pick("Otwórz jeszcze raz", "Open again"),
                    Tool::Again => pick("Spróbuj jeszcze raz", "Try again"),
                    Tool::Close => pick("Zamknij", "Close"),
                };
                bits::button(cx, button(kind, *tool), words, Tone::Quiet, Some(Msg::Tool(kind, *tool)))
            }).collect::<Vec<_>>();
            one = one.foot(row(all).gap(7.0).wrap());
        }
        (one, tools)
    }

    /// Bez programu nie ma czym się zalogować. O świeżo zainstalowanym wcześniej wie instalator niż limity.
    fn missing(&self, kind: Maker, install: &Install) -> bool {
        let id = name(kind);
        install.step(id, false) == Some(Offer::Install) || install.state(id).is_none() && self.sources.iter().any(|source| source.id == id && source.trouble == Some(Trouble::Missing))
    }

    fn invite(&self, cx: &mut Cx, install: &Install) -> Line<Msg> {
        let theme = theme::now();
        let all = MANY.map(|kind| {
            let (id, words) = (adder(kind), kind.names().0);
            let works = !self.courses.get(name(kind)).is_some_and(|course| course.on) && !self.missing(kind, install);
            let hot = cx.hovered(id) && works;
            let far = cx.on(id.of("sign"), hot, SPRING);
            let fill = cx.tint(id.of("fill"), if hot { theme.edge } else { theme.raised }, over(150.0, PLAIN));
            let sign = logo(kind, 14.0).mat(Mat::scale(1.0 + 0.16 * far, 1.0 + 0.16 * far).then(&Mat::turn(-5.0 * far))).layer();
            let node = row([sign, text(words).font(12.5, 400)]).id(id).gap(7.0).h(30.0).pad(Edges::sides(0.0, 13.0)).round(15.0).fill(fill).role(Role::Button, format!("{}: {words}", pick("Dodaj konto", "Add an account")));
            if works { node.click(Msg::Add(kind)) } else { node.opacity(0.55).off() }
        });
        line("dodawanie kont", PERSON, pick("Dodaj konto", "Add an account"), pick("Zalogujesz się w przeglądarce, a jego limity staną obok pozostałych", "You sign in in the browser, and its limits join the others")).foot(row(all).gap(7.0).wrap())
    }

    /// Oddaje klawiaturę następnemu, gdy ten, kto ją miał, właśnie zniknął.
    fn keep(&mut self, cx: &mut Cx, tools: Vec<(Maker, Tool)>) {
        let rows: Vec<String> = self.sources.iter().map(|source| source.id.clone()).collect();
        if let Some(kind) = self.owed.take() {
            cx.focus(button(kind, Tool::Cancel));
        } else if let Some(focus) = cx.focus_id() {
            let lost = self.rows.iter().position(|id| !rows.contains(id) && ["switch", "usuń", "get"].iter().any(|part| tile(id).of(*part) == focus));
            if let Some(at) = lost {
                cx.focus(rows.get(at.min(rows.len().saturating_sub(1))).map_or(adder(MANY[0]), |id| tile(id).of("switch")));
            } else if let Some((kind, _)) = self.tools.iter().find(|one| !tools.contains(one) && button(one.0, one.1) == focus) {
                cx.focus(tools.iter().find(|one| one.0 == *kind).map_or(adder(*kind), |one| button(one.0, one.1)));
            }
        }
        (self.rows, self.tools) = (rows, tools);
    }

    pub fn node(&mut self, cx: &mut Cx, install: &mut Install, wide: f32) -> Node<Msg> {
        if let Some((.., until)) = self.copied {
            if until > cx.now { let left = until - cx.now; cx.later(left) } else { self.copied = None }
        }
        let mut seen: Vec<Maker> = Vec::new();
        let sources: Vec<_> = self.sources.iter().map(|source| {
            let first = !seen.contains(&source.kind);
            seen.push(source.kind);
            self.source(cx, source, first, install, wide)
        }).collect();
        let mut all = Vec::new();
        if !sources.is_empty() {
            all.push(bits::panel(cx, sources));
        }
        if self.sources.iter().any(|source| install.step(name(source.kind), false) == Some(Offer::Install)) {
            all.push(small(terms(), 0.0));
        }
        let (mut more, mut shown) = (vec![self.invite(cx, install)], Vec::new());
        for kind in MANY {
            if let Some(course) = self.courses.get(name(kind)) {
                let (one, tools) = self.course(cx, kind, course);
                more.push(one);
                shown.extend(tools.into_iter().map(|tool| (kind, tool)));
            }
        }
        self.keep(cx, shown);
        all.push(bits::panel(cx, more));
        let without: Vec<_> = MANY.into_iter().filter(|kind| self.missing(*kind, install)).map(|kind| kind.names().1).collect();
        if !without.is_empty() {
            let without = without.join(", ");
            all.push(small(&say!("Żeby dodać konto, najpierw zainstaluj: {without}.", "To add an account, first install: {without}."), 0.0));
        }
        if self.sources.iter().any(|source| source.kind == Maker::Gemini) {
            all.push(small(pick("Gemini: Antigravity CLI pamięta jedno konto naraz. Żeby je zmienić, wpisz w nim /\u{2060}logout i zaloguj się na inne.", "Gemini: Antigravity CLI keeps one account at a time. To change it, type /\u{2060}logout in it and sign in to another one."), 0.0));
        }
        column(all).gap(8.0)
    }
}
