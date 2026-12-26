//! Gry, przy których odłączamy się od sterownika PawnIO. Ich ochrona przed oszustami potrafi zamknąć grę, gdy
//! jakiś program z niego korzysta. Źródła są w `docs/fans.md`.

use std::time::{Duration, Instant};

/// Program, małymi literami, i nazwa dla człowieka.
const GAMES: [(&str, (&str, &str)); 5] = [
    ("bf6.exe", ("Battlefield 6", "Battlefield 6")),
    ("bf2042.exe", ("Battlefield 2042", "Battlefield 2042")),
    ("bfv.exe", ("Battlefield V", "Battlefield V")),
    // Rusza przed każdą grą z ochroną EA, więc zdążymy się odłączyć.
    ("eaanticheat.gameservicelauncher.exe", ("gra z ochroną EA", "a game with EA anti-cheat")), // klucz po polsku, bez tłumaczenia
    // Bez potwierdzonych kłopotów, na wszelki wypadek.
    ("valorant-win64-shipping.exe", ("Valorant", "Valorant")),
];
/// Między programem startowym a samą grą bywa przerwa, a po grze jej ochrona jeszcze chwilę działa.
const CALM: Duration = Duration::from_secs(20);

#[derive(Default)]
pub struct Truce {
    seen: Option<(&'static str, Instant)>,
}

impl Truce {
    /// Gra, na czas której mamy się nie odzywać.
    pub fn with(&mut self, running: &[String], now: Instant) -> Option<&'static str> {
        let found = GAMES.iter().find(|(file, _)| running.iter().any(|name| name.eq_ignore_ascii_case(file)));
        match found {
            Some((_, (polish, english))) => self.seen = Some((words::pick(*polish, *english), now)),
            None => self.seen = self.seen.filter(|(_, when)| now.duration_since(*when) < CALM),
        }
        self.seen.map(|(name, _)| name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_aside_for_the_game_and_a_while_after_it() {
        let names = |names: &[&str]| -> Vec<String> { names.iter().map(|name| name.to_string()).collect() };
        let (mut truce, start) = (Truce::default(), Instant::now());
        let after = |seconds| start + Duration::from_secs(seconds);
        assert_eq!(truce.with(&names(&["explorer.exe", "bf6.exe.txt", "steam.exe"]), start), None);
        assert_eq!(truce.with(&names(&["explorer.exe", "EAAntiCheat.GameServiceLauncher.exe"]), start), Some("gra z ochroną EA"));
        assert_eq!(truce.with(&names(&["explorer.exe"]), after(10)), Some("gra z ochroną EA"), "gra dopiero wstaje");
        assert_eq!(truce.with(&names(&["BF6.exe"]), after(15)), Some("Battlefield 6"));
        assert_eq!(truce.with(&names(&[]), after(34)), Some("Battlefield 6"));
        assert_eq!(truce.with(&names(&[]), after(35)), None);
        assert!(GAMES.iter().all(|(file, _)| *file == file.to_lowercase()));
    }
}
