//! Kiedy przyszło powiadomienie, słowami.

use crate::time::Local;
use words::{pick, say};

/// „przed chwilą”, „12 min temu”, „14:05”, „wczoraj 18:20”, „pon. 09:10”, „3 gru”, „30 lis 2025”.
pub fn moment(when: Local, now: Local) -> String {
    let minutes = (now.unix - when.unix).div_euclid(60_000);
    match now.days() - when.days() {
        // Także z przyszłości, po cofnięciu zegara.
        _ if minutes < 1 => pick("przed chwilą", "just now").into(),
        _ if minutes < 60 => say!("{} min temu", "{} min ago", minutes),
        ..1 => when.clock(),
        1 => format!("{} {}", pick("wczoraj", "yesterday"), when.clock()),
        2..7 => format!("{} {}", when.day_name(), when.clock()),
        _ if when.year == now.year => when.brief(),
        _ => format!("{} {}", when.brief(), when.year),
    }
}

/// „środa, 23 grudnia 2026 18:30” albo „Wednesday, 23 December 2026 at 18:30”.
pub fn exact(when: Local) -> String {
    format!("{}{} {}", when.full(), pick("", " at"), when.clock())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time;

    #[test]
    fn a_moment_is_said_the_shorter_the_older() {
        let at = |text: &str| Local::new(time::read(text).unwrap(), 60);
        let now = at("2026-12-23T17:30:00Z");
        let say = |text| moment(at(text), now);
        assert_eq!(say("2026-12-23T17:31:00Z"), pick("przed chwilą", "just now"));
        assert_eq!(say("2026-12-23T17:18:00Z"), pick("12 min temu", "12 min ago"));
        assert_eq!(say("2026-12-23T15:55:00Z"), "16:55");
        assert_eq!(say("2026-12-22T17:20:00Z"), pick("wczoraj 18:20", "yesterday 18:20"));
        assert_eq!(say("2026-12-20T08:10:00Z"), pick("niedz. 09:10", "Sun 09:10"));
        assert_eq!(say("2026-12-03T07:00:00Z"), pick("3 gru", "3 Dec"));
        assert_eq!(say("2025-11-30T11:00:00Z"), pick("30 lis 2025", "30 Nov 2025"));
        assert_eq!(moment(at("2026-12-22T22:50:00Z"), at("2026-12-22T23:10:00Z")), pick("20 min temu", "20 min ago"), "północ po drodze niczego nie zmienia");
        assert_eq!(exact(now), pick("środa, 23 grudnia 2026 18:30", "Wednesday, 23 December 2026 at 18:30"));
    }
}
