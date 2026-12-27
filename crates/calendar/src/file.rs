//! Czytanie pliku iCal (RFC 5545). Bierzemy z niego tylko to, co pokazujemy: opisy, goście i załączniki przepadają.

use crate::{
    date::{read_day, read_time, DAY},
    event::{Calendar, Clock, Stamp, EFFORT},
    line::{words, Line, Lines},
    rule::Effort,
    zone::{offset, Shift, Zone},
};
use std::collections::HashMap;

/// Więcej wydarzeń nie czytamy, a stref nie ma tylu na świecie.
const MOST_EVENTS: usize = 50_000;
const MOST_ZONES: usize = 500;
pub(crate) const TITLE: usize = 300;
const NAME: usize = 80;

/// Wydarzenie w trakcie czytania. Strefa może być opisana dopiero dalej w pliku, więc liczymy wszystko na końcu.
#[derive(Default)]
pub(crate) struct Draft {
    pub id: String,
    pub title: Option<Box<str>>,
    pub place: Option<Box<str>>,
    pub meeting: Option<Box<str>>,
    pub start: Option<Stamp>,
    pub end: Option<Stamp>,
    pub length: Option<(i64, i64)>,
    pub rules: Vec<String>,
    pub extra: Vec<Stamp>,
    pub skipped: Vec<Stamp>,
    /// Ten wpis zastępuje jeden raz powtarzanego wydarzenia.
    pub instead: Option<Stamp>,
    pub cancelled: bool,
}

/// Opis strefy w trakcie czytania.
#[derive(Default)]
struct Sketch {
    name: String,
    shifts: Vec<Shift>,
}

enum Inside {
    Nothing,
    Event(Box<Draft>),
    Zone(Sketch),
    Shift(Sketch, Shift),
}

/// Nazwy stref i numery, pod którymi będą.
#[derive(Default)]
struct Names(HashMap<String, usize>);

impl Names {
    fn number(&mut self, name: &str) -> usize {
        let next = self.0.len();
        *self.0.entry(name.to_owned()).or_insert(next)
    }

    fn stamp(&mut self, value: &str, zone: Option<&str>) -> Option<Stamp> {
        let value = value.trim();
        let Some((day, time)) = value.split_once('T') else {
            return Some(Stamp { wall: read_day(value)? * DAY, clock: Clock::Day });
        };
        let (time, clock) = match (time.strip_suffix('Z'), zone) {
            (Some(time), _) => (time, Clock::Utc),
            (None, None) => (time, Clock::Local),
            (None, Some(name)) if ["UTC", "GMT", "Etc/UTC", "Etc/GMT"].iter().any(|utc| utc.eq_ignore_ascii_case(name)) => (time, Clock::Utc),
            (None, Some(name)) => (time, Clock::Zone(self.number(name))),
        };
        Some(Stamp { wall: read_day(day)? * DAY + read_time(time)?, clock })
    }

    /// EXDATE i RDATE mają listy. Okres (`początek/koniec`) liczy się od początku.
    fn stamps(&mut self, line: &Line) -> Vec<Stamp> {
        line.value.split(',').filter_map(|one| self.stamp(one.split('/').next()?, line.param("TZID"))).collect()
    }
}

/// `P1DT2H30M` jako dni i sekundy. Ujemna długość to żadna.
fn length(text: &str) -> Option<(i64, i64)> {
    let text = text.trim();
    let (back, text) = match text.strip_prefix('-') {
        Some(text) => (true, text),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let (mut days, mut seconds, mut digits, mut found) = (0_i64, 0_i64, String::new(), false);
    for letter in text.strip_prefix('P')?.chars() {
        if letter.is_ascii_digit() && digits.len() < 9 {
            digits.push(letter);
            continue;
        }
        if letter == 'T' && digits.is_empty() {
            continue;
        }
        let number: i64 = std::mem::take(&mut digits).parse().ok()?;
        match letter {
            'W' => days += number * 7,
            'D' => days += number,
            'H' => seconds += number * 3600,
            'M' => seconds += number * 60,
            'S' => seconds += number,
            _ => return None,
        }
        found = true;
    }
    (found && digits.is_empty()).then_some(if back { (0, 0) } else { (days, seconds) })
}

/// Adres spotkania, który wolno otworzyć: tylko Google Meet i tylko zwykłe znaki, bo trafia do systemu.
pub fn is_meeting(address: &str) -> bool {
    let plain = |letter: char| letter.is_ascii_alphanumeric() || "-_/?=&.".contains(letter);
    address.strip_prefix("https://meet.google.com/").is_some_and(|rest| !rest.is_empty() && rest.len() <= 200 && rest.chars().all(plain))
}

impl Draft {
    fn take(&mut self, line: &Line, names: &mut Names) {
        let zone = line.param("TZID");
        match line.name.as_str() {
            "UID" => self.id = line.value.trim().chars().take(500).collect(),
            "SUMMARY" => self.title = words(line.value, " ", TITLE),
            "LOCATION" => self.place = words(line.value, ", ", TITLE),
            "X-GOOGLE-CONFERENCE" => self.meeting = Some(line.value.trim()).filter(|address| is_meeting(address)).map(Into::into),
            "DTSTART" => self.start = names.stamp(line.value, zone),
            "DTEND" => self.end = names.stamp(line.value, zone),
            "DURATION" => self.length = length(line.value),
            "RRULE" => self.rules.push(line.value.to_owned()),
            "RDATE" => self.extra.extend(names.stamps(line)),
            "EXDATE" => self.skipped.extend(names.stamps(line)),
            "RECURRENCE-ID" => self.instead = names.stamp(line.value, zone),
            "STATUS" => self.cancelled = line.value.trim().eq_ignore_ascii_case("CANCELLED"),
            _ => {}
        }
    }
}

impl Shift {
    fn take(&mut self, line: &Line, names: &mut Names) {
        match line.name.as_str() {
            "TZOFFSETFROM" => self.from = offset(line.value.trim()).unwrap_or_default(),
            "TZOFFSETTO" => self.to = offset(line.value.trim()).unwrap_or_default(),
            "DTSTART" => self.start = names.stamp(line.value, None).map_or(0, |stamp| stamp.wall),
            "RRULE" => self.rules.push(line.value.to_owned()),
            "RDATE" => self.extra.extend(names.stamps(line).iter().map(|stamp| stamp.wall)),
            _ => {}
        }
    }
}

impl Calendar {
    /// `None`: to nie jest plik kalendarza, na przykład strona z logowaniem.
    pub fn read(file: &[u8]) -> Option<Self> {
        let mut lines = Lines::new(file).skip_while(|line| line.trim().is_empty());
        if !lines.next()?.trim().eq_ignore_ascii_case("BEGIN:VCALENDAR") {
            return None;
        }
        let (mut inside, mut deeper) = (Inside::Nothing, 0_usize);
        let (mut names, mut effort, mut name) = (Names::default(), Effort::new(EFFORT), None);
        let (mut drafts, mut known) = (Vec::new(), HashMap::new());
        for text in lines {
            let Some(line) = Line::read(&text) else { continue };
            let part = line.value.trim().to_ascii_uppercase();
            match (line.name.as_str(), part.as_str()) {
                ("BEGIN", "VEVENT") => (inside, deeper) = (Inside::Event(Box::default()), 0),
                ("BEGIN", "VTIMEZONE") => (inside, deeper) = (Inside::Zone(Sketch::default()), 0),
                ("BEGIN", "STANDARD" | "DAYLIGHT") => {
                    inside = match inside {
                        Inside::Zone(sketch) => Inside::Shift(sketch, Shift::default()),
                        other => other,
                    }
                }
                // Przypomnienia mają swoje SUMMARY i DURATION, których nie wolno wziąć za te z wydarzenia.
                ("BEGIN", _) => deeper += 1,
                ("END", _) if deeper > 0 => deeper -= 1,
                ("END", "VEVENT") => {
                    if let Inside::Event(draft) = std::mem::replace(&mut inside, Inside::Nothing) {
                        if drafts.len() < MOST_EVENTS {
                            drafts.push(*draft);
                        }
                    }
                }
                ("END", "STANDARD" | "DAYLIGHT") => {
                    inside = match inside {
                        Inside::Shift(mut sketch, shift) => {
                            if sketch.shifts.len() < MOST_ZONES {
                                sketch.shifts.push(shift);
                            }
                            Inside::Zone(sketch)
                        }
                        other => other,
                    }
                }
                ("END", "VTIMEZONE") => {
                    if let Inside::Zone(sketch) = std::mem::replace(&mut inside, Inside::Nothing) {
                        if known.len() < MOST_ZONES {
                            known.extend(Zone::new(sketch.shifts, &mut effort).map(|zone| (sketch.name, zone)));
                        }
                    }
                }
                _ if deeper > 0 => {}
                _ => match &mut inside {
                    Inside::Event(draft) => draft.take(&line, &mut names),
                    Inside::Shift(_, shift) => shift.take(&line, &mut names),
                    Inside::Zone(sketch) if line.name == "TZID" => sketch.name = line.value.trim().trim_matches('"').to_owned(),
                    Inside::Nothing if line.name == "X-WR-CALNAME" || (line.name == "NAME" && name.is_none()) => name = words(line.value, " ", NAME).or(name),
                    _ => {}
                },
            }
        }
        let mut zones: Vec<_> = names.0.iter().map(|(name, number)| (*number, known.remove(name))).collect();
        zones.sort_unstable_by_key(|(number, _)| *number);
        Some(Self::new(name, zones.into_iter().map(|(_, zone)| zone).collect(), drafts, &mut effort))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY_ONE: i64 = 1_798_329_600; // 27 grudnia 2026

    fn read(events: &str) -> Calendar {
        Calendar::read(format!("BEGIN:VCALENDAR\r\n{events}\r\nEND:VCALENDAR\r\n").as_bytes()).unwrap()
    }

    #[test]
    fn takes_what_is_shown_and_nothing_else() {
        let calendar = read("X-WR-CALNAME:Praca\\, dom\r\nBEGIN:VEVENT\r\nDTSTART:20261227T090000Z\r\nDTEND:20261227T100000Z\r\nUID:a@google.com\r\nATTENDEE;CN=ada@example.org:mailto:ada@example.org\r\nDESCRIPTION:Tajne\r\nX-GOOGLE-CONFERENCE:https://meet.google.com/abc-defg-hij\r\nLOCATION:Sala 1\\nParter\r\nSUMMARY:Bardzo dł\r\n ugi <b>tytuł</b>\r\nBEGIN:VALARM\r\nSUMMARY:Alarm\r\nDURATION:PT15M\r\nEND:VALARM\r\nEND:VEVENT");
        assert_eq!(calendar.name.as_deref(), Some("Praca, dom"));
        let found = calendar.between(DAY_ONE, DAY_ONE + DAY, 9);
        assert_eq!(found.len(), 1);
        let one = &found[0];
        assert_eq!((one.title.as_deref(), one.place.as_deref(), one.meeting.as_deref()), (Some("Bardzo długi <b>tytuł</b>"), Some("Sala 1, Parter"), Some("https://meet.google.com/abc-defg-hij")));
        assert_eq!((one.start.as_str(), one.end.as_str()), ("2026-12-27T09:00:00Z", "2026-12-27T10:00:00Z"));
        assert!(!format!("{calendar:?}").contains("Tajne") && !format!("{calendar:?}").contains("ada@"));
    }

    #[test]
    fn only_a_calendar_is_a_calendar() {
        for wrong in ["", "\n\n", "<!doctype html><title>Zaloguj się</title>", "BEGIN:VCARD\nEND:VCARD", "\u{0}\u{1}"] {
            assert!(Calendar::read(wrong.as_bytes()).is_none(), "{wrong}");
        }
        let empty = Calendar::read(b"\xef\xbb\xbf\r\nbegin:vcalendar\r\nNAME:Nowa\r\n").unwrap();
        assert_eq!((empty.name.as_deref(), empty.between(0, i64::MAX, 9).len()), (Some("Nowa"), 0));
    }

    #[test]
    fn only_a_meet_address_can_be_joined() {
        assert!(is_meeting("https://meet.google.com/abc-defg-hij?authuser=0"));
        for wrong in ["", "https://meet.google.com/", "http://meet.google.com/abc", "https://meet.google.com.example.org/abc", "https://meet.google.com@example.org/", "https://meet.google.com/a b", "https://meet.google.com/\"&calc", "https://meet.google.com/a\\b", "https://zoom.us/j/1", "javascript:alert(1)"] {
            assert!(!is_meeting(wrong), "{wrong}");
            let calendar = read(&format!("BEGIN:VEVENT\nDTSTART:20261227T090000Z\nX-GOOGLE-CONFERENCE:{wrong}\nEND:VEVENT"));
            assert_eq!(calendar.between(DAY_ONE, DAY_ONE + DAY, 9)[0].meeting, None);
        }
    }

    #[test]
    fn lengths_are_read() {
        assert_eq!((length("P1W"), length("P1DT2H30M5S"), length("+PT45M"), length("-PT15M"), length("PT0S")), (Some((7, 0)), Some((1, 9005)), Some((0, 2700)), Some((0, 0)), Some((0, 0))));
        for wrong in ["", "P", "PT", "15M", "P1", "P1X", "PT1H2", "PT99999999999H", "P1.5D"] {
            assert_eq!(length(wrong), None, "{wrong}");
        }
    }

    /// Prosty los, zawsze ten sam, żeby pomyłkę dało się powtórzyć.
    struct Chance(u64);

    impl Chance {
        fn under(&mut self, most: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % most as u64) as usize
        }
    }

    #[test]
    fn a_broken_file_never_stops_the_program() {
        let good = "BEGIN:VCALENDAR\r\nBEGIN:VTIMEZONE\r\nTZID:X\r\nBEGIN:DAYLIGHT\r\nTZOFFSETFROM:+0100\r\nTZOFFSETTO:+0200\r\nDTSTART:19700329T020000\r\nRRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU\r\nEND:DAYLIGHT\r\nEND:VTIMEZONE\r\nBEGIN:VEVENT\r\nUID:a\r\nDTSTART;TZID=X:20260107T090000\r\nDURATION:P1DT1H\r\nRRULE:FREQ=MONTHLY;INTERVAL=2;BYDAY=-1MO,2TU;BYMONTHDAY=1,-5;BYSETPOS=-1;COUNT=20;WKST=SU\r\nEXDATE;TZID=X:20260107T090000\r\nRDATE;VALUE=PERIOD:20260108T090000Z/PT1H\r\nSUMMARY:Zażółć\\n\r\n gęślą\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:a\r\nRECURRENCE-ID:20260107T080000Z\r\nDTSTART;VALUE=DATE:20260107\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n".as_bytes();
        let pieces: [&[u8]; 14] = [b"", b"\r\n", b"\n ", b";", b":", b"=", b",", b"-", b"99999999999999999999", b"0", b"BEGIN:VEVENT\r\n", b"END:VEVENT\r\n", b"\"", b"\xff\xc5"];
        let mut chance = Chance(0x9e37_79b9_7f4a_7c15);
        for _ in 0..4000 {
            let mut file = good.to_vec();
            for _ in 0..=chance.under(6) {
                let from = "BEGIN:VCALENDAR\r\n".len() + chance.under(file.len() - "BEGIN:VCALENDAR\r\n".len());
                let to = (from + chance.under(12)).min(file.len());
                file.splice(from..to, pieces[chance.under(pieces.len())].iter().copied());
            }
            file.truncate(file.len() - chance.under(40));
            let calendar = Calendar::read(&file).unwrap();
            for from in [DAY_ONE - 360 * DAY, i64::MIN, 0] {
                assert!(calendar.between(from, from.saturating_add(60 * DAY), 50).len() <= 50);
            }
        }
    }
}
