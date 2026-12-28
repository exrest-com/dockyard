//! Powtórzenia (RRULE): które dni wypadają z reguły. Godziny nie są tu potrzebne, bo powtórzenie ma zawsze godzinę pierwszego razu.
//!
//! Czego nie rozumiemy (tygodnie i dni roku, powtórzenia częstsze niż raz dziennie), tego nie zgadujemy:
//! zamiast reguły jest `None`, a z wydarzenia zostaje pierwszy raz.

use crate::date::{date_of, day_of, month_length, read_day, read_time, weekday, DAY, LAST_YEAR};

/// Dłuższych list w regule nie ma po co pisać: dni miesiąca i ich numerów od końca jest razem 62.
const LONGEST: usize = 100;

/// Ile dni wolno jeszcze sprawdzić. Plik jest od obcych, więc nie może kazać liczyć bez końca.
pub struct Effort(u32);

impl Effort {
    pub fn new(days: u32) -> Self {
        Self(days)
    }

    fn spend(&mut self, days: u32) -> bool {
        let enough = self.0 >= days;
        self.0 = self.0.saturating_sub(days);
        enough
    }

    fn is_over(&self) -> bool {
        self.0 == 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Every {
    Day,
    Week,
    Month,
    Year,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Until {
    Utc(i64),
    Wall(i64),
}

#[derive(Debug, PartialEq)]
pub struct Rule {
    every: Every,
    interval: i64,
    count: Option<u32>,
    until: Option<Until>,
    months: Vec<i64>,
    /// Ujemne liczą się od końca miesiąca.
    month_days: Vec<i64>,
    /// Który z kolei (0: każdy, ujemny: od końca) i dzień tygodnia.
    days: Vec<(i64, i64)>,
    /// Które z dni jednego okresu zostają.
    places: Vec<i64>,
    /// Od którego dnia zaczyna się tydzień.
    week: i64,
}

fn list<T: Ord>(value: &str, read: impl Fn(&str) -> Option<T>) -> Option<Vec<T>> {
    let mut all = value.split(',').map(|one| read(one.trim())).collect::<Option<Vec<_>>>()?;
    all.sort_unstable();
    all.dedup();
    (all.len() <= LONGEST).then_some(all)
}

fn number(text: &str, most: i64) -> Option<i64> {
    let number = i64::from(text.parse::<i16>().ok()?);
    (number != 0 && number.abs() <= most).then_some(number)
}

fn day_name(text: &str) -> Option<i64> {
    ["MO", "TU", "WE", "TH", "FR", "SA", "SU"].iter().position(|name| name.eq_ignore_ascii_case(text)).map(|day| day as i64)
}

/// `-1SU` albo `MO`
fn numbered_day(text: &str) -> Option<(i64, i64)> {
    let (order, name) = text.split_at_checked(text.len().checked_sub(2)?)?;
    Some((if order.is_empty() { 0 } else { number(order, 53)? }, day_name(name)?))
}

fn until(text: &str) -> Option<Until> {
    let Some((day, time)) = text.split_once('T') else {
        return Some(Until::Wall(read_day(text)? * DAY + DAY - 1)); // cały ten dzień jeszcze się liczy
    };
    let at = |time| Some(read_day(day)? * DAY + read_time(time)?);
    match time.strip_suffix('Z') {
        Some(time) => at(time).map(Until::Utc),
        None => at(time).map(Until::Wall),
    }
}

impl Rule {
    /// `time` to godzina pierwszego razu w sekundach od północy.
    pub fn read(text: &str, time: i64) -> Option<Self> {
        let mut every = None;
        let mut rule = Self { every: Every::Day, interval: 1, count: None, until: None, months: Vec::new(), month_days: Vec::new(), days: Vec::new(), places: Vec::new(), week: 0 };
        for part in text.split(';').map(str::trim).filter(|part| !part.is_empty()) {
            let (name, value) = part.split_once('=')?;
            let value = value.trim();
            match name.trim().to_ascii_uppercase().as_str() {
                "FREQ" => {
                    every = Some(match value.to_ascii_uppercase().as_str() {
                        "DAILY" => Every::Day,
                        "WEEKLY" => Every::Week,
                        "MONTHLY" => Every::Month,
                        "YEARLY" => Every::Year,
                        _ => return None,
                    });
                }
                "INTERVAL" => rule.interval = value.parse::<u32>().ok().filter(|every| *every > 0)?.into(),
                "COUNT" => rule.count = Some(value.parse().ok()?),
                "UNTIL" => rule.until = Some(until(value)?),
                "BYMONTH" => rule.months = list(value, |one| number(one, 12).filter(|month| *month > 0))?,
                "BYMONTHDAY" => rule.month_days = list(value, |one| number(one, 31))?,
                "BYDAY" => rule.days = list(value, numbered_day)?,
                "BYSETPOS" => rule.places = list(value, |one| number(one, 366))?,
                "WKST" => rule.week = day_name(value)?,
                // Godzina ta sama co w pierwszym razie niczego nie zmienia.
                "BYHOUR" if value.parse() == Ok(time / 3600) => {}
                "BYMINUTE" if value.parse() == Ok(time / 60 % 60) => {}
                "BYSECOND" if value.parse() == Ok(time % 60) => {}
                "RSCALE" if value.eq_ignore_ascii_case("GREGORIAN") => {}
                "BYHOUR" | "BYMINUTE" | "BYSECOND" | "BYWEEKNO" | "BYYEARDAY" | "RSCALE" => return None,
                _ => {}
            }
        }
        rule.every = every?;
        Some(rule)
    }

    /// Do kiedy reguła działa, według zegara wydarzenia. Pierwszy raz liczy się do COUNT, także gdy sam do reguły nie pasuje.
    pub fn last(&self, start: i64, to_wall: impl Fn(i64) -> i64, effort: &mut Effort) -> i64 {
        let until = match self.until {
            Some(Until::Utc(utc)) => to_wall(utc),
            Some(Until::Wall(wall)) => wall,
            None => i64::MAX,
        };
        let Some(count) = self.count else { return until };
        let (day, time) = (start.div_euclid(DAY), start.rem_euclid(DAY));
        let (mut left, mut last) = (count.saturating_sub(1), day);
        if left > 0 {
            self.walk(day, day, until.div_euclid(DAY), effort, |next| {
                if next > day {
                    (left, last) = (left - 1, next);
                }
                left > 0
            });
        }
        until.min(last * DAY + time)
    }

    /// Kolejne dni reguły zaczętej w dniu `start`, rosnąco: od okresu, w którym leży `from`, do `to`. `visit` kończy, zwracając `false`.
    pub fn walk(&self, start: i64, from: i64, to: i64, effort: &mut Effort, mut visit: impl FnMut(i64) -> bool) {
        let (mut turn, mut days) = (self.turn_with(start, from), Vec::new());
        while !effort.is_over() {
            let Some(begin) = self.fill(start, turn, &mut days) else { return };
            let cost = match self.every {
                Every::Day => 1,
                Every::Week => 7,
                Every::Month => 31,
                Every::Year if self.months.is_empty() => 366,
                Every::Year => 31 * self.months.len() as u32,
            };
            if begin > to || !effort.spend(cost) {
                return;
            }
            if !self.places.is_empty() {
                let place = |place: &i64| usize::try_from(if *place > 0 { place - 1 } else { days.len() as i64 + place }).ok().and_then(|at| days.get(at)).copied();
                let mut kept: Vec<_> = self.places.iter().filter_map(place).collect();
                kept.sort_unstable();
                kept.dedup();
                days = kept;
            }
            for day in days.iter().filter(|day| **day >= start) {
                if *day > to || !visit(*day) {
                    return;
                }
            }
            turn += 1;
        }
    }

    /// Numer okresu, w którym leży `day`, albo ostatniego przed nim. Dzięki temu nie liczymy od początku przy każdym pytaniu.
    fn turn_with(&self, start: i64, day: i64) -> i64 {
        let ((year, month, _), (at_year, at_month, _)) = (date_of(start), date_of(day));
        let passed = match self.every {
            Every::Day => day - start,
            Every::Week => (day - self.week_of(start)).div_euclid(7),
            Every::Month => (at_year - year) * 12 + at_month - month,
            Every::Year => at_year - year,
        };
        passed.div_euclid(self.interval).max(0)
    }

    fn week_of(&self, day: i64) -> i64 {
        day - (weekday(day) - self.week).rem_euclid(7)
    }

    /// Wpisuje dni okresu numer `turn` i podaje jego pierwszy dzień. `None`: dalej kalendarz nie sięga.
    fn fill(&self, start: i64, turn: i64, days: &mut Vec<i64>) -> Option<i64> {
        days.clear();
        let step = turn.checked_mul(self.interval)?;
        let (year, month, _) = date_of(start);
        let end = day_of(LAST_YEAR, 12, 31);
        match self.every {
            Every::Day => {
                let day = start.checked_add(step).filter(|day| *day <= end)?;
                let (year, month, date) = date_of(day);
                let fits = self.month_days.is_empty() || self.month_days.contains(&date) || self.month_days.contains(&(date - month_length(year, month) - 1));
                if fits && self.has_month(month) && (self.days.is_empty() || self.has_weekday(day)) {
                    days.push(day);
                }
                Some(day)
            }
            Every::Week => {
                let begin = step.checked_mul(7).and_then(|days| days.checked_add(self.week_of(start))).filter(|day| *day <= end)?;
                let fits = |day: &i64| self.has_month(date_of(*day).1) && if self.days.is_empty() { weekday(*day) == weekday(start) } else { self.has_weekday(*day) };
                days.extend((begin..begin + 7).filter(fits));
                Some(begin)
            }
            Every::Month => {
                let months = (year * 12 + month - 1).checked_add(step)?;
                let (year, month) = (months.div_euclid(12), months.rem_euclid(12) + 1);
                if year > LAST_YEAR {
                    return None;
                }
                if self.has_month(month) {
                    self.month(start, year, month, days);
                }
                Some(day_of(year, month, 1))
            }
            Every::Year => {
                let year = year.checked_add(step).filter(|year| *year <= LAST_YEAR)?;
                // Bez żadnych dni w regule to rocznica: ten sam miesiąc i dzień.
                let anniversary = self.months.is_empty() && self.month_days.is_empty() && self.days.is_empty();
                for one in (1..=12).filter(|one| if anniversary { *one == month } else { self.has_month(*one) }) {
                    self.month(start, year, one, days);
                }
                Some(day_of(year, 1, 1))
            }
        }
    }

    fn has_month(&self, month: i64) -> bool {
        self.months.is_empty() || self.months.contains(&month)
    }

    fn has_weekday(&self, day: i64) -> bool {
        self.days.iter().any(|(_, name)| *name == weekday(day))
    }

    fn month(&self, start: i64, year: i64, month: i64, days: &mut Vec<i64>) {
        let (first, length) = (day_of(year, month, 1), month_length(year, month));
        // „Drugi piątek” liczy się w miesiącu, a w regule rocznej bez miesięcy: w całym roku.
        let (from, to) = if self.every == Every::Year && self.months.is_empty() { (day_of(year, 1, 1), day_of(year, 12, 31)) } else { (first, first + length - 1) };
        for date in 1..=length {
            let day = first + date - 1;
            let fits = match (self.month_days.is_empty(), self.days.is_empty()) {
                (true, true) => date == date_of(start).2,
                (true, false) => true,
                (false, _) => self.month_days.contains(&date) || self.month_days.contains(&(date - length - 1)),
            };
            let (order, back) = ((day - from) / 7 + 1, -((to - day) / 7 + 1));
            let named = |(which, name): &(i64, i64)| *name == weekday(day) && (*which == 0 || *which == order || *which == back);
            if fits && (self.days.is_empty() || self.days.iter().any(named)) {
                days.push(day);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NINE: i64 = 9 * 3600;

    /// Dni reguły zaczętej `start` o 9:00, najwyżej `most`, tak jak w przykładach z RFC 5545.
    fn days(start: &str, rule: &str, most: usize) -> Vec<String> {
        days_from(start, rule, start, most)
    }

    fn days_from(start: &str, rule: &str, from: &str, most: usize) -> Vec<String> {
        let (rule, start, mut effort) = (Rule::read(rule, NINE).unwrap(), read_day(start).unwrap(), Effort::new(3_000_000));
        let last = rule.last(start * DAY + NINE, |utc| utc - 4 * 3600, &mut effort);
        let (from, mut found) = (read_day(from).unwrap(), Vec::new());
        rule.walk(start, from, last.div_euclid(DAY), &mut effort, |day| {
            if day * DAY + NINE <= last && day >= from {
                let (year, month, date) = date_of(day);
                found.push(format!("{year}{month:02}{date:02}"));
            }
            found.len() < most
        });
        found
    }

    #[test]
    fn every_day_and_every_few() {
        assert_eq!(days("19970902", "FREQ=DAILY;COUNT=10", 99).last().unwrap(), "19970911");
        assert_eq!(days("19970902", "FREQ=DAILY;UNTIL=19971224T000000Z", 999).len(), 113);
        assert_eq!(days("19970902", "FREQ=DAILY;INTERVAL=10;COUNT=5", 99), ["19970902", "19970912", "19970922", "19971002", "19971012"]);
        assert_eq!(days("19980101", "FREQ=DAILY;UNTIL=20000131T140000Z;BYMONTH=1", 999).len(), 93);
        assert_eq!(days("20260105", "FREQ=DAILY;BYDAY=MO,TU,WE,TH,FR", 7), ["20260105", "20260106", "20260107", "20260108", "20260109", "20260112", "20260113"]);
        assert_eq!(days("20260131", "FREQ=DAILY;BYMONTHDAY=-1", 3), ["20260131", "20260228", "20260331"]);
    }

    #[test]
    fn weeks_start_where_the_rule_says() {
        assert_eq!(days("19970902", "FREQ=WEEKLY;COUNT=10", 99).last().unwrap(), "19971104");
        assert_eq!(days("19970902", "FREQ=WEEKLY;INTERVAL=2;WKST=SU", 4), ["19970902", "19970916", "19970930", "19971014"]);
        assert_eq!(days("19970902", "FREQ=WEEKLY;UNTIL=19971007T000000Z;WKST=SU;BYDAY=TU,TH", 99).len(), 10);
        assert_eq!(days("19970901", "FREQ=WEEKLY;INTERVAL=2;UNTIL=19971224T000000Z;WKST=SU;BYDAY=MO,WE,FR", 99).len(), 25);
        assert_eq!(days("19970805", "FREQ=WEEKLY;INTERVAL=2;COUNT=4;BYDAY=TU,SU;WKST=MO", 99), ["19970805", "19970810", "19970819", "19970824"]);
        assert_eq!(days("19970805", "FREQ=WEEKLY;INTERVAL=2;COUNT=4;BYDAY=TU,SU;WKST=SU", 99), ["19970805", "19970817", "19970819", "19970831"]);
    }

    #[test]
    fn months_count_their_days_from_both_ends() {
        assert_eq!(days("19970905", "FREQ=MONTHLY;COUNT=4;BYDAY=1FR", 99), ["19970905", "19971003", "19971107", "19971205"]);
        assert_eq!(days("19970907", "FREQ=MONTHLY;INTERVAL=2;COUNT=6;BYDAY=1SU,-1SU", 99), ["19970907", "19970928", "19971102", "19971130", "19980104", "19980125"]);
        assert_eq!(days("19970922", "FREQ=MONTHLY;COUNT=3;BYDAY=-2MO", 99), ["19970922", "19971020", "19971117"]);
        assert_eq!(days("19970928", "FREQ=MONTHLY;BYMONTHDAY=-3", 4), ["19970928", "19971029", "19971128", "19971229"]);
        assert_eq!(days("19970930", "FREQ=MONTHLY;COUNT=5;BYMONTHDAY=1,-1", 99), ["19970930", "19971001", "19971031", "19971101", "19971130"]);
        // Trzydziestego pierwszego nie ma w każdym miesiącu i nie przechodzi na następny.
        assert_eq!(days("20260131", "FREQ=MONTHLY", 4), ["20260131", "20260331", "20260531", "20260731"]);
        // Piątek trzynastego.
        assert_eq!(days("19980213", "FREQ=MONTHLY;BYDAY=FR;BYMONTHDAY=13", 5), ["19980213", "19980313", "19981113", "19990813", "20001013"]);
    }

    #[test]
    fn years_know_leap_days_and_numbered_weekdays() {
        assert_eq!(days("19970610", "FREQ=YEARLY;COUNT=4;BYMONTH=6,7", 99), ["19970610", "19970710", "19980610", "19980710"]);
        assert_eq!(days("19970519", "FREQ=YEARLY;BYDAY=20MO", 3), ["19970519", "19980518", "19990517"]);
        assert_eq!(days("19970313", "FREQ=YEARLY;BYMONTH=3;BYDAY=TH", 4), ["19970313", "19970320", "19970327", "19980305"]);
        assert_eq!(days("19961105", "FREQ=YEARLY;INTERVAL=4;BYMONTH=11;BYDAY=TU;BYMONTHDAY=2,3,4,5,6,7,8", 3), ["19961105", "20001107", "20041102"]);
        assert_eq!(days("20240229", "FREQ=YEARLY", 3), ["20240229", "20280229", "20320229"]);
        assert_eq!(days("20260101", "FREQ=YEARLY;BYMONTHDAY=1", 3), ["20260101", "20260201", "20260301"]);
        assert_eq!(days("20261231", "FREQ=YEARLY;BYDAY=-1TH", 2), ["20261231", "20271230"]);
    }

    #[test]
    fn places_choose_from_one_period() {
        assert_eq!(days("19970904", "FREQ=MONTHLY;COUNT=3;BYDAY=TU,WE,TH;BYSETPOS=3", 99), ["19970904", "19971007", "19971106"]);
        assert_eq!(days("19970929", "FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-2", 4), ["19970929", "19971030", "19971127", "19971230"]);
        assert_eq!(days("20260105", "FREQ=WEEKLY;BYDAY=MO,WE,FR;BYSETPOS=1,-1,9", 4), ["20260105", "20260109", "20260112", "20260116"]);
    }

    #[test]
    fn the_first_time_counts_even_outside_the_rule() {
        // Zaczyna się w środę, a reguła mówi o poniedziałkach: środa, a po niej dwa poniedziałki.
        let rule = Rule::read("FREQ=WEEKLY;BYDAY=MO;COUNT=3", NINE).unwrap();
        let start = read_day("20260107").unwrap() * DAY + NINE;
        assert_eq!(rule.last(start, |utc| utc, &mut Effort::new(1000)), read_day("20260119").unwrap() * DAY + NINE);
        assert_eq!(Rule::read("FREQ=DAILY;COUNT=0", NINE).unwrap().last(start, |utc| utc, &mut Effort::new(1000)), start);
    }

    #[test]
    fn asking_about_later_days_gives_the_same_ones() {
        for rule in ["FREQ=DAILY;INTERVAL=3", "FREQ=WEEKLY;INTERVAL=3;BYDAY=MO,SU;WKST=SU", "FREQ=MONTHLY;INTERVAL=5;BYDAY=-1FR", "FREQ=YEARLY;INTERVAL=3;BYMONTH=2,11"] {
            let all = days("20200110", rule, 2000);
            for from in ["20200101", "20200110", "20230614", "20241231", "20250101"] {
                let later: Vec<_> = all.iter().filter(|day| day.as_str() >= from).take(5).cloned().collect();
                assert_eq!(days_from("20200110", rule, from, 5), later, "{rule} {from}");
            }
        }
    }

    #[test]
    fn what_we_do_not_know_is_not_guessed() {
        let wrong = [
            "", "FREQ=HOURLY", "FREQ=SECONDLY;COUNT=9", "COUNT=3", "FREQ=DAILY;INTERVAL=0", "FREQ=DAILY;INTERVAL=-1", "FREQ=DAILY;COUNT=x", "FREQ=DAILY;UNTIL=nigdy", "FREQ=YEARLY;BYWEEKNO=20",
            "FREQ=YEARLY;BYYEARDAY=100", "FREQ=DAILY;BYHOUR=9,15", "FREQ=DAILY;BYHOUR=10", "FREQ=MONTHLY;BYMONTHDAY=32", "FREQ=MONTHLY;BYMONTHDAY=0", "FREQ=YEARLY;BYMONTH=-1", "FREQ=WEEKLY;BYDAY=XX",
            "FREQ=WEEKLY;BYDAY=ż", "FREQ=WEEKLY;BYDAY=", "FREQ=WEEKLY;WKST=1", "FREQ", "FREQ=YEARLY;RSCALE=HEBREW", "FREQ=MONTHLY;BYDAY=99MO",
        ];
        for rule in wrong {
            assert_eq!(Rule::read(rule, NINE), None, "{rule}");
        }
        assert!(Rule::read("freq=daily;byhour=9;byminute=0;bysecond=0;rscale=gregorian;x-moje=1;", NINE).is_some());
        let long = |list: Vec<String>| Rule::read(&format!("FREQ=YEARLY;BYDAY={}", list.join(",")), NINE).map(|rule| rule.days.len());
        assert_eq!((long(vec!["1MO".into(); 5000]), long((1..=50).flat_map(|week| [format!("{week}MO"), format!("-{week}SU"), format!("{week}FR")]).collect())), (Some(1), None));
    }

    #[test]
    fn a_rule_that_never_comes_true_ends() {
        let start = read_day("20260101").unwrap();
        for (rule, cost) in [("FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=30;COUNT=2", 300_000), ("FREQ=DAILY;BYMONTHDAY=31;BYMONTH=2", 3_000_000), ("FREQ=DAILY;COUNT=4000000000", 1000)] {
            let (rule, mut effort, mut seen) = (Rule::read(rule, 0).unwrap(), Effort::new(cost), 0);
            let last = rule.last(start * DAY, |utc| utc, &mut effort);
            rule.walk(start, start, last.div_euclid(DAY), &mut effort, |_| {
                seen += 1;
                true
            });
            assert!(seen <= 1000);
        }
        // Ogromny odstęp nie przepełnia liczb.
        assert_eq!(days("20260101", "FREQ=YEARLY;INTERVAL=4294967295", 9), ["20260101"]);
        assert_eq!(days("20260101", "FREQ=WEEKLY;INTERVAL=4294967295;COUNT=4294967295", 9), ["20260101"]);
    }
}
