//! Wydarzenia i to, kiedy naprawdę wypadają.

use crate::{
    date::{day_of, here, write, DAY, LAST_YEAR},
    file::Draft,
    rule::{Effort, Rule},
    zone::Zone,
};
use serde::Serialize;
use std::collections::HashMap;

/// Tyle dni wolno sprawdzić przy czytaniu pliku i przy każdym pytaniu.
pub(crate) const EFFORT: u32 = 4_000_000;
/// Tyle powtórzeń zbieramy, zanim zostaną te najwcześniejsze.
const MOST_FOUND: usize = 50_000;
/// Tyle pojedynczych zmian rozdajemy wydarzeniom z całego pliku. Bez tego tysiące wpisów o tym samym UID mnożyłyby się przez siebie.
const MOST_INSTEAD: usize = 1_000_000;
/// O dłuższy okres nikt nie pyta: miesiąc w okienku to sześć tygodni.
const LONGEST_RANGE: i64 = 400 * DAY;
/// Dłuższe wydarzenie to pomyłka w pliku.
const LONGEST_EVENT: i64 = 20 * 366 * DAY;

/// Jak rozumieć godzinę zapisaną w pliku.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Clock {
    Utc,
    /// Godzina bez strefy: wszędzie ta sama, czyli według zegara tego, kto patrzy.
    Local,
    /// Cały dzień.
    Day,
    /// Strefa o tym numerze z [`Calendar::zones`].
    Zone(usize),
}

/// Chwila z pliku: sekundy od północy 1 stycznia 1970 według podanego zegara.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Stamp {
    pub wall: i64,
    pub clock: Clock,
}

/// Który raz powtarzanego wydarzenia wypada albo jest opisany osobno.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Mark {
    Day(i64),
    Moment(i64),
}

#[derive(Debug)]
struct Event {
    title: Option<Box<str>>,
    place: Option<Box<str>>,
    meeting: Option<Box<str>>,
    start: Stamp,
    /// Dni liczą się według zegara, a sekundy naprawdę: gdy w nocy zmienia się czas, to nie to samo.
    days: i64,
    seconds: i64,
    /// Reguła i ostatnia chwila, w której jeszcze działa.
    rules: Vec<(Rule, i64)>,
    extra: Vec<i64>,
    skipped: Vec<Mark>,
}

/// Wydarzenie w chwili, w której wypada. Czas zapisany tak, jak czyta go `new Date` na stronie.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Occurrence {
    pub title: Option<Box<str>>,
    pub place: Option<Box<str>>,
    /// Adres spotkania w Google Meet.
    pub meeting: Option<Box<str>>,
    pub start: String,
    /// Pierwsza chwila po wydarzeniu.
    pub end: String,
    pub whole: bool,
}

#[derive(Debug, Default)]
pub struct Calendar {
    /// Nazwa, którą kalendarz podaje sam o sobie.
    pub name: Option<Box<str>>,
    zones: Vec<Option<Zone>>,
    events: Vec<Event>,
}

impl Calendar {
    /// `zones` stoją pod numerami, których używają szkice.
    pub(crate) fn new(name: Option<Box<str>>, zones: Vec<Option<Zone>>, drafts: Vec<Draft>, effort: &mut Effort) -> Self {
        let mut calendar = Self { name, zones, events: Vec::new() };
        calendar.fill(drafts, effort);
        calendar
    }

    fn fill(&mut self, drafts: Vec<Draft>, effort: &mut Effort) {
        // Wpis z RECURRENCE-ID stoi zamiast jednego razu wydarzenia o tym samym UID.
        let mut instead: HashMap<String, Vec<Stamp>> = HashMap::new();
        for draft in drafts.iter().filter(|draft| !draft.id.is_empty()) {
            if let Some(stamp) = draft.instead {
                instead.entry(draft.id.clone()).or_default().push(stamp);
            }
        }
        let mut left = MOST_INSTEAD;
        for mut draft in drafts.into_iter().filter(|draft| !draft.cancelled) {
            if draft.instead.is_some() {
                (draft.rules, draft.extra, draft.skipped) = Default::default();
            } else if let Some(stamps) = instead.get(&draft.id) {
                let some = &stamps[..stamps.len().min(left)];
                left -= some.len();
                draft.skipped.extend(some);
            }
            self.events.extend(self.event(draft, effort));
        }
        self.events.shrink_to_fit();
    }

    fn event(&self, draft: Draft, effort: &mut Effort) -> Option<Event> {
        let start = self.settled(draft.start?);
        let (days, seconds) = match (draft.end.map(|end| self.settled(end)), draft.length) {
            (Some(end), _) if start.clock == Clock::Day => ((end.wall - start.wall).div_euclid(DAY), 0),
            (Some(end), _) if start.clock == Clock::Local => (0, self.seen_by(end, Clock::Local) - start.wall),
            (Some(end), _) => (0, self.moment(end) - self.moment(start)),
            (None, Some((days, seconds))) if start.clock == Clock::Day => (days + seconds / DAY, 0),
            (None, Some(length)) => length,
            (None, None) => (0, 0),
        };
        // Wydarzenie bez końca trwa cały swój dzień albo tylko chwilę.
        let days = days.clamp(i64::from(start.clock == Clock::Day), LONGEST_EVENT / DAY);
        let seconds = seconds.clamp(0, LONGEST_EVENT);
        let mut rules = Vec::new();
        for text in draft.rules.iter().take(20) {
            if let Some(rule) = Rule::read(text, start.wall.rem_euclid(DAY)) {
                let last = rule.last(start.wall, |utc| self.wall(utc, start.clock), effort);
                rules.push((rule, last));
            }
        }
        let extra = draft.extra.into_iter().map(|stamp| self.seen_by(self.settled(stamp), start.clock)).collect();
        let mut skipped: Vec<_> = draft.skipped.into_iter().map(|stamp| self.mark(self.settled(stamp), start.clock)).collect();
        skipped.sort_unstable();
        Some(Event { title: draft.title, place: draft.place, meeting: draft.meeting, start, days, seconds, rules, extra, skipped })
    }

    /// Strefa bez opisu w pliku to żadna strefa.
    fn settled(&self, stamp: Stamp) -> Stamp {
        match stamp.clock {
            Clock::Zone(number) if self.zone(number).is_none() => Stamp { clock: Clock::Local, ..stamp },
            _ => stamp,
        }
    }

    fn zone(&self, number: usize) -> Option<&Zone> {
        self.zones.get(number)?.as_ref()
    }

    /// Chwila w UTC. Godzina bez strefy zostaje taka, jaka jest.
    fn moment(&self, stamp: Stamp) -> i64 {
        match stamp.clock {
            Clock::Zone(number) => self.zone(number).map_or(stamp.wall, |zone| zone.to_utc(stamp.wall)),
            _ => stamp.wall,
        }
    }

    fn wall(&self, utc: i64, clock: Clock) -> i64 {
        match clock {
            Clock::Zone(number) => self.zone(number).map_or(utc, |zone| zone.to_wall(utc)),
            Clock::Local => here(utc),
            _ => utc,
        }
    }

    /// Ta sama chwila na zegarze wydarzenia.
    fn seen_by(&self, stamp: Stamp, clock: Clock) -> i64 {
        match (stamp.clock, clock) {
            (_, Clock::Day) => stamp.wall.div_euclid(DAY) * DAY,
            (Clock::Local | Clock::Day, _) => stamp.wall,
            _ => self.wall(self.moment(stamp), clock),
        }
    }

    fn mark(&self, stamp: Stamp, clock: Clock) -> Mark {
        if stamp.clock == Clock::Day || clock == Clock::Day {
            return Mark::Day(stamp.wall.div_euclid(DAY));
        }
        Mark::Moment(self.moment(Stamp { wall: self.seen_by(stamp, clock), clock }))
    }

    /// Wydarzenia, które choć na chwilę wypadają między `from` i `to` (sekundy od 1970 roku), od najwcześniejszego, najwyżej `most`.
    ///
    /// Godziny bez strefy i całe dni zależą od zegara tego, kto patrzy, więc tu są z zapasem jednego dnia z każdej strony.
    pub fn between(&self, from: i64, to: i64, most: usize) -> Vec<Occurrence> {
        let end = DAY * day_of(LAST_YEAR, 12, 31);
        let from = from.clamp(-end, end);
        let to = to.clamp(from, from + LONGEST_RANGE);
        let (mut found, mut effort) = (Vec::new(), Effort::new(EFFORT));
        for (number, event) in self.events.iter().enumerate() {
            self.look(event, from, to, &mut effort, |start, end| {
                found.push((start, number, end));
                found.len() < MOST_FOUND
            });
            if found.len() >= MOST_FOUND {
                break;
            }
        }
        found.sort_unstable();
        found.truncate(most);
        found.into_iter().map(|(start, number, end)| self.events[number].at(start, end)).collect()
    }

    fn look(&self, event: &Event, from: i64, to: i64, effort: &mut Effort, mut found: impl FnMut(i64, i64) -> bool) {
        let clock = event.start.clock;
        // Zegary różnią się o mniej niż dobę.
        let (first, last) = (from - DAY - event.days * DAY - event.seconds, to + DAY);
        let loose = if matches!(clock, Clock::Day | Clock::Local) { DAY } else { 0 };
        let mut check = |wall: i64| {
            let start = self.moment(Stamp { wall, clock });
            let end = self.moment(Stamp { wall: wall + event.days * DAY, clock }).max(start) + event.seconds;
            let skipped = |mark| event.skipped.binary_search(&mark).is_ok();
            let seen = start < to + loose && (end > from - loose || start >= from - loose);
            !seen || skipped(Mark::Day(wall.div_euclid(DAY))) || skipped(Mark::Moment(start)) || found(start, end)
        };
        if event.rules.is_empty() && event.extra.is_empty() {
            check(event.start.wall);
            return;
        }
        let (day, time) = (event.start.wall.div_euclid(DAY), event.start.wall.rem_euclid(DAY));
        // Ta sama chwila może wypaść z kilku reguł, a liczy się raz.
        let mut walls: Vec<_> = event.extra.iter().copied().chain([event.start.wall]).filter(|wall| (first..=last).contains(wall)).collect();
        for (rule, end) in &event.rules {
            rule.walk(day, first.div_euclid(DAY), last.min(*end).div_euclid(DAY), effort, |next| {
                let wall = next * DAY + time;
                if wall >= first && wall <= *end {
                    walls.push(wall);
                }
                walls.len() < MOST_FOUND
            });
        }
        walls.sort_unstable();
        walls.dedup();
        for wall in walls {
            if !check(wall) {
                return;
            }
        }
    }
}

impl Event {
    fn at(&self, start: i64, end: i64) -> Occurrence {
        let zone = if matches!(self.start.clock, Clock::Utc | Clock::Zone(_)) { "Z" } else { "" };
        let text = |moment| write(moment) + zone;
        Occurrence { title: self.title.clone(), place: self.place.clone(), meeting: self.meeting.clone(), start: text(start), end: text(end), whole: self.start.clock == Clock::Day }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::date::read_day;
    use std::time::{Duration, Instant};

    /// Tak Google opisuje strefę.
    const WARSAW: &str = "BEGIN:VTIMEZONE\nTZID:Europe/Warsaw\nX-LIC-LOCATION:Europe/Warsaw\nBEGIN:DAYLIGHT\nTZOFFSETFROM:+0100\nTZOFFSETTO:+0200\nTZNAME:GMT+2\nDTSTART:19700329T020000\nRRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU\nEND:DAYLIGHT\nBEGIN:STANDARD\nTZOFFSETFROM:+0200\nTZOFFSETTO:+0100\nTZNAME:GMT+1\nDTSTART:19701025T030000\nRRULE:FREQ=YEARLY;BYMONTH=10;BYDAY=-1SU\nEND:STANDARD\nEND:VTIMEZONE\n";

    fn calendar(events: &[&str]) -> Calendar {
        let events: String = events.iter().map(|event| format!("BEGIN:VEVENT\n{event}\nEND:VEVENT\n")).collect();
        Calendar::read(format!("BEGIN:VCALENDAR\nVERSION:2.0\n{WARSAW}{events}END:VCALENDAR\n").as_bytes()).unwrap()
    }

    fn moment(text: &str) -> i64 {
        read_day(text).unwrap() * DAY
    }

    /// Początki i końce wydarzeń z podanych dni, bez sekund.
    fn times(calendar: &Calendar, from: &str, to: &str) -> Vec<String> {
        calendar.between(moment(from), moment(to), 999).iter().map(|one| format!("{} {}", one.start.replace(":00Z", "Z"), one.end.replace(":00Z", "Z"))).collect()
    }

    fn starts(calendar: &Calendar, from: &str, to: &str) -> Vec<String> {
        times(calendar, from, to).iter().map(|one| one.split(' ').next().unwrap().to_owned()).collect()
    }

    #[test]
    fn a_weekly_meeting_keeps_its_hour_when_the_clock_changes() {
        let calendar = calendar(&["UID:a\nDTSTART;TZID=Europe/Warsaw:20260107T090000\nDTEND;TZID=Europe/Warsaw:20260107T100000\nRRULE:FREQ=WEEKLY;BYDAY=WE\nSUMMARY:Stand-up"]);
        // 29 marca zegar idzie do przodu, a 25 października do tyłu. W Warszawie zawsze jest dziewiąta.
        assert_eq!(times(&calendar, "20260325", "20260402"), ["2026-03-25T08:00Z 2026-03-25T09:00Z", "2026-04-01T07:00Z 2026-04-01T08:00Z"]);
        assert_eq!(starts(&calendar, "20261021", "20261029"), ["2026-10-21T07:00Z", "2026-10-28T08:00Z"]);
        assert!(times(&calendar, "20250101", "20260107").is_empty());
    }

    #[test]
    fn the_night_of_the_change_is_counted_well() {
        let night = "DTSTART;TZID=Europe/Warsaw:20260328T013000";
        let calendar = calendar(&[
            &format!("UID:a\n{night}\nDTEND;TZID=Europe/Warsaw:20260328T033000\nRRULE:FREQ=DAILY;COUNT=3"), // dwie godziny zawsze trwają dwie godziny
            "UID:b\nDTSTART;TZID=Europe/Warsaw:20260328T120000\nDURATION:P1D", // dzień to ta sama godzina jutro
            "UID:c\nDTSTART;TZID=Europe/Warsaw:20260328T120000\nDURATION:PT24H",
            "UID:d\nDTSTART;TZID=Europe/Warsaw:20260329T023000\nDURATION:PT30M", // tej godziny nie ma
            "UID:e\nDTSTART;TZID=Europe/Warsaw:20261025T023000\nDURATION:PT30M", // a ta jest dwa razy
        ]);
        assert_eq!(times(&calendar, "20260328", "20260331"), [
            "2026-03-28T00:30Z 2026-03-28T02:30Z",
            "2026-03-28T11:00Z 2026-03-29T10:00Z",
            "2026-03-28T11:00Z 2026-03-29T11:00Z",
            "2026-03-29T00:30Z 2026-03-29T02:30Z",
            "2026-03-29T01:30Z 2026-03-29T02:00Z",
            "2026-03-29T23:30Z 2026-03-30T01:30Z",
        ]);
        assert_eq!(times(&calendar, "20261025", "20261026"), ["2026-10-25T00:30Z 2026-10-25T01:00Z"]);
    }

    #[test]
    fn whole_days_have_no_zone() {
        let calendar = calendar(&["UID:a\nDTSTART;VALUE=DATE:20261224\nDTEND;VALUE=DATE:20261227\nSUMMARY:Święta", "UID:b\nDTSTART;VALUE=DATE:20200229\nRRULE:FREQ=YEARLY\nSUMMARY:Urodziny", "UID:c\nDTSTART:20261224\nDURATION:P2D"]);
        let found = calendar.between(moment("20261225"), moment("20261226"), 9);
        assert_eq!(found.iter().map(|one| (one.start.as_str(), one.end.as_str(), one.whole)).collect::<Vec<_>>(), [("2026-12-24T00:00:00", "2026-12-27T00:00:00", true), ("2026-12-24T00:00:00", "2026-12-26T00:00:00", true)]);
        assert_eq!(times(&calendar, "20280220", "20280310"), ["2028-02-29T00:00:00 2028-03-01T00:00:00"]);
        assert!(times(&calendar, "20270101", "20271101").is_empty());
    }

    #[test]
    fn hours_without_a_zone_stay_as_they_are() {
        let calendar = calendar(&["UID:a\nDTSTART:20261227T180000\nDTEND:20261227T190000", "UID:b\nDTSTART;TZID=Nie/Ma:20261227T200000", "UID:c\nDTSTART;TZID=UTC:20261227T210000", "UID:d\nDTSTART:20261227T220000Z"]);
        assert_eq!(times(&calendar, "20261227", "20261228"), ["2026-12-27T18:00:00 2026-12-27T19:00:00", "2026-12-27T20:00:00 2026-12-27T20:00:00", "2026-12-27T21:00Z 2026-12-27T21:00Z", "2026-12-27T22:00Z 2026-12-27T22:00Z"]);
    }

    #[test]
    fn single_times_can_be_moved_called_off_and_added() {
        let calendar = calendar(&[
            "UID:a\nDTSTART;TZID=Europe/Warsaw:20260302T090000\nDTEND;TZID=Europe/Warsaw:20260302T093000\nRRULE:FREQ=DAILY;UNTIL=20260309T080000Z\nEXDATE;TZID=Europe/Warsaw:20260303T090000,20260304T090000\nEXDATE:20260305T080000Z\nRDATE;TZID=Europe/Warsaw:20260320T170000,20260320T170000\nSUMMARY:Rano",
            "UID:a\nRECURRENCE-ID;TZID=Europe/Warsaw:20260306T090000\nDTSTART;TZID=Europe/Warsaw:20260306T150000\nDTEND;TZID=Europe/Warsaw:20260306T160000\nSUMMARY:Po południu\nRRULE:FREQ=DAILY",
            "UID:a\nRECURRENCE-ID:20260307T080000Z\nDTSTART;TZID=Europe/Warsaw:20260307T090000\nSTATUS:CANCELLED",
            "UID:b\nDTSTART;TZID=Europe/Warsaw:20260302T090000\nSTATUS:cancelled\nSUMMARY:Odwołane",
            "UID:c\nRECURRENCE-ID:20260308T080000Z\nDTSTART:20260308T100000Z\nSUMMARY:Sam jeden", // całej reszty nie ma w pliku
        ]);
        let found = calendar.between(moment("20260301"), moment("20260401"), 99);
        let short: Vec<_> = found.iter().map(|one| (one.start.as_str(), one.title.as_deref().unwrap())).collect();
        assert_eq!(short, [
            ("2026-03-02T08:00:00Z", "Rano"),
            ("2026-03-06T14:00:00Z", "Po południu"),
            ("2026-03-08T08:00:00Z", "Rano"),
            ("2026-03-08T10:00:00Z", "Sam jeden"),
            ("2026-03-09T08:00:00Z", "Rano"),
            ("2026-03-20T16:00:00Z", "Rano"),
        ]);
    }

    #[test]
    fn a_whole_day_can_be_left_out_whatever_the_hour() {
        let calendar = calendar(&["UID:a\nDTSTART;TZID=Europe/Warsaw:20260302T003000\nRRULE:FREQ=DAILY;COUNT=4\nEXDATE;VALUE=DATE:20260303", "UID:b\nDTSTART;VALUE=DATE:20260302\nRRULE:FREQ=DAILY;COUNT=3\nEXDATE:20260303T000000"]);
        assert_eq!(starts(&calendar, "20260301", "20260401"), ["2026-03-01T23:30Z", "2026-03-02T00:00:00", "2026-03-03T23:30Z", "2026-03-04T00:00:00", "2026-03-04T23:30Z"]);
    }

    #[test]
    fn a_long_event_is_seen_in_its_middle() {
        let calendar = calendar(&["UID:a\nDTSTART:20260101T100000Z\nDTEND:20260310T100000Z", "UID:b\nDTSTART:20260201T230000Z\nDTEND:20260202T010000Z\nRRULE:FREQ=MONTHLY"]);
        assert_eq!(starts(&calendar, "20260302", "20260303"), ["2026-01-01T10:00Z", "2026-03-01T23:00Z"]);
        assert_eq!(starts(&calendar, "20260310", "20260311"), ["2026-01-01T10:00Z"]);
        assert!(times(&calendar, "20260311", "20260312").is_empty());
    }

    #[test]
    fn other_names_of_zones_work_when_the_file_explains_them() {
        let zone = WARSAW.replace("Europe/Warsaw", "\"Central European Standard Time\"");
        let file = format!("BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART;TZID=\"Central European Standard Time\":20260701T120000\nEND:VEVENT\n{zone}END:VCALENDAR"); // strefa dopiero po wydarzeniu
        assert_eq!(starts(&Calendar::read(file.as_bytes()).unwrap(), "20260701", "20260702"), ["2026-07-01T10:00Z"]);
    }

    #[test]
    fn asking_for_too_much_gives_the_earliest_part() {
        let calendar = calendar(&["UID:a\nDTSTART:20200101T080000Z\nRRULE:FREQ=DAILY", "UID:b\nDTSTART:20200101T070000Z\nRRULE:FREQ=DAILY"]);
        let found = calendar.between(moment("20260101"), i64::MAX, 3);
        assert_eq!(found.iter().map(|one| one.start.as_str()).collect::<Vec<_>>(), ["2026-01-01T07:00:00Z", "2026-01-01T08:00:00Z", "2026-01-02T07:00:00Z"]);
        assert_eq!(calendar.between(moment("20260101"), i64::MAX, 9999).len(), 800);
        for (from, to) in [(i64::MIN, i64::MIN), (i64::MIN, i64::MAX), (5, 4)] {
            assert!(calendar.between(from, to, 9).is_empty());
        }
        assert_eq!(calendar.between(i64::MAX, i64::MIN, 9).len(), 0);
        assert_eq!(calendar.between(i64::MAX, i64::MAX, 9).len(), 2); // ostatni dzień kalendarza
    }

    /// Niektóre programy podają strefę, a nie opisują jej. Godziny są wtedy z zegara tego komputera, a koniec i wyjątki w UTC trzeba na niego przeliczyć.
    #[test]
    fn a_zone_without_a_description_still_ends_and_skips_well() {
        for day in ["20260302", "20260702"] {
            let first = moment(day) + 8 * 3600;
            let (wall, utc) = (|moment: i64| write(moment).replace(['-', ':'], ""), |moment: i64| write(moment).replace(['-', ':'], "") + "Z");
            let event = format!(
                "UID:a\nDTSTART;TZID=Nowhere/Known:{}\nDTEND:{}\nRRULE:FREQ=DAILY;UNTIL={}\nEXDATE:{}",
                wall(here(first)), utc(first + 1800), utc(first + 3 * DAY), utc(first + DAY),
            );
            let found: Vec<_> = calendar(&[&event]).between(first - 5 * DAY, first + 9 * DAY, 99).into_iter().map(|one| (one.start, one.end)).collect();
            let expected: Vec<_> = [0, 2, 3].map(|day| (write(here(first + day * DAY)), write(here(first + day * DAY) + 1800))).into();
            assert_eq!(found, expected);
        }
    }

    #[test]
    fn events_of_one_name_do_not_multiply() {
        let (plain, changed) = ("BEGIN:VEVENT\nUID:a\nDTSTART:20260101T080000Z\nEND:VEVENT\n", "BEGIN:VEVENT\nUID:a\nRECURRENCE-ID:20260101T090000Z\nDTSTART:20260101T100000Z\nEND:VEVENT\n");
        let found = Calendar::read(format!("BEGIN:VCALENDAR\n{}{}END:VCALENDAR", plain.repeat(3000), changed.repeat(3000)).as_bytes()).unwrap();
        assert_eq!(found.events.len(), 6000);
        assert_eq!(found.events.iter().map(|event| event.skipped.len()).sum::<usize>(), MOST_INSTEAD);
    }

    #[test]
    fn a_nasty_file_does_not_take_long() {
        let forever = "UID:a\nDTSTART:00010101T000000Z\nDTEND:99991231T000000Z\nRRULE:FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=30;COUNT=4000000000\nRRULE:FREQ=DAILY;COUNT=4000000000\nRDATE:99991231T235959Z";
        let daily = "DTSTART:19000101T000000Z\nDURATION:P99999999D\nRRULE:FREQ=DAILY";
        let since = Instant::now();
        let calendar = calendar(&[vec![forever; 500], vec![daily; 500]].concat());
        let found = calendar.between(moment("20260101"), moment("20270101"), 2000);
        assert_eq!(found.len(), 2000);
        assert!(since.elapsed() < Duration::from_secs(20), "{:?}", since.elapsed());
    }
}
