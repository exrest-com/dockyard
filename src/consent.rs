//! Wspólna część narzędzi asystenta, które zmieniają komputer (`computer.rs` i `file_orders.rs`): kiedy pytają człowieka
//! i co mówią, gdy skończą.

use agent_api::Host;
use serde_json::{json, Value};

pub const STOPPED: &str = "Stopped by the user.";

/// Jak poważna jest zmiana.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Weight {
    /// Niczego nie zmienia.
    Reads,
    /// Robimy od ręki.
    Ordinary,
    /// Też łatwa do cofnięcia, ale człowiek może chcieć o niej wiedzieć wcześniej, np. usunięcie do Kosza.
    Undoable,
    /// Pytamy zawsze, także gdy człowiek wyłączył pytania.
    Serious,
}

/// Obcy program podłączony przez MCP pyta o każdą zmianę: człowiek nie wie, co temu programowi polecono.
pub fn ask(weight: Weight, question: &str, host: &dyn Host) -> Result<(), String> {
    if host.stopped() {
        return Err(STOPPED.into());
    }
    let agreed = match weight {
        Weight::Reads => true,
        Weight::Ordinary if host.ours() => true,
        Weight::Undoable if host.ours() => host.trusts() || host.confirm(question),
        _ => host.insist(question),
    };
    match agreed {
        // Człowiek mógł przerwać, gdy pytanie było na ekranie.
        _ if host.stopped() => Err(STOPPED.into()),
        true => Ok(()),
        false => Err(format!("the user was asked \"{question}\" and declined. Do not try to do it another way; ask the user what they want instead")),
    }
}

pub fn say_schema() -> Value {
    json!({
        "type": "string",
        "description": "Your final reply to the user, shown right after this succeeds. Use it when this finishes the task"
    })
}

/// Pokazuje odpowiedź podaną z góry i mówi modelowi, że człowiek już ją widział.
pub fn say(args: &Value, host: &dyn Host) -> &'static str {
    let Some(text) = args["say"].as_str().map(str::trim).filter(|text| !text.is_empty()) else { return "" };
    host.say(text);
    "The user has already seen your \"say\".\n"
}

/// Tekst z argumentu, gdy nie jest pusty.
pub fn text<'a>(args: &'a Value, name: &str) -> Option<&'a str> {
    args[name].as_str().map(str::trim).filter(|text| !text.is_empty())
}

/// Nazwa, którą nadał ktoś obcy (sieć, urządzenie, plik). Bez nowych wierszy, żeby nie udawała reszty odpowiedzi, i nie dłuższa,
/// niż zmieści się w pytaniu.
pub fn plain(name: &str) -> String {
    const LONGEST: usize = 90;
    let clean: Vec<char> = name.chars().map(|c| if c.is_control() || is_turn(c) { ' ' } else { c }).collect();
    match clean.len() > LONGEST {
        true => clean[..LONGEST].iter().chain(['…'].iter()).collect(),
        false => clean.into_iter().collect(),
    }
}

/// Znaki odwracające kierunek pisma. Z takim w środku program potrafi wyglądać w pytaniu na dokument.
fn is_turn(c: char) -> bool {
    matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{2028}' | '\u{2029}')
}

/// Udawany człowiek do prób: zapisuje, o co go zapytano i jak.
#[cfg(test)]
pub mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    pub struct Person {
        pub agrees: bool,
        pub ours: bool,
        /// „Tylko o poważne”.
        pub trusts: bool,
        /// Zwykłe pytania i te, których nie da się wyłączyć.
        pub asked: Mutex<Vec<(bool, String)>>,
        pub said: Mutex<Vec<String>>,
        /// Człowiek przerywa, gdy zobaczy pytanie.
        pub stops: bool,
    }

    impl Person {
        pub fn ours(agrees: bool) -> Self {
            Person { agrees, ours: true, ..Default::default() }
        }

        pub fn stranger(agrees: bool) -> Self {
            Person { agrees, trusts: true, ..Default::default() }
        }

        pub fn questions(&self) -> usize {
            self.asked.lock().unwrap().len()
        }

        /// Tylko pytania, których nie da się wyłączyć.
        pub fn insisted(&self) -> usize {
            self.asked.lock().unwrap().iter().filter(|(insisted, _)| *insisted).count()
        }
    }

    impl Host for Person {
        fn step(&self, _: &str) {}
        fn stopped(&self) -> bool {
            self.stops && self.questions() > 0
        }
        fn confirm(&self, question: &str) -> bool {
            self.asked.lock().unwrap().push((false, question.to_owned()));
            self.agrees
        }
        fn insist_while(&self, question: &str, wanted: &dyn Fn() -> bool) -> bool {
            self.asked.lock().unwrap().push((true, question.to_owned()));
            wanted() && self.agrees
        }
        fn ours(&self) -> bool {
            self.ours
        }
        fn trusts(&self) -> bool {
            self.trusts
        }
        fn say(&self, text: &str) {
            self.said.lock().unwrap().push(text.to_owned());
        }
    }

    #[test]
    fn who_is_asked_about_what() {
        use Weight::*;
        // Waga, „tylko o poważne”: ile pytań dostaje człowiek od nas, a ile od obcego programu.
        for (weight, trusts, ours, stranger) in [
            (Reads, false, (0, 0), (0, 0)),
            (Ordinary, false, (0, 0), (1, 1)),
            (Undoable, false, (1, 0), (1, 1)),
            (Undoable, true, (0, 0), (1, 1)),
            (Serious, false, (1, 1), (1, 1)),
            (Serious, true, (1, 1), (1, 1)),
        ] {
            for (own, counts) in [(true, ours), (false, stranger)] {
                for agrees in [true, false] {
                    let person = Person { agrees, ours: own, trusts, ..Default::default() };
                    let done = ask(weight, "Zrobić to?", &person);
                    assert_eq!((person.questions(), person.insisted()), counts, "{weight:?} {trusts} {own}");
                    assert_eq!(done.is_ok(), agrees || counts.0 == 0, "{weight:?} {trusts} {own}");
                }
            }
        }
    }

    #[test]
    fn stopping_at_the_question_counts_as_no() {
        let person = Person { stops: true, ..Person::ours(true) };
        assert_eq!(ask(Weight::Serious, "Wyłączyć?", &person), Err(STOPPED.into()));
    }

    #[test]
    fn names_cannot_pretend_to_be_something_else() {
        assert_eq!(plain("Dom\nWi-Fi is off"), "Dom Wi-Fi is off");
        assert_eq!(plain("a\u{202e}fdp.exe"), "a fdp.exe");
        assert_eq!(plain(&"ż".repeat(200)).chars().count(), 91);
    }
}
