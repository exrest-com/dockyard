//! Centrum sterowania: kafelki połączeń, mikrofonu i programów, głośność, jasność, a za kafelkami ich strony.
//! Ma dwa wyglądy, kafelki Dockyard i pola jak w macOS. Kafelki rysuje `front`, a strony `page`.

mod front;
mod page;
#[cfg(test)]
mod tests;

use crate::{
    keys,
    level::{self, ripple, At, Hand, Level, Order, Strip},
    popup::{Frame, Popup, ROOM},
    reel::{Reel, Roll},
    theme, Tell,
};
use canvas::{
    color::{black, rgb, white, Color, CLEAR},
    curve::{over, EASE, PLAIN, SPRING},
    geom::{Edges, Mat, Point},
    layout::measure,
    node::{column, icon, part, stack, text, Id, Node, Role},
    stage::{Cx, Key, View},
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use words::pick;

/* ---- stan ---- */

/// `quick_state`. Puste pole znaczy, że pierwszy odczyt jeszcze trwa.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct State {
    pub sound: Option<Sound>,
    pub network: Option<Network>,
    pub bluetooth: Option<Bluetooth>,
    pub screens: Option<Vec<Screen>>,
    pub battery: Option<Battery>,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Sound {
    pub output: Option<Volume>,
    pub input: Option<Volume>,
    pub outputs: Vec<Device>,
    pub inputs: Vec<Device>,
    pub apps: Vec<App>,
}

#[derive(Clone, Copy, PartialEq, Debug, Deserialize)]
pub struct Volume {
    pub level: u8,
    pub muted: bool,
}

#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub adapter: String,
    #[serde(default)]
    pub current: bool,
}

/// Program, który ma teraz dźwięk. `target` wskazuje jego ikonę.
#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct App {
    pub id: String,
    pub name: String,
    pub target: String,
    pub level: u8,
    pub muted: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Wired,
    Mobile,
    Wifi,
    None,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Access {
    #[default]
    Internet,
    None,
    Local,
    Portal,
}

#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct Network {
    pub kind: Kind,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub access: Access,
    #[serde(default)]
    pub vpn: Option<String>,
    #[serde(default)]
    pub wifi: Option<Wifi>,
}

#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct Wifi {
    pub on: bool,
    #[serde(default)]
    pub blocked: bool,
    #[serde(default)]
    pub networks: Vec<Near>,
}

/// Sieć w zasięgu.
#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct Near {
    pub name: String,
    pub signal: u8,
    pub secured: bool,
    pub connected: bool,
    pub known: bool,
    /// Zniknęła, odkąd lista jest otwarta.
    #[serde(skip)]
    gone: bool,
}

#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct Bluetooth {
    pub on: bool,
    pub devices: Vec<Gadget>,
}

#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct Gadget {
    pub name: String,
    pub connected: bool,
}

#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct Screen {
    pub id: String,
    pub name: String,
    pub level: u8,
}

#[derive(Clone, Copy, PartialEq, Debug, Deserialize)]
pub struct Battery {
    pub level: u8,
    pub charging: bool,
    #[serde(default)]
    pub minutes: Option<u32>,
}

/* ---- prośby ---- */

/// Pole `change` z `quick_set`, słowo w słowo.
#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(tag = "what", rename_all = "camelCase")]
pub enum Change {
    Level { input: bool, level: u8 },
    Mute { input: bool, muted: bool },
    Device { id: String },
    AppLevel { id: String, level: u8 },
    AppMute { id: String, muted: bool },
    Wifi { on: bool },
    Join { name: String },
    Bluetooth { on: bool },
    Brightness { id: String, level: u8 },
}

/// O co człowiek prosi.
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// `quick_state`, przy otwarciu.
    Ask,
    /// `quick_set`. Po każdym program woła [`Quick::answered`].
    Change(Change),
    /// `open_from_popup`: zamyka okienko i otwiera stronę ustawień Windows.
    Settings(&'static str),
    /// `system` z `action: "quick"`: szybkie ustawienia Windows.
    Windows,
    /// `close_popup`.
    Close,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Page {
    #[default]
    Front,
    Wifi,
    Bluetooth,
    Sound,
    Talk,
    Mixer,
}

/// Czego dotyczy suwak.
#[derive(Clone, PartialEq, Debug)]
pub enum Slot {
    Volume,
    Talk,
    App(String),
    Screen(String),
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    /// Na stronę kafelka; `Id` to przycisk, do którego wróci klawiatura.
    Go(Page, Option<Id>),
    /// Wi-Fi, Bluetooth albo mikrofon.
    Turn(usize),
    Hush,
    Level(Slot, Hand),
    AppMute(String),
    Device(String),
    Join(String),
    Roll(Roll),
    Act(Act),
}

const WIFI: usize = 0;
const BLUETOOTH: usize = 1;
const TALK: usize = 2;

/// Przełącznik rusza od razu, a prawdziwy stan przychodzi później. W drodze jest najwyżej jedna zmiana.
#[derive(Clone, Copy, Default)]
struct Toggle {
    wish: Option<bool>,
    busy: bool,
    /// Wiadomość, która przyszła w trakcie zmiany; pokaże się zaraz po niej.
    news: bool,
}

pub struct Quick {
    frame: Frame,
    tell: Tell<Act>,
    /// Klawiatura ma przejść na początek strony, gdy tylko ta się ułoży.
    aim: bool,
    reel: Reel,
    state: State,
    page: Page,
    /// Tu wraca klawiatura po zamknięciu strony.
    opener: Option<Id>,
    /// Ile razy zmieniła się strona, i wysokość, od której karta wtedy rusza.
    moves: usize,
    from: f32,
    high: f32,
    toggles: [Toggle; 3],
    volume: Level,
    talk: Level,
    apps: HashMap<String, Level>,
    lamps: HashMap<String, Level>,
    /// Suwaki z tej klatki, dla klawiszy.
    sliders: Vec<(Id, Slot)>,
    /// Sieci w kolejności z ekranu.
    shown: Vec<Near>,
    joining: Option<String>,
    /// Co się nie udało i przy czym. Zdejmuje to dopiero powodzenie tego samego.
    trouble: Option<(String, &'static str)>,
}

fn kind_of(change: &Change) -> &'static str {
    match change {
        Change::Level { .. } => "level",
        Change::Mute { .. } => "mute",
        Change::Device { .. } => "device",
        Change::AppLevel { .. } => "appLevel",
        Change::AppMute { .. } => "appMute",
        Change::Wifi { .. } => "wifi",
        Change::Join { .. } => "join",
        Change::Bluetooth { .. } => "bluetooth",
        Change::Brightness { .. } => "brightness",
    }
}

fn at(volume: Volume) -> At {
    At { level: volume.level, muted: volume.muted }
}

/// Nowa rzecz dostaje swój suwak, znana zachowuje dotychczasowy, a tych, których już nie ma, nie pamiętamy.
fn follow(all: &mut HashMap<String, Level>, now: f64, list: impl Iterator<Item = (String, At)>) {
    let mut old = std::mem::take(all);
    for (id, at) in list {
        let mut level = old.remove(&id).unwrap_or_default();
        level.show(at, now);
        all.insert(id, level);
    }
}

impl Quick {
    pub fn new(tell: Tell<Act>) -> Self {
        Quick {
            frame: Frame::hugging(), tell, aim: false, reel: Reel::default(), state: State::default(), page: Page::Front, opener: None, moves: 0, from: 0.0, high: 0.0, toggles: Default::default(),
            volume: Level::default(), talk: Level::held(), apps: HashMap::new(), lamps: HashMap::new(), sliders: Vec::new(), shown: Vec::new(), joining: None, trouble: None,
        }
    }

    /// Cały stan naraz (`quick_state`).
    pub fn set(&mut self, state: State, now: f64) {
        self.sound(state.sound, now);
        self.network(state.network);
        self.bluetooth(state.bluetooth);
        self.screens(state.screens, now);
        self.state.battery = state.battery;
    }

    /// Zdarzenie `sound`.
    pub fn sound(&mut self, sound: Option<Sound>, now: f64) {
        let Some(sound) = sound else { return };
        if let Some(output) = sound.output {
            self.volume.show(at(output), now);
        }
        if let Some(input) = sound.input {
            self.talk.show(at(input), now);
            self.toggles[TALK].hear();
        }
        follow(&mut self.apps, now, sound.apps.iter().map(|app| (app.id.clone(), At { level: app.level, muted: app.muted })));
        self.state.sound = Some(sound);
        self.arrange();
    }

    /// Zdarzenie `network`.
    pub fn network(&mut self, network: Option<Network>) {
        let Some(network) = network else { return };
        if let Some(wifi) = &network.wifi {
            self.toggles[WIFI].hear();
            self.line_up(wifi.networks.clone());
        }
        self.state.network = Some(network);
        self.arrange();
    }

    /// Zdarzenie `bluetooth`; puste, gdy komputer go nie ma.
    pub fn bluetooth(&mut self, bluetooth: Option<Bluetooth>) {
        if bluetooth.is_some() {
            self.toggles[BLUETOOTH].hear();
        }
        self.state.bluetooth = bluetooth;
        self.arrange();
    }

    /// Zdarzenie `screens`.
    pub fn screens(&mut self, screens: Option<Vec<Screen>>, now: f64) {
        let Some(screens) = screens else { return };
        follow(&mut self.lamps, now, screens.iter().map(|screen| (screen.id.clone(), At { level: screen.level, muted: false })));
        self.state.screens = Some(screens);
    }

    /// Pola `battery` i `charging` ze zdarzenia `status`. Na ile starczy baterii, wie tylko pełny odczyt.
    pub fn battery(&mut self, level: Option<u8>, charging: bool) {
        let minutes = self.state.battery.and_then(|battery| battery.minutes);
        self.state.battery = level.map(|level| Battery { level, charging, minutes });
    }

    /// `quick_set` się skończyło.
    pub fn answered(&mut self, act: &Act, answer: Result<(), String>, now: f64) {
        let Act::Change(change) = act else { return };
        let (what, done) = (kind_of(change), answer.is_ok());
        match answer {
            Ok(()) if self.trouble.as_ref().is_some_and(|(_, failed)| *failed == what) => self.trouble = None,
            Ok(()) => {}
            Err(reason) => self.trouble = Some((reason, what)),
        }
        match change {
            Change::Level { input: false, .. } => self.next(Slot::Volume, done, now),
            Change::Level { input: true, .. } => self.next(Slot::Talk, done, now),
            Change::AppLevel { id, .. } => self.next(Slot::App(id.clone()), done, now),
            Change::Brightness { id, .. } => self.next(Slot::Screen(id.clone()), done, now),
            Change::Wifi { .. } => self.toggles[WIFI].end(done),
            Change::Bluetooth { .. } => self.toggles[BLUETOOTH].end(done),
            Change::Mute { input: true, .. } => self.toggles[TALK].end(done),
            Change::Join { .. } => self.joining = None,
            _ => {}
        }
    }

    /// Następny ruch suwaka, a po błędzie to, co jest naprawdę.
    fn next(&mut self, slot: Slot, done: bool, now: f64) {
        let real = self.real(&slot).filter(|_| !done);
        let Some(level) = self.slider(&slot) else { return };
        if let Some(real) = real {
            level.show(real, now);
        }
        if let Some(order) = level.answered(now) {
            self.order(slot, order);
        }
    }

    fn slider(&mut self, slot: &Slot) -> Option<&mut Level> {
        match slot {
            Slot::Volume => Some(&mut self.volume),
            Slot::Talk => Some(&mut self.talk),
            Slot::App(id) => self.apps.get_mut(id),
            Slot::Screen(id) => self.lamps.get_mut(id),
        }
    }

    fn real(&self, slot: &Slot) -> Option<At> {
        let sound = self.state.sound.as_ref();
        match slot {
            Slot::Volume => sound?.output.map(at),
            Slot::Talk => sound?.input.map(at),
            Slot::App(id) => sound?.apps.iter().find(|app| app.id == *id).map(|app| At { level: app.level, muted: app.muted }),
            Slot::Screen(id) => self.state.screens.as_ref()?.iter().find(|screen| screen.id == *id).map(|screen| At { level: screen.level, muted: false }),
        }
    }

    fn order(&self, slot: Slot, order: Order) {
        let Order::Level(level) = order else { return };
        self.change(match slot {
            Slot::Volume => Change::Level { input: false, level },
            Slot::Talk => Change::Level { input: true, level },
            Slot::App(id) => Change::AppLevel { id, level },
            Slot::Screen(id) => Change::Brightness { id, level },
        });
    }

    fn change(&self, change: Change) {
        (self.tell)(Act::Change(change));
    }

    /// Co pokazuje przełącznik: życzenie, a bez niego to, co jest.
    fn is_on(&self, which: usize) -> bool {
        let real = match which {
            WIFI => self.wifi().is_some_and(|wifi| wifi.on),
            BLUETOOTH => self.state.bluetooth.as_ref().is_some_and(|bluetooth| bluetooth.on),
            _ => self.input().is_some_and(|input| !input.muted),
        };
        self.toggles[which].wish.unwrap_or(real)
    }

    fn wifi(&self) -> Option<&Wifi> {
        self.state.network.as_ref()?.wifi.as_ref()
    }
    fn output(&self) -> Option<Volume> {
        self.state.sound.as_ref()?.output
    }
    fn input(&self) -> Option<Volume> {
        self.state.sound.as_ref()?.input
    }

    /// Czy kafelek, za którym stoi strona, w ogóle jest.
    fn has(&self, page: Page) -> bool {
        match page {
            Page::Front | Page::Mixer => true, // mikser sam mówi, że nic nie gra
            Page::Wifi => self.wifi().is_some(),
            Page::Bluetooth => self.state.bluetooth.is_some(),
            Page::Sound => self.state.sound.as_ref().is_some_and(|sound| sound.output.is_some() || !sound.outputs.is_empty()),
            Page::Talk => self.input().is_some(),
        }
    }

    /// Strona odłączonego urządzenia nie ma już czego pokazać.
    fn arrange(&mut self) {
        if !self.has(self.page) {
            self.go(Page::Front, None);
        }
    }

    /// Kliknięcie od razu łączy, więc pod kursorem nic nie może się przesunąć: otwarta lista trzyma kolejność, znikające sieci czekają
    /// na jej zamknięcie, a nowe idą na koniec.
    fn line_up(&mut self, mut fresh: Vec<Near>) {
        if !fresh.is_empty() && self.page == Page::Wifi {
            let old = std::mem::take(&mut self.shown);
            let mut kept: Vec<Near> = old.into_iter().map(|one| match fresh.iter().position(|new| new.name == one.name) {
                Some(place) => fresh.remove(place),
                None => Near { connected: false, gone: true, ..one },
            }).collect();
            kept.append(&mut fresh);
            fresh = kept;
        }
        self.shown = fresh;
    }

    /// Przechodzi do strony kafelka albo z powrotem.
    fn go(&mut self, page: Page, from: Option<Id>) {
        if page == self.page {
            return;
        }
        self.trouble = None;
        self.page = page;
        if page == Page::Wifi {
            self.shown = self.wifi().map(|wifi| wifi.networks.clone()).unwrap_or_default(); // lista układa się od nowa
        }
        self.reel.top();
        self.opener = from.or(self.opener);
        (self.moves, self.from) = (self.moves + 1, self.high);
        self.aim = true;
    }

    fn join(&mut self, name: String) {
        let Some(near) = self.wifi().and_then(|wifi| wifi.networks.iter().find(|one| one.name == name)) else { return };
        if near.connected || self.joining.is_some() {
            return;
        }
        if !near.known {
            // Tu stanie pole na hasło (`canvas::field`), gdy Dockyard zacznie o nie pytać. Dziś, tak jak na stronie, robi to Windows.
            return (self.tell)(Act::Settings("ms-settings:network-wifi"));
        }
        self.joining = Some(name.clone());
        self.change(Change::Join { name });
    }

    /* ---- wspólne części ---- */

    /// Przycisk na początku suwaka albo sam znak, gdy nie ma czego wyciszać.
    fn lead(&mut self, cx: &mut Cx, skin: &Skin, sign: Node<Msg>, press: Option<(Id, &str, &str, bool, Msg)>) -> Node<Msg> {
        let sign = sign.stroke(if skin.mac { 1.7 } else { 1.5 });
        let node = |sign| stack([sign]).pad(Edges::css(0.0, 0.0, 0.0, if skin.mac { 2.0 } else { 0.0 })); // w macOS pole ma 26 pikseli i zachodzi na suwak
        let Some((id, name, tip, pressed, message)) = press else { return node(sign) };
        let down = cx.pressed(id);
        let size = 1.0 - 0.14 * cx.on(id.of("down"), down, over(120.0, PLAIN));
        stack([node(sign).mat(Mat::scale(size, size))]).id(id).click(message).tip(tip).role(Role::Switch(pressed), name)
    }

    fn strip(&mut self, cx: &mut Cx, skin: &Skin, id: Id, slot: Slot, name: &str, lead: Option<Node<Msg>>) -> Node<Msg> {
        self.sliders.push((id, slot.clone()));
        let at = self.slider(&slot).map(|level| level.at()).unwrap_or_default();
        let small = matches!(slot, Slot::App(_));
        Strip::new(skin.mac, small).node(cx, id, at, name, lead, move |hand| Msg::Level(slot.clone(), hand))
    }

    fn volume_strip(&mut self, cx: &mut Cx, skin: &Skin, id: &str) -> Node<Msg> {
        let id = Id::from(id);
        let hovered = cx.hovered(id.of("strip"));
        let sign = level::speaker(cx, id.of("sign"), self.volume.at(), skin.sign, hovered);
        let muted = self.output().is_some_and(|output| output.muted);
        let name = pick("Wycisz dźwięk", "Mute sound");
        let lead = self.lead(cx, skin, sign, Some((id.of("lead"), name, if muted { pick("Włącz dźwięk", "Unmute sound") } else { name }, muted, Msg::Hush)));
        self.strip(cx, skin, id, Slot::Volume, pick("Głośność", "Volume"), Some(lead))
    }

    fn trouble(&self) -> Option<Node<Msg>> {
        let theme = theme::now();
        let (words, _) = self.trouble.as_ref()?;
        Some(column([text(words).font(12.0, 400).line(16.8).lines(0).ink(theme.danger)]).pad(Edges::css(9.0, 13.0, 10.0, 13.0)).round(12.0).fill(theme.danger_soft))
    }
}

impl Toggle {
    fn hear(&mut self) {
        if self.busy {
            self.news = true;
        } else {
            self.wish = None;
        }
    }
    fn end(&mut self, done: bool) {
        self.busy = false;
        if !done || self.news {
            self.wish = None;
        }
    }
}

/* ---- wygląd ---- */

/// Kolory i miary jednego z dwóch wyglądów.
struct Skin {
    mac: bool,
    back: Color,
    edge: (f32, Color),
    /// Rozmycie i siła cienia pod polem.
    shade: Option<(f32, f32)>,
    curve: f32,
    /// Kółko, które nie jest włączone.
    knob: Color,
    lit: Color,
    on: Color,
    /// Wysokość wiersza drugiego napisu i jego pismo.
    small: f32,
    sign: f32,
}

impl Skin {
    /// Decyduje to samo, co o oknie Pliki.
    fn now() -> Skin {
        let theme = theme::now();
        if theme::look().mac_windows() {
            let (back, edge, shade, knob) = if theme.light { (white(0.56), white(0.7), (4.0, 0.1), black(0.09)) } else { (white(0.09), white(0.14), (3.0, 0.12), white(0.15)) };
            Skin { mac: true, back, edge: (0.5, edge), shade: Some(shade), curve: 17.0, knob, lit: theme.accent, on: white(1.0), small: 11.0, sign: 15.0 }
        } else {
            Skin { mac: false, back: theme.shade, edge: (1.0, theme.line), shade: None, curve: theme.radius + 4.0, knob: theme.raised, lit: theme.accent, on: theme.on_accent, small: 12.0, sign: 18.0 }
        }
    }

    /// Pole z tłem i brzegiem.
    fn field(&self, node: Node<Msg>) -> Node<Msg> {
        let node = node.round(self.curve).fill(self.back).edge(self.edge.0, self.edge.1);
        match self.shade {
            Some((blur, dark)) => node.shadow(0.0, 1.0, blur, black(dark)),
            None => node,
        }
    }

    fn detail(&self, words: &str) -> Node<Msg> {
        text(words).font(self.small, 400).line(self.small * 1.35).ink(theme::now().muted)
    }
}

const MICROPHONE: &str = r#"<svg viewBox="0 0 20 20"><rect x="7.5" y="3" width="5" height="9" rx="2.5"/><path d="M4.8 9.8a5.2 5.2 0 0 0 10.4 0M10 15v2.2"/><path class="slash" d="m4 3.5 12 13"/></svg>"#;
const SUN: &str = r#"<svg viewBox="0 0 20 20"><circle cx="10" cy="10" r="3.2"/><path d="M10 2.8v1.4m0 11.6v1.4M2.8 10h1.4m11.6 0h1.4M4.9 4.9l1 1m8.2 8.2 1 1m0-10.2-1 1m-8.2 8.2-1 1"/></svg>"#;
const WAVES: &str = r#"<svg viewBox="0 0 20 20"><path class="far" d="M2.8 8.2a10.4 10.4 0 0 1 14.4 0"/><path class="near" d="M5.4 11a6.6 6.6 0 0 1 9.2 0"/><circle fill="currentColor" stroke="none" cx="10" cy="14.4" r="1.4"/></svg>"#;
const RUNE: &str = r#"<svg viewBox="0 0 20 20"><path d="m5.8 6.4 8.2 7.2-4 3.6V2.8l4 3.6-8.2 7.2"/></svg>"#;

/// Mikrofon; wyciszony jest przekreślony, a pod kursorem lekko się unosi.
fn microphone(cx: &mut Cx, id: Id, size: f32, muted: bool, hovered: bool) -> Node<Msg> {
    let (slash, up) = (cx.on(id.of("slash"), muted, over(250.0, PLAIN)), cx.on(id.of("up"), hovered, SPRING));
    icon(MICROPHONE, size).part(part("slash").drawn(slash)).mat(Mat::scale(1.0 + 0.1 * up, 1.0 + 0.1 * up).then(&Mat::shift(0.0, -up)))
}

impl Popup for Quick {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
    fn opened(&mut self, _: &mut Cx) {
        (self.page, self.trouble, self.opener, self.aim) = (Page::Front, None, None, true);
        self.reel.top();
        (self.tell)(Act::Ask);
    }
    fn closed(&mut self, _: &mut Cx) {
        self.let_go();
    }
}

impl Quick {
    fn let_go(&mut self) {
        self.volume.release();
        self.talk.release();
        self.apps.values_mut().chain(self.lamps.values_mut()).for_each(Level::release);
    }
}

impl View for Quick {
    type Msg = Msg;

    fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
        cx.ink = theme::now().text;
        self.sliders.clear();
        self.volume.tick(cx);
        self.talk.tick(cx);
        self.apps.values_mut().chain(self.lamps.values_mut()).for_each(|level| level.tick(cx));
        let skin = Skin::now();
        let view = if self.page == Page::Front { self.front(cx, &skin) } else { self.sheet(cx, &skin) }.shrink(1.0);
        if self.aim {
            // Suwaka może jeszcze nie być: stan przychodzi już po otwarciu.
            let wanted = if self.page == Page::Front { [self.opener, Some("volume".into())] } else { [Some("back".into()), None] };
            if let Some(id) = wanted.into_iter().flatten().find(|id| view.holds(*id)) {
                self.aim = false;
                cx.focus_unseen(id);
            }
        }

        // Karta płynnie zmienia wysokość, a treść wjeżdża z boku.
        let (wide, room) = (cx.size.w - 2.0 * ROOM.0 - 2.0, cx.size.h - 2.0 * ROOM.1 - 2.0);
        let full = measure(&view, Some(wide), cx.words()).h.min(room);
        let way = cx.play("way", self.moves, 300.0).filter(|_| self.high > 0.0).map(|t| EASE.at(t));
        self.high = way.map_or(full, |t| self.from + (full - self.from) * t);
        let view = match way {
            Some(t) => {
                let side = if self.page == Page::Front { -26.0 } else { 26.0 };
                column([view.opacity(t.clamp(0.01, 1.0)).mat(Mat::shift(side * (1.0 - t), 0.0)).layer()]).h(self.high).clip()
            }
            None => self.frame.enter(cx, view),
        };
        self.frame.node(cx, vec![view])
    }

    fn update(&mut self, message: Msg, cx: &mut Cx) {
        let now = cx.now;
        self.aim = false; // człowiek jest już gdzie indziej
        match message {
            Msg::Go(page, from) => self.go(page, from),
            Msg::Turn(which) => {
                if self.toggles[which].busy {
                    return; // poprzednia zmiana jeszcze trwa
                }
                let on = !self.is_on(which);
                self.toggles[which] = Toggle { wish: Some(on), busy: true, news: false };
                self.change(match which {
                    WIFI => Change::Wifi { on },
                    BLUETOOTH => Change::Bluetooth { on },
                    _ => Change::Mute { input: true, muted: !on },
                });
            }
            Msg::Hush => {
                if let Some(output) = self.output() {
                    self.change(Change::Mute { input: false, muted: !output.muted });
                }
            }
            Msg::Level(slot, hand) => {
                if let Some(order) = self.slider(&slot).and_then(|level| level.hand(hand, now)) {
                    self.order(slot, order);
                }
            }
            Msg::AppMute(id) => {
                if let Some(real) = self.real(&Slot::App(id.clone())) {
                    self.change(Change::AppMute { id, muted: !real.muted });
                }
            }
            Msg::Device(id) => {
                let sound = self.state.sound.as_ref();
                let used = sound.is_some_and(|sound| sound.outputs.iter().chain(&sound.inputs).any(|device| device.id == id && device.current));
                if !used {
                    self.change(Change::Device { id });
                }
            }
            Msg::Join(name) => self.join(name),
            Msg::Roll(roll) => self.reel.update(cx, "scroll".into(), roll),
            Msg::Act(act) => (self.tell)(act),
        }
    }

    fn key(&mut self, key: Key, cx: &mut Cx) -> bool {
        let Key::Down(code, _) = key else { return false };
        if code == keys::ESCAPE {
            (self.tell)(Act::Close);
            return true;
        }
        let slot = self.sliders.iter().find(|(id, _)| cx.focused(*id)).map(|(_, slot)| slot.clone());
        let (Some(by), Some(slot)) = (level::step(code), slot) else { return false };
        self.update(Msg::Level(slot, Hand::Step(by)), cx);
        true
    }

    fn focused(&mut self, id: Id, _: &mut Cx) {
        self.aim = false;
        self.reel.show(id);
    }

    fn focus(&mut self, has: bool, _: &mut Cx) {
        if !has {
            self.let_go();
        }
    }
}
