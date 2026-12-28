//! Znak asystenta: który z rysunków z ui/agent-sign.js stoi na pasku, w oknie rozmowy i na wyspie.

use crate::{
    config::{lenient, Store},
    look, Reply,
};
use serde::{Deserialize, Deserializer, Serialize};
use tauri::{async_runtime::spawn_blocking, AppHandle, Manager};

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mark {
    #[default]
    Buddy,
    Smile,
    Voice,
    Spark,
    Comet,
    Bubble,
    Pointer,
    Robot,
    Ball,
}

/// Nieznany znak, na przykład z nowszej wersji, nie może zabrać ze sobą innych ustawień.
pub fn from_file<'de, D: Deserializer<'de>>(from: D) -> Result<Mark, D::Error> {
    lenient(from).map(Option::unwrap_or_default)
}

#[tauri::command]
pub async fn agent_sign(app: AppHandle, mark: Mark) -> Reply<()> {
    let work = move || {
        app.state::<Store>().update(|config| config.agent_sign = mark)?;
        look::repaint(&app);
        Ok(())
    };
    spawn_blocking(work).await.map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    #[test]
    fn a_strange_mark_does_not_take_other_settings_with_it() {
        let read = |mark: &str| serde_json::from_str::<Config>(&format!(r#"{{ "always_visible": true, "agent_sign": {mark} }}"#)).unwrap();
        assert_eq!(read(r#""comet""#).agent_sign, Mark::Comet);
        for broken in [r#""hexagon""#, "7", "null", r#"{ "mark": "comet" }"#] {
            let config = read(broken);
            assert!(config.always_visible && config.agent_sign == Mark::default(), "{broken}");
        }
        assert_eq!(serde_json::from_str::<Config>("{}").unwrap().agent_sign, Mark::Buddy);
    }

    /// Strona rysuje to, co tu jest do wyboru, i w obu miejscach domyślny jest ten sam.
    #[test]
    fn the_page_draws_every_mark() {
        let page = include_str!("../ui/agent-sign.js");
        let drawn: Vec<_> = page.lines().filter_map(|line| line.strip_prefix("  [\"")?.split('"').next()).collect();
        let known: Vec<Mark> = drawn.iter().map(|name| serde_json::from_value(serde_json::json!(name)).expect(name)).collect();
        assert_eq!(known.len(), Mark::Ball as usize + 1);
        assert!(known.iter().enumerate().all(|(at, mark)| *mark as usize == at) && known[0] == Mark::default());
    }
}
