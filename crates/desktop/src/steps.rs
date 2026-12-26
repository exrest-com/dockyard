//! Zamienia argumenty `act` na kroki. Cała seria jest sprawdzana, zanim ruszy pierwszy krok.

use crate::{
    input::Button,
    keys::{self, Chord, Key},
};
use serde_json::{json, Value};
use std::time::Duration;

const MAX_STEPS: usize = 50;
const MAX_TIMES: u64 = 50;
/// Najdłuższe przytrzymanie, w milisekundach.
const MAX_HOLD: u64 = 10_000;

#[derive(Clone, Debug, PartialEq)]
pub enum At {
    Element(usize),
    /// Piksel ostatniego zrzutu.
    Point(i32, i32),
    /// Element o takiej widocznej nazwie, być może jeszcze go nie ma.
    Named(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Click(At),
    Double(At),
    Right(At),
    Hover(At),
    Drag { at: At, to: At, button: Button },
    /// Przytrzymanie przycisku myszy.
    Press { at: At, button: Button, time: Duration },
    Set { at: At, text: String, enter: bool },
    /// Z `at` zastępuje całą zawartość pola, bez niego pisze tam, gdzie jest fokus.
    Type { at: Option<At>, text: String },
    Key { chords: Vec<Chord>, text: String, times: usize },
    /// Przytrzymanie klawiszy.
    Hold { keys: Vec<Key>, text: String, time: Duration },
    Repeat { times: usize, steps: Vec<Step> },
    Scroll { at: Option<At>, by: f64 },
    Focus(At),
    Select { at: At, option: String },
    Pause(Duration),
    WaitFor { text: String, limit: Duration },
}

impl Step {
    pub fn places(&self) -> Vec<&At> {
        match self {
            Step::Click(at) | Step::Double(at) | Step::Right(at) | Step::Hover(at) | Step::Focus(at) => vec![at],
            Step::Set { at, .. } | Step::Select { at, .. } | Step::Press { at, .. } => vec![at],
            Step::Drag { at, to, .. } => vec![at, to],
            Step::Repeat { steps, .. } => steps.iter().flat_map(Step::places).collect(),
            Step::Type { at, .. } | Step::Scroll { at, .. } => at.iter().collect(),
            Step::Key { .. } | Step::Hold { .. } | Step::Pause(_) | Step::WaitFor { .. } => Vec::new(),
        }
    }

    /// Nazwa elementu, którego trzeba dopiero poszukać.
    pub fn name(&self) -> Option<&str> {
        if matches!(self, Step::Repeat { .. }) {
            return None; // każdy z powtarzanych kroków szuka swojego
        }
        self.places().into_iter().find_map(|at| if let At::Named(name) = at { Some(name.as_str()) } else { None })
    }

    /// Ten sam krok na znalezionym już elemencie.
    pub fn at_element(&self, number: usize) -> Step {
        let mut step = self.clone();
        match &mut step {
            Step::Click(at) | Step::Double(at) | Step::Right(at) | Step::Hover(at) | Step::Focus(at) => {
                *at = At::Element(number)
            }
            Step::Set { at, .. } | Step::Select { at, .. } | Step::Press { at, .. } => *at = At::Element(number),
            Step::Type { at, .. } => *at = Some(At::Element(number)),
            _ => {}
        }
        step
    }
}

/// Lista kroków, wspólna dla `act` i `open`.
pub fn list_schema() -> Value {
    let place = |text: &str| {
        json!({
            "description": text,
            "anyOf": [
                { "type": "integer" },
                { "type": "array", "items": { "type": "integer" }, "minItems": 2, "maxItems": 2 }
            ]
        })
    };
    json!({
        "type": "array",
        "minItems": 1,
        "maxItems": MAX_STEPS,
        "items": {
            "type": "object",
            "properties": {
                        "do": {
                            "type": "string",
                            "enum": ["click", "double", "right", "hover", "drag", "set", "type", "key", "scroll",
                                     "focus", "select", "wait", "hold", "press", "repeat"]
                        },
                        "on": { "type": "string", "description": "Instead of \"at\": visible name of the element (its words, any case)" },
                        "at": place("Element number from the last view (12 for #12), or [x,y] in the last screenshot"),
                        "to": place("drag: where to drop"),
                        "text": { "type": "string", "description": "set: new content of the field. type: real keystrokes into the focused field, or replacing the content of at/on" },
                        "enter": { "type": "boolean", "description": "set, type: press Enter afterwards" },
                        "keys": { "type": "string", "description": "key: e.g. \"enter\", \"ctrl+shift+t\". hold: keys held together, e.g. \"w+shift\"" },
                        "times": { "type": "integer", "minimum": 1, "maximum": 50, "description": "key, repeat: how many times" },
                        "by": { "type": "number", "description": "scroll: screens, positive = down, 0.5 = half" },
                        "option": { "type": "string", "description": "select: visible name of the option" },
                        "for": { "type": "string", "description": "wait: until this text appears" },
                        "ms": { "type": "integer", "description": "wait: pause, or time limit with \"for\" (default 3000). hold, press: how long, up to 10000" },
                "button": { "type": "string", "enum": ["left", "right"], "description": "press, drag: default left" },
                "steps": { "type": "array", "items": { "type": "object" }, "description": "repeat: steps like these, without another repeat; at most 60 s" }
                    },
            "required": ["do"]
        }
    })
}

pub fn say_schema() -> Value {
    json!({
        "type": "string",
        "description": words::pick("Your final reply to the user, shown immediately if every step succeeds. Use it when these steps \
            finish the task. Say what you are doing (\"Włączam…\"), not that it is confirmed.", "Your final reply to the user, shown immediately if every step succeeds. Use it when these steps \
            finish the task. Say what you are doing (\"Turning on…\"), not that it is confirmed.")
    })
}

pub fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "steps": list_schema(),
            "say": say_schema(),
            "look": { "type": "boolean", "description": "Return the new view afterwards (default true)" },
            "picture": { "type": "boolean", "description": "Return a picture of the window instead of text, for games. Later [x,y] refer to it" }
        },
        "required": ["steps"]
    })
}

/// `field` to nazwa argumentu, z którego pochodzi lista.
pub fn parse(raw: &Value, field: &str) -> Result<Vec<Step>, String> {
    // Zdarza się, że model poda jeden krok zamiast listy.
    let list = match raw {
        Value::Array(list) => list.clone(),
        Value::Object(one) => vec![Value::Object(one.clone())],
        _ => return Err(format!("\"{field}\" must be a list like [{{\"do\":\"click\",\"at\":12}}]")),
    };
    if list.is_empty() || list.len() > MAX_STEPS {
        return Err(format!("\"{field}\" must have 1 to {MAX_STEPS} items"));
    }
    list.iter().enumerate().map(|(i, raw)| step(raw).map_err(|e| format!("Step {}: {e}. Nothing was done.", i + 1))).collect()
}

fn step(raw: &Value) -> Result<Step, String> {
    let kind = raw["do"].as_str().ok_or("\"do\" is missing")?;
    let need = |name: &str| format!("\"{kind}\" needs \"{name}\"");
    let place = |name: &str| at(&raw[name])?.ok_or_else(|| need(name));
    let named = || raw["on"].as_str().map(str::trim).filter(|n| !n.is_empty()).map(|n| At::Named(n.to_owned()));
    let target = || match (at(&raw["at"])?, named()) {
        (Some(at), _) | (None, Some(at)) => Ok(at),
        (None, None) => Err(format!("\"{kind}\" needs \"at\" or \"on\"")),
    };
    let element = || match target()? {
        At::Point(..) => Err(format!("\"{kind}\" needs an element number in \"at\", not coordinates")),
        at => Ok(at),
    };
    let button = || match raw["button"].as_str() {
        None | Some("left") => Ok(Button::Left),
        Some("right") => Ok(Button::Right),
        Some(other) => Err(format!("unknown button \"{other}\"; use \"left\" or \"right\"")),
    };
    let enter = raw["enter"].as_bool().unwrap_or(false);
    let text = |name: &str| raw[name].as_str().map(str::to_owned).ok_or_else(|| need(name));
    let ms = |default: u64, max: u64| Duration::from_millis(raw["ms"].as_u64().unwrap_or(default).min(max));
    Ok(match kind {
        "click" => Step::Click(target()?),
        "double" => Step::Double(target()?),
        "right" => Step::Right(target()?),
        "hover" => Step::Hover(target()?),
        "drag" => Step::Drag { at: place("at")?, to: place("to")?, button: button()? },
        "press" => Step::Press { at: target()?, button: button()?, time: ms(500, MAX_HOLD) },
        "hold" => {
            let text = text("keys")?;
            Step::Hold { keys: keys::together(&text)?, text, time: ms(500, MAX_HOLD) }
        }
        "repeat" => {
            let steps = parse(&raw["steps"], "steps")?;
            if steps.iter().any(|step| matches!(step, Step::Repeat { .. })) {
                return Err("\"repeat\" cannot contain another \"repeat\"".into());
            }
            let times = raw["times"].as_u64().ok_or_else(|| need("times"))?;
            if !(1..=MAX_TIMES).contains(&times) {
                return Err(format!("\"times\" must be 1 to {MAX_TIMES}"));
            }
            Step::Repeat { times: times as usize, steps }
        }
        "set" => Step::Set { at: element()?, text: typed(&text("text")?), enter },
        "type" => {
            let has_place = !raw["at"].is_null() || named().is_some();
            let mut text = typed(&text("text")?);
            if enter && !text.ends_with('\n') {
                text.push('\n');
            }
            Step::Type { at: has_place.then(element).transpose()?, text }
        }
        "key" => {
            let text = text("keys")?;
            let times = raw["times"].as_u64().unwrap_or(1).clamp(1, 50) as usize;
            Step::Key { chords: keys::parse(&text)?, text, times }
        }
        "scroll" => Step::Scroll {
            at: at(&raw["at"])?,
            by: raw["by"].as_f64().filter(|by| *by != 0.0).ok_or_else(|| need("by"))?.clamp(-100.0, 100.0),
        },
        "focus" => Step::Focus(element()?),
        "select" => Step::Select { at: element()?, option: typed(&text("option")?) },
        "wait" => match raw["for"].as_str().filter(|t| !t.trim().is_empty()) {
            Some(text) => Step::WaitFor { text: text.to_owned(), limit: ms(3_000, 30_000) },
            None if raw["ms"].is_u64() => Step::Pause(ms(0, 30_000)),
            None => return Err("\"wait\" needs \"ms\" or \"for\"".into()),
        },
        other => return Err(format!("unknown action \"{other}\"")),
    })
}

/// Tekst do wpisania: każdy rodzaj końca wiersza to Enter, a inne znaki sterujące (Escape, Ctrl+C…)
/// znikają, żeby nie obejść nimi pytań o zgodę.
fn typed(text: &str) -> String {
    let lines = text.replace("\r\n", "\n").replace(['\r', '\u{85}', '\u{2028}', '\u{2029}'], "\n");
    lines.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect()
}

/// Numer elementu (`12`, `"#12"`) albo `[x, y]`.
pub fn at(raw: &Value) -> Result<Option<At>, String> {
    let wrong = || format!("{raw} is not an element number or [x,y]");
    match raw {
        Value::Null => Ok(None),
        Value::Number(_) => raw.as_u64().map(|n| Some(At::Element(n as usize))).ok_or_else(wrong),
        Value::String(text) => {
            text.trim().trim_start_matches('#').parse().map(|n| Some(At::Element(n))).map_err(|_| wrong())
        }
        Value::Array(pair) => match pair.iter().map(Value::as_f64).collect::<Option<Vec<_>>>().as_deref() {
            Some([x, y]) => Ok(Some(At::Point(x.round() as i32, y.round() as i32))),
            _ => Err(wrong()),
        },
        _ => Err(wrong()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_every_kind() {
        let args = json!({ "steps": [
            { "do": "click", "at": 12 }, { "do": "double", "at": "#3" }, { "do": "right", "at": [10, 20.4] },
            { "do": "hover", "at": 1 }, { "do": "drag", "at": 1, "to": [5, 6] }, { "do": "set", "at": 2, "text": "" },
            { "do": "type", "text": "a\r\nb" }, { "do": "key", "keys": "ctrl+s", "times": 2 },
            { "do": "scroll", "by": -1 }, { "do": "focus", "at": 4 }, { "do": "select", "at": 5, "option": "PL" },
            { "do": "wait", "ms": 99999999 }, { "do": "wait", "for": "Gotowe" }
        ]});
        let steps = parse(&args["steps"], "steps").unwrap();
        assert_eq!(steps.len(), 13);
        assert_eq!(steps[1], Step::Double(At::Element(3)));
        assert_eq!(steps[2], Step::Right(At::Point(10, 20)));
        assert_eq!(steps[6], Step::Type { at: None, text: "a\nb".into() });
        assert_eq!(steps[8], Step::Scroll { at: None, by: -1.0 });
        assert_eq!(steps[11], Step::Pause(Duration::from_secs(30)));
        assert_eq!(steps[12], Step::WaitFor { text: "Gotowe".into(), limit: Duration::from_secs(3) });
    }

    #[test]
    fn says_what_is_missing_before_doing_anything() {
        let error = |step: Value| parse(&json!([{ "do": "key", "keys": "tab" }, step]), "steps").unwrap_err();
        assert!(error(json!({ "do": "click" })).starts_with("Step 2: \"click\" needs \"at\" or \"on\""));
        assert!(error(json!({ "do": "set", "at": [1, 2], "text": "x" })).contains("element number"));
        assert!(error(json!({ "do": "fly" })).contains("unknown action"));
        assert!(error(json!({ "do": "wait" })).contains("ms"));
        assert!(error(json!({ "do": "click", "at": -4 })).contains("-4"));
        assert!(parse(&json!(null), "then").unwrap_err().contains("then"));
    }

    #[test]
    fn every_line_end_is_enter_and_control_characters_vanish() {
        assert_eq!(typed("a\rb\r\nc\u{2028}d"), "a\nb\nc\nd");
        assert_eq!(typed("a\u{3}\u{1b}[A\tb"), "a[A\tb");
        let set = json!({ "do": "set", "at": 1, "text": "dir\u{3}\u{1b}\rdel" });
        let text = "dir\ndel".into();
        assert_eq!(parse(&set, "steps").unwrap(), [Step::Set { at: At::Element(1), text, enter: false }]);
    }

    #[test]
    fn elements_by_name_and_enter() {
        let one = |step: Value| parse(&step, "steps").unwrap().remove(0);
        let named = At::Named("Zapisz jako".into());
        assert_eq!(one(json!({ "do": "click", "on": " Zapisz jako " })), Step::Click(named.clone()));
        assert_eq!(one(json!({ "do": "click", "on": "x", "at": 3 })), Step::Click(At::Element(3)));
        let set = one(json!({ "do": "set", "on": "Zapisz jako", "text": "a", "enter": true }));
        assert_eq!((set.name(), &set), (Some("Zapisz jako"), &Step::Set { at: named, text: "a".into(), enter: true }));
        assert_eq!(set.at_element(7).places(), [&At::Element(7)]);
        for text in ["a", "a\n"] {
            let typed = one(json!({ "do": "type", "at": 2, "text": text, "enter": true }));
            assert_eq!(typed, Step::Type { at: Some(At::Element(2)), text: "a\n".into() });
        }
    }

    #[test]
    fn game_steps_have_limits() {
        let one = |step: Value| parse(&json!([step]), "steps").map(|mut steps| steps.remove(0));
        let seconds = Duration::from_secs;
        let hold = one(json!({ "do": "hold", "keys": "w+shift", "ms": 60000 })).unwrap();
        assert!(matches!(&hold, Step::Hold { keys, time, .. } if keys.len() == 2 && *time == seconds(10)));
        let press = one(json!({ "do": "press", "at": [5, 6], "button": "right", "ms": 1000 })).unwrap();
        assert_eq!(press, Step::Press { at: At::Point(5, 6), button: Button::Right, time: seconds(1) });
        let drag = one(json!({ "do": "drag", "at": [1, 1], "to": [9, 9] })).unwrap();
        assert_eq!(drag, Step::Drag { at: At::Point(1, 1), to: At::Point(9, 9), button: Button::Left });
        let repeat = |times: u64, inner: Value| one(json!({ "do": "repeat", "times": times, "steps": [inner] }));
        let click = json!({ "do": "click", "on": "Atak" });
        let good = repeat(50, click.clone()).unwrap();
        assert!(good.name().is_none() && good.places() == [&At::Named("Atak".into())]);
        assert!(repeat(51, click.clone()).is_err() && repeat(0, click.clone()).is_err());
        let nested = json!({ "do": "repeat", "times": 2, "steps": [click] });
        assert!(repeat(2, nested).unwrap_err().contains("another"));
        assert!(one(json!({ "do": "press", "at": [1, 1], "button": "middle" })).is_err());
    }

    #[test]
    fn single_step_without_list() {
        assert_eq!(parse(&json!({ "do": "click", "at": 1 }), "steps").unwrap(), [Step::Click(At::Element(1))]);
    }
}
