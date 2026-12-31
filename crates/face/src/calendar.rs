//! Okienko pod zegarem: miesiąc, wydarzenia z połączonych kalendarzy, a w wyspie także
//! duży zegar i pogoda.

mod agenda;
mod outside;

pub use agenda::{Calendar, Event, Tone};

use crate::{
    keys,
    popup::{self, Frame, Mark, Popup},
    reel::{Reel, Roll},
    sky::{describe, Weather},
    theme::{self, Theme},
    time::{self, Local, DAY},
    touch::{pose, Pose, REST},
    Tell,
};
use agenda::{fault, groups, nothing, sorted, title, tones, upper, SOON};
use canvas::{
    curve::{over, PLAIN},
    geom::{rect, Edges, Rect},
    node::{blank, column, icon, row, spring, stack, text, Id, Len, Node, Pack, Place, Role, Side},
    stage::{Cx, Key, View},
    text::{Align, Face},
};
use outside::outside;
use words::{pick, plural, say};

const CAMERA: &str = r#"<svg viewBox="0 0 20 20"><rect x="2.5" y="5.5" width="10" height="9" rx="2.4"/><path d="m12.5 9 4.5-2.5v7L12.5 11"/></svg>"#;
/// To, co się skończyło, schodzi z listy, a to, co się zaczęło, się wyróżnia.
const BEAT: f64 = 20_000.0;
/// Bez kalendarzy karta jest zawsze tak wysoka.
const LOW: f32 = 384.0;
/// W wyspie: lewa strona i cała karta, gdy obok miesiąca nic nie ma.
const LEFT: f32 = 322.0;
const ALONE: f32 = 342.0;

/// O co okienko prosi program.
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// Połączone kalendarze (`calendars_state`). Odpowiedź, tak samo jak zdarzenie `calendars`, wraca do `set`.
    State,
    /// Okienko jest otwarte, więc niech kalendarze się odświeżą (`calendars_check`).
    Check,
    /// Wydarzenia między tymi sekundami od 1970 roku (`calendar_events`). Odpowiedź wraca do `events` z tym samym numerem i częścią.
    Events { turn: u32, part: Part, from: i64, to: i64 },
    /// Spotkanie w przeglądarce (`calendar_join`). O kłopocie mówi sam program.
    Join(String),
    /// Połączone kalendarze w Centrum (`widget_settings` z nazwą `calendar`).
    Settings,
    /// Powiadomienia w miejscu tego okienka (`open_popup` z nazwą `notices`); prostokąt to całe okno.
    Notices(Rect),
    /// Prognoza, tylko w wyspie (`weather`). Odpowiedź wraca do `weather` z tym samym numerem.
    Weather(u32),
    /// Strona źródła pogody (`open_from_popup`).
    Open(&'static str),
    /// Zamknij okienko (`close_popup`).
    Close,
}

/// Dni w siatce i najbliższe dwa tygodnie wczytują się osobno.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Grid,
    Soon,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Month(i64),
    Wheel(f32),
    Day(i64),
    Near,
    Roll(Roll),
    Join(String),
    Settings,
    Notices,
    Source,
}

pub struct Card {
    tell: Tell<Act>,
    frame: Frame,
    /// Czas od 1970 roku w milisekundach i przesunięcie strefy w minutach. Próby podają swój.
    clock: fn() -> (i64, i64),
    /// Przesunięcie strefy w minutach w chwili podanej w milisekundach: latem jest inne niż zimą.
    zone: Option<fn(i64) -> i64>,
    /// Miesiące od bieżącego.
    offset: i64,
    /// Część ząbka kółka, która czeka na następny ruch.
    notch: f32,
    calendars: Vec<Calendar>,
    grid: Vec<Event>,
    soon: Vec<Event>,
    /// Pierwszy dzień siatki, o którą ostatnio pytano.
    range: Option<i64>,
    /// Numer ostatniego pytania o wydarzenia i to, co już na nie przyszło.
    turn: u32,
    came: [Option<Vec<Event>>; 2],
    chosen: Option<i64>,
    /// Karta stoi przy pasku, więc każda zmiana jej wysokości przesuwałaby dni pod palcem. Lista dnia ma tyle miejsca, ile najbliższe.
    high: Option<f32>,
    reel: Reel,
    /// Po otwarciu kalendarze mają się odświeżyć, gdy tylko wiadomo, że jakieś są.
    check: bool,
    weather: Option<Weather>,
    asked: u32,
}

impl Card {
    /// Bez tego każda chwila jest liczona z dzisiejszym przesunięciem.
    pub fn zone(self, zone: fn(i64) -> i64) -> Self {
        Card { zone: Some(zone), ..self }
    }
    pub fn new(tell: Tell<Act>, clock: fn() -> (i64, i64)) -> Self {
        Card {
            tell, frame: Frame::hugging(), clock, zone: None, offset: 0, notch: 0.0, calendars: Vec::new(), grid: Vec::new(), soon: Vec::new(), range: None, turn: 0, came: [None, None], chosen: None, high: None,
            reel: Reel::default(), check: false, weather: None, asked: 0,
        }
    }

    /* ---- co mówi program ---- */

    /// Połączone kalendarze: odpowiedź na `Act::State` albo zdarzenie `calendars`. Można je podać przed otwarciem i wtedy okienko otworzy
    /// się już z wydarzeniami.
    pub fn set(&mut self, calendars: Vec<Calendar>, cx: &mut Cx) {
        self.calendars = calendars;
        if self.on() {
            if std::mem::take(&mut self.check) {
                self.act(Act::Check);
            }
        } else {
            (self.grid, self.soon) = (Vec::new(), Vec::new());
            self.settle(None, cx);
        }
        self.range = None;
        self.sync(cx);
        cx.redraw();
    }
    /// Odpowiedź na `Act::Events`. Ta sprzed zmiany miesiąca już się nie liczy, a po nieudanej zostaje to, co było.
    pub fn events(&mut self, turn: u32, part: Part, list: Vec<Event>, cx: &mut Cx) {
        if turn != self.turn || !self.on() {
            return;
        }
        self.came[part as usize] = Some(list);
        if let [Some(_), Some(_)] = &self.came {
            let [grid, soon] = std::mem::take(&mut self.came).map(Option::unwrap_or_default);
            let (first, today) = (self.range.unwrap_or_default(), self.now().days());
            (self.grid, self.soon) = (sorted(grid, first, first + 42), sorted(soon, today, today + SOON));
            cx.redraw();
        }
    }
    /// Odpowiedź na `Act::Weather` z tym numerem. Bez sieci zostaje ostatnia prognoza.
    pub fn weather(&mut self, turn: u32, answer: Option<Weather>, cx: &mut Cx) {
        if turn != self.asked {
            return;
        }
        if let Some(weather) = answer.filter(|weather| weather.data.is_some()) {
            let now = &weather.data.as_ref().expect("jest").current;
            self.frame.sky(Some((describe(now.weather_code).kind, now.is_day != 0)));
            self.weather = Some(weather);
            cx.redraw();
        }
    }

    /* ---- kolejne kroki ---- */

    fn act(&self, act: Act) {
        (self.tell)(act);
    }
    fn now(&self) -> Local {
        let (unix, offset) = (self.clock)();
        Local::new(unix, offset)
    }
    /// Chwila na zegarze człowieka, w sekundach.
    fn wall(&self) -> i64 {
        let (unix, offset) = (self.clock)();
        unix.div_euclid(1000) + offset * 60
    }
    /// Czy jest co pokazywać.
    fn on(&self) -> bool {
        self.calendars.iter().any(|one| one.on)
    }
    /// Pierwszy dzień pokazanego miesiąca.
    fn month(&self) -> Local {
        let now = self.now();
        let months = now.year * 12 + now.month as i64 - 1 + self.offset;
        Local::midnight(time::days(months.div_euclid(12), months.rem_euclid(12) + 1, 1))
    }
    /// Sześć tygodni od poniedziałku obejmuje cały miesiąc.
    fn first(&self) -> i64 {
        let month = self.month();
        month.days() - (month.weekday as i64 + 6) % 7
    }
    /// Gdy siatka pokazuje inne dni, pyta o ich wydarzenia.
    fn sync(&mut self, cx: &mut Cx) {
        let first = self.first();
        if self.range == Some(first) {
            return;
        }
        let held = self.held(self.range.unwrap_or(first), cx);
        self.range = Some(first);
        let seen = first..first + 42;
        if self.chosen.is_some_and(|day| !seen.contains(&day)) {
            self.settle(None, cx);
        }
        if held.is_some_and(|day| !seen.contains(&day)) {
            cx.focus(cell(self.start())); // dzień z klawiaturą zniknął, a ona zostaje na siatce
        }
        self.turn += 1;
        self.came = [None, None];
        if self.on() {
            // Przed zmianą czasu północ wypada o godzinę inaczej, ale program i tak podaje wydarzenia z zapasem dnia.
            let ((_, offset), today, turn) = ((self.clock)(), self.now().days(), self.turn);
            let ask = |part, from: i64, days: i64| Act::Events { turn, part, from: from * DAY - offset * 60, to: (from + days) * DAY - offset * 60 };
            self.act(ask(Part::Grid, first, 42));
            self.act(ask(Part::Soon, today, SOON));
        }
    }
    fn settle(&mut self, day: Option<i64>, cx: &Cx) {
        self.chosen = day;
        self.high = day.and(self.high.or_else(|| cx.place("room").map(|place| place.h)));
    }
    /// Drugie kliknięcie tego samego dnia wraca do najbliższych.
    fn choose(&mut self, day: Option<i64>, cx: &Cx) {
        self.settle(day.filter(|day| self.chosen != Some(*day)), cx);
        self.reel.top();
    }
    fn turn(&mut self, by: i64, cx: &mut Cx) {
        self.offset = if by == 0 { 0 } else { self.offset + by };
        self.sync(cx);
    }
    /// Strzałki na wybranym dniu; za brzegiem miesiąca przechodzą do następnego.
    fn step(&mut self, to: i64, cx: &mut Cx) {
        let (day, now) = (Local::midnight(to), self.now());
        self.offset = day.year * 12 + day.month as i64 - now.year * 12 - now.month as i64;
        cx.focus(cell(to));
        self.sync(cx);
    }
    /// Dzień z siatki od `first`, który ma klawiaturę.
    fn held(&self, first: i64, cx: &Cx) -> Option<i64> {
        (first..first + 42).find(|day| cx.focused(cell(*day)))
    }
    /// Gdzie na siatce zatrzymuje się Tab: na wybranym dniu, dzisiejszym albo na początku miesiąca. Po pozostałych chodzą strzałki.
    fn start(&self) -> i64 {
        let (first, today, month) = (self.first(), self.now().days(), self.month().days());
        self.chosen.unwrap_or(if (first..first + 42).contains(&today) { today } else { month })
    }

    /* ---- miesiąc ---- */

    fn header(&self, cx: &Cx, theme: &Theme) -> Node<Msg> {
        let arrow = |id: &'static str, sign: &str, name: &str, by: i64| {
            row([text(sign).font(20.0, 400).line(20.0)]).id(id).size(32.0, 32.0).pack(Pack::Center).round(theme.small).when(cx.hovered(id), |node| node.fill(theme.raised)).click(Msg::Month(by)).role(Role::Button, name)
        };
        row([
            row([text(upper(&self.month().heading())).font(18.0, 600)]).id("month").grow(1.0).click(Msg::Month(0)).role(Role::Heading, "").tip(pick("Wróć do dzisiaj", "Back to today")),
            arrow("back", "‹", pick("Poprzedni miesiąc", "Previous month"), -1),
            arrow("forward", "›", pick("Następny miesiąc", "Next month"), 1),
        ])
    }

    fn dates(&self, cx: &mut Cx, theme: &Theme, cell: f32, head: f32) -> Node<Msg> {
        let (first, month, today, on) = (self.first(), self.month().month, self.now().days(), self.on());
        let stop = self.held(first, cx).unwrap_or_else(|| self.start());
        let seventh = || Len::Part(1.0 / 7.0);
        let names = row((first..first + 7).map(|day| {
            let day = Local::midnight(day);
            text(day.letters()).font(12.0, 400).tabular().text_align(Align::Center).ink(theme.muted).w(seventh())
        })).h(head);
        let weeks: Vec<_> = (0..6).map(|week| row((0..7).map(|at| {
            let day = first + week * 7 + at;
            row([self.day(cx, theme, day, month, today, on, cell).when(day != stop, Node::skip)]).w(seventh()).pack(Pack::Center)
        }))).collect();
        column([names]).kids(weeks).gap(2.0).id("dates").wheel(Msg::Wheel)
    }

    /// Z połączonym kalendarzem dzień da się wybrać, a kropki mówią, czy coś w nim jest.
    #[allow(clippy::too_many_arguments)]
    fn day(&self, cx: &mut Cx, theme: &Theme, number: i64, month: usize, today: i64, on: bool, high: f32) -> Node<Msg> {
        let (id, day) = (cell(number), Local::midnight(number));
        let (now, chosen) = (number == today, self.chosen == Some(number));
        let ink = if now { theme.on_accent } else if day.weekday == 0 { theme.danger } else { theme.text };
        let words = text(day.day.to_string()).font(13.0, if now { 700 } else { 400 }).tabular().ink(ink);
        // Liczba stoi trochę wyżej, gdy pod nią mogą być kropki.
        let node = stack([words]).id(id).size(34.0, high).round(theme.small).tip(day.full()).when(on, |node| node.pad(Edges { b: 5.0, ..Edges::default() }));
        let node = if now { node.fill(theme.accent) } else { node.opacity(if day.month == month { 1.0 } else { 0.45 }) };
        if !on {
            return node;
        }
        let part = { let lit = cx.hovered(id) && !now; cx.on(id.of("lit"), lit, over(140.0, PLAIN)) };
        let count = self.grid.iter().filter(|event| event.on(number)).count();
        let name = if count > 0 { format!("{}, {count} {}", day.full(), plural(count as u64, ["wydarzenie", "wydarzenia", "wydarzeń"], ["event", "events"])) } else { day.full() };
        let dots = tones(&self.calendars, &self.grid, number).into_iter().map(|tone| blank().size(4.0, 4.0).round(2.0).fill(if now { theme.on_accent } else { tone.color(theme) }));
        let around = |by: f32, wide: f32, color| blank().place(Place { l: Some(-by), t: Some(-by), r: Some(-by), b: Some(-by) }).round(theme.small + by).edge(wide, color);
        node.when(part > 0.0, |node| node.fill(theme.raised.fade(part)))
            .kid(row(dots).gap(2.0).place(Place { b: Some(4.0), ..Place::default() }))
            .when(chosen && !now, |node| node.kid(around(0.0, 1.5, theme.accent)))
            .when(chosen && now, |node| node.kid(around(3.0, 1.5, theme.accent)).kid(around(1.5, 1.5, theme.solid)))
            .click(Msg::Day(number)).role(Role::Item(chosen), name)
    }

    /* ---- wydarzenia ---- */

    fn section(&mut self, cx: &mut Cx, theme: &Theme) -> Node<Msg> {
        let (now, today) = (self.wall(), self.now());
        let shown: Vec<_> = self.calendars.iter().filter(|one| one.on).collect();
        let days = groups(self.chosen, &self.grid, &self.soon, now);
        let mut head = vec![text(self.chosen.map_or(pick("Najbliższe", "Upcoming").into(), |day| title(day, today.days()))).font(14.0, 600).flex().role(Role::Heading, "")];
        if self.chosen.is_some() {
            let part = { let lit = cx.hovered("near"); cx.on("near-lit", lit, over(140.0, PLAIN)) };
            let name = pick("Najbliższe", "Upcoming");
            head.push(row([text(name).font(12.0, 400)]).id("near").pad(Edges::sides(3.0, 10.0)).round(12.0).fill(theme.raised.mix(theme.edge, part)).click(Msg::Near).role(Role::Button, name));
        }
        head.push(popup::gear(cx, "setup", pick("Połączone kalendarze", "Connected calendars"), Msg::Settings));

        let mut list = Vec::new();
        for (at, (day, some)) in days.iter().enumerate() {
            if self.chosen.is_none() {
                list.push(text(title(*day, today.days())).role(Role::Heading, "").font(12.0, 400).ink(theme.muted).margin(Edges::css(if at == 0 { 2.0 } else { 8.0 }, 8.0, 2.0, 8.0)));
            }
            list.extend(some.iter().enumerate().map(|(i, event)| self.event(cx, theme, Id::from("event").of((*day as usize, i)), event, *day, now)));
        }
        if days.iter().all(|(_, some)| some.is_empty()) {
            let words = nothing(&shown, self.chosen.is_some());
            list = if words.is_empty() { Vec::new() } else { vec![text(words).role(Role::Text, "").lines(0).ink(theme.muted).margin(Edges::css(4.0, 8.0, 6.0, 8.0))] };
        }
        let faults: Vec<_> = { let (offset, zone) = ((self.clock)().1, self.zone); shown.iter().filter_map(|one| fault(one, today, |at| zone.map_or(offset, |zone| zone(at)))).collect() };
        let list = self.reel.node(cx, "agenda".into(), column(list).pad(Edges::css(4.0, 10.0, 8.0, 10.0)), Msg::Roll).id("room").min_h(104.0).with(self.high, |node, high| node.h(high));
        let mut kids = vec![row(head).gap(8.0).min_h(24.0).pad(Edges::css(0.0, 16.0, 0.0, 18.0)), list];
        if !faults.is_empty() {
            kids.push(column(faults.into_iter().map(|words| text(words).role(Role::Text, "").font(12.0, 400).line(16.0).lines(0).ink(theme.muted))).gap(4.0).id("fault").pad(Edges::css(6.0, 18.0, 10.0, 18.0)));
        }
        column(kids).id("events").shrink(1.0)
    }

    fn event(&self, cx: &mut Cx, theme: &Theme, id: Id, event: &Event, day: i64, now: i64) -> Node<Msg> {
        let tone = self.calendars.iter().find(|one| one.id == event.calendar).map_or(Tone::Accent, |one| one.color).color(theme);
        let goes = event.goes(now);
        // W minionym dniu skończyło się wszystko, więc nie ma czego przygaszać.
        let over_now = day == now.div_euclid(DAY) && event.over(now);
        let pale = if over_now { 0.55 } else { 1.0 };
        let (from, to) = event.hours(day);
        let said = [Some([&*from, &*to].join(" ").trim_end().to_owned()), Some(event.name().to_owned()), goes.then(|| pick("Trwa", "Now").to_owned()), event.place.clone()];
        let said = said.into_iter().flatten().collect::<Vec<_>>().join(", ");
        // Wyśrodkowane na pół piksela staje wyżej, a nie niżej.
        let up = |by: f32| Edges { t: -by, b: by, ..Edges::default() };
        let hour = |words: String| text(words).font(12.0, 400).line(16.0).tabular();
        let times = column([hour(from)]).when(!to.is_empty(), |node| node.kid(hour(to).ink(theme.muted))).w(38.0).margin(up(0.1)).opacity(pale);
        let more = [goes.then(|| pick("Trwa", "Now").to_owned()), event.place.clone()].into_iter().flatten().collect::<Vec<_>>().join(", ");
        let name = text(event.name().replace('\n', " ")).font(13.0, 600).line(17.0).when(more.is_empty(), |node| node.lines(2)).id(id.of("name")).tip(event.name());
        let words = column([name]).when(!more.is_empty(), |node| {
            node.kid(text(&*more).font(12.0, 400).line(16.0).ink(if goes { theme.text } else { theme.muted }).id(id.of("more")).tip(event.place.clone().unwrap_or_default()))
        }).flex().margin(up(0.1)).opacity(pale);
        let bar = blank().place(Place { l: Some(54.0), t: Some(7.0), b: Some(7.0), r: None }).w(3.0).round(2.0).fill(tone.fade(if over_now { 0.45 } else { 1.0 }));
        let mut node = row([times, words]).gap(19.0).min_h(42.0).pad(Edges::sides(5.0, 8.0)).round(12.0).when(goes, |node| node.fill(tone.fade(0.15))).kid(bar).role(Role::Text, said);
        if let Some(address) = event.meeting.as_ref().filter(|_| !event.over(now)) {
            let join = id.of("join");
            let hovered = cx.hovered(join);
            let part = cx.on(join.of("lit"), hovered, over(140.0, PLAIN));
            let mat = pose(cx, join.of("icon"), hovered, false, Pose { turn: -5.0, size: 1.16, ..REST }, REST);
            let (fill, ink) = if goes { (theme.primary, theme.on_primary) } else { (theme.raised.mix(theme.edge, part), theme.text) };
            let name = pick("Dołącz", "Join");
            node = node.kid(row([icon(CAMERA, 16.0).mat(mat).layer(), text(name).font(12.0, 600).shrink(0.0)]).id(join).gap(5.0).h(28.0).margin(Edges { l: -9.0, ..up(if more.is_empty() { 0.0 } else { 0.5 }) }).pad(Edges::css(0.0, 11.0, 0.0, 9.0)).round(14.0)
                .fill(fill).ink(ink).opacity(if goes && hovered { 0.88 } else { 1.0 }).click(Msg::Join(address.clone())).role(Role::Button, say!("Dołącz: {}", "Join: {}", event.name()))
                .tip(pick("Otwórz spotkanie w Google Meet", "Open the Google Meet call")));
        }
        node
    }

    fn footer(&self, cx: &Cx, theme: &Theme) -> Node<Msg> {
        let name = pick("Powiadomienia", "Notifications");
        row([text(name).font(12.0, 400)]).id("notifications").own(Side::Start).margin(Edges::sides(-5.0, -8.0)).pad(Edges::sides(5.0, 10.0)).round(theme.small).when(cx.hovered("notifications"), |node| node.fill(theme.raised))
            .click(Msg::Notices).role(Role::Button, name)
    }
}

impl Popup for Card {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
    fn opened(&mut self, cx: &mut Cx) {
        self.settle(None, cx);
        self.reel.top();
        (self.check, self.notch) = (true, 0.0);
        self.act(Act::State);
        self.turn(0, cx);
        if theme::look().style.bar.island {
            self.asked += 1;
            self.act(Act::Weather(self.asked));
        }
    }
}

impl View for Card {
    type Msg = Msg;

    fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
        let theme = theme::now();
        cx.ink = theme.text;
        self.sync(cx);
        let (now, on, island, open) = (self.now(), self.on(), theme::look().style.bar.island, self.frame.is_open());
        if open {
            // Bez zegara i wydarzeń zmienia się tylko dzień.
            let day = (DAY - now.hour * 3600 - now.minute * 60 - now.second) as f64 * 1000.0;
            cx.later(if on { BEAT } else { day });
            if island {
                cx.later(now.to_minute() + 10.0);
            }
        }
        let line = || blank().h(1.0).fill(theme.line);
        let today = text(now.full()).ink(theme.muted).role(Role::Text, "");
        let header = self.header(cx, &theme);
        if !island {
            let main = column([today.margin(Edges { b: 10.0, ..Edges::default() }), header.margin(Edges { b: 6.0, ..Edges::default() }), self.dates(cx, &theme, 32.0, 24.0)]).pad(Edges::css(16.0, 16.0, 12.0, 16.0));
            let mut kids = vec![self.frame.enter(cx, main)];
            if on {
                let section = self.section(cx, &theme);
                let section = self.frame.enter(cx, section);
                kids.push(column([line(), section.margin(Edges { t: 10.0, ..Edges::default() })]).shrink(1.0));
            }
            let footer = column([line(), column([self.footer(cx, &theme)]).pad(Edges::css(9.0, 16.0, 11.0, 16.0))]);
            kids.extend([spring(), self.frame.enter(cx, footer)]);
            (self.frame.hug, self.frame.wide) = (true, None);
            let room = cx.size.h - 2.0 * popup::ROOM.1;
            return self.frame.node(cx, vec![column(kids).min_h(LOW.min(room) - 2.0).shrink(1.0)]);
        }

        let clock = row([text(now.clock()).font(44.0, 600).line(50.0).face(Face::Display).spacing(-0.02).tabular()]);
        let clock = self.frame.fly(cx, Mark::Clock, "clock", clock).own(Side::Start);
        let dates = self.dates(cx, &theme, 30.0, 22.0);
        let rest = [today.margin(Edges { b: 12.0, ..Edges::default() }), header.margin(Edges { b: 6.0, ..Edges::default() }), dates].map(|node| self.frame.beside(cx, node));
        let main = column([clock]).kids(rest).pad(Edges::css(14.0, 16.0, 6.0, 18.0));
        let wide = cx.size.w - 2.0 * popup::ROOM.0 - 2.0;
        let mut aside = Vec::new();
        let weather = self.weather.take();
        if let Some(node) = weather.as_ref().and_then(|weather| outside(cx, &theme, weather, wide - LEFT - 34.0, on, open)) {
            aside.push(self.frame.enter(cx, node));
        }
        self.weather = weather;
        if on {
            let top = if aside.is_empty() { 18.0 } else { 6.0 };
            let section = self.section(cx, &theme).margin(Edges { r: 6.0, ..Edges::default() }).pad(Edges { t: top, ..Edges::default() });
            aside.push(self.frame.enter(cx, section));
        }
        let footer = column([self.footer(cx, &theme)]).pad(Edges::css(4.0, 16.0, 12.0, 16.0));
        let footer = self.frame.enter(cx, footer);
        self.frame.wide = aside.is_empty().then_some(ALONE);
        let whole = if aside.is_empty() { main } else { row([main.w(LEFT), column(aside).flex()]).align(Side::Stretch).shrink(1.0) };
        self.frame.node(cx, vec![whole, footer])
    }

    fn update(&mut self, message: Msg, cx: &mut Cx) {
        match message {
            Msg::Month(by) => self.turn(by, cx),
            Msg::Wheel(notches) => {
                self.notch -= notches;
                let by = self.notch.trunc();
                self.notch -= by;
                if by != 0.0 {
                    self.turn(by as i64, cx);
                }
            }
            Msg::Day(day) => self.choose(Some(day), cx),
            Msg::Near => self.choose(None, cx),
            Msg::Roll(roll) => self.reel.update(cx, "agenda".into(), roll),
            Msg::Join(address) => self.act(Act::Join(address)),
            Msg::Settings => self.act(Act::Settings),
            Msg::Notices => self.act(Act::Notices(rect(0.0, 0.0, cx.size.w, cx.size.h))),
            Msg::Source => self.act(Act::Open("https://open-meteo.com/")),
        }
    }

    fn key(&mut self, key: Key, cx: &mut Cx) -> bool {
        let Key::Down(code, _) = key else { return false };
        let by = match code {
            keys::LEFT => -1,
            keys::RIGHT => 1,
            keys::UP => -7,
            keys::DOWN => 7,
            _ => 0,
        };
        match (code, self.held(self.first(), cx)) {
            (keys::ESCAPE, _) => self.act(Act::Close),
            (_, Some(day)) if by != 0 => self.step(day + by, cx),
            (keys::LEFT | keys::RIGHT, None) => self.turn(by, cx),
            _ => return false,
        }
        true
    }

    fn focused(&mut self, id: Id, _: &mut Cx) {
        self.reel.show(id);
    }
}

fn cell(day: i64) -> Id {
    Id::from("day").of(day as usize)
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas::{geom::{pt, Size}, gfx::Gfx, stage::{Mods, Pointer, Stage}};
    use serde_json::{json, Value};
    use std::{cell::{Cell, RefCell}, rc::Rc};

    type Asked = Rc<RefCell<Vec<Act>>>;
    const MEET: &str = "https://meet.google.com/abc-defg-hij";
    /// Niedziela 27 grudnia 2026, 10:20 w Warszawie.
    const NOW: i64 = 1_798_329_600 + 9 * 3600 + 20 * 60;

    thread_local!(static AHEAD: Cell<i64> = const { Cell::new(0) });
    fn clock() -> (i64, i64) {
        ((NOW + AHEAD.get() * 60) * 1000, 60)
    }

    fn one(id: u8, name: &str, color: &str, more: Value) -> Calendar {
        let mut all = json!({ "id": id, "name": name, "color": color, "on": true, "seen": NOW - 300, "busy": false, "trouble": null });
        all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        serde_json::from_value(all).unwrap()
    }
    fn three() -> Vec<Calendar> {
        vec![one(1, "Praca", "accent", json!({})), one(2, "Dom", "amber", json!({})), one(3, "Święta w Polsce", "violet", json!({}))]
    }
    fn event(calendar: u8, title: Option<&str>, start: &str, end: &str, more: Value) -> Event {
        let mut all = json!({ "calendar": calendar, "title": title, "place": null, "meeting": null, "start": start, "end": end, "whole": start.ends_with("T00:00:00") });
        all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        serde_json::from_value(all).unwrap()
    }
    fn some() -> Vec<Event> {
        let no = || json!({});
        vec![
            event(1, Some("Przegląd tygodnia"), "2026-12-27T08:00:00", "2026-12-27T09:00:00", no()),
            event(1, Some("Rozmowa z zespołem"), "2026-12-27T10:00:00", "2026-12-27T11:00:00", json!({ "meeting": MEET, "place": "Sala konferencyjna" })),
            event(2, Some("Obiad u babci"), "2026-12-27T14:00:00", "2026-12-27T16:30:00", json!({ "place": "Lipowa 8" })),
            event(3, Some("Drugi dzień świąt"), "2026-12-26T00:00:00", "2026-12-27T00:00:00", no()),
            event(2, Some("Narty"), "2026-12-28T00:00:00", "2026-12-31T00:00:00", json!({ "place": "Szczyrk" })),
            event(1, Some("Nocne wdrożenie"), "2026-12-28T22:00:00", "2026-12-29T02:00:00", no()),
            event(1, Some("Telefon"), "2026-12-29T09:15:00", "2026-12-29T09:15:00", json!({ "meeting": MEET })),
            event(3, Some("Nowy Rok"), "2027-01-01T00:00:00", "2027-01-02T00:00:00", no()),
            event(1, Some("<img src=x onerror=alert(1)>"), "2026-12-10T12:00:00", "2026-12-10T13:00:00", no()),
            event(2, None, "2026-12-10T12:00:00", "2026-12-10T13:00:00", no()),
            event(3, Some("Dzień"), "2026-12-10T00:00:00", "2026-12-11T00:00:00", no()),
        ]
    }

    /// Próba razem z programem, który odpowiada na pytania o wydarzenia.
    struct Page {
        stage: Stage<Card>,
        asked: Asked,
        list: Vec<Event>,
        now: f64,
        read: usize,
    }

    impl Page {
        fn new(calendars: Vec<Calendar>, list: Vec<Event>, high: f32) -> Page {
            let asked = Asked::default();
            let tell = asked.clone();
            let stage = Stage::new(Card::new(Rc::new(move |act| tell.borrow_mut().push(act)), clock), Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 356.0, h: high }, 1.0));
            let mut page = Page { stage, asked, list, now: 0.0, read: 0 };
            page.open();
            page.set(calendars);
            page
        }
        fn open(&mut self) {
            self.stage.view.frame.open(None, &mut self.stage.cx);
            self.stage.view.opened(&mut self.stage.cx);
            self.go(300.0);
        }
        fn set(&mut self, calendars: Vec<Calendar>) {
            self.stage.view.set(calendars, &mut self.stage.cx);
            self.go(300.0);
        }
        /// Odpowiada na wszystko, o co okienko zdążyło zapytać, i rysuje przez tyle milisekund.
        fn go(&mut self, time: f64) {
            let end = self.now + time;
            while self.now < end {
                self.stage.frame(self.now);
                let new: Vec<_> = self.asked.borrow()[self.read..].to_vec();
                self.read += new.len();
                for act in new {
                    if let Act::Events { turn, part, .. } = act {
                        self.stage.view.events(turn, part, self.list.clone(), &mut self.stage.cx);
                    }
                }
                self.now += 20.0;
            }
        }
        fn press(&mut self, id: impl Into<Id>) {
            assert!(self.stage.press(id, self.now));
            self.go(200.0);
        }
        fn day(&mut self, year: i64, month: i64, day: i64) {
            self.press(Id::from("day").of(time::days(year, month, day) as usize));
        }
        fn key(&mut self, code: u16) {
            assert!(self.stage.key(Key::Down(code, Mods::default()), self.now));
            self.go(60.0);
        }
        /// Słowa z nagłówka wydarzeń i z listy, po kolei.
        fn rows(&self) -> Vec<String> {
            let all: Vec<_> = self.stage.said().map(str::to_owned).collect();
            let from = all.iter().position(|text| text == pick("niedz", "Sun")).unwrap() + 43;
            all[from..all.len() - 1].iter().filter(|text| *text != pick("Dołącz", "Join")).cloned().collect()
        }
        fn has(&self, words: &str) -> bool {
            self.stage.said().any(|text| text == words)
        }
        fn high(&self) -> f32 {
            self.stage.cx.place("card").unwrap().h.round()
        }
        fn count(&self, act: impl Fn(&Act) -> bool) -> usize {
            self.asked.borrow().iter().filter(|one| act(one)).count()
        }
        fn dots(&self, month: i64, day: i64) -> Vec<Tone> {
            tones(&self.stage.view.calendars, &self.stage.view.grid, time::days(2026, month, day))
        }
    }

    #[test]
    fn without_a_calendar_it_is_a_small_month() {
        let mut page = Page::new(Vec::new(), some(), 780.0);
        assert_eq!(page.high(), 384.0);
        assert!(page.has(pick("Grudzień 2026", "December 2026")) && page.has(pick("niedziela, 27 grudnia 2026", "Sunday, 27 December 2026")) && !page.has(pick("Najbliższe", "Upcoming")));
        assert_eq!(*page.asked.borrow(), [Act::State], "bez kalendarza nie ma o co pytać");
        page.press("forward");
        assert!(page.has(pick("Styczeń 2027", "January 2027")));
        page.stage.pointer(Pointer::Wheel(2.0, pt(150.0, 600.0)), page.now);
        page.go(60.0);
        assert!(page.has(pick("Listopad 2026", "November 2026")), "kółko w górę cofa");
        page.press("month");
        page.key(keys::RIGHT);
        assert!(page.has(pick("Styczeń 2027", "January 2027")));
        page.key(keys::ESCAPE);
        page.press("notifications");
        assert_eq!(page.asked.borrow()[1..], [Act::Close, Act::Notices(rect(0.0, 0.0, 356.0, 780.0))]);
        // Zamiast klatek czeka na północ.
        page.go(400.0);
        assert!(page.stage.due().is_some_and(|due| due > page.now + 3_600_000.0));
    }

    #[test]
    fn shows_what_comes_next_and_the_dots() {
        let page = Page::new(three(), some(), 780.0);
        let (all, day) = pick(("Cały", "dzień"), ("All", "day"));
        assert_eq!(page.rows(), [
            pick("Najbliższe", "Upcoming"), pick("Dziś", "Today"), "10:00", "11:00", "Rozmowa z zespołem", pick("Trwa, Sala konferencyjna", "Now, Sala konferencyjna"), "14:00", "16:30", "Obiad u babci", "Lipowa 8",
            pick("Jutro", "Tomorrow"), all, day, "Narty", "Szczyrk", pick("od", "from"), "22:00", "Nocne wdrożenie",
        ]);
        use Tone::*;
        assert_eq!([10, 26, 27, 28, 30, 31].map(|day| page.dots(12, day)), [vec![Accent, Amber, Violet], vec![Violet], vec![Accent, Amber], vec![Accent, Amber], vec![Amber], vec![]]);
        assert_eq!(page.count(|act| *act == Act::Check), 1);
        let asked = page.asked.borrow().clone();
        let midnight = time::days(2026, 11, 30) * DAY - 3600;
        assert!(asked.contains(&Act::Events { turn: 2, part: Part::Grid, from: midnight, to: midnight + 42 * DAY }), "{asked:?}");
        assert!(page.high() > 384.0 && page.high() <= 760.0);
    }

    #[test]
    fn a_chosen_day_shows_everything_and_a_second_click_goes_back() {
        let mut page = Page::new(three(), some(), 780.0);
        let before = page.high();
        page.day(2026, 12, 10);
        let (all, day) = pick(("Cały", "dzień"), ("All", "day"));
        assert_eq!(page.rows(), [pick("Czwartek, 10 grudnia", "Thursday 10 December"), pick("Najbliższe", "Upcoming"), all, day, "Dzień", "12:00", "13:00", pick("Bez tytułu", "No title"), "12:00", "13:00", "<img src=x onerror=alert(1)>"]);
        assert_eq!(page.high(), before, "dni nie uciekają spod palca");
        page.day(2026, 12, 27);
        assert_eq!(page.rows()[2..5], ["08:00", "09:00", "Przegląd tygodnia"], "w wybranym dniu widać też to, co minęło");
        page.day(2026, 12, 27);
        assert_eq!(page.rows()[0], pick("Najbliższe", "Upcoming"));
        page.day(2026, 12, 24);
        assert_eq!(page.rows()[2..], [pick("Brak wydarzeń", "No events")]);
        page.press("near");
        assert_eq!(page.rows()[1], pick("Dziś", "Today"));
    }

    #[test]
    fn arrows_walk_over_the_days_and_past_the_edge_of_the_month() {
        let mut page = Page::new(three(), some(), 780.0);
        for _ in 0..3 {
            page.key(keys::TAB);
        }
        assert!(page.stage.cx.ringed(cell(time::days(2026, 12, 27))), "na siatce Tab staje raz, na dzisiaj");
        for code in [keys::LEFT, keys::UP, keys::UP, keys::UP, keys::UP] {
            page.key(code);
        }
        assert!(page.stage.cx.ringed(cell(time::days(2026, 11, 28))));
        assert!(page.has(pick("Listopad 2026", "November 2026")));
        page.key(keys::ENTER);
        assert_eq!(page.rows()[0], pick("Sobota, 28 listopada", "Saturday 28 November"));
        // Kółko zabiera miesiąc spod klawiatury, więc przechodzi ona na dzień, na którym Tab stanąłby w nowym.
        page.stage.pointer(Pointer::Wheel(-3.0, page.stage.cx.place("dates").unwrap().center()), page.now);
        page.go(60.0);
        assert!(page.has(pick("Luty 2027", "February 2027")) && page.stage.cx.focused(cell(time::days(2027, 2, 1))));
        page.key(keys::TAB);
        assert!(page.stage.cx.ringed("setup"), "a potem idzie dalej");
        page.key(keys::RIGHT);
        assert!(page.has(pick("Marzec 2027", "March 2027")));
    }

    #[test]
    fn another_month_keeps_the_chosen_day_while_it_is_seen() {
        let mut page = Page::new(three(), some(), 780.0);
        page.day(2027, 1, 1);
        page.press("forward");
        assert_eq!(page.rows()[0], pick("Piątek, 1 stycznia", "Friday 1 January"));
        page.press("forward");
        assert_eq!(page.rows()[0], pick("Najbliższe", "Upcoming"));
        // Spóźniona odpowiedź o innym miesiącu niczego nie zmienia.
        let old = page.stage.view.turn;
        page.press("month");
        let grid = page.stage.view.grid.clone();
        page.stage.view.events(old, Part::Grid, Vec::new(), &mut page.stage.cx);
        page.stage.view.events(old, Part::Soon, Vec::new(), &mut page.stage.cx);
        assert_eq!(page.stage.view.grid, grid);
    }

    #[test]
    fn a_call_and_the_gear_lead_out() {
        let mut page = Page::new(three(), some(), 780.0);
        let today = time::days(2026, 12, 27) as usize;
        page.press(Id::from("event").of((today, 0usize)).of("join"));
        page.press("setup");
        assert!(page.count(|act| *act == Act::Join(MEET.into())) == 1 && page.count(|act| *act == Act::Settings) == 1);
        AHEAD.set(60);
        page.open();
        assert_eq!(page.rows()[2..4], ["14:00", "16:30"], "to, co się skończyło, zeszło z listy");
        let last = page.rows();
        assert_eq!(last[last.len() - 2..], ["09:15", "Telefon"]);
        assert!(last.contains(&pick("Wtorek, 29 grudnia", "Tuesday 29 December").to_owned()) && last.contains(&pick("do", "until").to_owned()));
        AHEAD.set(0);
        page.set(Vec::new());
        assert_eq!(page.high(), 384.0);
        // Zamknięte nie prosi o klatki.
        page.stage.view.frame.close(&mut page.stage.cx);
        page.go(600.0);
        assert_eq!(page.stage.due(), None);
    }

    #[test]
    fn trouble_waiting_and_nothing_are_said() {
        let lost = "Nie udało się połączyć";
        let mut page = Page::new(vec![one(1, "Praca", "accent", json!({ "trouble": lost })), one(2, "Dom", "amber", json!({ "on": false }))], some(), 780.0);
        assert!(page.has(&format!("Praca: {lost}{}", pick(". Ostatnio wczytany o 10:15", ". Last loaded at 10:15"))) && page.rows().len() > 6);
        page.list.clear();
        page.set(vec![one(1, "Praca", "teal", json!({ "seen": null, "busy": true }))]);
        assert_eq!(page.rows()[1..], [pick("Wczytuję wydarzenia…", "Loading events…")]);
        page.set(vec![one(1, "Praca", "teal", json!({}))]);
        assert_eq!(page.rows()[1..], [pick("Brak wydarzeń w najbliższych dwóch tygodniach", "No events in the next two weeks")]);
        page.set(vec![one(1, "Praca", "teal", json!({ "seen": null, "trouble": "Adres przestał działać" }))]);
        assert_eq!(page.rows()[1..], ["Praca: Adres przestał działać"], "bez żadnej odpowiedzi nie mówi, że nic nie ma");
    }

    #[test]
    fn an_older_moment_has_the_hour_of_its_own_day() {
        let broken = || vec![one(1, "Praca", "teal", json!({ "seen": NOW - 11 * 3600, "trouble": "Brak sieci" }))];
        let mut page = Page::new(broken(), some(), 780.0);
        assert!(page.has(pick("Praca: Brak sieci. Ostatnio wczytany wczoraj o 23:20", "Praca: Brak sieci. Last loaded yesterday at 23:20")));
        page.stage.view.zone = Some(|at| if at < (NOW - 3600) * 1000 { 120 } else { 60 });
        page.set(broken());
        assert!(page.has(pick("Praca: Brak sieci. Ostatnio wczytany o 0:20", "Praca: Brak sieci. Last loaded at 0:20")), "tuż przy północy zmienia się też dzień");
    }

    #[test]
    fn a_lot_of_events_scroll_on_a_low_screen() {
        let many = (0..30).map(|i| event(1, Some("Spotkanie z bardzo długim tytułem, który zajmuje więcej niż dwa wiersze i musi się gdzieś skończyć"), &format!("2026-12-27T{}:00:00", 11 + i % 12), &format!("2026-12-27T{}:30:00", 11 + i % 12), json!({}))).collect();
        let mut page = Page::new(three(), many, 560.0);
        assert_eq!(page.high(), 540.0);
        let (seen, whole) = page.stage.cx.roll("agenda").unwrap();
        assert!(whole.h > seen.h * 2.0 && seen.h >= 104.0);
        assert!(page.stage.cx.place("notifications").unwrap().bottom() <= 550.0);
        let row = Id::from("event").of((time::days(2026, 12, 27) as usize, 0usize)).of("name");
        let top = page.stage.cx.place(row).unwrap().y;
        page.stage.pointer(Pointer::Wheel(-1.0, pt(150.0, 460.0)), page.now);
        page.go(300.0);
        assert_eq!(page.stage.cx.place(row).unwrap().y, top - 100.0);
    }

    #[test]
    fn the_keyboard_finds_a_call_far_down_the_list() {
        let many = (0..20).map(|i| event(1, Some("Spotkanie"), &format!("2026-12-27T{}:00:00", 11 + i % 12), &format!("2026-12-27T{}:30:00", 11 + i % 12), json!({ "meeting": MEET }))).collect();
        let mut page = Page::new(three(), many, 560.0);
        page.stage.key(Key::Down(keys::TAB, Mods { shift: true, ..Mods::default() }), page.now);
        page.go(40.0);
        assert!(page.stage.cx.ringed("notifications"));
        page.stage.key(Key::Down(keys::TAB, Mods { shift: true, ..Mods::default() }), page.now);
        page.go(300.0);
        let (join, room) = (page.stage.cx.focus_id().and_then(|id| page.stage.cx.place(id)).unwrap(), page.stage.cx.place("room").unwrap());
        assert!(join.y >= room.y && join.bottom() <= room.bottom(), "{join:?} {room:?}");
        page.key(keys::ENTER);
        assert_eq!(page.asked.borrow().last(), Some(&Act::Join(MEET.into())));
        let items = page.stage.items();
        let said = items.iter().map(|item| item.name.as_str());
        assert!(said.clone().any(|name| name == "22:00 22:30, Spotkanie") && said.clone().any(|name| name == pick("Grudzień 2026", "December 2026")));
    }
}
