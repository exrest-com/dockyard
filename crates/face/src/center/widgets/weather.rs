//! Pogoda w dziale Widgety: próbka taka jak na pasku, miejsce, co stoi obok stopni, jednostka i co pokazuje okienko.

use super::{Act, Ask};
use crate::{
    center::{
        bits::{self, line, Tone},
        desk::Desk,
        follow::Known,
        pages::{below, option},
        Act as Order,
    },
    keys,
    sky::{self, degrees, Beside, Options, Place, Unit, Weather as Report},
    theme::{self, Dress},
};
use canvas::{
    curve::{over, EASE, PLAIN, SPRING},
    field::{Field, Input, Style as Pen, Told},
    geom::{Edges, Mat},
    layout::measure,
    node::{blank, column, icon, row, text, Id, Node, Pack, Ring, Role, Side},
    stage::{Cx, Key},
    text::{Align, Type},
};
use serde::{Deserialize, Serialize};
use words::{pick, say};

const PIN: &str = r#"<path d="M10 17s5.2-4.7 5.2-8.7a5.2 5.2 0 0 0-10.4 0C4.8 12.3 10 17 10 17Z"/><circle cx="10" cy="8.3" r="1.8"/>"#;
const HEAT: &str = r#"<path d="M8 11.4V4.8a2 2 0 1 1 4 0v6.6a3.3 3.3 0 1 1-4 0Z"/><path d="M10 8v5"/>"#;
const WIND: &str = r#"<path d="M3 7.5h8.2a2 2 0 1 0-1.9-2.7M3 10.500h11.300a2.200 2.200 0 1 1-2.100 3M3 13.500h5.500"/>"#;
const CLOCK: &str = r#"<circle cx="10" cy="10" r="6.8"/><path d="M10 6v4.200l2.700 1.600"/>"#;
const DAYS: &str = r#"<rect x="3.2" y="4.5" width="13.6" height="12" rx="2.2"/><path d="M3.2 8.5h13.6M7 3v3M13 3v3"/>"#;
const LETTER: &str = r#"<path d="M4 6V4.5h12V6M10 4.5v11M7.5 15.5h5"/>"#;
const HERE: &str = r#"<svg viewBox="0 0 20 20"><path d="M17 3 3 9l6 2 2 6Z"/></svg>"#;
/// Tyle po ostatniej literze zaczyna się szukanie.
const PAUSE: f64 = 250.0;
/// Od tej szerokości próbka i miejsce stoją obok siebie, tak samo obie grupy ustawień.
const WIDE: f32 = 560.0;

/// To, co o pogodzie jest w ustawieniach (`place_kept`).
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub place: Option<String>,
    pub region: String,
    /// Miejsce podaje usługa lokalizacji Windows.
    pub auto: bool,
    pub show_place: bool,
    pub options: Options,
}

/// Jedna zmiana wyglądu, zapisana tak samo jak `Change` w src/weather.rs.
#[derive(Clone, Copy, PartialEq, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Change {
    Unit(Unit),
    Beside(Beside),
    Details(bool),
    Hours(bool),
    Days(bool),
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Finder,
    Search(Input),
    Here,
    Settings,
    Pick(usize),
    Beside(Beside),
    Unit(usize),
    Details,
    Hours,
    Days,
    Name,
}

pub struct Weather {
    kept: Known<Kept>,
    /// Ostatnia prognoza. Do nowej zostaje poprzednia, ale widać, że już nieaktualna.
    report: Option<Report>,
    turn: u32,
    trouble: String,
    finder: bool,
    query: Field,
    note: String,
    /// Pomóc mogą ustawienia lokalizacji.
    blocked: bool,
    seek: Option<f64>,
    /// O co ostatnio pytano; pusty, gdy odpowiedź już się nie liczy.
    sought: String,
    places: Vec<Place>,
    /// Ostatni wybór miejsca unieważnia wcześniejsze.
    choice: u32,
    /// Miejsce wybrane, więc szukanie się zwija.
    close: bool,
}

impl Default for Weather {
    fn default() -> Self {
        Weather {
            kept: Known::default(), report: None, turn: 0, trouble: String::new(), finder: false, query: Field::new().named("miejscowość").most(200), note: String::new(), blocked: false, seek: None,
            sought: String::new(), places: Vec::new(), choice: 0, close: false,
        }
    }
}

fn tell(desk: &mut Desk, act: Act) {
    desk.tell(Order::Widgets(act));
}

fn change() -> Id {
    "zmień miejscowość".into()
}

impl Weather {
    pub fn ask(&mut self, desk: &mut Desk) {
        if let Some(turn) = self.kept.follow.ask() {
            self.pull(turn, desk);
        }
    }
    fn pull(&mut self, turn: u32, desk: &mut Desk) {
        self.turn += 1;
        tell(desk, Act::Ask(Ask::Forecast, self.turn));
        tell(desk, Act::Ask(Ask::Place, turn));
    }
    pub fn stop(&mut self, cx: &mut Cx) {
        if self.finder {
            self.search(false, cx);
        }
    }

    pub fn place(&mut self, turn: u32, kept: Option<Kept>) {
        self.kept.hear(turn, kept);
    }
    pub fn forecast(&mut self, turn: u32, answer: Result<Report, String>) {
        if turn != self.turn {
            return;
        }
        match answer {
            Ok(report) => (self.report, self.trouble) = (Some(report), String::new()),
            Err(reason) => self.trouble = reason,
        }
    }
    pub fn found(&mut self, query: &str, answer: Result<Vec<Place>, String>) {
        if self.sought.is_empty() || query != self.sought {
            return; // w międzyczasie wpisano coś innego
        }
        match answer {
            Ok(places) => {
                self.say(if places.is_empty() { say!("Nie znam miejscowości „{query}”.", "I do not know a place called “{query}”.") } else { String::new() });
                self.places = places;
            }
            Err(reason) => self.say(reason),
        }
    }
    pub fn located(&mut self, choice: u32, answer: Result<Place, String>, desk: &mut Desk) {
        if choice != self.choice {
            return;
        }
        match answer {
            Ok(place) => self.choose(place, desk),
            Err(reason) => {
                self.say(reason);
                self.blocked = true;
            }
        }
    }
    /// Odpowiedź na `Act::Choose`. O odmowie mówi samo szukanie, a nie dopisek pod podglądem.
    pub fn chosen(&mut self, good: bool, desk: &mut Desk) {
        if good {
            self.close = true;
            self.ask(desk);
        } else {
            let reason = std::mem::take(&mut desk.note);
            self.say(reason);
        }
    }
    /// Zapis zmiany się skończył, dobrze albo źle: pytamy, co naprawdę zostało.
    pub fn done(&mut self, desk: &mut Desk) {
        if let Some(turn) = self.kept.follow.done() {
            self.pull(turn, desk);
        }
    }

    fn say(&mut self, note: impl Into<String>) {
        (self.note, self.blocked) = (note.into(), false);
    }
    fn choose(&mut self, place: Place, desk: &mut Desk) {
        self.choice += 1;
        tell(desk, Act::Choose(place));
    }
    fn search(&mut self, on: bool, cx: &mut Cx) {
        let inside = cx.focus_id().is_some_and(|id| id == self.query.id() || id == "moja lokalizacja".into() || (0..self.places.len()).any(|at| id == Id::from("miejsce").of(at)));
        // Spóźnione odpowiedzi na to, o co pytano wcześniej, już się nie liczą.
        self.seek = None;
        self.sought.clear();
        self.query.set("");
        self.places.clear();
        self.choice += 1;
        self.say("");
        self.finder = on;
        if on { self.query.focus(cx) } else if inside { cx.focus(change()) }
        cx.redraw();
    }
    fn set(&mut self, one: Change, desk: &mut Desk) {
        let known = self.kept.change(|kept| match one {
            Change::Unit(unit) => kept.options.unit = unit,
            Change::Beside(beside) => kept.options.beside = beside,
            Change::Details(on) => kept.options.details = on,
            Change::Hours(on) => kept.options.hours = on,
            Change::Days(on) => kept.options.days = on,
        });
        if known {
            tell(desk, Act::Weather(one));
        }
    }

    pub fn update(&mut self, message: Msg, desk: &mut Desk, cx: &mut Cx) {
        let options = self.kept.now.as_ref().map(|kept| kept.options.clone()).unwrap_or_default();
        match message {
            Msg::Finder => self.search(!self.finder, cx),
            Msg::Search(input) => match self.query.take(input, cx) {
                Told::Changed => {
                    self.sought.clear(); // Enter nie może wybrać wyniku dla poprzedniego tekstu
                    self.places.clear();
                    self.seek = Some(cx.now + PAUSE);
                    cx.redraw();
                }
                Told::Enter => self.update(Msg::Pick(0), desk, cx),
                _ => {}
            },
            Msg::Here => {
                self.choice += 1;
                self.say(pick("Ustalam położenie…", "Finding your location…"));
                tell(desk, Act::Locate(self.choice));
            }
            Msg::Settings => tell(desk, Act::Open("ms-settings:privacy-location")),
            Msg::Pick(at) => {
                if let Some(place) = self.places.get(at).cloned() {
                    self.choose(place, desk);
                }
            }
            Msg::Beside(beside) => self.set(Change::Beside(beside), desk),
            Msg::Unit(at) => self.set(Change::Unit([Unit::Celsius, Unit::Fahrenheit][at.min(1)]), desk),
            Msg::Details => self.set(Change::Details(!options.details), desk),
            Msg::Hours => self.set(Change::Hours(!options.hours), desk),
            Msg::Days => self.set(Change::Days(!options.days), desk),
            Msg::Name => {
                let on = !self.kept.now.as_ref().is_some_and(|kept| kept.show_place);
                if self.kept.change(|kept| kept.show_place = on) {
                    tell(desk, Act::ShowPlace(on));
                }
            }
        }
    }

    pub fn key(&mut self, key: &Key, cx: &mut Cx) -> bool {
        let shut = self.finder && matches!(key, Key::Down(keys::ESCAPE, _));
        if shut {
            self.search(false, cx);
        }
        shut
    }

    /* ---- obraz ---- */

    /// Prognoza dla tego miejsca, które jest w ustawieniach, i z tym wyglądem.
    fn now(&self) -> Option<Report> {
        let kept = self.kept.now.as_ref().filter(|kept| kept.place.is_some())?;
        self.report.clone().filter(|report| report.data.is_some()).map(|report| Report { options: kept.options.clone(), ..report })
    }

    fn sample(&self, cx: &mut Cx, now: Option<&Report>, corners: [f32; 4], awake: bool) -> Node<Msg> {
        let theme = theme::now();
        let id = Id::from("próbka pogody");
        let kept = self.kept.now.as_ref().and_then(|kept| kept.place.as_deref());
        // Rusza się tylko wtedy, gdy ktoś na nią patrzy.
        let seen = awake && cx.visible(id).is_some();
        let near = cx.hovered(id);
        let hop = cx.on(id.of("hop"), near, SPRING);
        let (code, day) = now.and_then(|now| now.data.as_ref()).map_or((2, true), |data| (data.current.weather_code, data.current.is_day != 0));
        let picture = sky::sky(cx, id.of("niebo"), code, day, 24.0, seen).mat(Mat::scale(1.0 + 0.2 * hop, 1.0 + 0.2 * hop).then(&Mat::shift(0.0, -hop))).layer();
        let words = match (now, kept) {
            (Some(now), _) => sky::beside(now),
            (_, Some(_)) => pick("Pogoda", "Weather").into(),
            _ => pick("Ustaw pogodę", "Set the weather").into(),
        };
        let warm = now.and_then(|now| now.data.as_ref().map(|data| degrees(data.current.temperature_2m, now.options.unit == Unit::Fahrenheit)));
        let late = now.is_some_and(|now| self.trouble.is_empty() && kept != Some(&now.place.name));
        let faint = cx.ease(id.of("late"), if late { 0.5 } else { 1.0 }, over(200.0, PLAIN));
        let pill = row([picture]).kids(warm.map(|warm| text(warm).font(15.0, 600).tabular())).kids((!words.is_empty()).then(|| text(words).ink(theme.muted).shrink(1.0)))
            .gap(8.0).h(48.0).pad(Edges::css(0.0, 14.0, 0.0, 10.0)).glassy(&theme).round(16.0).id(id).solid().opacity(faint);
        let why = (now.is_none() && !self.trouble.is_empty()).then(|| text(&*self.trouble).font(11.5, 400).line(15.0).lines(0).text_align(Align::Center).ink(theme.muted).role(Role::Text, ""));
        column([pill]).kids(why).align(Side::Center).pack(Pack::Center).gap(6.0).min_h(84.0).pad(Edges::sides(10.0, 14.0)).fill(theme.shade).corners(corners)
    }

    fn finder(&mut self, cx: &mut Cx, room: f32) -> Node<Msg> {
        let theme = theme::now();
        let near = cx.focused(self.query.id());
        let pen = Pen { look: Type { size: 13.5, ..Type::default() }, hint: pick("Wpisz miejscowość", "Type a place").into(), faint: theme.muted, ..Pen::default() };
        let field = row([self.query.node(cx, &pen, Msg::Search).flex().ring(Ring::Off).role(Role::Input, pick("Miejscowość", "Place"))]).h(36.0).pad(Edges::sides(0.0, 15.0)).round(18.0).fill(theme.raised).flex()
            .when(near, |node| node.edge(2.0, theme.focus));
        let id = Id::from("moja lokalizacja");
        let name = pick("Moja lokalizacja", "My location");
        let near = cx.hovered(id);
        let hop = cx.on(id.of("hop"), near, SPRING);
        let arrow = icon(HERE, 16.0).mat(Mat::scale(1.0 + 0.16 * hop, 1.0 + 0.16 * hop).then(&Mat::shift(hop, -hop))).layer();
        let fill = bits::warm(cx, id, theme.raised, theme.edge);
        let here = row([arrow, text(name).font(12.5, 400)]).id(id).gap(7.0).h(36.0).pad(Edges::sides(0.0, 13.0)).round(18.0).fill(fill).click(Msg::Here).role(Role::Button, name);
        let wide = room - 28.0;
        let mut all = vec![row([field, here]).gap(8.0)];
        if !self.note.is_empty() {
            all.push(text(&*self.note).line(17.0).lines(0).ink(theme.muted).margin(Edges::sides(0.0, 6.0)).role(Role::Text, "").id("kłopot z miejscem"));
        }
        if self.blocked {
            all.push(bits::button(cx, "ustawienia lokalizacji", pick("Otwórz ustawienia lokalizacji", "Open location settings"), Tone::Quiet, Some(Msg::Settings)).own(Side::Start));
        }
        if !self.places.is_empty() {
            let tiles = self.places.iter().enumerate().map(|(at, place)| {
                let id = Id::from("miejsce").of(at);
                let near = cx.hovered(id) || cx.ringed(id);
                let fill = cx.tint(id.of("fill"), if near { theme.raised } else { theme.raised.alpha(0.0) }, over(150.0, PLAIN));
                column([text(&*place.name).font(13.0, 600), text(&*place.region).font(11.5, 400).line(15.0).ink(theme.muted)]).id(id).pad(Edges::sides(7.0, 12.0)).round(12.0).fill(fill).click(Msg::Pick(at))
                    .when(cx.ringed(id), |node| node.edge(1.5, theme.accent)).ring(Ring::Off).role(Role::Button, format!("{}, {}", place.name, place.region))
            }).collect();
            all.push(bits::grid(wide, 230.0, 4.0, false, false, tiles));
        }
        let source = pick("Prognozę podaje Open-Meteo.com, nazwy GeoNames.org", "Forecast by Open-Meteo.com, place names from GeoNames.org");
        all.push(text(source).font(11.5, 400).lines(0).ink(theme.muted).margin(Edges::sides(0.0, 6.0)));
        let far = cx.enter("szukanie miejscowości", 0.0, 1.0, over(220.0, EASE));
        column([blank().h(1.0).fill(theme.line), column(all).gap(8.0).pad(Edges::sides(12.0, 14.0)).opacity(far.max(0.001)).mat(Mat::shift(0.0, 6.0 * (1.0 - far)))])
    }

    pub fn node(&mut self, cx: &mut Cx, desk: &mut Desk, room: f32) -> Node<Msg> {
        let theme = theme::now();
        if std::mem::take(&mut self.close) {
            self.search(false, cx);
        }
        if let Some(left) = self.seek.map(|at| at - cx.now) {
            if left > 0.0 { cx.later(left) } else { self.wanted(desk) }
        }
        let (now, kept) = (self.now(), self.kept.now.clone());
        let options = kept.as_ref().map(|kept| kept.options.clone());
        let two = room >= WIDE;
        let bend = if bits::mac() { 12.0 } else { 16.0 };

        // Próbka i miejsce obok siebie, a szukanie rozwija się pod nimi na całą szerokość.
        let low = if self.finder { 0.0 } else { bend };
        let sample = self.sample(cx, now.as_ref(), if two { [bend, 0.0, 0.0, low] } else { [bend, bend, 0.0, 0.0] }, desk.open);
        let about = match kept.as_ref().and_then(|kept| Some((kept.place.clone()?, kept))) {
            None => pick("Nie wybrano", "None chosen").to_owned(),
            Some((place, kept)) => {
                let from = if kept.auto { pick("z lokalizacji Windows", "from Windows location") } else { &kept.region };
                if from.is_empty() { place } else { format!("{place} · {from}") }
            }
        };
        let words = if self.finder { pick("Zamknij", "Close") } else if kept.is_some_and(|kept| kept.place.is_some()) { pick("Zmień", "Change") } else { pick("Wybierz", "Choose") };
        let button = bits::button(cx, change(), words, Tone::Quiet, Some(Msg::Finder));
        let place = line("miejscowość pogody", PIN, pick("Miejscowość", "Place"), about).control(button).loose(cx, if two { [0.0, bend, low, 0.0] } else { [0.0, 0.0, low, low] }, if two { 84.0 } else { 64.0 }, Edges::sides(9.0, 16.0));
        let half = (room - 1.0) / 2.0;
        let top = if two { row([sample.w(half), blank().w(1.0).fill(theme.line), place.flex()]).align(Side::Stretch) } else { column([sample, blank().h(1.0).fill(theme.line), place]) };
        let finder = self.finder.then(|| self.finder(cx, room));
        let top = column([top]).kids(finder).round(bend).fill(theme.shade).edge(1.0, theme.line).margin(below());

        let side = if two { (room - 8.0) / 2.0 } else { room };
        let popup = self.popup(cx);
        let popup = if two { popup.w(side) } else { popup };
        let tall = if two { measure(&popup, Some(side), cx.words()).h } else { 0.0 };
        let bar = self.bar(cx, now.as_ref(), options.as_ref(), side, tall);
        let title = |words: &str| bits::title(words, 10.0);
        let (bar, popup) = (column([title(pick("Obok stopni", "Next to the degrees")), bar]).w(side), column([title(pick("W okienku", "In the pop-up")), popup]).w(side));
        column([top, if two { row([bar, popup]).gap(8.0).align(Side::Start) } else { column([bar, popup]) }])
    }

    /// Minęła chwila ciszy, więc pora zapytać.
    fn wanted(&mut self, desk: &mut Desk) {
        self.seek = None;
        let query = self.query.text().trim().to_owned();
        if query.chars().count() >= 2 {
            tell(desk, Act::Find(query.clone()));
            self.sought = query;
        }
    }

    /// Co stoi na pasku obok stopni, z przykładem na teraz, i jednostka. Kafelki dopełniają wysokość `tall`.
    fn bar(&mut self, cx: &mut Cx, now: Option<&Report>, options: Option<&Options>, room: f32, tall: f32) -> Node<Msg> {
        let theme = theme::now();
        let known = now.and_then(sky::facts);
        let fahrenheit = options.is_some_and(|options| options.unit == Unit::Fahrenheit);
        let all = [
            (Beside::Nothing, pick("Nic", "Nothing")), (Beside::Text, pick("Opis pogody", "Description")), (Beside::Feels, pick("Odczuwalna", "Feels like")), (Beside::Place, pick("Miejscowość", "Place")),
            (Beside::Range, pick("Zakres na dziś", "Range for today")), (Beside::Rain, pick("Szansa opadów", "Chance of rain")),
        ];
        let unit = bits::segment(cx, "jednostka", &["°C", "°F"], options.map(|_| usize::from(fahrenheit)), Msg::Unit);
        let about = if fahrenheit { pick("Wiatr w milach na godzinę", "Wind in miles per hour") } else { pick("Wiatr w kilometrach na godzinę", "Wind in kilometres per hour") };
        let unit = bits::sheet(vec![line("jednostka pogody", HEAT, pick("Jednostka", "Unit"), about).control(unit).loose(cx, [16.0; 4], 60.0, Edges::sides(8.0, 12.0))]);
        let rest = measure(&unit, Some(room), cx.words()).h;
        let high = ((tall - rest - 8.0 - 16.0) / 3.0).max(54.0);
        let tiles = all.into_iter().map(|(beside, name)| {
            let example = known.as_ref().map(|known| match beside {
                Beside::Nothing => Some(pick("Same stopnie", "Only the degrees").to_owned()),
                Beside::Text => Some(known.text.clone()),
                Beside::Feels => Some(known.feels.clone()),
                Beside::Place => Some(known.place.clone()),
                Beside::Range => known.range.clone(),
                Beside::Rain => known.rain.clone(),
            }.unwrap_or_else(|| pick("Teraz brak danych", "No data now").into()));
            let inside = column([text(name).font(13.0, 600).line(18.0)]).kids(example.map(|words| text(words).font(12.0, 400).line(16.0).tabular().ink(theme.muted))).pack(Pack::Center).h(high).pad(Edges::sides(7.0, 13.0));
            option(cx, Id::from("obok stopni").of(beside as usize), name, options.is_some_and(|options| options.beside == beside), 14.0, options.map(|_| Msg::Beside(beside)), inside)
        }).collect();
        column([bits::grid(room, (room - 8.0) / 2.0, 8.0, false, false, tiles), unit]).gap(8.0)
    }

    fn popup(&mut self, cx: &mut Cx) -> Node<Msg> {
        let kept = self.kept.now.as_ref();
        let on = |get: fn(&Kept) -> bool| kept.map(get);
        let rows = [
            ("szczegóły", WIND, pick("Szczegóły", "Details"), pick("Odczuwalna, wiatr i wilgotność", "Feels like, wind and humidity"), on(|kept| kept.options.details), Msg::Details),
            ("godziny", CLOCK, pick("Godziny", "Hours"), pick("Najbliższe pół doby", "The next twelve hours"), on(|kept| kept.options.hours), Msg::Hours),
            ("dni", DAYS, pick("Dni", "Days"), pick("Cały tydzień", "The whole week"), on(|kept| kept.options.days), Msg::Days),
            ("nazwa miejsca", LETTER, pick("Nazwa miejscowości", "Place name"), pick("U góry okienka i w dymku", "At the top of the pop-up and in the hint"), on(|kept| kept.show_place), Msg::Name),
        ];
        let rows = rows.into_iter().map(|(id, svg, name, about, on, flip)| line(("okienko pogody", id), svg, name, about).switch(cx, on, flip)).collect();
        bits::panel(cx, rows)
    }
}
