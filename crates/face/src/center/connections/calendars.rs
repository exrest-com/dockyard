//! Połączone kalendarze: lista, zmiana nazwy i koloru, logowanie do Google i dodawanie adresem iCal.
//! Adres kalendarza jest jak hasło: stąd wychodzi tylko w prośbie, od razu znika z pola i nigdy tu nie wraca. O koncie Google wiadomo
//! tylko, czy jest zalogowane, a bez `google.ready` w ogóle się o nim nie wspomina.

use super::{Act, Ask};
use crate::{
    calendar::Tone,
    center::{
        bits::{self, extra, line, Sure},
        desk::Desk,
        follow::Secret,
        parts::Part,
        Act as Order,
    },
    keys,
    limits::{moment, Clock},
    theme,
};
use canvas::{
    curve::{over, PLAIN, SPRING},
    field::{Field, Input, Told},
    geom::{Edges, Mat},
    node::{blank, column, row, text, Id, Node, Pack, Role},
    stage::{Cx, Key},
};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use words::{english, pick, plural, say};

/// Kolory do wyboru, od lewej.
const TONES: [Tone; 8] = [Tone::Accent, Tone::Teal, Tone::Green, Tone::Amber, Tone::Coral, Tone::Pink, Tone::Violet, Tone::Slate];
/// Tak zamiast komputera podpisane są kalendarze z konta.
const GOOGLE: &str = "Google";
const KEY: &str = r#"<circle cx="7" cy="10" r="3.500"/><path d="M10.500 10h6.300M14 10v2.700M16.800 10v2"/>"#;
const PLUS: &str = r#"<rect x="3.200" y="4.500" width="13.600" height="12" rx="2.200"/><path d="M3.200 8.500h13.600M7 3v3M13 3v3M10 10.400v4M8 12.400h4"/>"#;
const PEN: &str = r#"<path d="m4 16 .8-3.400 8.100-8.100a1.600 1.600 0 0 1 2.300 0l.3.300a1.600 1.600 0 0 1 0 2.300l-8.100 8.100Z"/><path d="m11.600 5.800 2.600 2.600"/>"#;
const OUT: &str = r#"<path d="M4.500 6h11M8 6V4.300h4V6M6 6l.7 9.700h6.600L14 6"/>"#;
const POWER: &str = r#"<path d="M10 3v6.500"/><path d="M6 5.400a6 6 0 1 0 8 0"/>"#;
/// Tyle miejsca w panelu trzeba, żeby guziki logowania stały w jednym wierszu z objaśnieniem.
const LINED: f32 = 540.0;

/// To, co o kalendarzach mówi program (`calendars_state`).
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct View {
    pub calendars: Vec<Joined>,
    pub most: usize,
    pub google: Google,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Joined {
    pub id: u8,
    pub name: String,
    pub color: Tone,
    pub on: bool,
    /// Sam komputer, bez reszty adresu, albo „Google”.
    pub host: String,
    pub seen: Option<u64>,
    pub busy: bool,
    pub trouble: Option<String>,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Google {
    /// Czy Dockyard ma się czym przedstawić.
    pub ready: bool,
    pub account: Option<Stand>,
    pub step: Option<Step>,
    pub trouble: Option<String>,
    /// Tyle kalendarzy się nie zmieściło.
    pub left: u64,
}

#[derive(Clone, Copy, PartialEq, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stand {
    In,
    /// Google wylogował Dockyard i trzeba zalogować się jeszcze raz.
    Out,
}

#[derive(Clone, Copy, PartialEq, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Step {
    Browser,
    #[serde(other)]
    Reading,
}

/// Zmiana jednego kalendarza (`Change` w src/calendars.rs).
#[derive(Clone, PartialEq, Debug, serde::Serialize)]
#[serde(rename_all = "lowercase", tag = "option", content = "value")]
pub enum Change {
    /// Pusta wraca do tej, którą kalendarz podaje sam.
    Name(String),
    Color(Hue),
    On(bool),
}

/// Kolor tak, jak nazywa go program.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Hue(pub Tone);

impl serde::Serialize for Hue {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(match self.0 {
            Tone::Accent => "accent",
            Tone::Teal => "teal",
            Tone::Green => "green",
            Tone::Amber => "amber",
            Tone::Coral => "coral",
            Tone::Pink => "pink",
            Tone::Violet => "violet",
            Tone::Slate => "slate",
        })
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Flip(u8),
    Edit(u8),
    Remove(u8),
    Away,
    Name(u8, Input),
    Tone(u8, usize),
    More,
    Address(Input),
    Join,
    Unfold,
    Sign,
    Stop,
    SignOut,
    Settings,
    TurnOn,
}

/// O co pada pytanie, czy na pewno.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Doubt {
    Row(u8),
    Account,
}

/// Co zrobić, gdy program po naszej prośbie powie, jak jest naprawdę.
#[derive(Clone, PartialEq, Debug)]
enum Then {
    Added(Option<u8>),
    Opened,
    Removed(u8, bool),
    SignedOut(Result<bool, ()>),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Signer {
    /// Przy dodawaniu.
    Fresh,
    /// Przy koncie, które Google wylogował.
    Again,
}

pub struct Calendars {
    /// `None`: jeszcze nie wiadomo.
    view: Option<View>,
    turn: u32,
    /// Wybory, których program jeszcze nie zapisał.
    wishes: Vec<(u8, Change)>,
    leaving: HashSet<u8>,
    doubt: Option<Doubt>,
    sure: Sure,
    /// Wiersze z rozwiniętą nazwą i kolorem.
    pens: HashMap<u8, Field>,
    then: Vec<(u32, Then)>,
    address: Field,
    /// Z połączonym kalendarzem instrukcja czeka, aż ktoś chce dodać następny.
    folded: bool,
    /// Instrukcja z adresem iCal obok logowania.
    unfolded: bool,
    /// Program sprawdza adres.
    busy: bool,
    /// Przeglądarka dopiero się otwiera.
    opening: bool,
    /// Trwa wylogowanie.
    going: bool,
}

impl Default for Calendars {
    fn default() -> Self {
        Calendars {
            view: None, turn: 0, wishes: Vec::new(), leaving: HashSet::new(), doubt: None, sure: Sure::default(), pens: HashMap::new(), then: Vec::new(), address: Field::new().secret().named("adres kalendarza").most(4000), folded: true,
            unfolded: false, busy: false, opening: false, going: false,
        }
    }
}

fn tile(id: u8) -> Id {
    Id::from("kalendarz").of(id as usize)
}
fn pen(id: u8) -> Id {
    tile(id).of("nazwa i kolor")
}
fn cut(id: u8) -> Id {
    tile(id).of("odłącz")
}
fn signer(which: Signer, stop: bool) -> Id {
    Id::from("logowanie do Google").of(which as usize).of(stop as usize)
}
const MORE: &str = "dodaj kalendarz";
const LEAVE: &str = "wyloguj z Google";
const PANEL: &str = "połącz kalendarz";
const LIST: &str = "lista kalendarzy";

fn hue(tone: Tone) -> &'static str {
    match tone {
        Tone::Accent => pick("Kolor stylu", "Style colour"),
        Tone::Teal => pick("Morski", "Teal"),
        Tone::Green => pick("Zielony", "Green"),
        Tone::Amber => pick("Bursztynowy", "Amber"),
        Tone::Coral => pick("Koralowy", "Coral"),
        Tone::Pink => pick("Różowy", "Pink"),
        Tone::Violet => pick("Fioletowy", "Violet"),
        Tone::Slate => pick("Szary", "Grey"),
    }
}

fn tell(desk: &mut Desk, act: Act) {
    desk.note.clear();
    desk.tell(Order::Connections(act));
}

impl Calendars {
    fn all(&self) -> &[Joined] {
        self.view.as_ref().map_or(&[], |view| &view.calendars)
    }
    fn google(&self) -> Google {
        self.view.as_ref().map(|view| view.google.clone()).unwrap_or_default()
    }
    fn full(&self) -> bool {
        self.view.as_ref().is_some_and(|view| view.calendars.len() >= view.most)
    }
    /// Czy przy dodawaniu jest logowanie. Zalogowane konto ma swój wiersz, więc wtedy zostaje sam adres.
    fn offered(&self) -> bool {
        self.view.as_ref().is_some_and(|view| view.google.ready && view.google.account.is_none())
    }
    /// Logowanie, o którym trzeba powiedzieć także przy zwiniętej instrukcji, na przykład po ponownym otwarciu Centrum.
    fn signing(&self) -> bool {
        self.offered() && self.view.as_ref().is_some_and(|view| view.google.step.is_some() || view.google.trouble.is_some())
    }
    /// Czy widać, jak połączyć kalendarz.
    fn guided(&self) -> bool {
        self.view.is_some() && !self.full() && (self.all().is_empty() || !self.folded || self.signing())
    }
    fn stepped(&self) -> bool {
        self.guided() && (!self.offered() || self.unfolded)
    }
    /// Czy jest choć jeden kalendarz.
    pub fn some(&self) -> bool {
        !self.all().is_empty()
    }
    /// Miejsce, do którego prowadzi zębatka z okienka.
    pub fn spot(&self) -> Id {
        if self.some() { LIST.into() } else { PANEL.into() }
    }

    /// Kalendarz razem z tym, co człowiek właśnie wybrał.
    fn seen(&self, id: u8) -> Option<Joined> {
        let mut one = self.all().iter().find(|one| one.id == id)?.clone();
        for change in self.wishes.iter().filter(|(of, _)| *of == id).map(|(_, change)| change.clone()) {
            match change {
                Change::Name(name) => one.name = name,
                Change::Color(Hue(tone)) => one.color = tone,
                Change::On(on) => one.on = on,
            }
        }
        Some(one)
    }

    /* ---- pytania i odpowiedzi ---- */

    pub fn start(&mut self, desk: &mut Desk) {
        self.ask(desk);
        desk.tell(Order::Connections(Act::Check));
    }
    fn ask(&mut self, desk: &mut Desk) {
        self.turn += 1;
        desk.tell(Order::Connections(Act::Ask(Ask::Calendars, self.turn)));
    }
    fn later(&mut self, then: Then, desk: &mut Desk) {
        self.ask(desk);
        self.then.push((self.turn, then));
    }

    /// Zero w `turn` to zdarzenie `calendars`.
    pub fn hear(&mut self, turn: u32, view: Option<View>, desk: &mut Desk, cx: &mut Cx) {
        if turn == 0 || turn == self.turn {
            self.turn += 1;
            if let Some(view) = view {
                self.take(view, cx);
            }
        }
        if turn > 0 {
            let (done, rest) = std::mem::take(&mut self.then).into_iter().partition(|(asked, _)| *asked <= turn);
            self.then = rest;
            for (_, then) in done {
                self.settle(then, desk, cx);
            }
        }
    }

    fn take(&mut self, view: View, cx: &mut Cx) {
        let was = self.google();
        let known: Vec<u8> = self.all().iter().map(|one| one.id).collect();
        let focus = cx.focus_id();
        let on = |which, stop| focus == Some(signer(which, stop));
        let entered = self.view.is_some() && was.account != Some(Stand::In) && view.google.account == Some(Stand::In);
        let held = [Signer::Fresh, Signer::Again].into_iter().find(|which| on(*which, false) || on(*which, true));
        self.pens.retain(|id, _| view.calendars.iter().any(|one| one.id == *id));
        self.view = Some(view);
        if entered {
            self.folded = true;
        }
        if !self.guided() {
            // Pole właśnie zniknęło, a kto zna adres, widzi cały kalendarz.
            self.address.set("");
            self.unfolded = false;
        }
        let Some(which) = held else { return };
        if entered {
            // Guziki logowania właśnie zniknęły.
            let fresh = self.all().iter().find(|one| !known.contains(&one.id)).map(|one| pen(one.id));
            cx.focus(fresh.unwrap_or(LEAVE.into()));
        } else {
            cx.focus(signer(which, self.google().step.is_some())); // guzik mógł się zmienić pod klawiaturą
        }
    }

    fn settle(&mut self, then: Then, desk: &mut Desk, cx: &mut Cx) {
        match then {
            Then::Added(id) => {
                self.busy = false;
                match id {
                    Some(id) => cx.focus(pen(id)),
                    None => self.address.focus(cx),
                }
            }
            Then::Opened => self.opening = false,
            Then::Removed(id, good) => {
                self.leaving.remove(&id);
                if good && cx.focus_id().is_none_or(|focus| focus == cut(id)) {
                    self.onward(cx);
                }
            }
            Then::SignedOut(told) => {
                self.going = false;
                if told == Ok(false) {
                    desk.note = pick("Wylogowano, ale Google tego nie potwierdził. Zgodę możesz cofnąć na stronie swojego konta Google", "Signed out, but Google did not confirm it. You can take the consent back on your Google account page").into();
                }
                // Google odpowiada długo i ktoś mógł zacząć już co innego.
                if told.is_ok() && cx.focus_id().is_none_or(|focus| focus == LEAVE.into()) {
                    self.onward(cx);
                }
            }
        }
    }

    /// Dokąd idzie klawiatura, gdy zniknął wiersz, na którym stała.
    fn onward(&self, cx: &mut Cx) {
        if self.some() && !self.full() {
            cx.focus(MORE);
        } else if self.guided() && self.offered() {
            cx.focus(signer(Signer::Fresh, self.google().step.is_some()));
        } else if self.stepped() {
            self.address.focus(cx);
        } else if self.google().account.is_some() {
            cx.focus(LEAVE);
        }
    }

    pub fn added(&mut self, answer: Result<u8, String>, desk: &mut Desk) {
        let id = match answer {
            Ok(id) => {
                self.folded = true;
                Some(id)
            }
            Err(reason) => {
                desk.note = reason;
                None
            }
        };
        self.later(Then::Added(id), desk);
    }
    pub fn signed_out(&mut self, answer: Result<bool, String>, desk: &mut Desk) {
        let told = answer.map_err(|reason| desk.note = reason);
        self.later(Then::SignedOut(told), desk);
    }
    /// Prośba doszła albo program odmówił; powód stoi już w dopisku.
    pub fn answered(&mut self, act: &Act, good: bool, desk: &mut Desk) {
        match act {
            Act::Change { id, change } => {
                let count = self.wishes.len();
                self.wishes.retain(|(of, wish)| of != id || wish != change);
                if self.wishes.len() < count {
                    self.ask(desk); // inaczej był już następny wybór
                }
            }
            Act::Remove(id) => self.later(Then::Removed(*id, good), desk),
            Act::SignIn => self.later(Then::Opened, desk),
            Act::CancelSignIn => self.ask(desk),
            _ => {}
        }
    }

    /* ---- kliknięcia ---- */

    /// Klawiatura poszła do `id` (albo kursor zszedł z guzika), więc pytanie znika.
    pub fn away(&mut self, id: Option<Id>) {
        let asked = self.doubt.map(|doubt| match doubt {
            Doubt::Row(id) => cut(id),
            Doubt::Account => LEAVE.into(),
        });
        if id.is_none() || asked != id {
            (self.doubt, self.sure) = (None, Sure::default());
        }
    }
    fn twice(&mut self, doubt: Doubt, now: f64) -> bool {
        if self.doubt != Some(doubt) {
            (self.doubt, self.sure) = (Some(doubt), Sure::default());
        }
        let good = self.sure.press(now);
        if good {
            self.away(None);
        }
        good
    }

    fn change(&mut self, id: u8, change: Change, desk: &mut Desk) {
        self.wishes.retain(|(of, wish)| *of != id || std::mem::discriminant(wish) != std::mem::discriminant(&change));
        self.wishes.push((id, change.clone()));
        tell(desk, Act::Change { id, change });
    }
    /// Zapisuje wpisaną nazwę, gdy jest inna niż ta, która jest.
    fn name(&mut self, id: u8, desk: &mut Desk) {
        let (Some(field), Some(one)) = (self.pens.get(&id), self.seen(id)) else { return };
        let name = field.text().trim().to_owned();
        if name != one.name {
            self.change(id, Change::Name(name), desk);
        }
    }
    /// Okno się zamyka: to, co wpisane, ma się zapisać.
    pub fn flush(&mut self, desk: &mut Desk) {
        for id in self.pens.keys().copied().collect::<Vec<_>>() {
            self.name(id, desk);
        }
    }
    pub fn stop(&mut self, desk: &mut Desk) {
        self.flush(desk);
        self.address.set("");
        self.away(None);
    }

    fn join(&mut self, desk: &mut Desk, cx: &mut Cx) {
        if self.busy {
            return;
        }
        if self.address.text().trim().is_empty() {
            return self.address.focus(cx);
        }
        self.busy = true;
        tell(desk, Act::Add(Secret(self.address.text().into())));
        self.address.set("");
    }

    pub fn update(&mut self, message: Msg, desk: &mut Desk, cx: &mut Cx) {
        match message {
            Msg::Flip(id) => {
                if let Some(one) = self.seen(id).filter(|_| !self.leaving.contains(&id)) {
                    self.change(id, Change::On(!one.on), desk);
                }
            }
            Msg::Edit(id) => {
                if self.pens.remove(&id).is_none() {
                    let mut field = Field::new().named(tile(id).of("nazwa")).most(60);
                    field.set(&self.seen(id).map(|one| one.name).unwrap_or_default());
                    field.focus(cx);
                    self.pens.insert(id, field);
                }
            }
            Msg::Remove(id) => {
                if !self.leaving.contains(&id) && self.twice(Doubt::Row(id), cx.now) {
                    self.leaving.insert(id);
                    tell(desk, Act::Remove(id));
                }
            }
            Msg::Away => self.away(None),
            Msg::Name(id, input) => {
                let left = input == Input::Blur;
                let Some(field) = self.pens.get_mut(&id) else { return };
                if field.take(input, cx) == Told::Enter {
                    field.blur(cx);
                } else if left {
                    self.name(id, desk);
                }
            }
            Msg::Tone(id, at) => {
                cx.focus(tile(id).of("kolor").of(at));
                if self.seen(id).is_some_and(|one| one.color != TONES[at]) {
                    self.change(id, Change::Color(Hue(TONES[at])), desk);
                }
            }
            Msg::More => {
                if self.busy {
                    return; // sprawdzania adresu nie da się cofnąć
                }
                self.folded = self.guided();
                if self.folded {
                    self.address.set("");
                    self.unfolded = false;
                    if self.signing() {
                        tell(desk, Act::CancelSignIn);
                    }
                    if let Some(view) = &mut self.view {
                        (view.google.step, view.google.trouble) = (None, None); // widać to od razu
                    }
                    return;
                }
                if self.offered() { cx.focus(signer(Signer::Fresh, self.google().step.is_some())) } else { self.address.focus(cx) }
                desk.show(PANEL);
            }
            Msg::Address(input) => {
                // Dopóki trwa sprawdzanie, pola nie da się zmienić, ale klawiatura w nim zostaje.
                if (!self.busy || matches!(input, Input::Focus { .. } | Input::Blur)) && self.address.take(input, cx) == Told::Enter {
                    self.join(desk, cx);
                }
            }
            Msg::Join => self.join(desk, cx),
            Msg::Unfold => {
                if !self.busy {
                    self.unfolded = !self.unfolded;
                    if self.unfolded {
                        self.address.focus(cx);
                        desk.show(PANEL);
                    }
                }
            }
            Msg::Sign => {
                if !std::mem::replace(&mut self.opening, true) {
                    tell(desk, Act::SignIn);
                }
            }
            Msg::Stop => tell(desk, Act::CancelSignIn),
            Msg::SignOut => {
                if !self.going && self.twice(Doubt::Account, cx.now) {
                    self.going = true;
                    tell(desk, Act::SignOut);
                }
            }
            Msg::Settings => tell(desk, Act::Google),
            Msg::TurnOn => {
                if let Some(part) = lacks(desk) {
                    desk.flip(part, true);
                }
            }
        }
    }

    /// Escape zamyka nazwę i kolor, a strzałki chodzą po kolorach.
    pub fn key(&mut self, key: &Key, desk: &mut Desk, cx: &mut Cx) -> bool {
        let Key::Down(code, mods) = key else { return false };
        let picked = |cx: &Cx, id: u8| (0..TONES.len()).find(|at| cx.focused(tile(id).of("kolor").of(*at)));
        let Some(id) = self.pens.iter().find(|(id, field)| cx.focused(field.id()) || picked(cx, **id).is_some()).map(|(id, _)| *id) else { return false };
        if *code == keys::ESCAPE {
            self.pens.remove(&id);
            cx.focus(pen(id));
            return true;
        }
        let Some(at) = picked(cx, id).filter(|_| !mods.ctrl && !mods.alt) else { return false };
        let next = match *code {
            keys::RIGHT | keys::DOWN => (at + 1) % TONES.len(),
            keys::LEFT | keys::UP => (at + TONES.len() - 1) % TONES.len(),
            _ => return false,
        };
        self.update(Msg::Tone(id, next), desk, cx);
        true
    }

    /* ---- obraz ---- */

    fn about(&self, one: &Joined, clock: Clock) -> String {
        if self.leaving.contains(&one.id) {
            return pick("Odłączam…", "Disconnecting…").into();
        }
        if self.doubt == Some(Doubt::Row(one.id)) {
            return pick("Na pewno? Kliknij jeszcze raz", "Are you sure? Click again").into();
        }
        let (host, when) = (&one.host, one.seen.map(|seen| moment(seen, clock, english())));
        match (&one.trouble, when) {
            (Some(trouble), Some(when)) => say!("{trouble}. Ostatnio wczytany {when}", "{trouble}. Last loaded {when}"),
            (Some(trouble), None) => trouble.clone(),
            _ if !one.on => say!("{host}, wydarzenia ukryte", "{host}, events hidden"),
            (_, Some(when)) => say!("{host}, sprawdzono {when}", "{host}, checked {when}"),
            _ => pick("Wczytuję wydarzenia…", "Loading events…").into(),
        }
    }

    fn joined(&mut self, cx: &mut Cx, one: &Joined, first: bool, last: bool, clock: Clock, wide: f32) -> Node<Msg> {
        let theme = theme::now();
        let (id, own) = (one.id, tile(one.id));
        let (leaving, sure) = (self.leaving.contains(&id), self.doubt == Some(Doubt::Row(id)));
        let near = cx.hovered(own);
        let hop = cx.on(own.of("znak"), near, SPRING);
        let fill = cx.tint(own.of("barwa"), one.color.color(&theme), over(200.0, PLAIN));
        let mark = blank().size(14.0, 14.0).round(5.0).fill(fill).mat(Mat::scale(1.0 + 0.16 * hop, 1.0 + 0.16 * hop).then(&Mat::turn(-5.0 * hop))).margin(Edges::sides(0.0, 3.0));
        // Wyłączony wiersz i tak przygasza swój znak, a ten ma zniknąć jeszcze bardziej.
        let mark = row([if one.on { mark } else { mark.opacity(0.72) }]);
        let name = if one.name.is_empty() { &one.host } else { &one.name };
        let tool = |node: Node<Msg>, words: &str| node.role(Role::Button, format!("{words}: {name}")).margin(Edges::css(0.0, -4.0, 0.0, -5.0)).when(sure, |node| node.ink(theme.danger));
        let (edit, leave) = (pick("Zmień nazwę albo kolor", "Change the name or colour"), pick("Odłącz", "Disconnect"));
        let write = tool(extra(cx, pen(id), PEN, edit, 30.0, Msg::Edit(id)), edit);
        let out = tool(extra(cx, cut(id), OUT, leave, 30.0, Msg::Remove(id)), leave).leave(Msg::Away).opacity(if leaving { 0.5 } else { 1.0 });
        let open = self.pens.contains_key(&id);
        let (tall, pad, bend) = metrics();
        let (top, low) = (if first { bend } else { 0.0 }, if last && !open { bend } else { 0.0 });
        let head = line(own, "", &**name, self.about(one, clock)).picture(mark).sure(sure).off(!one.on).control(write).control(out).stuck(leaving).aloud(format!("{}: {name}", pick("Pokazuj wydarzenia", "Show events"))).switch(cx, Some(one.on), Msg::Flip(id))
            .loose(cx, [top, top, low, low], if first { tall } else { tall - 1.0 }, pad);
        let Some(field) = self.pens.get_mut(&id) else { return head };
        if !cx.focused(field.id()) && field.text() != one.name {
            field.set(&one.name); // nie pod palcami
        }
        let field = bits::field(cx, field, wide - 59.0 - 14.0 - 232.0, pick("Nazwa z kalendarza", "The calendar's own name"), move |input| Msg::Name(id, input)).role(Role::None, "");
        let tones = TONES.iter().enumerate().map(|(at, tone)| {
            let (pick, on, color) = (own.of("kolor").of(at), *tone == one.color, tone.color(&theme));
            let near = cx.hovered(pick);
            let hop = cx.on(pick.of("hop"), near, SPRING);
            let dot = blank().size(16.0, 16.0).round(8.0).fill(color).mat(Mat::scale(1.0 + 0.16 * hop, 1.0 + 0.16 * hop));
            row([dot]).pack(Pack::Center).size(26.0, 26.0).round(13.0).when(on, |node| node.edge(2.0, color)).id(pick).click(Msg::Tone(id, at)).when(!on, Node::skip).tip(hue(*tone)).role(Role::Item(on), hue(*tone))
        }).collect::<Vec<_>>();
        let tones = row(tones).gap(4.0).margin(Edges::css(0.0, 0.0, 0.0, -4.0)).role(Role::None, pick("Kolor", "Colour"));
        column([head, row([field, tones]).gap(14.0).pad(Edges::css(2.0, 14.0, 13.0, 45.0))])
    }

    fn standing(&self, google: &Google) -> String {
        if self.going {
            return pick("Wylogowuję…", "Signing out…").into();
        }
        if self.doubt == Some(Doubt::Account) {
            return pick("Jego kalendarze znikną z listy. Na pewno? Kliknij jeszcze raz", "Its calendars will leave the list. Are you sure? Click again").into();
        }
        if google.account == Some(Stand::Out) {
            return if google.ready { pick("Google wylogował Dockyard", "Google signed Dockyard out") } else { pick("Google wylogował Dockyard, a do ponownego logowania brakuje pliku google-client.json", "Google signed Dockyard out, and the google-client.json file needed to sign in again is missing") }.into();
        }
        let all = pick("Zalogowano, tylko do odczytu", "Signed in, only for reading");
        if google.left == 0 {
            return all.into();
        }
        let (left, most) = (google.left, self.view.as_ref().map_or(0, |view| view.most));
        let rest = plural(left, ["kalendarz się nie zmieścił", "kalendarze się nie zmieściły", "kalendarzy się nie zmieściło"], ["calendar did not fit", "calendars did not fit"]);
        let limit = say!("najwyżej {most} razem", "{most} in all at most");
        format!("{all}. {left} {rest}: {limit}")
    }

    /// Guzik logowania, a w trakcie „Anuluj”, i zdanie obok. `quiet` stoi tam, gdzie nic się nie dzieje.
    fn signer(&self, cx: &mut Cx, which: Signer, words: &str, quiet: &str, more: Option<Node<Msg>>, wide: f32) -> Node<Msg> {
        let (theme, google) = (theme::now(), self.google());
        let button = match google.step {
            Some(_) => bits::button(cx, signer(which, true), pick("Anuluj", "Cancel"), bits::Tone::Quiet, Some(Msg::Stop)),
            None => bits::button(cx, signer(which, false), words, bits::Tone::Main, Some(Msg::Sign)).opacity(if self.opening { 0.5 } else { 1.0 }),
        };
        let wrong = google.step.is_none() && google.trouble.is_some();
        let about = match google.step {
            Some(Step::Browser) => pick("Dokończ w przeglądarce", "Finish in the browser").into(),
            Some(Step::Reading) => pick("Wczytuję listę kalendarzy…", "Loading the list of calendars…").into(),
            None => google.trouble.unwrap_or_else(|| quiet.into()),
        };
        let about = (!about.is_empty()).then(|| text(&*about).font(12.5, 400).line(17.0).lines(0).ink(if wrong { theme.danger } else { theme.muted }).flex().role(Role::Text, ""));
        let first = row([button]).kids(about).gap(12.0);
        let all = if wide >= LINED { column([first.kids(more)]) } else { column([first]).kids(more.map(|more| row([more]))).gap(8.0) };
        all.pad(Edges::css(1.0, 14.0, 14.0, 14.0))
    }

    fn steps(&mut self, cx: &mut Cx) -> Node<Msg> {
        let theme = theme::now();
        let faint = if self.busy { 0.5 } else { 1.0 };
        let number = |at: &str| row([text(at).font(11.5, 600)]).pack(Pack::Center).size(20.0, 20.0).round(10.0).fill(theme.raised);
        let said = |words: &str| text(words).font(12.5, 400).line(17.0).lines(0).role(Role::Text, "");
        let google = bits::button(cx, "ustawienia Google", pick("Otwórz ustawienia Google", "Open Google settings"), bits::Tone::Quiet, Some(Msg::Settings));
        let field = bits::field(cx, &mut self.address, 200.0, pick("Tajny adres iCal", "Secret iCal address"), Msg::Address);
        let join = bits::button(cx, "połącz adresem", pick("Połącz", "Connect"), bits::Tone::Quiet, Some(Msg::Join)).opacity(faint);
        column([
            row([number("1"), said(pick("W ustawieniach Kalendarza Google, po lewej, w części „Ustawienia moich kalendarzy”, wybierz kalendarz.", "In the Google Calendar settings, on the left under “Settings for my calendars”, choose a calendar.")).flex(), google]).gap(12.0),
            row([number("2"), said(pick("Znajdź „Integrowanie kalendarza” i skopiuj „Tajny adres w formacie iCal”, a nie publiczny.", "Find “Integrate calendar” and copy “Secret address in iCal format”, not the public one.")).flex()]).gap(12.0),
            row([number("3"), said(pick("Wklej go tutaj.", "Paste it here.")), row([field.grow(1.0), join]).gap(7.0).flex()]).gap(12.0),
        ]).gap(9.0).pad(Edges::css(1.0, 14.0, 14.0, 14.0))
    }

    pub fn node(&mut self, cx: &mut Cx, desk: &Desk, room: f32, called: bool) -> Node<Msg> {
        let clock = Clock { now: desk.unix.max(0) as u64, offset: desk.offset as i32, shift: None };
        let (google, wide) = (self.google(), room - 2.0);
        let (tall, pad, bend) = metrics();
        let (some, full, guided, stepped, offered) = (self.some(), self.full(), self.guided(), self.stepped(), self.offered());
        let mut all = Vec::new();

        if let Some(part) = lacks(desk).filter(|_| some) {
            let name = if part == Part::Bar { pick("Pasek jest wyłączony", "The bar is off") } else { pick("Kalendarz pod zegarem jest wyłączony", "The calendar under the clock is off") };
            let on = bits::button(cx, "włącz kalendarz", pick("Włącz", "Turn on"), bits::Tone::Quiet, Some(Msg::TurnOn));
            all.push(line("brak kalendarza", POWER, name, pick("Bez tego nie zobaczysz wydarzeń", "Without it you will not see the events")).control(on).card(cx));
        }

        let seen: Vec<Joined> = self.all().iter().filter_map(|one| self.seen(one.id)).collect();
        if some {
            let last = seen.len() - 1;
            let rows = seen.iter().enumerate().map(|(at, one)| self.joined(cx, one, at == 0, at == last, clock, wide)).collect();
            all.push(bits::sheet(rows).id(LIST).kids(bits::calling(cx, LIST.into(), called)));
        }

        if google.account.is_some() {
            let again = google.account == Some(Stand::Out) && google.ready;
            let sure = self.doubt == Some(Doubt::Account);
            let words = pick("Wyloguj", "Sign out");
            let leave = bits::button(cx, LEAVE, words, bits::Tone::Quiet, Some(Msg::SignOut)).leave(Msg::Away).role(Role::Button, format!("{words}: {GOOGLE}")).opacity(if self.going { 0.5 } else { 1.0 });
            let low = if again { 0.0 } else { bend };
            let head = line("konto Google", KEY, GOOGLE, self.standing(&google)).sure(sure).control(leave).loose(cx, [bend, bend, low, low], tall, pad);
            let back = again.then(|| self.signer(cx, Signer::Again, pick("Zaloguj się ponownie", "Sign in again"), "", None, wide));
            all.push(bits::sheet(vec![column([head]).kids(back)]));
        }

        let words = match () {
            _ if self.busy => pick("Sprawdzam adres…", "Checking the address…").into(),
            _ if full => { let most = self.view.as_ref().map_or(0, |view| view.most); say!("Połączono już {most}, więcej się nie zmieści", "{most} are connected, there is no room for more") }
            _ => pick("Kalendarz Google albo inny, który ma adres iCal", "Google Calendar or another one with an iCal address").into(),
        };
        let mut head = line("dodawanie kalendarza", PLUS, pick("Połącz kalendarz", "Connect a calendar"), words);
        if some && !full {
            head = head.control(bits::button(cx, MORE, if guided { pick("Anuluj", "Cancel") } else { pick("Dodaj", "Add") }, bits::Tone::Quiet, Some(Msg::More)).opacity(if self.busy { 0.5 } else { 1.0 }));
        }
        let low = if guided { 0.0 } else { bend };
        let mut panel = column([head.loose(cx, [bend, bend, low, low], tall, pad)]);
        if guided && offered {
            let more = bits::button(cx, "mam adres", pick("Mam adres iCal", "I have an iCal address"), bits::Tone::Quiet, Some(Msg::Unfold));
            panel = panel.kid(self.signer(cx, Signer::Fresh, pick("Zaloguj się przez Google", "Sign in with Google"), pick("Dockyard będzie tylko odczytywać kalendarze.", "Dockyard will only read the calendars."), Some(more), wide));
        }
        if stepped {
            panel = panel.kid(self.steps(cx));
        }
        all.push(bits::sheet(vec![panel]).id(PANEL).kids(bits::calling(cx, PANEL.into(), called && !some)));

        let note = |words: &str| text(words).font(11.5, 400).line(16.0).lines(0).ink(theme::now().muted).margin(Edges::sides(0.0, 6.0)).role(Role::Text, "");
        if stepped {
            all.push(note(pick(
                "Nie ma tam tajnego adresu? W kontach firmowych i szkolnych administrator mógł go ukryć. Kalendarz z Outlooka, iCloud albo innego programu połączysz tak samo: opublikuj go tam i wklej jego adres iCal (ICS). Może zaczynać się od webcal://.",
                "No secret address there? In work and school accounts the administrator may have hidden it. A calendar from Outlook, iCloud or another program connects the same way: publish it there and paste its iCal (ICS) address. It may start with webcal://.",
            )));
        }
        if self.view.is_some() && (stepped || self.all().iter().any(|one| one.host != GOOGLE)) {
            all.push(note(pick(
                "Kto zna ten adres, widzi cały kalendarz, więc nikomu go nie pokazuj. Dockyard trzyma go w Menedżerze poświadczeń Windows, a nie w swoich ustawieniach, i tylko odczytuje wydarzenia: co 30 minut i po otwarciu kalendarza. Odłączenie nie zmienia niczego w Google. Jeśli adres wpadł w cudze ręce, kliknij tam „Resetuj”, a stary przestanie działać.",
                "Anyone who knows this address can see the whole calendar, so show it to nobody. Dockyard keeps it in Windows Credential Manager, not in its settings, and only reads the events: every 30 minutes and when you open the calendar. Disconnecting changes nothing in Google. If somebody else got the address, select “Reset” there and the old one stops working.",
            )));
        }
        if google.account.is_some() || guided && google.ready {
            all.push(note(pick(
                "Po zalogowaniu Dockyard może tylko odczytać listę Twoich kalendarzy i wydarzenia. Niczego nie zmieni i nie zobaczy hasła, bo podajesz je w przeglądarce. Przepustkę od Google trzyma w Menedżerze poświadczeń Windows. Kalendarz odłączony z listy wróci, gdy się wylogujesz i zalogujesz jeszcze raz.",
                "After signing in Dockyard can only read the list of your calendars and the events. It changes nothing and never sees the password, because you give it in the browser. It keeps the pass from Google in Windows Credential Manager. A calendar disconnected from the list comes back when you sign out and in again.",
            )));
        }
        column(all).gap(8.0)
    }
}

/// Część, bez której wydarzeń nie widać.
fn lacks(desk: &Desk) -> Option<Part> {
    [Part::Bar, Part::Calendar].into_iter().find(|part| !desk.on(*part))
}

/// Wysokość wiersza w panelu, jego odstępy i zaokrąglenie panelu.
fn metrics() -> (f32, Edges, f32) {
    if bits::mac() { (52.0, Edges::sides(7.0, 14.0), 12.0) } else { (64.0, Edges::sides(9.0, 14.0), 16.0) }
}
