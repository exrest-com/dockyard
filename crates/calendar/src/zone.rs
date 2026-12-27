//! Strefa czasowa opisana w pliku (VTIMEZONE): kiedy zegar się przestawia i o ile różni się od UTC.

use crate::{
    date::{day_of, DAY},
    rule::{Effort, Rule},
};

/// Z tych lat znamy zmiany czasu. Dalsze przyszłe dni mają tę ostatnią.
const YEARS: (i64, i64) = (1970, 2100);

/// Jedna część opisu: czas letni albo zimowy.
#[derive(Default)]
pub struct Shift {
    /// Różnica wobec UTC przed zmianą i po niej, w sekundach.
    pub from: i64,
    pub to: i64,
    /// Pierwsza zmiana, według zegara sprzed niej.
    pub start: i64,
    /// RRULE i RDATE.
    pub rules: Vec<String>,
    pub extra: Vec<i64>,
}

#[derive(Debug, PartialEq)]
struct Change {
    utc: i64,
    /// Od tej godziny na zegarze obowiązuje nowa różnica.
    wall: i64,
    offset: i64,
}

#[derive(Debug, Default)]
pub struct Zone {
    /// Różnica sprzed pierwszej znanej zmiany.
    first: i64,
    changes: Vec<Change>,
}

impl Zone {
    pub fn new(shifts: Vec<Shift>, effort: &mut Effort) -> Option<Self> {
        let mut changes = Vec::new();
        let years = (day_of(YEARS.0, 1, 1), day_of(YEARS.1, 1, 1));
        for shift in &shifts {
            let mut onsets = shift.extra.clone();
            onsets.push(shift.start);
            let (day, time) = (shift.start.div_euclid(DAY), shift.start.rem_euclid(DAY));
            for rule in shift.rules.iter().filter_map(|rule| Rule::read(rule, time)) {
                let last = rule.last(shift.start, |utc| utc + shift.from, effort);
                rule.walk(day, years.0, years.1, effort, |day| {
                    let onset = day * DAY + time;
                    onsets.extend((onset <= last).then_some(onset));
                    onset <= last
                });
            }
            // Godzina, której przy zmianie na letni nie ma, liczy się jeszcze według starego czasu (RFC 5545, 3.3.5).
            changes.extend(onsets.into_iter().map(|onset| (shift.from, Change { utc: onset - shift.from, wall: onset + (shift.to - shift.from).max(0), offset: shift.to })));
        }
        changes.sort_by_key(|(_, change)| change.utc);
        let first = changes.first()?.0;
        let mut changes: Vec<_> = changes.into_iter().map(|(_, change)| change).collect();
        changes.dedup();
        Some(Self { first, changes })
    }

    fn at(&self, passed: impl Fn(&Change) -> bool) -> i64 {
        let next = self.changes.partition_point(passed);
        next.checked_sub(1).map_or(self.first, |last| self.changes[last].offset)
    }

    /// Godzina, która przy zmianie na zimowy wypada dwa razy, to ta pierwsza.
    pub fn to_utc(&self, wall: i64) -> i64 {
        wall - self.at(|change| change.wall <= wall)
    }

    pub fn to_wall(&self, utc: i64) -> i64 {
        utc + self.at(|change| change.utc <= utc)
    }
}

/// `+0100`, `-0330` albo `+013000` w sekundach.
pub fn offset(text: &str) -> Option<i64> {
    let (sign, digits) = match text.split_at_checked(1)? {
        ("+", digits) => (1, digits),
        ("-", digits) => (-1, digits),
        _ => (1, text),
    };
    if !matches!(digits.len(), 4 | 6) || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let part = |from: usize| digits.get(from..from + 2).and_then(|two| two.parse::<u8>().ok()).map_or(0, i64::from);
    let (hours, minutes) = (part(0), part(2));
    (hours < 24 && minutes < 60).then(|| sign * (hours * 3600 + minutes * 60 + part(4)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i64 = 3600;

    fn rule(text: &str) -> Vec<String> {
        vec![text.into()]
    }

    fn warsaw() -> Zone {
        let at = |month, day, hour| day_of(1970, month, day) * DAY + hour * HOUR;
        let shifts = vec![
            Shift { from: HOUR, to: 2 * HOUR, start: at(3, 29, 2), rules: rule("FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU"), extra: Vec::new() },
            Shift { from: 2 * HOUR, to: HOUR, start: at(10, 25, 3), rules: rule("FREQ=YEARLY;BYMONTH=10;BYDAY=-1SU"), extra: Vec::new() },
        ];
        Zone::new(shifts, &mut Effort::new(100_000)).unwrap()
    }

    #[test]
    fn warsaw_changes_its_clock_twice_a_year() {
        let zone = warsaw();
        let wall = |month, day, minutes: i64| day_of(2026, month, day) * DAY + minutes * 60;
        let offset = |wall| (wall - zone.to_utc(wall)) / 60;
        assert_eq!((offset(wall(1, 15, 720)), offset(wall(7, 15, 720)), offset(wall(12, 27, 720))), (60, 120, 60));
        // 29 marca o 2:00 robi się 3:00. O 2:30 zegar nigdy nie stoi, więc to 3:30 czasu letniego.
        assert_eq!((offset(wall(3, 29, 119)), offset(wall(3, 29, 150)), offset(wall(3, 29, 180))), (60, 60, 120));
        // 25 października o 3:00 robi się 2:00, więc 2:30 jest dwa razy.
        assert_eq!((offset(wall(10, 25, 150)), offset(wall(10, 25, 180))), (120, 60));
        for minutes in 0..=12 * 60 {
            let utc = wall(3, 29, 0) - HOUR + minutes * 60;
            assert_eq!(zone.to_utc(zone.to_wall(utc)), utc);
        }
        // Przed pierwszą zmianą i po ostatniej też coś wiadomo.
        assert_eq!((offset(day_of(1950, 7, 1) * DAY), offset(day_of(2300, 7, 1) * DAY)), (60, 60));
    }

    #[test]
    fn a_zone_that_never_changes_still_has_its_offset() {
        let zone = Zone::new(vec![Shift { from: 9 * HOUR, to: 9 * HOUR, ..Shift::default() }], &mut Effort::new(9)).unwrap();
        assert_eq!((zone.to_utc(0), zone.to_wall(day_of(2026, 7, 1) * DAY)), (-9 * HOUR, day_of(2026, 7, 1) * DAY + 9 * HOUR));
        assert!(Zone::new(Vec::new(), &mut Effort::new(9)).is_none());
    }

    #[test]
    fn a_rule_that_ended_does_not_shift_later_years() {
        let shifts = vec![
            Shift { from: 0, to: HOUR, start: day_of(1990, 4, 1) * DAY, rules: rule("FREQ=YEARLY;UNTIL=19950401T000000Z"), extra: Vec::new() },
            Shift { from: HOUR, to: 0, start: day_of(1990, 9, 1) * DAY, rules: rule("FREQ=YEARLY;COUNT=6"), extra: vec![day_of(2001, 1, 1) * DAY] },
        ];
        let zone = Zone::new(shifts, &mut Effort::new(100_000)).unwrap();
        let offset = |year, month| (zone.to_wall(day_of(year, month, 10) * DAY) - day_of(year, month, 10) * DAY) / HOUR;
        assert_eq!((offset(1995, 6), offset(1995, 10), offset(1996, 6), offset(2010, 6)), (1, 0, 0, 0));
    }

    #[test]
    fn offsets_are_read_with_their_sign() {
        assert_eq!((offset("+0100"), offset("-0330"), offset("+013015"), offset("0200")), (Some(3600), Some(-12_600), Some(5415), Some(7200)));
        for wrong in ["", "+", "+1", "+2500", "+0160", "ż100", "+01:00"] {
            assert_eq!(offset(wrong), None, "{wrong}");
        }
    }
}
