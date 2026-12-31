//! Górny albo dolny pasek. Trzy układy: osobne wyspy ze szkła, jeden pas i pigułka na środku.
//! Jedno okno na monitor. Widok sam dzieli miejsce, a o wszystko, czego nie umie, prosi przez `Tell<Act>`.

mod bits;
mod forecast;
mod helper;
mod kept;
mod pill;
mod share;
mod steps;

pub use bits::picture_side;
pub use forecast::Forecast;
pub use helper::{Event, Voice};
pub use pill::{Marks, Open, Shape};

use crate::{
    bell::{self, Bell},
    life::Life,
    limits::{self, Limits},
    look::{Edge, Look, Piece},
    meters::{self, Meters},
    music::{self, Music},
    news::{self, News},
    openbot,
    rail::Rail,
    sky,
    theme::{self, Dress, Theme},
    time::Local,
    touch,
    wheel::Wheel,
    Tell,
};
use canvas::{
    curve::{over, Curve, Move, EASE, PLAIN},
    geom::{Edges, Mat, Rect},
    node::{blank, row, text, Id, Node, Place, Role},
    stage::{Cx, View},
    text::Type,
};
use kept::Kept;
use pill::{mark, Mode, Pill, Spot};
use serde::Deserialize;
use share::{lay, lay_pill, long, Fit, Item, Rows, Tiles};
use std::rc::Rc;
use steps::{Step, Steps};
use words::pick;

/// Otwarte okna jednego programu (zdarzenie `groups`).
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Group {
    pub target: String,
    pub name: String,
    pub windows: Vec<Window>,
    pub active: bool,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Window {
    pub title: String,
}

/// Głośność, sieć i bateria (zdarzenie `status`).
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Status {
    pub volume: Option<u8>,
    pub muted: bool,
    pub network: String,
    pub battery: Option<u8>,
    pub charging: bool,
}

/// Co jest włączone w Centrum (zdarzenie `parts`).
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Parts {
    pub weather: bool,
    pub music: bool,
    pub limits: bool,
    pub openbot: bool,
    pub notices: bool,
    pub meters: bool,
    pub assistant: bool,
    pub preview: bool,
}

/// Dzisiejsze wydarzenie do dymka zegara.
#[derive(Clone, PartialEq, Debug)]
pub struct Date {
    /// W milisekundach od 1970 roku.
    pub start: i64,
    pub whole: bool,
    pub title: String,
}

/// O co pasek prosi program. W komentarzach polecenie, które to zastępuje.
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// Przełącza otwarty program (`click_app`). `area` to miejsce kafelka w oknie.
    Click { target: String, area: Rect },
    /// Wskaźnik wszedł na otwarty program (`hover_app`).
    Hover { target: String, area: Rect },
    /// Menu otwartego programu (`app_menu`).
    AppMenu(String),
    /// Menu paska (`show_menu`).
    Menu,
    /// Okienko nad tym miejscem, czasem o kimś konkretnym (`open_popup`).
    Popup { name: &'static str, area: Rect, about: Option<String> },
    /// Pulpit albo Menedżer zadań (`system`).
    System(&'static str),
    /// Ustawienia pamięci w Windows (`launch`).
    Storage,
    /// Głośność komputera (`quick_set`); po niej program woła `Panel::turned`.
    Turn(i32),
    /// Muzyka: `music_play`, `music_press` i `music_turn`.
    Music(music::Act),
    /// Rozmowa z asystentem (`toggle_assistant`).
    Assistant,
    /// Zatrzymuje obcą aplikację (`agent_stop`).
    Stop,
    /// Kształt pigułki (`pill_shape`).
    Shape(Shape, Marks),
    /// Zegary obciążenia widać albo nie: tylko wtedy warto mierzyć.
    Measure(bool),
    /// Zaczął się nowy dzień, więc potrzebna jest nowa lista wydarzeń.
    Day,
    /// Szerokości do zapamiętania na następne uruchomienie.
    Keep(String),
}

#[derive(Clone)]
pub enum Msg {
    Popup(&'static str, Id),
    App(String, Id),
    AppOver(String, Id),
    AppMenu(String),
    Menu,
    System(&'static str),
    Turn(f32),
    Assistant,
    Stop,
    Music(music::Msg),
    News(news::Msg),
    Limits(limits::Msg),
    Openbot(openbot::Msg),
    Meters(meters::Msg),
    Bell(bell::Msg),
}

const MUSIC: &str = "music";
const GITHUB: &str = "github";
/// Szerokość muzyki i GitHuba zmienia się płynnie.
const WIDER: (Move, Move) = (over(420.0, EASE), over(500.0, EASE));
const AT_ONCE: Move = over(0.0, Curve::Linear);
/// Zjazd z ekranu przy zmianie układu.
const FALL: Move = over(180.0, Curve::Bezier(0.5, 0.0, 0.9, 0.5));

/// Szerokość napisu.
fn wide(cx: &Cx, words: &str, size: f32, weight: u16, tabular: bool) -> f32 {
    if words.is_empty() { 0.0 } else { cx.words().width(words, Type { size, weight, tabular, ..Type::default() }) }
}

/// Elementy z jednej rodziny dzielą wyspę, gdy stoją obok siebie. Pozostałe są wyspami same.
fn kin(piece: Piece) -> Option<&'static str> {
    match piece {
        Piece::Start | Piece::Search | Piece::Assistant | Piece::Apps => Some("nav"),
        Piece::Tray | Piece::Status | Piece::Notices | Piece::Clock | Piece::Desktop => Some("aside"),
        _ => None,
    }
}

pub struct Panel {
    tell: Tell<Act>,
    look: Option<Rc<Look>>,
    light: bool,
    theme: Rc<Theme>,
    steps: Steps,
    kept: Kept,
    /// Program mówi, kiedy pasek jest na ekranie.
    visible: bool,
    parts: Parts,
    groups: Vec<Group>,
    status: Status,
    turning: Wheel,
    forecast: Forecast,
    pub music: Music,
    pub news: News,
    pub limits: Limits,
    pub openbot: openbot::Widget,
    pub meters: Meters,
    pub bell: Bell,
    helper: helper::Helper,
    life: Life,
    copied: Option<f32>,
    dates: Vec<Date>,
    day: Option<i64>,
    pill: Pill,
    shape: Option<(Shape, Marks)>,
    /// Okładka i godzina w swojej części pigułki: która to część i gdzie w niej.
    spots: [Option<(usize, Rect)>; 2],
    measuring: bool,
    /// Czas od 1970 roku w milisekundach i przesunięcie strefy w minutach. Próby podają swój.
    pub clock: fn() -> (i64, i64),
}

impl Panel {
    /// `kept` to zapis z `Act::Keep`, pusty przy pierwszym uruchomieniu.
    pub fn new(tell: Tell<Act>, kept: &str, clock: fn() -> (i64, i64)) -> Self {
        Panel {
            tell, look: None, light: false, theme: theme::now(), steps: Steps::default(), kept: Kept::read(kept), visible: false, parts: Parts::default(), groups: Vec::new(), status: Status::default(),
            turning: Wheel::default(), forecast: Forecast::default(), music: Music::default(), news: News::default(), limits: Limits::default(), openbot: Default::default(), meters: Meters::default(), bell: Bell::default(),
            helper: Default::default(), life: Life::new(false), copied: None, dates: Vec::new(), day: None, pill: Pill::default(), shape: None, spots: [None; 2], measuring: false, clock,
        }
    }

    /* ---- co mówi program ---- */

    /// Nowy styl albo układ (zdarzenie `look`).
    pub fn look(&mut self, look: Rc<Look>, light: bool, cx: &mut Cx) {
        if light != self.light {
            self.light = light;
            if let Some(look) = &self.look {
                self.theme = Rc::new(Theme::new(look, light));
            }
        }
        let seen = self.visible && self.look.is_some();
        if let Some(look) = self.steps.look(look, seen, cx.now) {
            self.wear(look);
        }
    }
    /// Okna stoją już po zmianie o tym numerze (zdarzenie `landed`).
    pub fn landed(&mut self, number: u32) {
        self.steps.landed(number);
    }
    fn wear(&mut self, look: Rc<Look>) {
        self.theme = Rc::new(Theme::new(&look, self.light));
        self.life.style(match look.style.life {
            crate::look::Life::None => "none",
            crate::look::Life::Wave => "wave",
            crate::look::Life::Aurora => "aurora",
            crate::look::Life::Light => "light",
            crate::look::Life::Weather => "weather",
        });
        self.life.accent(self.theme.accent, !self.light);
        if !look.style.bar.island {
            (self.shape, self.spots) = (None, [None; 2]);
            self.pill.leave_style();
        }
        self.look = Some(look);
    }

    /// Schowany pasek nie ma klatek, więc zmiana układu kończy się w nim od razu.
    pub fn shown(&mut self, visible: bool) {
        self.visible = visible;
        if !visible {
            if let Some(look) = self.steps.finish() {
                self.wear(look);
            }
            self.openbot.sleep();
            self.measure(false);
        }
    }
    pub fn covered(&mut self, covered: bool) {
        self.pill.covered = covered;
    }
    /// Z pigułki coś wyrosło albo do niej wróciło (zdarzenie `pill-popup`).
    pub fn grown(&mut self, open: Option<Open>) {
        self.pill.grown(open);
    }
    pub fn groups(&mut self, groups: Vec<Group>) {
        self.groups = groups;
    }
    pub fn parts(&mut self, parts: Parts) {
        self.parts = parts;
    }
    pub fn status(&mut self, status: Status) {
        self.status = status;
    }
    pub fn volume(&mut self, level: Option<u8>, muted: bool) {
        (self.status.volume, self.status.muted) = (level, muted);
    }
    /// Poprzednia zmiana głośności doszła.
    pub fn turned(&mut self) {
        if let Some(by) = self.turning.sent() {
            (self.tell)(Act::Turn(by));
        }
    }
    pub fn weather(&mut self, weather: Result<sky::Weather, String>) {
        if self.forecast.set(weather) {
            self.kept.settle(Piece::Weather);
        }
        self.life.sky(self.forecast.sky());
    }
    pub fn github(&mut self, data: news::Data) {
        self.news.set(data);
        self.kept.settle(Piece::Github);
    }
    pub fn limit(&mut self, data: limits::Data) {
        self.limits.set(data);
        self.kept.settle(Piece::Limits);
    }
    pub fn agents(&mut self, bot: Option<openbot::Bot>) {
        self.openbot.set(bot);
        self.kept.settle(Piece::Openbot);
    }
    pub fn copied(&mut self, percent: Option<f32>) {
        self.copied = percent;
    }
    pub fn agent(&mut self, event: Event, now: f64) {
        self.helper.hear(event, now);
    }
    pub fn voice(&mut self, voice: Voice) {
        self.helper.voice(voice);
    }
    pub fn dates(&mut self, dates: Vec<Date>) {
        self.dates = dates;
    }

    /// Co stoi na pasku i gdzie, od lewej: nazwy elementów każdej wyspy i jej miejsce w oknie. Dla prób.
    pub fn isles(&self, cx: &Cx) -> Vec<(String, Rect)> {
        let Some(look) = &self.look else { return Vec::new() };
        let name = |isle: &Vec<Piece>| isle.iter().map(|piece| format!("{piece:?}").to_lowercase()).collect::<Vec<_>>().join("+");
        let blocks = self.blocks(look);
        let mut list: Vec<_> = blocks.iter().flatten().filter_map(|isle| Some((name(isle), cx.place(Id::from("isle").of(isle[0] as usize))?))).collect();
        list.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
        list
    }

    fn measure(&mut self, on: bool) {
        if self.measuring != on {
            self.measuring = on;
            (self.tell)(Act::Measure(on));
        }
    }

    /* ---- układ ---- */

    /// Czy ten element jest teraz na pasku.
    fn stands(&self, look: &Look, piece: Piece) -> bool {
        match piece {
            Piece::Apps => !look.docked && !self.groups.is_empty(), // resztę trzyma dok
            Piece::Title => self.active().is_some(),
            Piece::Assistant => self.parts.assistant || self.helper.foreign(), // wyłączony wraca, bo nim się zatrzymuje obcą aplikację
            Piece::Weather => self.parts.weather,
            Piece::Music => self.parts.music,
            Piece::Github => self.news.is_on() || self.kept.width(Piece::Github, &look.style).is_some(), // czy jest włączony, wiadomo dopiero po chwili
            Piece::Meters => self.parts.meters,
            Piece::Limits => self.parts.limits,
            Piece::Openbot => self.parts.openbot,
            Piece::Notices => self.parts.notices,
            _ => true,
        }
    }
    fn active(&self) -> Option<&str> {
        self.groups.iter().find(|group| group.active).map(|group| group.name.as_str()).filter(|name| !name.is_empty())
    }

    /// Wyspy i samodzielne widgety w kolejności, której chce styl.
    fn blocks(&self, look: &Look) -> [Vec<Vec<Piece>>; 3] {
        let bar = &look.style.bar;
        [&bar.left, &bar.center, &bar.right].map(|side| {
            let mut row: Vec<Vec<Piece>> = Vec::new();
            let mut last = None;
            for piece in side {
                let own = kin(*piece);
                if own.is_none() || own != last {
                    row.push(Vec::new());
                }
                last = own;
                if self.stands(look, *piece) {
                    row.last_mut().unwrap().push(*piece);
                }
            }
            row.retain(|isle| !isle.is_empty());
            row
        })
    }

    /// Szerokość elementu wyspy.
    fn wide(&self, cx: &Cx, rail: &Rail, piece: Piece, isle: &[Piece], now: &Local, corner: bool) -> f32 {
        match piece {
            Piece::Start | Piece::Search | Piece::Assistant => bits::tile(rail),
            Piece::Apps => {
                let (before, after) = dividers(rail, isle);
                self.groups.len() as f32 * bits::tile(rail) + 11.0 * (before as u8 + after as u8) as f32
            }
            Piece::Tray => bits::slim(rail),
            Piece::Status => bits::status_wide(rail, &self.status),
            Piece::Notices => self.bell.width(rail),
            Piece::Clock => bits::clock_wide(cx, rail, &now.clock(), &now.short()),
            _ => {
                let (left, right) = rim(isle);
                10.0 + left + right - if corner { share::EDGE } else { 0.0 }
            }
        }
    }

    fn isle_wide(&self, cx: &Cx, rail: &Rail, isle: &[Piece], now: &Local, corner: bool) -> f32 {
        let inside: f32 = isle.iter().map(|piece| self.wide(cx, rail, *piece, isle, now, corner && Some(piece) == isle.last())).sum();
        if rail.strip {
            return inside + 2.0 * (isle.len() - 1) as f32;
        }
        let (left, right) = pads(isle);
        inside + left + right + 2.0
    }

    fn widget(&self, cx: &Cx, rail: &Rail, look: &Look, piece: Piece) -> Item {
        let widths = &look.style.widths;
        let small = rail.cell + 8.0;
        let card = |chosen: f32| Fit::Card { want: if chosen < share::TIGHT { small } else { chosen }, small, least: share::TIGHT };
        let (fit, min, fair) = match piece {
            Piece::Meters => {
                // W pigułce podpisy zajęłyby połowę miejsca; mówią je dymki.
                let list: Vec<f32> = self.meters.widths(cx, rail).into_iter().map(f32::ceil).collect();
                let (most, min) = (if rail.island { list[1] } else { f32::INFINITY }, *list.last().unwrap());
                (Fit::Shapes { list, most }, min, None)
            }
            Piece::Limits => {
                let list: Vec<f32> = self.limits.widths(cx, rail).into_iter().map(f32::ceil).collect();
                let end = list.len();
                let (tight, bare, few) = (list[end - 3], list[end - 2], list[end - 1]);
                // Liczby są ważniejsze od podanej szerokości: przy trzecim koncie nie znikają, dopóki na pasku jest na nie miejsce.
                let most = match widths.limits {
                    None => list[0],
                    Some(given) if given < 86.0 => bare,
                    Some(given) => given.max(tight),
                };
                (Fit::Shapes { list, most }, few, Some(bare))
            }
            Piece::Music => {
                // W pigułce szkoda miejsca na „Nic nie gra”.
                let quiet = rail.island && self.music.is_idle();
                (card(if quiet { small } else { widths.music.unwrap_or(232.0) }), small, None)
            }
            Piece::Github => (card(widths.github.unwrap_or(300.0)), small, None),
            Piece::Openbot => {
                let most = self.openbot.fit(cx, rail, f32::INFINITY).ceil();
                let mut list = vec![most];
                list.extend(self.openbot.widths(cx, rail).into_iter().map(f32::ceil).filter(|width| *width < most));
                let fit = if self.openbot.has_faces() { Fit::Shapes { list, most } } else { Fit::Card { want: most, small, least: most.min(110.0) } };
                (fit, small, None)
            }
            Piece::Weather => {
                let (fit, min) = self.forecast.fit(cx, rail, widths.weather);
                (fit, min, None)
            }
            _ => {
                let natural = (wide(cx, self.active().unwrap_or_default(), 13.0, 600, false) + if rail.strip { 18.0 } else { 26.0 }).ceil();
                let want = natural.min(240.0);
                (Fit::Words { want, min: want.min(64.0), legible: 0.0 }, want.min(64.0), None)
            }
        };
        let fit = match self.kept.width(piece, &look.style) {
            Some(kept) => Fit::Kept(kept, Box::new(fit)),
            None => fit,
        };
        Item::widget(piece, fit, min, fair)
    }

    /* ---- rysowanie ---- */

    fn draw_widget(&mut self, cx: &mut Cx, rail: &Rail, look: &Look, item: &Item, now: Local, offset: i64) -> Node<Msg> {
        let small = item.width < share::TIGHT;
        match item.piece {
            Piece::Meters => {
                let shape = self.meters.widths(cx, rail).iter().position(|width| width.ceil() <= item.width).unwrap_or(2);
                self.meters.node(cx, rail, shape).map(Msg::Meters)
            }
            Piece::Limits => {
                let shape = self.limits.widths(cx, rail).iter().position(|width| width.ceil() <= item.width).unwrap_or(limits::SHAPES - 1);
                self.limits.node(cx, rail, shape).map(Msg::Limits)
            }
            Piece::Music => self.music.node(cx, rail, MUSIC.into(), item.width, small).map(Msg::Music),
            Piece::Github => self.news.node(cx, rail, GITHUB.into(), item.width, small, now, offset).map(Msg::News),
            Piece::Openbot => self.openbot.node(cx, rail, item.width).map(Msg::Openbot),
            Piece::Weather => self.forecast.node(cx, rail, &look.style.bar, item.width, Msg::Popup("weather", "weather".into())),
            _ => {
                let name = self.active().unwrap_or_default().to_owned();
                let theme = theme::now();
                let title = row([text(name.clone()).font(13.0, 600).flex()]).pad(Edges::sides(0.0, if rail.strip { 9.0 } else { 13.0 })).size(item.width, rail.widget()).id("title").tip(name);
                if rail.strip { title } else { title.glassy(&theme).round(theme.radius) }
            }
        }
    }

    fn draw_isle(&mut self, cx: &mut Cx, rail: &Rail, look: &Look, isle: &[Piece], width: f32, shown: usize, now: &Local, corner: bool) -> Node<Msg> {
        let theme = theme::now();
        let mut list: Vec<Node<Msg>> = Vec::new();
        for piece in isle {
            let node = match piece {
                Piece::Start => bits::start(cx, rail, look),
                Piece::Search => bits::search(cx, rail),
                Piece::Assistant => bits::assistant(cx, rail, look, &self.helper),
                Piece::Apps => {
                    let (before, after) = dividers(rail, isle);
                    let line = || blank().size(1.0, rail.cell - 14.0).margin(Edges::sides(0.0, 5.0)).fill(theme.line);
                    let tiles: Vec<_> = self.groups.iter().take(shown).map(|group| bits::app(cx, rail, group, self.parts.preview)).collect();
                    row(before.then(line).into_iter().chain(tiles).chain(after.then(line)))
                }
                Piece::Tray => bits::tray(cx, rail),
                Piece::Status => {
                    let turning = self.turning.turning(cx);
                    bits::status(cx, rail, &self.status, turning)
                }
                Piece::Notices => {
                    let node = self.bell.node(cx, rail).map(Msg::Bell);
                    if rail.strip { node.h(rail.height) } else { node }
                }
                Piece::Clock => {
                    let next = self.dates.iter().find(|date| !date.whole && date.start > now.unix && Local::new(date.start, (self.clock)().1).days() == now.days());
                    let next = next.map(|date| {
                        let title = if date.title.trim().is_empty() { pick("Bez tytułu", "No title") } else { &date.title };
                        format!("\n{}: {} {title}", pick("Następne", "Next"), Local::new(date.start, (self.clock)().1).clock())
                    });
                    bits::clock(cx, rail, &now.clock(), &now.short(), &(now.full() + &next.unwrap_or_default()))
                }
                _ => {
                    let id = Id::from("desktop");
                    let hovered = cx.hovered(id);
                    let lit = cx.on(id.of("lit"), hovered, canvas::curve::TOUCH);
                    let (left, right) = rim(isle);
                    let name = pick("Pokaż pulpit", "Show desktop");
                    let mut edge = blank().size(10.0, if rail.strip { rail.height } else { rail.high - 2.0 }).id(id).fill(theme.accent.fade(lit)).click(Msg::System("desktop")).tip(name).role(Role::Button, name);
                    let line = || blank().w(1.0).fill(theme.line);
                    if left > 0.0 {
                        edge = edge.kid(line().place(Place { l: Some(0.0), t: Some(0.0), b: Some(0.0), r: None }));
                    }
                    if isle.last() != Some(piece) {
                        edge = edge.kid(line().place(Place { r: Some(0.0), t: Some(0.0), b: Some(0.0), l: None }));
                    }
                    edge.margin(Edges::css(0.0, right - if corner { share::EDGE } else { 0.0 }, 0.0, left))
                }
            };
            list.push(node.shrink(0.0));
        }
        if rail.strip {
            return row(list).gap(2.0).size(width, rail.height);
        }
        let (left, right) = pads(isle);
        let edged = isle.contains(&Piece::Desktop);
        let inside = row(list).pad(Edges::css(0.0, right + 1.0, 0.0, left + 1.0)).size(width, rail.high);
        let node = blank().size(width, rail.high).round(theme.radius).glassy(&theme);
        node.kid(if edged { inside.round(theme.radius).clip().over() } else { inside.over() })
    }

    /// Wszystko, co stoi w jednej części, ustawione od `from`.
    #[allow(clippy::too_many_arguments)]
    fn draw_row(&mut self, cx: &mut Cx, rail: &Rail, look: &Look, side: usize, items: &[Item], isles: &[Vec<Piece>], shown: usize, now: Local, offset: i64) -> Vec<Node<Msg>> {
        let middle = cx.size.w / 2.0;
        let arrives = if let Step::In(since) = self.steps.step { Some(cx.now - since) } else { None };
        let mut nodes = Vec::new();
        let count = items.len();
        for (index, item) in items.iter().enumerate().filter(|(_, item)| item.seen()) {
            let isle = isles.get(index).map(Vec::as_slice).unwrap_or_default();
            let node = if isle.is_empty() {
                bits::copying(cx, rail, self.copied.unwrap_or(0.0))
            } else if item.fit.is_some() {
                self.draw_widget(cx, rail, look, item, now, offset)
            } else {
                self.draw_isle(cx, rail, look, isle, item.width, shown, &now, side == 2 && index + 1 == count && corner(rail, isle))
            };
            let high = if rail.island { rail.height } else { cx.size.h };
            let place = Id::from("isle").of(isle.first().map_or(usize::MAX, |piece| *piece as usize));
            let mut spot = row([node.shrink(0.0)]).id(place).at(item.x, 0.0).size(item.width, high);
            if let Some(gone) = arrives {
                // Elementy wjeżdżają od środka paska ku bokom.
                let late = ((item.x + item.width / 2.0 - middle).abs() / middle * 170.0).round() as f64;
                let k = EASE.at((((gone - late) / 500.0) as f32).clamp(0.0, 1.0));
                if k < 1.0 {
                    cx.soon();
                    spot = spot.layer().mat(Mat::shift(0.0, 0.6 * beyond(rail, cx.size.h) * (1.0 - k))).opacity(k);
                }
            }
            nodes.push(spot);
        }
        nodes
    }

    /// Szerokość muzyki i GitHuba zmienia się płynnie, a sąsiedzi jadą razem z nią.
    fn glide(&self, cx: &mut Cx, rail: &Rail, rows: &mut Rows) {
        for (side, row) in rows.iter_mut().enumerate() {
            let list: Vec<f32> = row.iter().map(|item| {
                let how = if item.piece == Piece::Github && !rail.strip { WIDER.1 } else { WIDER.0 };
                match item.piece {
                    Piece::Music | Piece::Github if item.seen() => cx.ease(Id::from("wide").of(item.piece as usize), item.width, how).round() - item.width,
                    _ => 0.0,
                }
            }).collect();
            let all: f32 = list.iter().sum();
            let mut before = match side { 0 => 0.0, 1 => -(all / 2.0).round(), _ => -all };
            for (item, more) in row.iter_mut().zip(list) {
                (item.x, item.width) = (item.x + before, item.width + more);
                before += more;
            }
        }
    }

    fn paint(&mut self, cx: &mut Cx, look: &Look) -> Node<Msg> {
        let bar = &look.style.bar;
        let rail = Rail::new(bar);
        let theme = theme::now();
        cx.ink = theme.text;
        let (unix, offset) = (self.clock)();
        let now = Local::new(unix, offset);
        cx.later(now.to_minute() + 5.0);
        if self.day != Some(now.days()) {
            self.day = Some(now.days());
            (self.tell)(Act::Day);
        }
        self.helper.step(cx);
        self.pill.held = self.helper.foreign();
        if let Some(left) = self.kept.step(cx.now) {
            cx.later(left);
        }
        self.news.step(cx);
        self.life.play(self.music.is_playing());

        let isles = self.blocks(look);
        let mut rows: Rows = Default::default();
        for (side, list) in isles.iter().enumerate() {
            let count = list.len();
            rows[side] = list.iter().enumerate().map(|(index, isle)| match kin(isle[0]) {
                Some(_) => Item::firm(isle[0], self.isle_wide(cx, &rail, isle, &now, side == 2 && index + 1 == count && corner(&rail, isle))),
                None => self.widget(cx, &rail, look, isle[0]),
            }).collect();
        }
        if rail.island && self.copied.is_some() {
            rows[1].push(Item::firm(Piece::Desktop, bits::tile(&rail)));
        }
        let home = isles.iter().flatten().find(|isle| isle.contains(&Piece::Apps)).map(|isle| isle[0]);
        let tiles = Tiles { count: if home.is_some() { self.groups.len() } else { 0 }, wide: bits::tile(&rail) };
        let gap = if rail.strip { 4.0 } else { 8.0 };
        let loud = self.news.is_loud();
        let shown = if rail.island { lay_pill(&mut rows, Pill::room(cx.size.w), gap, tiles, home) } else { lay(&mut rows, cx.size.w, gap, tiles, home, loud) };
        for item in rows.iter().flatten().filter(|item| item.fit.is_some() && item.seen() && !(loud && item.piece == Piece::Github)) {
            self.kept.keep(item.piece, item.width, &look.style);
        }
        if !self.news.is_on() {
            self.kept.keep(Piece::Github, 0.0, &look.style);
        }
        if let Some(text) = self.kept.text() {
            (self.tell)(Act::Keep(text));
        }
        if rail.island {
            return self.paint_pill(cx, &rail, look, rows, isles, shown, now, offset, gap);
        }
        self.pill.mode = Mode::Off;
        self.measure(rows.iter().flatten().any(|item| item.piece == Piece::Meters && item.seen()));
        self.glide(cx, &rail, &mut rows);
        let mut body = blank().full();
        if rail.strip {
            body = body.glass(theme.tint, theme.solid);
            self.life.show(true);
            if self.life.painter().is_some() {
                let (w, h) = (cx.size.w, cx.size.h);
                body = body.kid(self.life.node(cx, "life", w, h, (0.0, w)).at(0.0, 0.0).layer());
            }
        }
        let mut all = Vec::new();
        for (side, items) in rows.iter().enumerate() {
            all.extend(self.draw_row(cx, &rail, look, side, items, &isles[side], shown, now, offset));
        }
        // Nad tłem, które rusza się osobno, treść też musi mieć swoją warstwę.
        if rail.strip && self.life.painter().is_some() { body.kid(blank().full().over().layer().kids(all)) } else { body.kids(all) }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_pill(&mut self, cx: &mut Cx, rail: &Rail, look: &Look, rows: Rows, isles: [Vec<Vec<Piece>>; 3], shown: usize, now: Local, offset: i64, gap: f32) -> Node<Msg> {
        let theme = theme::now();
        let middle = cx.size.w / 2.0;
        self.pill.parts = [0, 1, 2].map(|side| long(&rows[side], gap));
        (self.pill.height, self.pill.screen) = (rail.height, cx.size.w);
        let near = cx.hovered("pill");
        self.pill.point(near, cx);
        let (spot, how, shape) = self.pill.step(cx);
        let mode = self.pill.mode;
        let how = how.unwrap_or(AT_ONCE);
        let [w, h, top, aside] = cx.pose("pill-size", [spot.width, spot.height, spot.top, spot.aside], how);
        let at = cx.pose("pill-at", [spot.at[0], spot.at[1], spot.at[2], 0.0], how);
        let left = middle + aside - w / 2.0;

        let glass = cx.on("pill-glass", mode != Mode::Sunk, over(200.0, PLAIN));
        let mut inside = blank().full().over().round(h / 2.0).clip();
        if glass > 0.0 {
            inside = inside.kid(blank().full().over().glassy(&theme).round(h / 2.0).opacity(glass));
        }
        // Pod okienkiem pigułki nie widać, a na Starcie nie ma ona własnego szkła.
        self.life.show(!matches!(mode, Mode::Under | Mode::Sunk));
        if self.life.painter().is_some() && glass > 0.0 {
            let wide = self.pill.canvas();
            let node = self.life.node(cx, "life", wide, rail.height, ((wide - w) / 2.0 + aside, w));
            inside = inside.kid(node.at(middle - wide / 2.0 - left, h - rail.height).opacity(glass).layer());
        }

        let mut bottom = self.pill.bottom().unwrap_or(f32::INFINITY);
        let mut hidden = Vec::new();
        for (side, item) in rows[1].iter().map(|item| (1, item)).chain(rows[2].iter().rev().map(|item| (2, item))).filter(|(_, item)| item.seen()) {
            bottom -= item.width + gap;
            if bottom < -gap {
                hidden.push((side, item.piece));
            }
        }
        for side in 0..3 {
            let sees = self.pill.sees(side);
            let part = cx.on(Id::from("pill-part").of(side), sees, over(if mode == Mode::Mini { 100.0 } else { 220.0 }, PLAIN));
            if part <= 0.0 {
                continue;
            }
            let area = Id::from("pill-area").of(side);
            let nodes = self.draw_row(cx, rail, look, side, &rows[side], &isles[side], shown, now, offset);
            let nodes: Vec<_> = nodes.into_iter().zip(rows[side].iter().filter(|item| item.seen())).map(|(node, item)| {
                let gone = hidden.contains(&(side, item.piece));
                let seen = cx.on(area.of(item.piece as usize), !gone, over(200.0, PLAIN));
                let node = if seen < 1.0 { node.layer().opacity(seen) } else { node };
                if gone { node.off() } else { node }
            }).collect();
            let node = blank().at((middle + at[side] - left).round(), 0.0).size(self.pill.parts[side], rail.height).id(area).kids(nodes).layer().opacity(part);
            inside = inside.kid(if sees { node } else { node.off() });
            // Skąd okładka i godzina polecą do okienka.
            if let Some(home) = cx.place(area) {
                for (index, id) in [Id::from("music").of("cover"), Id::from("time")].into_iter().enumerate() {
                    if let Some(place) = cx.place(id) {
                        if place.x >= home.x - 1.0 && place.x <= home.x + home.w {
                            self.spots[index] = Some((side, Rect { x: place.x - home.x, y: place.y - home.y, ..place }));
                        }
                    }
                }
            }
        }
        let time = now.clock();
        let mini = cx.on("pill-mini", mode == Mode::Mini, if mode == Mode::Mini { over(200.0, PLAIN).after(120.0) } else { over(140.0, PLAIN) });
        if mini > 0.0 {
            inside = inside.kid(text(time.clone()).font(13.5, 600).tabular().place(Place::default()).layer().opacity(mini));
        }
        if self.helper.mic() {
            // Mikrofon działa, a jego przycisk może być akurat schowany.
            inside = inside.kid(blank().size(5.0, 5.0).round(2.5).fill(theme.good).at(4.0, h / 2.0 - 2.5).layer());
        }
        self.measure(rows.iter().enumerate().any(|(side, row)| self.pill.sees(side) && row.iter().any(|item| item.piece == Piece::Meters && item.seen())));
        self.report(cx, &spot, shape, &time);

        let shade = cx.on("pill-shade", mode != Mode::Sunk, over(200.0, PLAIN));
        let pill = blank().at(left, top).size(w, h).round(h / 2.0).id("pill").solid().layer();
        blank().full().kid(pill.when(shade > 0.0, |pill| pill.shadow(0.0, 2.0, 7.0, canvas::color::black(0.26 * shade))).kid(inside))
    }

    /// Mówi programowi o nowym kształcie, gdy coś się w nim zmieniło.
    fn report(&mut self, cx: &Cx, spot: &Spot, shape: Shape, time: &str) {
        let [cover, clock] = self.spots;
        let clock = if self.pill.mode == Mode::Mini {
            let (w, h) = (wide(cx, time, 13.5, 600, true), 13.5 * 1.35);
            Some([-w / 2.0, spot.top + (pill::MINI.1 - h) / 2.0, w, h])
        } else {
            clock.map(|(side, place)| mark(spot, side, place))
        };
        let marks = Marks { cover: cover.filter(|_| self.pill.mode != Mode::Mini).map(|(side, place)| mark(spot, side, place)), clock };
        let next = (shape, marks);
        if self.shape.as_ref() != Some(&next) {
            (self.tell)(Act::Shape(next.0.clone(), next.1.clone()));
            self.shape = Some(next);
        }
    }
}

/// O ile zjeżdża pasek, żeby zniknąć z ekranu.
fn beyond(rail: &Rail, height: f32) -> f32 {
    if rail.island { -72.0 } else if rail.edge == Edge::Top { -height } else { height }
}

/// Kreska dzieli programy od sąsiadów, więc bez nich jej nie ma.
fn dividers(rail: &Rail, isle: &[Piece]) -> (bool, bool) {
    if rail.strip {
        return (false, false);
    }
    (isle.first() != Some(&Piece::Apps), isle.last() != Some(&Piece::Apps))
}

/// Odstępy wyspy z boków; przy krawędzi, która pokazuje pulpit, nie ma ich.
fn pads(isle: &[Piece]) -> (f32, f32) {
    (if isle.first() == Some(&Piece::Desktop) { 0.0 } else { 4.0 }, if isle.last() == Some(&Piece::Desktop) { 0.0 } else { 4.0 })
}
/// Odstępy obok tej krawędzi.
fn rim(isle: &[Piece]) -> (f32, f32) {
    (if isle.first() == Some(&Piece::Desktop) { 0.0 } else { 3.0 }, if isle.last() == Some(&Piece::Desktop) { 0.0 } else { 3.0 })
}
/// Na pasie sięga samego rogu ekranu.
fn corner(rail: &Rail, isle: &[Piece]) -> bool {
    rail.strip && !rail.island && isle.last() == Some(&Piece::Desktop)
}

impl View for Panel {
    type Msg = Msg;

    fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
        if let Some(look) = self.steps.go(cx) {
            self.wear(look);
        }
        let Some(look) = self.look.clone().filter(|_| self.visible) else { return blank() };
        // Zjeżdżający pasek ma jeszcze stary styl, a reszta okien może mieć już nowy.
        let before = theme::lend((look.clone(), self.theme.clone()));
        let body = self.paint(cx, &look);
        theme::lend(before);
        let rail = Rail::new(&look.style.bar);
        let gone = beyond(&rail, cx.size.h);
        let (away, seen) = match self.steps.step {
            Step::Rest => (0.0, 1.0),
            Step::Out(_) => (cx.enter("shift", 0.0, 1.0, FALL), cx.enter("shift-seen", 1.0, 0.0, over(160.0, Curve::Linear).after(20.0))),
            Step::Wait(_) => (cx.ease("shift", 1.0, AT_ONCE), cx.ease("shift-seen", 0.0, AT_ONCE)),
            Step::In(_) => (cx.ease("shift", 0.0, over(500.0, EASE)), cx.ease("shift-seen", 1.0, over(200.0, PLAIN))),
        };
        let root = blank().full().context(Msg::Menu);
        if away == 0.0 && seen == 1.0 { root.kid(body.over()) } else { root.kid(body.over().layer().mat(Mat::shift(0.0, gone * away)).opacity(seen)) }
    }

    fn update(&mut self, message: Msg, cx: &mut Cx) {
        let tell = self.tell.clone();
        let popup = |cx: &Cx, name: &'static str, id: Id, about: Option<String>| {
            if let Some(area) = touch::field(cx, id) {
                tell(Act::Popup { name, area, about });
            }
        };
        match message {
            Msg::Popup(name, id) => popup(cx, name, id, None),
            Msg::App(target, id) => if let Some(area) = touch::field(cx, id) { tell(Act::Click { target, area }) },
            Msg::AppOver(target, id) => if let Some(area) = touch::field(cx, id) { tell(Act::Hover { target, area }) },
            Msg::AppMenu(target) => tell(Act::AppMenu(target)),
            Msg::Menu => tell(Act::Menu),
            Msg::System(action) => tell(Act::System(action)),
            Msg::Turn(notches) => if let Some(by) = self.turning.roll(notches, cx.now) { tell(Act::Turn(by)) },
            Msg::Assistant => tell(Act::Assistant),
            Msg::Stop => tell(Act::Stop),
            Msg::Music(message) => match self.music.update(message, cx) {
                Some(music::Act::Open) => popup(cx, "music", MUSIC.into(), None),
                Some(act) => tell(Act::Music(act)),
                None => {}
            },
            Msg::News(news::Msg::Open) => popup(cx, "github", GITHUB.into(), None),
            Msg::Limits(message) => if let Some(limits::Act::Open { about, place: Some(area) }) = self.limits.update(message, cx) { tell(Act::Popup { name: "limits", area, about }) },
            Msg::Openbot(message) => if let Some(openbot::Act::Open { area, about }) = self.openbot.update(message, cx) { tell(Act::Popup { name: "openbot", area, about }) },
            Msg::Meters(message) => match self.meters.update(message, cx) {
                Some(meters::Act::Tasks) => tell(Act::System("tasks")),
                Some(meters::Act::Storage) => tell(Act::Storage),
                None => {}
            },
            Msg::Bell(message) => if self.bell.update(message, cx).is_some() { popup(cx, "notices", "bell".into(), None) },
        }
    }
}
