//! Co program mówi asystentowi: zdarzenie `agent` (src/agent.rs, src/voice.rs, crate `chat`), stan po otwarciu okna i stan głosu.

use serde::Deserialize;

/// Zdarzenie `agent`; wyspa dostaje te same jako `island`.
#[derive(Clone, PartialEq, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Event {
    /// Polecenie człowieka. `late`: zapis mowy przyszedł, gdy odpowiedź już trwa.
    User {
        text: String,
        #[serde(default)]
        late: bool,
    },
    /// Kawałek odpowiedzi; `fresh` zaczyna nowy dymek.
    Text {
        delta: String,
        #[serde(default)]
        fresh: bool,
    },
    /// Cała odpowiedź naraz.
    Say { text: String },
    Step {
        text: String,
        #[serde(default)]
        by: Option<String>,
    },
    Think,
    Stopped,
    /// Steruje inna aplikacja.
    Outside { on: bool, name: String },
    Ask(Ask),
    Answered { id: u64 },
    Done { ms: f64 },
    Error {
        message: String,
        #[serde(default)]
        login: bool,
    },
    Voice(Voice),
    /// Głośność rozmowy albo dyktowania, od zera do jednego.
    Level { level: f32 },
    /// Podyktowane słowa.
    Heard { text: String, done: bool },
    /// Słowa, zanim ktoś skończy zdanie.
    Caption { who: String, text: String },
    /// Okno rozmowy się pokazało albo schowało.
    Window { shown: bool },
    Ready,
    Reset,
    #[serde(other)]
    Other,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Ask {
    pub id: u64,
    pub question: String,
}

/// `Status` z src/voice.rs.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Voice {
    pub phase: Phase,
    /// Hasło, na które czeka.
    pub phrase: String,
    pub problem: Option<String>,
    pub mic: bool,
    /// `openai` albo `local`.
    pub engine: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    #[default]
    Off,
    Waiting,
    Connecting,
    Listening,
    Thinking,
    Speaking,
    Dictating,
}

impl Phase {
    pub fn talks(self) -> bool {
        matches!(self, Phase::Connecting | Phase::Listening | Phase::Thinking | Phase::Speaking)
    }
}

/// Odpowiedź na `agent_state`: `Talk` z src/agent.rs.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct State {
    pub messages: Vec<Line>,
    pub busy: bool,
    pub shown: bool,
    pub ask: Option<Ask>,
    pub ready: bool,
    pub problem: Option<String>,
    pub voice: Option<Voice>,
}

#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct Line {
    pub who: Who,
    pub text: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Who {
    User,
    Assistant,
    Step,
    Error,
}

/// To z odpowiedzi na `voice_state`, od czego zależy, czy jest czym słuchać.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Speech {
    pub options: Options,
    /// Rozpoznawanie mowy jest pobrane.
    pub installed: bool,
    pub live: Option<Live>,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Options {
    pub engine: String,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Live {
    /// Codex jest zalogowany.
    pub ready: bool,
}

impl Speech {
    /// Rozmowa z OpenAI obywa się bez pobranego modelu, dyktowanie nie.
    pub fn hears(&self, talk: bool) -> bool {
        if talk && self.options.engine == "openai" { self.live.as_ref().is_none_or(|live| live.ready) } else { self.installed }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{from_value, json};

    /// Zdarzenia w kształcie, w jakim wysyła je program.
    #[test]
    fn every_event_of_the_program_is_understood() {
        let read = |value| from_value::<Event>(value).unwrap();
        assert_eq!(read(json!({ "kind": "user", "text": "a" })), Event::User { text: "a".into(), late: false });
        assert_eq!(read(json!({ "kind": "user", "text": "a", "late": true })), Event::User { text: "a".into(), late: true });
        assert_eq!(read(json!({ "kind": "text", "delta": "b" })), Event::Text { delta: "b".into(), fresh: false });
        assert_eq!(read(json!({ "kind": "text", "delta": "b", "fresh": true })), Event::Text { delta: "b".into(), fresh: true });
        assert_eq!(read(json!({ "kind": "say", "text": "c" })), Event::Say { text: "c".into() });
        assert_eq!(read(json!({ "kind": "step", "text": "Klikam", "by": null })), Event::Step { text: "Klikam".into(), by: None });
        assert_eq!(read(json!({ "kind": "step", "text": "Klikam", "by": "Codex" })), Event::Step { text: "Klikam".into(), by: Some("Codex".into()) });
        assert_eq!((read(json!({ "kind": "think" })), read(json!({ "kind": "stopped" }))), (Event::Think, Event::Stopped));
        assert_eq!(read(json!({ "kind": "outside", "on": true, "name": "Codex" })), Event::Outside { on: true, name: "Codex".into() });
        assert_eq!(read(json!({ "kind": "ask", "id": 7, "question": "Usunąć?" })), Event::Ask(Ask { id: 7, question: "Usunąć?".into() }));
        assert_eq!(read(json!({ "kind": "answered", "id": 7 })), Event::Answered { id: 7 });
        assert_eq!(read(json!({ "kind": "done", "ms": 4200 })), Event::Done { ms: 4200.0 });
        assert_eq!(read(json!({ "kind": "error", "message": "x", "login": true })), Event::Error { message: "x".into(), login: true });
        assert_eq!(read(json!({ "kind": "level", "level": 0.5 })), Event::Level { level: 0.5 });
        assert_eq!(read(json!({ "kind": "heard", "text": "ala", "done": false })), Event::Heard { text: "ala".into(), done: false });
        assert_eq!(read(json!({ "kind": "caption", "who": "user", "text": "ala" })), Event::Caption { who: "user".into(), text: "ala".into() });
        assert_eq!(read(json!({ "kind": "window", "shown": true })), Event::Window { shown: true });
        assert_eq!((read(json!({ "kind": "ready" })), read(json!({ "kind": "reset" }))), (Event::Ready, Event::Reset));
        assert_eq!((read(json!({ "kind": "exit" })), read(json!({ "kind": "tool", "name": "look", "input": {} }))), (Event::Other, Event::Other));
        for (word, phase) in [("off", Phase::Off), ("waiting", Phase::Waiting), ("connecting", Phase::Connecting), ("listening", Phase::Listening), ("thinking", Phase::Thinking), ("speaking", Phase::Speaking), ("dictating", Phase::Dictating)] {
            let voice = read(json!({ "kind": "voice", "phase": word, "phrase": "Hej pizza", "problem": null, "mic": true, "engine": "local" }));
            assert_eq!(voice, Event::Voice(Voice { phase, phrase: "Hej pizza".into(), problem: None, mic: true, engine: "local".into() }));
        }
    }

    #[test]
    fn the_state_and_what_can_hear() {
        let state: State = from_value(json!({
            "messages": [{ "who": "user", "text": "a" }, { "who": "step", "text": "b" }, { "who": "assistant", "text": "c" }, { "who": "error", "text": "d" }], "busy": true, "shown": false, "ask": { "id": 1, "question": "?" },
            "options": { "model": "sonnet", "ask_first": true }, "ready": true, "problem": null, "voice": { "phase": "off", "phrase": "hej", "problem": null, "mic": false, "engine": "openai" },
        })).unwrap();
        assert_eq!((state.messages.len(), state.messages[1].who, state.ask.unwrap().id, state.voice.unwrap().phase), (4, Who::Step, 1, Phase::Off));
        let speech = |engine: &str, installed: bool, live: serde_json::Value| from_value::<Speech>(json!({ "options": { "phrase": "hej", "engine": engine }, "installed": installed, "live": live, "voices": [] })).unwrap();
        assert!(speech("openai", false, json!(null)).hears(true), "nie wiadomo, więc próbujemy");
        assert!(!speech("openai", false, json!({ "ready": false, "problem": null })).hears(true));
        assert!(!speech("openai", false, json!({ "ready": true })).hears(false), "dyktowanie potrzebuje modelu");
        assert!(speech("local", true, json!(null)).hears(true) && !speech("local", false, json!({ "ready": true })).hears(true));
    }
}
