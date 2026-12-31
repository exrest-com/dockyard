//! Okienko pogody: prognoza dla miejscowości albo jej wybór.

use crate::{
    keys,
    popup::{self, Frame, Popup},
    sky::{self, degrees, describe, Place, Unit, Weather as Report},
    theme::{self, Theme},
    time, Tell,
};
use canvas::{
    field::{self, Field, Input, Told},
    geom::{Edges, Size},
    node::{blank, column, icon, row, text, Id, Node, Pack, Ring, Role, Side},
    stage::{Cx, Key, View},
    text::{Align, Face, Run, Type},
};
use words::{pick, say};

const HERE: &str = r#"<svg viewBox="0 0 20 20"><path d="M17 3 3 9l6 2 2 6Z"/></svg>"#;
const PENCIL: &str = r#"<svg viewBox="0 0 20 20"><path d="m12.5 4.5 3 3L7 16H4v-3Z"/></svg>"#;
/// Tyle po ostatniej literze zaczyna się szukanie.
const PAUSE: f64 = 250.0;
/// Otwarte okienko samo dociąga nową prognozę.
const FRESH: f64 = 5.0 * 60_000.0;
/// Niebo za bieżącą pogodą jest najwyżej tak wysokie.
const SCENE: f32 = 190.0;

/// O co okienko prosi program.
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// Prognoza (`weather`). Odpowiedź wraca do `set` z tym samym numerem.
    Weather(u32),
    /// Miejscowości o takiej nazwie (`find_place`). Odpowiedź: `found`.
    Find(String),
    /// Położenie z Windows (`my_location`). Odpowiedź: `located` z tym samym numerem.
    Locate(u32),
    /// Zapamiętaj miejscowość (`set_place`). Odpowiedź: `chosen`.
    Choose(Place),
    /// Czy pogoda podpisuje się nazwą miejscowości (`show_place`). Odpowiedź: `named`.
    ShowPlace(bool),
    /// Strona w przeglądarce albo ustawienia Windows (`open_from_popup`).
    Open(&'static str),
    /// Zamknij okienko (`close_popup`).
    Close,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Finder,
    Search(Input),
    Here,
    Pick(usize),
    Name,
    Open(&'static str),
}

pub struct Card {
    tell: Tell<Act>,
    frame: Frame,
    report: Option<Report>,
    /// Numer ostatniego pytania o prognozę. Spóźnione odpowiedzi na wcześniejsze już się nie liczą.
    turn: u32,
    asked_at: f64,
    /// Jest już wybrana miejscowość, więc z szukania można wrócić.
    known: bool,
    show_place: bool,
    finder: bool,
    note: String,
    /// Pomóc mogą ustawienia lokalizacji.
    blocked: bool,
    query: Field,
    /// Kiedy zacząć szukać tego, co wpisano.
    seek: Option<f64>,
    /// O co ostatnio pytano; pusty, gdy odpowiedź już się nie liczy.
    sought: String,
    places: Vec<Place>,
    /// Ostatni wybór miejsca unieważnia wcześniejsze.
    choice: u32,
}

impl Card {
    pub fn new(tell: Tell<Act>) -> Self {
        Card {
            tell, frame: Frame::default(), report: None, turn: 0, asked_at: 0.0, known: false, show_place: false, finder: false, note: String::new(), blocked: false, query: Field::new().named("search").most(200), seek: None,
            sought: String::new(), places: Vec::new(), choice: 0,
        }
    }

    /* ---- co mówi program ---- */

    /// Odpowiedź na `Act::Weather` z tym numerem.
    pub fn set(&mut self, turn: u32, answer: Result<Report, String>, cx: &mut Cx) {
        // Tymczasem coś się zmieniło albo otwarto wybór miejscowości i to on teraz mówi.
        if turn != self.turn || self.finder {
            return;
        }
        cx.redraw();
        match answer {
            Ok(report) => {
                self.say("");
                self.known = !report.place.name.is_empty() || report.data.is_some();
                self.show_place = report.show_place;
                if report.data.is_some() { self.report = Some(report) } else { self.find(cx) }
            }
            Err(reason) => self.say(reason),
        }
    }
    /// Miejsce albo wygląd zmieniono gdzie indziej, na przykład w Centrum obok (zdarzenie `place`).
    pub fn changed(&mut self, cx: &mut Cx) {
        if !self.finder {
            self.refresh(cx);
        }
    }
    /// Odpowiedź na `Act::Find` z tym samym `query`.
    pub fn found(&mut self, query: &str, answer: Result<Vec<Place>, String>, cx: &mut Cx) {
        if self.sought.is_empty() || query != self.sought {
            return; // w międzyczasie wpisano coś innego
        }
        cx.redraw();
        match answer {
            Ok(places) => {
                self.say(if places.is_empty() { say!("Nie znam miejscowości „{query}”.", "I do not know a place called “{query}”.") } else { String::new() });
                self.places = places;
            }
            Err(reason) => self.say(reason),
        }
    }
    /// Odpowiedź na `Act::Locate` z tym numerem.
    pub fn located(&mut self, choice: u32, answer: Result<Place, String>, cx: &mut Cx) {
        if choice != self.choice {
            return;
        }
        cx.redraw();
        match answer {
            Ok(place) => self.choose(place),
            Err(reason) => {
                self.say(reason);
                self.blocked = true;
            }
        }
    }
    /// Miejscowość zapisana (`set_place`) albo nie.
    pub fn chosen(&mut self, answer: Result<(), String>, cx: &mut Cx) {
        match answer {
            Ok(()) => self.load(cx),
            Err(reason) => self.say(reason),
        }
        cx.redraw();
    }
    /// Odpowiedź na `Act::ShowPlace`.
    pub fn named(&mut self, answer: Result<(), String>, cx: &mut Cx) {
        if let Err(reason) = answer {
            self.show_place = !self.show_place;
            self.say(reason);
            cx.redraw();
        }
    }

    /* ---- kolejne kroki ---- */

    fn act(&self, act: Act) {
        (self.tell)(act);
    }
    fn say(&mut self, note: impl Into<String>) {
        (self.note, self.blocked) = (note.into(), false);
    }
    /// Prognoza, a dopóki nie przyjdzie nowsza, ta ostatnia.
    fn load(&mut self, cx: &mut Cx) {
        self.finder = false;
        self.refresh(cx);
    }
    fn refresh(&mut self, cx: &mut Cx) {
        self.turn += 1;
        self.asked_at = cx.now;
        self.say(if self.report.is_some() { "" } else { pick("Pobieram prognozę…", "Getting the forecast…") });
        self.act(Act::Weather(self.turn));
    }
    fn find(&mut self, cx: &mut Cx) {
        self.finder = true;
        self.forget();
        if self.frame.is_open() {
            self.query.focus(cx); // odpowiedź mogła przyjść już po zamknięciu
        }
        self.say(if self.known { "" } else { pick("Wpisz swoją miejscowość, a pokażę prognozę.", "Type your place and I will show the forecast.") });
    }
    /// Od nowa: spóźnione odpowiedzi na to, o co pytano wcześniej, już się nie liczą.
    fn forget(&mut self) {
        self.seek = None;
        self.sought.clear();
        self.query.set("");
        self.places.clear();
        self.choice += 1;
    }
    /// W polu szukania stoi coś innego.
    fn typed(&mut self, cx: &mut Cx) {
        self.sought.clear(); // Enter nie może wybrać wyniku dla poprzedniego tekstu
        self.places.clear();
        self.seek = Some(cx.now + PAUSE);
        cx.redraw();
    }
    fn choose(&mut self, place: Place) {
        self.choice += 1;
        self.act(Act::Choose(place));
    }
    fn seek(&mut self) {
        self.seek = None;
        let query = self.query.text().trim().to_owned();
        if query.chars().count() >= 2 {
            self.sought.clone_from(&query);
            self.act(Act::Find(query));
        }
    }

    /* ---- wybór miejscowości ---- */

    /// Kursor wystarcza, żeby było widać, gdzie się pisze, więc pole nie ma obwódki.
    fn field(&mut self, cx: &mut Cx, theme: &Theme) -> Node<Msg> {
        let style = field::Style { look: Type { size: 14.0, ..Type::default() }, hint: pick("Wpisz miejscowość", "Type a place").into(), faint: theme.muted, ..Default::default() };
        self.query.node(cx, &style, Msg::Search).align(Side::Center).h(38.9).pad(Edges::sides(0.0, 14.0)).margin(Edges::css(12.0, 12.0, 8.0, 12.0)).round(20.0).fill(theme.raised).ring(Ring::Off)
            .role(Role::Input, pick("Miejscowość", "Place"))
    }

    fn places(&self, cx: &Cx, theme: &Theme) -> Node<Msg> {
        column(self.places.iter().enumerate().map(|(i, place)| {
            let id = Id::from("found").of(i);
            column([text(&*place.name), text(&*place.region).font(SMALL, 400).ink(theme.muted)]).id(id).pad(Edges::sides(8.0, 12.0)).round(theme.small).when(cx.hovered(id) || cx.ringed(id), |node| node.fill(theme.raised))
                .click(Msg::Pick(i)).ring(Ring::Off).role(Role::Button, "")
        })).pad(Edges::sides(0.0, 12.0))
    }

    fn chooser(&mut self, cx: &mut Cx, theme: &Theme) -> Node<Msg> {
        let here = pick("Użyj mojej lokalizacji", "Use my location");
        let mut kids = vec![
            self.field(cx, theme),
            row([icon(HERE, 16.0), text(here)]).id("here").gap(10.0).margin(Edges::css(0.0, 12.0, 6.0, 12.0)).pad(Edges::sides(9.0, 12.0)).round(theme.small).when(cx.hovered("here") || cx.ringed("here"), |node| node.fill(theme.raised))
                .click(Msg::Here).ring(Ring::Off).role(Role::Button, here),
            self.places(cx, theme),
        ];
        if self.known {
            let name = pick("Pokazuj nazwę miejscowości", "Show the place name");
            let switch = popup::switch(cx, "show-place", name, self.show_place, Msg::Name);
            kids.push(column([line(theme), row([text(name).flex(), switch]).id("naming").gap(16.0).pad(Edges::sides(9.0, 12.0)).click(Msg::Name)]).margin(Edges::css(6.0, 12.0, 0.0, 12.0)));
        }
        let source = pick("Prognozę podaje Open-Meteo.com, nazwy GeoNames.org", "Forecast by Open-Meteo.com, place names from GeoNames.org");
        kids.push(text(source).role(Role::Text, "").font(SMALL, 400).lines(0).ink(theme.muted).margin(Edges::css(10.0, 24.0, 14.0, 24.0)));
        column(kids)
    }

    /* ---- prognoza ---- */

    fn forecast(&self, cx: &mut Cx, theme: &Theme, report: &Report) -> Option<Node<Msg>> {
        let data = report.data.as_ref()?;
        let (now, options) = (&data.current, &report.options);
        let fahrenheit = options.unit == Unit::Fahrenheit;
        let deg = |value: f64| degrees(value, fahrenheit);
        let moving = self.frame.is_open();
        let wide = cx.size.w - 2.0 * popup::ROOM.0 - 2.0;
        let high = cx.place("report").map_or(SCENE, |place| place.h).min(SCENE);

        let name = if report.show_place { report.place.name.clone() } else { pick("Pogoda", "Weather").to_owned() };
        let place = row([text(name.clone()).font(13.0, 600), icon(PENCIL, 16.0).opacity(0.7)]).id("place").own(Side::Start).gap(8.0).margin(Edges { l: -10.0, ..Edges::default() }).pad(Edges::sides(4.0, 10.0))
            .round(theme.small).when(cx.hovered("place"), |node| node.fill(theme.raised)).click(Msg::Finder).role(Role::Button, name).tip(pick("Ustawienia lokalizacji", "Location settings"));
        let big = sky::sky(cx, "sky-now", now.weather_code, now.is_day != 0, 52.0, moving).layer();
        let mut kids = vec![place, row([
            big,
            text(deg(now.temperature_2m)).font(46.0, 300).line(46.0).face(Face::Display).spacing(-0.02).shrink(0.0),
            text(describe(now.weather_code).text).font(15.0, 400).lines(0).flex(),
        ]).gap(12.0).margin(Edges { t: 6.0, ..Edges::default() }).role(Role::Text, "")];
        if options.details {
            let (feels, blows, wet) = (deg(now.apparent_temperature), sky::wind(now.wind_speed_10m, fahrenheit), now.relative_humidity_2m);
            kids.push(text(say!("Odczuwalna {feels} · wiatr {blows} · wilgotność {wet}%", "Feels like {feels} · wind {blows} · humidity {wet}%")).role(Role::Text, "").ink(theme.muted).lines(0).margin(Edges { t: 2.0, ..Edges::default() }));
        }
        if options.hours {
            kids.push(hours(cx, theme, data, &deg, moving, options.days));
        }
        if options.days {
            kids.push(days(cx, theme, data, &deg, moving, !options.hours));
        }
        // Licencja danych wymaga linku obok pogody.
        let credit = pick("Dane pogodowe: Open-Meteo.com", "Weather data: Open-Meteo.com");
        let over = cx.hovered("credit") || cx.ringed("credit");
        let words = text(credit).font(11.0, 400).when(over, |node| node.runs(vec![Run { from: 0, len: credit.encode_utf16().count() as u32, underline: true, ..Run::default() }]));
        kids.push(row([words]).id("credit").own(Side::Center).margin(Edges::css(5.0, 0.0, -5.0, 0.0)).pad(Edges::sides(1.0, 8.0)).round(theme.small).ink(theme.muted).opacity(if over { 1.0 } else { 0.8 })
            .click(Msg::Open("https://open-meteo.com/")).ring(Ring::Off).role(Role::Link, credit).tip("https://open-meteo.com"));

        let behind = sky::scene(cx, "scene", now.weather_code, now.is_day != 0, Size { w: wide, h: high }, theme.large - 1.0, moving).at(0.0, 0.0);
        Some(column([behind, column(kids).pad(Edges::sides(12.0, 16.0)).layer()]).id("report"))
    }
}

/// `small` z przeglądarki: pięć szóstych zwykłego pisma.
const SMALL: f32 = 13.0 * 5.0 / 6.0;

fn line<M>(theme: &Theme) -> Node<M> {
    blank().h(1.0).fill(theme.line)
}

/// Co druga godzina z najbliższych dwunastu.
fn hours(cx: &mut Cx, theme: &Theme, data: &sky::Forecast, deg: &dyn Fn(f64) -> String, moving: bool, days: bool) -> Node<Msg> {
    let hourly = &data.hourly;
    let list: Vec<_> = hourly.time.iter().enumerate().step_by(2).map(|(i, time)| {
        let code = hourly.weather_code.get(i).copied().unwrap_or(-1);
        let sky = sky::sky(cx, Id::from("hour").of(i), code, hourly.is_day.get(i) != Some(&0), 24.0, moving).layer();
        let warm = hourly.temperature_2m.get(i).map_or(String::new(), |value| deg(*value));
        let when = time.get(11..16).unwrap_or("");
        let said = format!("{when}, {}, {warm}", describe(code).text);
        column([text(when).font(12.0, 400).tabular().ink(theme.muted), sky, text(warm).tabular()]).align(Side::Center).gap(5.0).role(Role::Text, said)
    }).collect();
    let row = row(list).pack(Pack::Between).align(Side::Start).pad(Edges::css(10.0, 0.0, if days { 10.0 } else { 4.0 }, 0.0));
    column([line(theme), row]).when(days, |node| node.kid(line(theme))).margin(Edges { t: 14.0, ..Edges::default() })
}

fn days(cx: &mut Cx, theme: &Theme, data: &sky::Forecast, deg: &dyn Fn(f64) -> String, moving: bool, first: bool) -> Node<Msg> {
    let daily = &data.daily;
    let lowest = daily.temperature_2m_min.iter().copied().fold(f64::INFINITY, f64::min);
    let width = daily.temperature_2m_max.iter().copied().fold(f64::NEG_INFINITY, f64::max) - lowest;
    let width = if width > 0.0 { width } else { 1.0 };
    let side = |words: String, wide: f32| text(words).tabular().text_align(Align::End).w(wide).shrink(0.0);
    let list: Vec<_> = daily.time.iter().enumerate().map(|(i, date)| {
        let (low, high) = (daily.temperature_2m_min.get(i).copied().unwrap_or(lowest), daily.temperature_2m_max.get(i).copied().unwrap_or(lowest));
        let wet = daily.precipitation_probability_max.get(i).copied().flatten().unwrap_or(0.0);
        let name = if i == 0 { pick("dzisiaj", "today").to_owned() } else { time::read(&format!("{date}T12:00:00Z")).map_or(String::new(), |at| time::Local::new(at, 0).weekday().to_owned()) };
        let code = daily.weather_code.get(i).copied().unwrap_or(-1);
        let sky = sky::sky(cx, Id::from("day").of(i), code, true, 22.0, moving).layer();
        let rain = if wet >= 10.0 { format!(", {}: {wet}%", pick("szansa opadów", "chance of rain")) } else { String::new() };
        let said = format!("{name}, {}, {} – {}{rain}", describe(code).text, deg(low), deg(high));
        let part = |value: f64| (value / width) as f32 * 60.0;
        let fill = blank().at(part(low - lowest), 0.0).size(part(high - low).max(4.0), 4.0).round(2.0).fill(theme.accent);
        row([
            text(name).tabular().flex(),
            row([sky]).w(24.0),
            side(if wet >= 10.0 { format!("{wet}%") } else { String::new() }, 44.0).font(12.0, 400).ink(theme.muted).id(("wet", i)).tip(pick("Szansa opadów", "Chance of rain")),
            side(deg(low), 36.0).ink(theme.muted),
            blank().size(60.0, 4.0).round(2.0).fill(theme.line).kid(fill),
            side(deg(high), 36.0),
        ]).gap(6.0).h(29.0).role(Role::Text, said)
    }).collect();
    let list = column(list).pad(Edges { t: 6.0, ..Edges::default() });
    if first { column([line(theme), list]).margin(Edges { t: 14.0, ..Edges::default() }) } else { list }
}

impl Popup for Card {
    fn frame(&mut self) -> &mut Frame {
        &mut self.frame
    }
    fn opened(&mut self, cx: &mut Cx) {
        self.load(cx);
    }
}

impl View for Card {
    type Msg = Msg;

    fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
        let theme = theme::now();
        cx.ink = theme.text;
        if self.frame.is_open() {
            if let Some(left) = self.seek.map(|at| at - cx.now) {
                if left <= 0.0 { self.seek() } else { cx.later(left) }
            }
            if self.known && !self.finder {
                let left = self.asked_at + FRESH - cx.now;
                if left <= 0.0 { self.refresh(cx) } else { cx.later(left) }
            }
        }
        let report = self.report.take();
        let shown = if self.finder { None } else { report.as_ref().and_then(|report| self.forecast(cx, &theme, report)) };
        self.report = report;
        // Prognoza jest tak wysoka, jak potrzebuje, a wybór miejscowości zajmuje całe okno, żeby pole nie skakało, gdy pod nim przybywa wyników.
        self.frame.hug = shown.is_some();
        let mut kids: Vec<_> = shown.into_iter().collect();
        if self.finder {
            kids.push(self.chooser(cx, &theme));
        }
        if !self.note.is_empty() {
            kids.push(text(&*self.note).lines(0).text_align(Align::Center).ink(theme.muted).margin(Edges::all(24.0)).id("note").role(Role::Text, ""));
        }
        if self.blocked {
            let name = pick("Otwórz ustawienia lokalizacji", "Open location settings");
            kids.push(row([text(name)]).id("allow").own(Side::Center).pad(Edges::sides(8.0, 14.0)).round(theme.small).ink(theme.accent).when(cx.hovered("allow"), |node| node.fill(theme.raised))
                .click(Msg::Open("ms-settings:privacy-location")).role(Role::Button, name));
        }
        let kids = kids.into_iter().map(|kid| self.frame.enter(cx, kid)).collect();
        self.frame.node(cx, kids)
    }

    fn update(&mut self, message: Msg, cx: &mut Cx) {
        match message {
            Msg::Finder => self.find(cx),
            Msg::Search(input) => match self.query.take(input, cx) {
                Told::Changed => self.typed(cx),
                Told::Enter => self.update(Msg::Pick(0), cx),
                _ => {}
            },
            Msg::Here => {
                self.choice += 1;
                self.say(pick("Ustalam położenie…", "Finding your location…"));
                self.act(Act::Locate(self.choice));
            }
            Msg::Pick(at) => {
                if let Some(place) = self.places.get(at).cloned() {
                    self.choose(place);
                }
            }
            Msg::Name => {
                self.show_place = !self.show_place;
                self.act(Act::ShowPlace(self.show_place));
            }
            Msg::Open(target) => self.act(Act::Open(target)),
        }
    }

    fn key(&mut self, key: Key, cx: &mut Cx) -> bool {
        match key {
            Key::Down(keys::ESCAPE, _) if self.known && self.finder => {
                self.forget();
                self.load(cx);
            }
            Key::Down(keys::ESCAPE, _) => self.act(Act::Close),
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas::{gfx::Gfx, stage::{Mods, Stage}};
    use serde_json::{json, Value};
    use std::{cell::RefCell, rc::Rc};

    type Asked = Rc<RefCell<Vec<Act>>>;

    /// Otwarte okienko i to, o co prosiło.
    fn opened() -> (Stage<Card>, Asked) {
        let asked = Asked::default();
        let list = asked.clone();
        let mut stage = Stage::new(Card::new(Rc::new(move |act| list.borrow_mut().push(act))), Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 376.0, h: 484.0 }, 1.0));
        open(&mut stage, 1000.0);
        (stage, asked)
    }
    fn open(stage: &mut Stage<Card>, now: f64) {
        stage.cx.motion.now = now;
        stage.view.frame.open(None, &mut stage.cx);
        stage.view.opened(&mut stage.cx);
        go(stage, now, now + 300.0);
    }
    fn go(stage: &mut Stage<Card>, from: f64, to: f64) {
        let mut now = from;
        while now <= to {
            stage.frame(now);
            now += 20.0;
        }
    }
    fn report(options: Value) -> Report {
        let days: Vec<_> = (0..7).map(|i| format!("2026-12-{}", 25 + i)).collect();
        serde_json::from_value(json!({ "place": { "name": "Przykładowo" }, "show_place": true, "options": options, "data": {
            "current": { "temperature_2m": -2.6, "apparent_temperature": 1, "wind_speed_10m": 9, "relative_humidity_2m": 80, "weather_code": 73, "is_day": 1 },
            "hourly": { "time": ["2026-12-25T10:00", "2026-12-25T11:00", "2026-12-25T12:00"], "weather_code": [73, 71, 3], "is_day": [1, 1, 1], "temperature_2m": [-3, -2.5, -2] },
            "daily": { "time": days, "weather_code": [73, 71, 3, 2, 1, 61, 95], "temperature_2m_min": [-5, -7, -3, 0, 1, 2, 4], "temperature_2m_max": [-1, -2, 1, 4, 6, 7, 9], "precipitation_probability_max": [90, 60, 10, 0, 5, 80, 95] } } })).unwrap()
    }
    fn answer(stage: &mut Stage<Card>, options: Value) {
        let turn = stage.view.turn;
        stage.view.set(turn, Ok(report(options)), &mut stage.cx);
        go(stage, 1300.0, 1400.0);
    }
    fn says(stage: &Stage<Card>, words: &str) -> bool {
        stage.said().any(|text| text == words)
    }
    fn high(stage: &Stage<Card>) -> f32 {
        stage.cx.place("card").unwrap().h
    }
    fn press(stage: &mut Stage<Card>, id: impl Into<Id>) {
        assert!(stage.press(id, 1400.0));
        go(stage, 1400.0, 1440.0);
    }
    fn typed(stage: &mut Stage<Card>, words: &str, now: f64) {
        stage.key(Key::Typed(words.into()), now);
        stage.frame(now);
    }

    #[test]
    fn a_new_person_is_asked_for_a_town_and_escape_closes() {
        let (mut stage, asked) = opened();
        assert!(says(&stage, pick("Pobieram prognozę…", "Getting the forecast…")));
        let empty: Report = serde_json::from_str(r#"{ "place": null, "show_place": true, "data": null }"#).unwrap();
        stage.view.set(1, Ok(empty), &mut stage.cx);
        go(&mut stage, 1300.0, 1400.0);
        assert!(says(&stage, pick("Wpisz swoją miejscowość, a pokażę prognozę.", "Type your place and I will show the forecast.")));
        assert!(stage.cx.place("naming").is_none() && high(&stage) == 464.0, "nie ma jeszcze czego podpisywać");
        assert!(stage.cx.typing(), "pisać można od razu");
        stage.key(Key::Down(keys::ESCAPE, Mods::default()), 1400.0);
        assert_eq!(*asked.borrow(), [Act::Weather(1), Act::Close]);
    }

    #[test]
    fn every_part_can_be_put_away() {
        let (mut stage, _) = opened();
        answer(&mut stage, json!({}));
        let whole = high(&stage);
        let shown = |stage: &Stage<Card>| [stage.said().any(|text| text.contains("80%") && text.contains('·')), says(stage, "10:00"), says(stage, pick("czwartek", "Thursday"))];
        assert!(shown(&stage) == [true; 3] && says(&stage, "−3°") && says(&stage, "9°") && says(&stage, "90%") && !says(&stage, "5%"));
        for (off, parts) in [(json!({ "details": false }), [false, true, true]), (json!({ "hours": false }), [true, false, true]), (json!({ "days": false }), [true, true, false]), (json!({ "details": false, "hours": false, "days": false }), [false; 3])] {
            answer(&mut stage, off);
            assert_eq!(shown(&stage), parts);
            let (card, link) = (stage.cx.place("card").unwrap(), stage.cx.place("credit").unwrap());
            assert!(card.h < whole && card.bottom() == 474.0, "karta stoi przy pasku: {card:?}");
            assert!((4.0..=16.0).contains(&(card.bottom() - link.bottom())), "link do źródła mieści się w karcie");
        }
    }

    #[test]
    fn the_link_leads_to_the_source() {
        let (mut stage, asked) = opened();
        answer(&mut stage, json!({}));
        press(&mut stage, "credit");
        assert_eq!(asked.borrow().last(), Some(&Act::Open("https://open-meteo.com/")));
    }

    #[test]
    fn a_change_shows_at_once_in_fahrenheit() {
        let (mut stage, asked) = opened();
        answer(&mut stage, json!({}));
        stage.view.changed(&mut stage.cx);
        assert_eq!(asked.borrow().last(), Some(&Act::Weather(2)));
        stage.view.set(1, Ok(report(json!({}))), &mut stage.cx);
        answer(&mut stage, json!({ "unit": "fahrenheit", "hours": false }));
        assert!(says(&stage, "27°") && says(&stage, "48°") && !says(&stage, "10:00"));
        assert!(says(&stage, pick("Odczuwalna 34° · wiatr 6 mph · wilgotność 80%", "Feels like 34° · wind 6 mph · humidity 80%")));
    }

    #[test]
    fn choosing_a_town_is_not_interrupted_and_only_the_last_question_counts() {
        let (mut stage, asked) = opened();
        answer(&mut stage, json!({}));
        press(&mut stage, "place");
        assert!(high(&stage) == 464.0 && stage.cx.place("naming").is_some() && stage.cx.place("note").is_none());
        let before = asked.borrow().len();
        stage.view.changed(&mut stage.cx);
        assert_eq!(asked.borrow().len(), before);
        typed(&mut stage, "w", 1500.0);
        go(&mut stage, 1500.0, 1760.0);
        assert_eq!(asked.borrow().len(), before, "jedna litera to za mało");
        typed(&mut stage, "ro", 1760.0);
        go(&mut stage, 1760.0, 2020.0);
        typed(&mut stage, "c", 2020.0);
        go(&mut stage, 2020.0, 2280.0);
        assert_eq!(asked.borrow()[before..], [Act::Find("wro".into()), Act::Find("wroc".into())]);
        let town = |name: &str| Place { name: name.into(), region: "Polska".into(), latitude: 1.0, longitude: 2.0, auto: false };
        stage.view.found("wroc", Ok(vec![town("wroc")]), &mut stage.cx);
        stage.view.found("wro", Ok(vec![town("wro")]), &mut stage.cx);
        stage.frame(2300.0);
        assert!(says(&stage, "wroc") && says(&stage, "Polska") && !says(&stage, "wro"));
        stage.key(Key::Down(keys::ENTER, Mods::default()), 2300.0);
        assert_eq!(asked.borrow().last(), Some(&Act::Choose(town("wroc"))));
        let names = |stage: &Stage<Card>| stage.items().into_iter().filter(|item| item.reach).map(|item| item.name).collect::<Vec<_>>();
        assert_eq!(names(&stage), [pick("Miejscowość", "Place"), pick("Użyj mojej lokalizacji", "Use my location"), "wroc Polska", pick("Pokazuj nazwę miejscowości", "Show the place name")]);
        stage.view.chosen(Ok(()), &mut stage.cx);
        go(&mut stage, 2320.0, 2400.0);
        assert!(!stage.view.finder && stage.cx.place("report").is_some() && asked.borrow().last() == Some(&Act::Weather(2)));
    }

    #[test]
    fn an_unknown_town_and_a_forbidden_location_say_so() {
        let (mut stage, asked) = opened();
        answer(&mut stage, json!({}));
        press(&mut stage, "place");
        typed(&mut stage, "Xyz", 1440.0);
        go(&mut stage, 1440.0, 1800.0);
        stage.view.found("Xyz", Ok(Vec::new()), &mut stage.cx);
        stage.frame(1800.0);
        assert!(says(&stage, pick("Nie znam miejscowości „Xyz”.", "I do not know a place called “Xyz”.")));
        press(&mut stage, "here");
        assert!(says(&stage, pick("Ustalam położenie…", "Finding your location…")));
        let Some(Act::Locate(turn)) = asked.borrow().last().cloned() else { panic!() };
        stage.view.located(turn, Err("Nie wolno.".into()), &mut stage.cx);
        stage.frame(1900.0);
        assert!(says(&stage, "Nie wolno."));
        press(&mut stage, "allow");
        assert_eq!(asked.borrow().last(), Some(&Act::Open("ms-settings:privacy-location")));
        // Powrót do prognozy unieważnia pytanie o położenie.
        stage.key(Key::Down(keys::ESCAPE, Mods::default()), 1950.0);
        let count = asked.borrow().len();
        stage.view.located(turn, Ok(Place::default()), &mut stage.cx);
        assert!(!stage.view.finder && asked.borrow().len() == count);
    }

    #[test]
    fn a_name_that_was_not_kept_goes_back() {
        let (mut stage, asked) = opened();
        answer(&mut stage, json!({}));
        press(&mut stage, "place");
        press(&mut stage, "show-place");
        assert!(asked.borrow().last() == Some(&Act::ShowPlace(false)) && !stage.view.show_place);
        stage.view.named(Err("Nie zapisano.".into()), &mut stage.cx);
        stage.frame(1500.0);
        assert!(stage.view.show_place && says(&stage, "Nie zapisano."));
    }

    #[test]
    fn a_closed_popup_sleeps_and_an_open_one_asks_again_every_five_minutes() {
        let (mut stage, asked) = opened();
        answer(&mut stage, json!({}));
        assert!(stage.due().is_some(), "pada, więc coś się rusza");
        stage.frame(1000.0 + FRESH + 1.0);
        assert_eq!(asked.borrow().last(), Some(&Act::Weather(2)));
        stage.view.set(2, Err("Brak internetu.".into()), &mut stage.cx);
        stage.frame(1000.0 + FRESH + 20.0);
        assert!(says(&stage, "Brak internetu.") && says(&stage, "−3°"), "ostatnia prognoza zostaje");
        stage.view.frame.close(&mut stage.cx);
        go(&mut stage, 1000.0 + FRESH + 20.0, 1000.0 + FRESH + 400.0);
        assert_eq!(stage.due(), None);
    }

    #[test]
    fn the_cursor_in_the_field_does_not_outlive_it() {
        let (mut stage, _) = opened();
        answer(&mut stage, json!({}));
        stage.cx.blink = 530.0;
        stage.focus(true, 1400.0);
        press(&mut stage, "place");
        go(&mut stage, 1440.0, 1800.0);
        assert!(stage.cx.typing() && stage.due().is_some_and(|due| due > 1800.0), "miga tylko kursor");
        stage.key(Key::Down(keys::ESCAPE, Mods::default()), 1800.0);
        go(&mut stage, 1800.0, 2200.0);
        assert!(!stage.view.finder && !stage.cx.typing());
        press(&mut stage, "place");
        stage.view.frame.close(&mut stage.cx);
        go(&mut stage, 2200.0, 2700.0);
        assert_eq!(stage.due(), None);
        stage.view.set(1, Ok(serde_json::from_str(r#"{ "place": null, "show_place": true, "data": null }"#).unwrap()), &mut stage.cx);
        go(&mut stage, 2700.0, 2800.0);
        assert!(stage.view.finder && !stage.cx.typing() && stage.due().is_none(), "ani odpowiedź po zamknięciu");
    }
}
