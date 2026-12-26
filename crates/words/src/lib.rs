//! Język, w którym program mówi do człowieka. Oba zdania stoją obok siebie w miejscu, w którym się ich używa:
//! `say!("Zapisano {name}", "Saved {name}")`, a dla stałych napisów `pick("Zamknij", "Close")`. Na stronach robi to `t` z ui/words.js.
//!
//! Dopóki nikt nie wywoła [`set`], jest po polsku. Tak jest w testach i w rolach bez okien.

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows::Win32::Globalization::GetUserDefaultUILanguage;

/// Wybór człowieka.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    /// Taki jak w Windows: polski na polskim, a na każdym innym angielski.
    #[default]
    System,
    Pl,
    En,
}

static ENGLISH: AtomicBool = AtomicBool::new(false);

impl Language {
    pub fn is_english(self) -> bool {
        match self {
            Language::System => !is_polish(unsafe { GetUserDefaultUILanguage() }),
            Language::Pl => false,
            Language::En => true,
        }
    }
}

/// Język główny to dziesięć najniższych bitów, reszta to kraj.
fn is_polish(id: u16) -> bool {
    id & 0x3ff == 0x15
}

pub fn set(language: Language) {
    ENGLISH.store(language.is_english(), Relaxed);
}

pub fn english() -> bool {
    ENGLISH.load(Relaxed)
}

/// Skrót języka, taki jak w `lang` na stronach.
pub fn code() -> &'static str {
    pick("pl", "en")
}

pub fn pick<T>(polish: T, english: T) -> T {
    if self::english() { english } else { polish }
}

/// Zdanie z wartościami w środku, jak w `format!`.
#[macro_export]
macro_rules! say {
    ($polish:literal, $english:literal $(, $($value:tt)*)?) => {
        if $crate::english() { format!($english $(, $($value)*)?) } else { format!($polish $(, $($value)*)?) }
    };
}

/// Odmiana po liczbie: `plural(3, ["plik", "pliki", "plików"], ["file", "files"])`.
pub fn plural(count: u64, polish: [&'static str; 3], english: [&'static str; 2]) -> &'static str {
    let few = matches!(count % 10, 2..=4) && !matches!(count % 100, 12..=14);
    pick(if count == 1 { polish[0] } else if few { polish[1] } else { polish[2] }, english[usize::from(count != 1)])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Jeden test, bo język jest wspólny dla całego programu.
    #[test]
    fn both_languages() {
        let name = "a.txt";
        let words = |count| plural(count, ["plik", "pliki", "plików"], ["file", "files"]);
        assert_eq!((say!("Zapisano {name}", "Saved {name}"), code()), ("Zapisano a.txt".into(), "pl"));
        assert_eq!([1, 2, 5, 12, 22, 112].map(words), ["plik", "pliki", "plików", "plików", "pliki", "plików"]);
        set(Language::En);
        assert_eq!((say!("Zapisano {name}: {}", "Saved {name}: {}", 3), code()), ("Saved a.txt: 3".into(), "en"));
        assert_eq!([0, 1, 2].map(words), ["files", "file", "files"]);
        set(Language::Pl);
        assert!(!english());
    }

    #[test]
    fn only_polish_windows_speaks_polish() {
        assert!(is_polish(0x0415));
        assert!(![0x0409, 0x0809, 0x0407, 0x0405].into_iter().any(is_polish));
    }
}
