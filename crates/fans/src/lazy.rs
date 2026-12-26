//! Urządzenie otwierane dopiero wtedy, gdy ktoś go potrzebuje. Usługa może działać tylko dla płyty głównej
//! albo na komputerze bez karty, którą umiemy sterować.

use crate::{Reading, Source};
use std::time::{Duration, Instant};

/// Tyle po nieudanym otwarciu próbujemy znowu: sterownik karty może właśnie wstawać.
const AGAIN: Duration = Duration::from_secs(5);

pub struct Lazy<S> {
    open: fn() -> Result<S, String>,
    source: Option<S>,
    /// Czemu się nie otworzyło i kiedy to było.
    trouble: Option<(String, Instant)>,
}

impl<S: Source> Lazy<S> {
    pub fn new(open: fn() -> Result<S, String>) -> Self {
        Self { open, source: None, trouble: None }
    }

    pub fn wake(&mut self) -> Option<&mut S> {
        if self.source.is_none() && self.trouble.as_ref().is_none_or(|(_, when)| when.elapsed() >= AGAIN) {
            (self.source, self.trouble) = match (self.open)() {
                Ok(source) => (Some(source), None),
                Err(message) => (None, Some((message, Instant::now()))),
            };
        }
        self.source.as_mut()
    }

    fn opened(&mut self) -> Result<&mut S, String> {
        self.source.as_mut().ok_or_else(|| "Karta nie odpowiada.".into()) // bez tłumaczenia
    }
}

impl<S: Source> Source for Lazy<S> {
    fn read(&mut self) -> Reading {
        self.wake().map(S::read).unwrap_or_default()
    }

    fn set(&mut self, fan: &str, speed: u8) -> Result<(), String> {
        self.opened()?.set(fan, speed)
    }

    fn release(&mut self, fan: &str) -> Result<(), String> {
        self.opened()?.release(fan)
    }

    fn rest(&mut self) {
        (self.source, self.trouble) = (None, None);
    }

    fn trouble(&self) -> Option<String> {
        self.trouble.as_ref().map(|(message, _)| message.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering::SeqCst};

    struct Card;

    impl Source for Card {
        fn read(&mut self) -> Reading {
            Reading { sensors: vec![crate::Sensor { id: "core".into(), name: "Karta".into(), heat: Some(50), hot: 88 }], fans: Vec::new() }
        }

        fn set(&mut self, _: &str, _: u8) -> Result<(), String> {
            Ok(())
        }

        fn release(&mut self, _: &str) -> Result<(), String> {
            Ok(())
        }
    }

    #[test]
    fn opens_when_read_and_closes_when_nobody_needs_it() {
        static OPENED: AtomicU32 = AtomicU32::new(0);
        let mut card = Lazy::new(|| {
            OPENED.fetch_add(1, SeqCst);
            Ok(Card)
        });
        assert!(card.release("a").is_err(), "zamkniętej karty nie oddamy, więc nie mówimy, że się udało");
        assert_eq!((card.read().sensors.len(), card.read().sensors.len(), OPENED.load(SeqCst)), (1, 1, 1));
        assert!(card.set("a", 50).is_ok() && card.release("a").is_ok());
        card.rest();
        assert!(card.source.is_none());
        card.read();
        assert_eq!(OPENED.load(SeqCst), 2);
    }

    #[test]
    fn remembers_why_and_does_not_knock_all_the_time() {
        static ASKED: AtomicU32 = AtomicU32::new(0);
        let mut card: Lazy<Card> = Lazy::new(|| {
            ASKED.fetch_add(1, SeqCst);
            Err("Nie ma karty.".into())
        });
        assert_eq!((card.read(), card.read()), Default::default());
        assert_eq!((card.trouble().as_deref(), ASKED.load(SeqCst)), (Some("Nie ma karty."), 1));
    }
}
