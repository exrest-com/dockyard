//! Daty bez stref: dzień to numer liczony od 1 stycznia 1970, a czas z zegara na ścianie to sekundy od tej samej północy.

use windows::Win32::{
    Foundation::{FILETIME, SYSTEMTIME},
    System::Time::{FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTimeEx},
};

pub const DAY: i64 = 86_400;
/// Dalej kalendarz nie sięga. Rok ma w pliku cztery cyfry.
pub const LAST_YEAR: i64 = 9999;

/// Numer dnia. Miesiąc liczony od 1.
pub fn day_of(year: i64, month: i64, day: i64) -> i64 {
    // Rok zaczyna się w marcu, więc dzień przestępny jest na jego końcu i niczego nie przesuwa.
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

/// Rok, miesiąc i dzień o tym numerze.
pub fn date_of(day: i64) -> (i64, i64, i64) {
    let day = day + 719_468;
    let era = day.div_euclid(146_097);
    let of_era = day.rem_euclid(146_097);
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let date = of_year - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    (year + era * 400 + i64::from(month <= 2), month, date)
}

/// Ta sama chwila na zegarze tego komputera, z czasem letnim z tamtego dnia. Gdy Windows jej nie zna, zostaje jak była.
pub fn here(utc: i64) -> i64 {
    /// Od 1601 roku, od którego liczy Windows, do 1970.
    const EARLIER: i64 = 11_644_473_600;
    let read = || {
        let ticks = utc.checked_add(EARLIER)?.checked_mul(10_000_000).filter(|ticks| *ticks >= 0)?;
        let (mut moment, mut local, mut file) = (SYSTEMTIME::default(), SYSTEMTIME::default(), FILETIME::default());
        unsafe {
            FileTimeToSystemTime(&FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 }, &mut moment).ok()?;
            SystemTimeToTzSpecificLocalTimeEx(None, &moment, &mut local).ok()?;
            SystemTimeToFileTime(&local, &mut file).ok()?;
        }
        Some(((i64::from(file.dwHighDateTime) << 32) | i64::from(file.dwLowDateTime)) / 10_000_000 - EARLIER)
    };
    read().unwrap_or(utc)
}

/// Dzień tygodnia: 0 to poniedziałek.
pub fn weekday(day: i64) -> i64 {
    (day + 3).rem_euclid(7)
}

pub fn month_length(year: i64, month: i64) -> i64 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// `20261227` jako numer dnia.
pub fn read_day(text: &str) -> Option<i64> {
    let number = |from: usize, to: usize| text.get(from..to)?.parse::<u16>().ok().map(i64::from);
    if text.len() != 8 || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let (year, month, day) = (number(0, 4)?, number(4, 6)?, number(6, 8)?);
    (year >= 1 && (1..=12).contains(&month) && (1..=month_length(year, month)).contains(&day)).then(|| day_of(year, month, day))
}

/// `091500` jako sekundy od północy. Sekunda przestępna to ta przed nią.
pub fn read_time(text: &str) -> Option<i64> {
    if text.len() != 6 || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let number = |from: usize| text.get(from..from + 2)?.parse::<u8>().ok().map(i64::from);
    let (hour, minute, second) = (number(0)?, number(2)?, number(4)?);
    (hour < 24 && minute < 60 && second <= 60).then(|| hour * 3600 + minute * 60 + second.min(59))
}

/// `2026-12-27T09:15:00`. Tak zapisany czas strony czytają tym samym `new Date`, z literą Z na końcu albo bez niej.
pub fn write(wall: i64) -> String {
    let (year, month, day) = date_of(wall.div_euclid(DAY));
    let second = wall.rem_euclid(DAY);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}", second / 3600, second / 60 % 60, second % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_go_both_ways() {
        assert_eq!((day_of(1970, 1, 1), day_of(2000, 3, 1), day_of(1969, 12, 31)), (0, 11_017, -1));
        let mut next = day_of(1, 1, 1);
        for year in 1..=2400 {
            for month in 1..=12 {
                assert_eq!((day_of(year, month, 1), date_of(next)), (next, (year, month, 1)));
                next += month_length(year, month);
                assert_eq!(date_of(next - 1), (year, month, month_length(year, month)));
            }
        }
        assert_eq!((weekday(day_of(2026, 12, 27)), weekday(day_of(2026, 12, 28)), weekday(day_of(1900, 1, 1))), (6, 0, 0));
    }

    #[test]
    fn only_real_dates_are_read() {
        assert_eq!(read_day("20240229"), Some(day_of(2024, 2, 29)));
        for wrong in ["", "20230229", "20261301", "20260100", "00000101", "2026122", "202612277", "2026-1-1", "+2026122", "２０２６", "żółw"] {
            assert_eq!(read_day(wrong), None, "{wrong}");
        }
        assert_eq!((read_time("091501"), read_time("235960"), read_time("000000")), (Some(33_301), Some(86_399), Some(0)));
        for wrong in ["", "0915", "240000", "096000", "+91500", "09:15:"] {
            assert_eq!(read_time(wrong), None, "{wrong}");
        }
        assert_eq!(write(day_of(2026, 3, 9) * DAY + 33_301), "2026-03-09T09:15:01");
    }
}
