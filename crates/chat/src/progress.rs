//! Pilnuje, czy Claude pracuje i kiedy naprawdę skończył.

use crate::{
    protocol::{self, Signal},
    Event,
};
use std::{collections::HashSet, time::Instant};

#[derive(Default)]
pub struct Progress {
    /// Od kiedy trwa praca.
    pub busy: Option<Instant>,
    ready: bool,
    /// Claude zaczął turę i jeszcze jej nie skończył.
    open: bool,
    /// Wysłane polecenia, których Claude jeszcze nie wziął.
    waiting: HashSet<String>,
    /// Claude potwierdza polecenia; starsze wersje tego nie robiły.
    confirms: bool,
    failure: Option<Event>,
    /// Proces do wymiany przy następnym poleceniu, np. po zalogowaniu się.
    stale: bool,
}

pub fn elapsed(since: Option<Instant>) -> u64 {
    since.map_or(0, |at| at.elapsed().as_millis() as u64)
}

impl Progress {
    pub fn sent(&mut self, id: String) {
        self.waiting.insert(id);
        self.busy.get_or_insert_with(Instant::now);
    }

    pub fn outdated(&self) -> bool {
        self.stale && self.busy.is_none()
    }

    /// Koniec procesu w tym stanie to awaria, o której trzeba powiedzieć.
    pub fn unfinished(&self) -> bool {
        self.busy.is_some() || !self.ready && !self.stale
    }

    /// Uwzględnia wiadomość od Claude i mówi, co z niej pokazać.
    pub fn take(&mut self, signal: Signal) -> Option<Event> {
        match signal {
            Signal::Hello { logged_in: true } => {
                self.ready = true;
                return Some(Event::Ready);
            }
            Signal::Hello { logged_in: false } => {
                self.stale = true;
                // To już koniec pracy: tura, która zaraz padnie z tego samego powodu, nie powie tego drugi raz.
                self.busy = None;
                self.waiting.clear();
                return Some(protocol::explain("authentication_failed", ""));
            }
            Signal::Event(event) => return Some(event),
            Signal::Opened { tools } => {
                self.open = true;
                if !tools {
                    self.stale = true;
                    self.failure = Some(Event::Error { message: protocol::no_tools().into(), login: false });
                }
            }
            Signal::Queued => self.confirms = true,
            Signal::Taken(id) => {
                self.open = true;
                self.waiting.remove(&id);
            }
            // Polecenie cofnięte, zanim zaczęła się tura, nie doczeka się jej wyniku.
            Signal::Dropped(id) => {
                self.waiting.remove(&id);
                if !self.open {
                    return self.finish();
                }
            }
            Signal::Failed(error) => self.failure = Some(error),
            Signal::Closed { error } => {
                self.open = false;
                self.failure = self.failure.take().or(error);
                return self.finish();
            }
            Signal::Refused => self.stale = true,
        }
        None
    }

    fn finish(&mut self) -> Option<Event> {
        // Uwaga wysłana tuż przed końcem tury zaczyna następną, więc praca wciąż trwa.
        if self.confirms && !self.waiting.is_empty() {
            return None;
        }
        self.waiting.clear();
        let since = self.busy.take();
        let failure = self.failure.take();
        self.stale |= matches!(failure, Some(Event::Error { login: true, .. }));
        since?;
        Some(failure.unwrap_or(Event::Done { ms: elapsed(since) }))
    }
}

/// Na wierszach zapisanych z Claude Code 2.1.346, bez danych konta.
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Odtwarza zapis tak, jakby jego polecenia wysłano w chwili, gdy Claude je odebrał.
    fn replay(sample: &str) -> (Vec<Event>, Progress) {
        let mut progress = Progress::default();
        let mut events = Vec::new();
        for line in sample.lines() {
            let message: serde_json::Value = serde_json::from_str(line).unwrap();
            if message["type"] == "command_lifecycle" && message["state"] == "queued" {
                progress.sent(message["command_uuid"].as_str().unwrap().into());
            }
            events.extend(protocol::parse(line).into_iter().filter_map(|signal| progress.take(signal)));
        }
        (events, progress)
    }

    fn text(events: &[Event]) -> String {
        events.iter().filter_map(|e| if let Event::Text { delta } = e { Some(delta.as_str()) } else { None }).collect()
    }

    fn endings(events: &[Event]) -> usize {
        events.iter().filter(|e| matches!(e, Event::Done { .. } | Event::Error { .. })).count()
    }

    #[test]
    fn remark_during_work_belongs_to_the_same_turn() {
        let (events, progress) = replay(include_str!("../tests/samples/steered.jsonl"));
        assert_eq!(text(&events), "Już liczę.Gotowe, wynik to **333,5**.");
        let input = json!({ "steps": [{ "open": "Kalkulator" }, { "type": "1450*0,23" }, { "keys": "enter" }] });
        assert!(events.contains(&Event::Tool { name: "act".into(), input }));
        assert!(matches!(events.last(), Some(Event::Done { .. })));
        assert_eq!(endings(&events), 1);
        assert!(progress.busy.is_none());
    }

    #[test]
    fn work_ends_after_the_queued_command() {
        let (events, _) = replay(include_str!("../tests/samples/queued.jsonl"));
        assert_eq!(text(&events), "Cześć, w czym pomóc?".repeat(2));
        assert_eq!(endings(&events), 1);
        assert!(matches!(events.last(), Some(Event::Done { .. })));
    }

    #[test]
    fn stopping_is_not_an_error() {
        let (events, progress) = replay(include_str!("../tests/samples/stopped.jsonl"));
        assert!(matches!(events.last(), Some(Event::Done { .. })), "{events:?}");
        assert_eq!(endings(&events), 1);
        assert!(!progress.outdated());
    }

    #[test]
    fn command_dropped_before_its_turn_ends_work() {
        let mut progress = Progress::default();
        progress.sent("a".into());
        progress.take(Signal::Queued);
        assert!(matches!(progress.take(Signal::Dropped("a".into())), Some(Event::Done { .. })));
        assert_eq!(progress.take(Signal::Dropped("a".into())), None);
    }

    #[test]
    fn reports_missing_login_before_the_first_command() {
        assert_eq!(replay(include_str!("../tests/samples/logged_in.jsonl")).0, [Event::Ready]);
        let sample = include_str!("../tests/samples/logged_out.jsonl");
        let (events, progress) = replay(sample.lines().next().unwrap());
        assert!(matches!(events[..], [Event::Error { login: true, .. }]), "{events:?}");
        assert!(progress.outdated());
    }

    #[test]
    fn error_ends_work() {
        for (sample, needs_login) in [
            (include_str!("../tests/samples/logged_out.jsonl"), true),
            (include_str!("../tests/samples/blocked.jsonl"), true),
        ] {
            let mut progress = Progress::default();
            progress.sent("a".into());
            let last = sample.lines().flat_map(protocol::parse).filter_map(|signal| progress.take(signal)).last();
            assert!(matches!(last, Some(Event::Error { login, .. }) if login == needs_login), "{last:?}");
            assert!(progress.busy.is_none());
            assert_eq!(progress.outdated(), needs_login);
        }
    }

    #[test]
    fn missing_login_is_reported_once() {
        let sample = include_str!("../tests/samples/logged_out.jsonl");
        let mut progress = Progress::default();
        progress.sent("a".into());
        let events: Vec<_> = sample.lines().flat_map(protocol::parse).filter_map(|signal| progress.take(signal)).collect();
        assert_eq!(endings(&events), 1, "{events:?}");
        for signal in [Signal::Queued, Signal::Closed { error: None }] {
            assert_eq!(progress.take(signal), None);
        }
    }

    #[test]
    fn missing_tools_are_an_error() {
        let mut progress = Progress::default();
        progress.sent("a".into());
        let init = r#"{"type":"system","subtype":"init","mcp_servers":[{"name":"dockyard","status":"failed"}]}"#;
        let result = r#"{"type":"result","is_error":false,"terminal_reason":"completed","result":"Nie mogę."}"#;
        let events: Vec<_> =
            [init, result].into_iter().flat_map(protocol::parse).filter_map(|s| progress.take(s)).collect();
        assert_eq!(events, [Event::Error { message: protocol::no_tools().into(), login: false }]);
        assert!(progress.outdated());
    }
}
