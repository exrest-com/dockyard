//! GitHub podaje czas jako `2026-12-25T07:06:00Z`. Taki tekst porównuje się wprost, a liczyć umiemy sami.

use std::time::{SystemTime, UNIX_EPOCH};

pub fn now() -> String {
    iso(SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs() as i64))
}

/// Chwila wcześniejsza o tyle sekund.
pub fn before(text: &str, back: i64) -> String {
    seconds(text).map_or_else(String::new, |at| iso(at - back))
}

fn iso(seconds: i64) -> String {
    let (days, rest) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    // Kalendarz liczony od 1 marca roku zerowego, więc dzień przestępny wypada na końcu roku.
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day = shifted.rem_euclid(146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let (day, month) = (day - (153 * month + 2) / 5 + 1, if month < 10 { month + 3 } else { month - 9 });
    let year = year + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", rest / 3600, rest / 60 % 60, rest % 60)
}

/// Sekundy od 1970 roku; `None` dla czegoś, co nie jest czasem z GitHuba.
pub fn seconds(text: &str) -> Option<i64> {
    let part = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
    let (year, month, day) = (part(0, 4)?, part(5, 7)?, part(8, 10)?);
    let year = year - i64::from(month <= 2);
    let days = 365 * year + year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400);
    let days = days + (153 * ((month + 9) % 12) + 2) / 5 + day - 1 - 719_468;
    Some(days * 86_400 + part(11, 13)? * 3600 + part(14, 16)? * 60 + part(17, 19)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_goes_both_ways() {
        for (text, value) in [
            ("1970-01-01T00:00:00Z", 0),
            ("2000-02-29T12:30:05Z", 951_827_405),
            ("2026-12-25T07:06:00Z", 1_798_182_360),
            ("2028-03-01T00:00:00Z", 1_835_481_600),
        ] {
            assert_eq!(seconds(text), Some(value), "{text}");
            assert_eq!(iso(value), text);
        }
        assert_eq!(seconds("wczoraj"), None);
        assert_eq!(before("2026-03-01T00:00:10Z", 60), "2026-02-28T23:59:10Z");
    }
}
