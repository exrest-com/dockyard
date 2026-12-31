//! Przycisk asystenta: kto teraz steruje komputerem i czy mikrofon słucha (zdarzenie `agent`).

use canvas::motion::Motion;
use serde::Deserialize;
use words::{pick, say};

/// Świeci, gdy ktoś pracuje. Po tylu milisekundach ciszy gaśnie samo, bo inne aplikacje nie mówią, że skończyły.
const OWN: f64 = 60_000.0;
const OTHER: f64 = 12_000.0;

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Voice {
    pub phase: String,
    pub phrase: String,
    pub problem: Option<String>,
    pub mic: bool,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Event {
    pub kind: String,
    pub on: bool,
    pub name: Option<String>,
    pub by: Option<String>,
    #[serde(flatten)]
    pub voice: Voice,
}

#[derive(Default)]
pub struct Helper {
    /// Do kiedy świeci nasz.
    own: Option<f64>,
    /// Obca aplikacja i do kiedy o niej pamiętać; bez końca, dopóki wykonuje polecenie.
    other: Option<(String, Option<f64>)>,
    active: bool,
    voice: Voice,
}

impl Helper {
    pub fn hear(&mut self, event: Event, now: f64) {
        let Event { kind, on, name, by, voice } = event;
        if kind == "voice" {
            self.voice = voice;
            return;
        }
        if kind == "outside" {
            self.active = on;
        }
        if kind == "outside" || by.is_some() {
            let limit = if self.active { None } else { Some(now + OTHER) };
            self.other = name.or(by).map(|name| (name, limit));
            return;
        }
        match kind.as_str() {
            "think" if self.own.is_none() => {} // spóźnione, już po pracy
            "user" | "text" | "say" | "step" | "think" => self.own = Some(now + OWN),
            "done" | "error" | "reset" => self.own = None,
            "stopped" => (self.active, self.other) = (false, None),
            _ => {}
        }
    }

    /// Stan głosu, zanim przyjdzie pierwsze zdarzenie.
    pub fn voice(&mut self, voice: Voice) {
        self.voice = voice;
    }

    pub fn step(&mut self, motion: &mut Motion) {
        let now = motion.now;
        let mut late = |until: Option<f64>| {
            let left = until.map(|until| until - now);
            if let Some(left) = left.filter(|left| *left > 0.0) {
                motion.later(left);
            }
            left.is_some_and(|left| left <= 0.0)
        };
        if late(self.own) {
            self.own = None;
        }
        if late(self.other.as_ref().and_then(|other| other.1)) {
            self.other = None;
        }
    }

    pub fn works(&self) -> bool {
        self.own.is_some() || self.other.is_some()
    }
    /// Steruje obca aplikacja. Nie widać jej w rozmowie, więc kliknięcie ją zatrzymuje.
    pub fn foreign(&self) -> bool {
        self.other.is_some() && self.own.is_none()
    }
    pub fn mic(&self) -> bool {
        self.voice.mic
    }

    pub fn about(&self) -> String {
        let Voice { phase, phrase, problem, .. } = &self.voice;
        let mut letters = phrase.chars();
        let name: String = letters.next().into_iter().flat_map(char::to_uppercase).chain(letters).collect();
        let hearing = problem.clone().filter(|text| !text.is_empty()).unwrap_or_else(|| match phase.as_str() {
            "waiting" => say!("Czeka na „{}”", "Waiting for “{}”", name),
            "connecting" => pick("Łączy się", "Connecting").into(),
            "listening" => pick("Słucha", "Listening").into(),
            "thinking" => pick("Pracuje", "Working").into(),
            "speaking" => pick("Mówi", "Speaking").into(),
            "dictating" => pick("Zapisuje, co mówisz", "Writing down what you say").into(),
            _ => String::new(),
        });
        let first = match &self.other {
            Some((other, _)) if self.foreign() => say!("{} steruje komputerem. Kliknij, aby zatrzymać.", "{} is controlling the computer. Click to stop.", other),
            _ => pick("Asystent", "Assistant").to_owned() + if hearing.is_empty() { "" } else { "." },
        };
        format!("{first} {hearing}").trim().to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(json: &str) -> Event {
        serde_json::from_str(json).unwrap()
    }
    fn at(helper: &mut Helper, now: f64) -> Option<f64> {
        let mut motion = Motion::default();
        motion.begin(now);
        helper.step(&mut motion);
        motion.end()
    }

    #[test]
    fn another_program_is_shown_until_it_goes_quiet() {
        let mut helper = Helper::default();
        helper.hear(event(r#"{"kind":"outside","on":true,"name":"Codex"}"#), 0.0);
        at(&mut helper, 100_000.0);
        assert!(helper.foreign(), "dopóki pracuje, świeci");
        assert_eq!(helper.about(), "Codex steruje komputerem. Kliknij, aby zatrzymać.");
        helper.hear(event(r#"{"kind":"outside","on":false,"name":"Codex"}"#), 100_000.0);
        assert!(at(&mut helper, 111_000.0).is_some() && helper.foreign());
        at(&mut helper, 112_000.0);
        assert!(!helper.works());
    }

    #[test]
    fn our_own_work_comes_first_and_late_thoughts_do_not_count() {
        let mut helper = Helper::default();
        helper.hear(event(r#"{"kind":"think"}"#), 0.0);
        assert!(!helper.works());
        helper.hear(event(r#"{"kind":"user"}"#), 0.0);
        helper.hear(event(r#"{"kind":"step","by":"Codex"}"#), 0.0);
        assert!(helper.works() && !helper.foreign());
        helper.hear(event(r#"{"kind":"done"}"#), 1.0);
        assert!(helper.foreign());
        helper.hear(event(r#"{"kind":"stopped"}"#), 2.0);
        assert!(!helper.works());
        helper.hear(event(r#"{"kind":"voice","phase":"waiting","phrase":"hej pizza","mic":true}"#), 3.0);
        assert_eq!((helper.about().as_str(), helper.mic()), ("Asystent. Czeka na „Hej pizza”", true));
    }
}
