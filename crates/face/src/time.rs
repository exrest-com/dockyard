//! Data i godzina słowami, tak jak pisały je strony (`Intl` dla pl-PL i en-GB). Chwilę podaje program, więc próby mają własną.

const MINUTE: i64 = 60;
pub const DAY: i64 = 86_400;

/// Chwila na zegarze człowieka.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Local {
    /// Milisekundy od 1970 roku.
    pub unix: i64,
    pub year: i64,
    pub month: usize,
    pub day: i64,
    /// Od niedzieli.
    pub weekday: usize,
    pub hour: i64,
    pub minute: i64,
    pub second: i64,
}

impl Local {
    /// `offset` to minuty względem czasu uniwersalnego.
    pub fn new(unix: i64, offset: i64) -> Self {
        let seconds = unix.div_euclid(1000) + offset * MINUTE;
        let (days, rest) = (seconds.div_euclid(DAY), seconds.rem_euclid(DAY));
        let (year, month, day) = civil(days);
        Local { unix, year, month, day, weekday: (days + 4).rem_euclid(7) as usize, hour: rest / 3600, minute: rest / 60 % 60, second: rest % 60 }
    }
    /// Początek dnia o takim numerze (`days`).
    pub fn midnight(day: i64) -> Self {
        Local::new(day * DAY * 1000, 0)
    }
    /// Ile dni minęło od 1970 roku; różnica takich liczb to liczba północy.
    pub fn days(&self) -> i64 {
        days(self.year, self.month as i64, self.day)
    }
    /// Milisekundy do następnej minuty.
    pub fn to_minute(&self) -> f64 {
        (60_000 - self.second * 1000 - self.unix.rem_euclid(1000)) as f64
    }
    /// „09:05”.
    pub fn clock(&self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }
    /// „pt., 25 gru” albo „Fri 25 Dec”.
    pub fn short(&self) -> String {
        let (day, month) = (self.day_name(), words::pick(MONTHS[self.month - 1].0, MONTHS[self.month - 1].1));
        words::pick(format!("{day}, {} {month}", self.day), format!("{day} {} {month}", self.day))
    }
    /// „piątek” albo „Friday”.
    pub fn weekday(&self) -> &'static str {
        words::pick(DAYS[self.weekday].2, DAYS[self.weekday].3)
    }
    /// „pt.” albo „Fri”.
    pub fn day_name(&self) -> &'static str {
        words::pick(DAYS[self.weekday].0, DAYS[self.weekday].1)
    }
    /// „pt” albo „Fri”, do nagłówków kolumn.
    pub fn letters(&self) -> &'static str {
        self.day_name().trim_end_matches('.')
    }
    /// „grudzień 2026” albo „December 2026”.
    pub fn heading(&self) -> String {
        format!("{} {}", words::pick(NAMES[self.month - 1], MONTHS[self.month - 1].3), self.year)
    }
    /// „piątek, 25 grudnia” albo „Friday 25 December”.
    pub fn long(&self) -> String {
        format!("{}{} {}", self.weekday(), words::pick(",", ""), self.date())
    }
    /// „25 grudnia” albo „25 December”.
    pub fn date(&self) -> String {
        format!("{} {}", self.day, words::pick(MONTHS[self.month - 1].2, MONTHS[self.month - 1].3))
    }
    /// „25 gru” albo „25 Dec”.
    pub fn brief(&self) -> String {
        format!("{} {}", self.day, words::pick(MONTHS[self.month - 1].0, MONTHS[self.month - 1].1))
    }
    /// „piątek, 25 grudnia 2026” albo „Friday, 25 December 2026”.
    pub fn full(&self) -> String {
        format!("{}, {} {} {}", words::pick(DAYS[self.weekday].2, DAYS[self.weekday].3), self.day, words::pick(MONTHS[self.month - 1].2, MONTHS[self.month - 1].3), self.year)
    }
}

/// Skrót i pełna nazwa, każda w obu językach.
// Oba języki obok siebie: bez tłumaczenia od tego miejsca
const DAYS: [(&str, &str, &str, &str); 7] = [
    ("niedz.", "Sun", "niedziela", "Sunday"),
    ("pon.", "Mon", "poniedziałek", "Monday"),
    ("wt.", "Tue", "wtorek", "Tuesday"),
    ("śr.", "Wed", "środa", "Wednesday"),
    ("czw.", "Thu", "czwartek", "Thursday"),
    ("pt.", "Fri", "piątek", "Friday"),
    ("sob.", "Sat", "sobota", "Saturday"),
];
// bez tłumaczenia do tego miejsca
const MONTHS: [(&str, &str, &str, &str); 12] = [
    ("sty", "Jan", "stycznia", "January"),
    ("lut", "Feb", "lutego", "February"),
    ("mar", "Mar", "marca", "March"),
    ("kwi", "Apr", "kwietnia", "April"),
    ("maj", "May", "maja", "May"),
    ("cze", "Jun", "czerwca", "June"),
    ("lip", "Jul", "lipca", "July"),
    ("sie", "Aug", "sierpnia", "August"),
    ("wrz", "Sept", "września", "September"),
    ("paź", "Oct", "października", "October"),
    ("lis", "Nov", "listopada", "November"),
    ("gru", "Dec", "grudnia", "December"),
];
/// Sama nazwa miesiąca, bez dnia, jest po polsku w mianowniku.
const NAMES: [&str; 12] = ["styczeń", "luty", "marzec", "kwiecień", "maj", "czerwiec", "lipiec", "sierpień", "wrzesień", "październik", "listopad", "grudzień"]; // angielskie są te same co w dacie, więc bez tłumaczenia

/// Ile dni minęło od 1970 roku do tego.
pub fn days(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

fn civil(days: i64) -> (i64, usize, i64) {
    let from = days + 719_468;
    let (era, of_era) = (from.div_euclid(146_097), from.rem_euclid(146_097));
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let shifted = (5 * of_year + 2) / 153;
    let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };
    (year + era * 400 + i64::from(month <= 2), month as usize, of_year - (153 * shifted + 2) / 5 + 1)
}

/// Milisekundy od 1970 roku z zapisu „2026-12-25T10:00:00Z” albo „…+01:00”.
pub fn read(text: &str) -> Option<i64> {
    let number = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
    let date = days(number(0, 4)?, number(5, 7)?, number(8, 10)?);
    let time = number(11, 13)? * 3600 + number(14, 16)? * 60 + number(17, 19)?;
    let zone = text.get(19..)?.trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let offset = match zone.get(..1) {
        Some(sign @ ("+" | "-")) => (zone.get(1..3)?.parse::<i64>().ok()? * 60 + zone.get(4..6)?.parse::<i64>().ok()?) * if sign == "+" { 1 } else { -1 },
        _ => 0,
    };
    Some((date * DAY + time - offset * MINUTE) * 1000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moment_is_read_and_said() {
        let at = read("2026-12-25T08:05:07Z").unwrap();
        let here = Local::new(at, 60);
        assert_eq!((here.year, here.month, here.day, here.weekday, here.hour, here.minute, here.second), (2026, 12, 25, 5, 9, 5, 7));
        assert_eq!(here.clock(), "09:05");
        assert_eq!(here.short(), words::pick("pt., 25 gru", "Fri 25 Dec"));
        assert_eq!(here.full(), words::pick("piątek, 25 grudnia 2026", "Friday, 25 December 2026"));
        assert_eq!((here.heading(), here.long(), here.letters()), words::pick(("grudzień 2026".into(), "piątek, 25 grudnia".into(), "pt"), ("December 2026".into(), "Friday 25 December".into(), "Fri")));
        assert_eq!(Local::midnight(here.days()).day, 25);
        assert_eq!(here.to_minute(), 53_000.0);
        assert_eq!(read("2026-12-25T10:05:07+02:00"), Some(at));
        assert_eq!(read("2026-12-25T08:05:07.123Z"), Some(at));
        assert_eq!(read("wczoraj"), None);
    }

    #[test]
    fn every_day_comes_back_the_same() {
        for day in (-800_000..800_000).step_by(37) {
            let (y, m, d) = civil(day);
            assert_eq!(days(y, m as i64, d), day);
        }
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(days(2028, 2, 29)), (2028, 2, 29));
    }
}
