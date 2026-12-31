//! Wydarzenia z połączonych kalendarzy: co i kiedy. Czas to sekundy na zegarze człowieka, bo tak
//! podaje go program, a przy porównywaniu dni strefa tylko by przeszkadzała.

use crate::{
    theme::Theme,
    time::{self, Local, DAY},
};
use canvas::color::{rgb, Color};
use serde::{Deserialize, Deserializer};
use words::{pick, say};

/// Tyle dni naprzód sięga lista najbliższych.
pub const SOON: i64 = 14;
/// Po tylu wierszach nie zaczyna następnego dnia.
const ENOUGH: usize = 4;
/// Więcej kropek nie mieści się pod liczbą.
const DOTS: usize = 3;

/// Kolor kalendarza (`Tone` w src/calendars.rs).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    #[default]
    Accent,
    Teal,
    Green,
    Amber,
    Coral,
    Pink,
    Violet,
    Slate,
}

impl Tone {
    pub fn color(self, theme: &Theme) -> Color {
        let (dark, light) = match self {
            Tone::Accent => return theme.accent,
            Tone::Teal => (0x4fc7bd, 0x0e8f86),
            Tone::Green => (0x7dcf9f, 0x2f8f57),
            Tone::Amber => (0xe9bd5c, 0xb07d0a),
            Tone::Coral => (0xf2937c, 0xcf5a3e),
            Tone::Pink => (0xee8fbd, 0xc9487f),
            Tone::Violet => (0xb39af5, 0x7a56d6),
            Tone::Slate => (0xa3acba, 0x6b7585),
        };
        rgb(if theme.light { light } else { dark })
    }
}

/// Połączony kalendarz. Adresu, serwera ani konta tu nie ma i nie ma być: okienko ich nie potrzebuje.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Calendar {
    pub id: u8,
    pub name: String,
    pub color: Tone,
    pub on: bool,
    /// Kiedy ostatnio się wczytał, w sekundach od 1970 roku.
    pub seen: Option<i64>,
    pub busy: bool,
    pub trouble: Option<String>,
}

/// Tytuł i miejsce pisze ktoś obcy, więc są zawsze zwykłym tekstem.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
pub struct Event {
    pub calendar: u8,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub place: Option<String>,
    /// Adres spotkania w Google Meet.
    #[serde(default)]
    pub meeting: Option<String>,
    #[serde(deserialize_with = "wall")]
    pub start: i64,
    #[serde(deserialize_with = "wall")]
    pub end: i64,
    pub whole: bool,
}

/// „2026-12-27T10:00:00” bez strefy.
fn wall<'de, D: Deserializer<'de>>(from: D) -> Result<i64, D::Error> {
    let text = String::deserialize(from)?;
    time::read(&text).map(|at| at / 1000).ok_or_else(|| serde::de::Error::custom("not a moment"))
}

pub fn clock(at: i64) -> String {
    Local::new(at * 1000, 0).clock()
}

impl Event {
    /// Czy choć na chwilę wypada między tymi chwilami.
    fn touches(&self, from: i64, to: i64) -> bool {
        self.start < to && (self.end > from || self.start >= from)
    }
    pub fn on(&self, day: i64) -> bool {
        self.touches(day * DAY, (day + 1) * DAY)
    }
    /// Całodniowe trwa cały dzień, ale nikt nie „jest w trakcie” urodzin.
    pub fn goes(&self, now: i64) -> bool {
        !self.whole && self.start <= now && self.end > now
    }
    pub fn over(&self, now: i64) -> bool {
        self.end <= now && self.start < now
    }
    pub fn name(&self) -> &str {
        self.title.as_deref().unwrap_or(pick("Bez tytułu", "No title"))
    }
    /// Godziny tego dnia, w dwóch wierszach. Długie zaczyna się albo kończy innego dnia.
    pub fn hours(&self, day: i64) -> (String, String) {
        let (before, after) = (self.start < day * DAY, self.end > (day + 1) * DAY);
        match (before, after) {
            _ if self.whole || before && after => (pick("Cały", "All").into(), pick("dzień", "day").into()),
            (true, _) => (pick("do", "until").into(), clock(self.end)),
            (_, true) => (pick("od", "from").into(), clock(self.start)),
            _ => (clock(self.start), if self.end > self.start { clock(self.end) } else { String::new() }),
        }
    }
}

/// Wydarzenia od dnia `from` do dnia przed `to`, od najwcześniejszego; całodniowe stoją przed innymi z tego dnia.
pub fn sorted(mut list: Vec<Event>, from: i64, to: i64) -> Vec<Event> {
    list.retain(|event| event.touches(from * DAY, to * DAY));
    list.sort_by_cached_key(|event| (!event.whole, event.start, event.end, event.title.as_deref().unwrap_or("").to_lowercase()));
    list
}

/// Dni z wydarzeniami do pokazania: wybrany albo dzisiejszy i kilka następnych.
pub fn groups<'a>(chosen: Option<i64>, grid: &'a [Event], soon: &'a [Event], now: i64) -> Vec<(i64, Vec<&'a Event>)> {
    if let Some(day) = chosen {
        return vec![(day, grid.iter().filter(|event| event.on(day)).collect())];
    }
    let today = now.div_euclid(DAY);
    let (mut groups, mut rows) = (Vec::new(), 0);
    for day in today..today + SOON {
        let some: Vec<_> = soon.iter().filter(|event| event.on(day) && !event.over(now)).collect();
        rows += some.len();
        if !some.is_empty() {
            groups.push((day, some));
        }
        if rows >= ENOUGH {
            break;
        }
    }
    groups
}

/// Kolory kropek pod dniem, w kolejności kalendarzy.
pub fn tones(calendars: &[Calendar], grid: &[Event], day: i64) -> Vec<Tone> {
    calendars.iter().filter(|one| grid.iter().any(|event| event.calendar == one.id && event.on(day))).take(DOTS).map(|one| one.color).collect()
}

/// „Dziś”, „Jutro” albo „Czwartek, 10 grudnia”.
pub fn title(day: i64, today: i64) -> String {
    match day - today {
        0 => pick("Dziś", "Today").into(),
        1 => pick("Jutro", "Tomorrow").into(),
        _ => upper(&Local::midnight(day).long()),
    }
}

pub fn upper(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map_or(String::new(), |first| first.to_uppercase().chain(letters).collect())
}

/// Co stoi zamiast pustej listy.
pub fn nothing(on: &[&Calendar], chosen: bool) -> &'static str {
    let waits = on.iter().any(|one| one.seen.is_none() && (one.busy || one.trouble.is_none()));
    if waits {
        pick("Wczytuję wydarzenia…", "Loading events…")
    } else if on.iter().all(|one| one.seen.is_none()) {
        "" // nie ma żadnych danych, więc „brak wydarzeń” byłoby zgadywaniem
    } else if chosen {
        pick("Brak wydarzeń", "No events")
    } else {
        pick("Brak wydarzeń w najbliższych dwóch tygodniach", "No events in the next two weeks")
    }
}

/// Zdanie o kalendarzu, który się nie wczytał. `offset` to minuty względem czasu uniwersalnego w podanej chwili.
pub fn fault(one: &Calendar, now: Local, offset: impl Fn(i64) -> i64) -> Option<String> {
    let trouble = one.trouble.as_ref()?;
    let seen = one.seen.map_or(String::new(), |seen| say!(". Ostatnio wczytany {}", ". Last loaded {}", moment(Local::new(seen * 1000, offset(seen * 1000)), now)));
    Some(format!("{}: {trouble}{seen}", one.name))
}

/// „o 10:15”, „wczoraj o 10:15”, a dawniej z datą.
fn moment(when: Local, now: Local) -> String {
    let time = format!("{} {}:{:02}", pick("o", "at"), when.hour, when.minute);
    match when.days() - now.days() {
        0 => time,
        -1 => format!("{} {time}", pick("wczoraj", "yesterday")),
        _ => format!("{} {time}", when.date()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> i64 {
        time::read(text).unwrap() / 1000
    }
    fn event(title: &str, start: &str, end: &str) -> Event {
        Event { title: Some(title.into()), start: at(start), end: at(end), whole: start.ends_with("T00:00:00"), ..Event::default() }
    }

    #[test]
    fn hours_say_where_a_long_event_starts_and_ends() {
        let night = event("Nocne wdrożenie", "2026-12-28T22:00:00", "2026-12-29T02:00:00");
        let day = |text: &str| at(text) / DAY;
        assert_eq!(night.hours(day("2026-12-28T00:00:00")), (pick("od", "from").into(), "22:00".into()));
        assert_eq!(night.hours(day("2026-12-29T00:00:00")), (pick("do", "until").into(), "02:00".into()));
        let call = event("Telefon", "2026-12-29T09:15:00", "2026-12-29T09:15:00");
        assert_eq!(call.hours(day("2026-12-29T00:00:00")), ("09:15".into(), String::new()));
        assert!(call.on(day("2026-12-29T00:00:00")), "bez czasu trwania też jest w swoim dniu");
        assert!(!event("Święto", "2026-12-26T00:00:00", "2026-12-27T00:00:00").on(day("2026-12-27T00:00:00")));
    }

    #[test]
    fn whole_days_come_first_and_strangers_are_left_out() {
        let list = vec![event("b", "2026-12-10T12:00:00", "2026-12-10T13:00:00"), event("A", "2026-12-10T12:00:00", "2026-12-10T13:00:00"), event("Dzień", "2026-12-10T00:00:00", "2026-12-11T00:00:00"), event("Dawno", "2026-12-01T12:00:00", "2026-12-01T13:00:00")];
        let from = at("2026-12-10T00:00:00") / DAY;
        let names: Vec<_> = sorted(list, from, from + 1).into_iter().map(|event| event.title.unwrap()).collect();
        assert_eq!(names, ["Dzień", "A", "b"]);
    }

    #[test]
    fn an_answer_of_the_program_is_read_without_its_private_fields() {
        let one: Calendar = serde_json::from_str(r##"{ "id": 1, "name": "Praca", "color": "amber", "on": true, "host": "example.com", "seen": 5, "busy": false, "trouble": null }"##).unwrap();
        assert_eq!((one.color, one.seen), (Tone::Amber, Some(5)));
        assert!(!format!("{one:?}").contains("example.com"));
        assert!(serde_json::from_str::<Event>(r#"{ "calendar": 1, "start": "jutro", "end": "", "whole": false }"#).is_err());
    }
}
