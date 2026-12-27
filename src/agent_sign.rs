//! Znak asystenta: który z rysunków z ui/agent-sign.js stoi na pasku, w oknie rozmowy i na wyspie. Zamiast rysunku może
//! to być obrazek człowieka albo ikona programu z tego komputera. Obraz robi z niej strona, a mała kopia zostaje w folderze ustawień.

use crate::{
    config::{lenient, Item, Store},
    look, shell, start_icon, Reply,
};
use serde::{Deserialize, Deserializer, Serialize};
use std::{fs, io::ErrorKind, sync::Mutex};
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
    Fluff,
    Kitty,
    Antenna,
    Flicker,
    Ball,
    /// Obrazek człowieka.
    Own,
    /// Ikona innego asystenta zainstalowanego na tym komputerze.
    App,
}

impl Mark {
    /// Plik z obrazkiem. Dwa, żeby wybór programu nie zabrał obrazka człowieka.
    fn file(self) -> Option<&'static str> {
        match self {
            Mark::Own => Some("assistant.png"),
            Mark::App => Some("assistant-app.png"),
            _ => None,
        }
    }
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Picture {
    /// Rośnie z każdą zmianą obrazków, żeby strony wiedziały, kiedy wczytać je od nowa.
    pub stamp: u32,
    /// Z którego programu jest ikona.
    pub app: String,
}

/// Nieznany znak, na przykład z nowszej wersji, nie może zabrać ze sobą innych ustawień.
pub fn from_file<'de, D: Deserializer<'de>>(from: D) -> Result<Mark, D::Error> {
    lenient(from).map(Option::unwrap_or_default)
}

pub fn picture_from_file<'de, D: Deserializer<'de>>(from: D) -> Result<Picture, D::Error> {
    lenient(from).map(Option::unwrap_or_default)
}

/// Asystenci, których ikony proponujemy: słowa, z których każde wystarczy w nazwie programu, i początki jego identyfikatora.
/// Nazwa, która jest zwykłym słowem, musi się zgadzać w całości, bo „Muse” to też początek nazw programów do nut.
struct Known {
    words: &'static [&'static str],
    names: &'static [&'static str],
    ids: &'static [&'static str],
}

const KNOWN: &[Known] = &[
    Known { words: &["openbot"], names: &[], ids: &[] },
    Known { words: &["grok"], names: &[], ids: &["xai."] },
    Known { words: &[], names: &["muse", "muse spark", "meta ai"], ids: &[] },
    Known { words: &["chatgpt"], names: &[], ids: &["openai.chatgpt"] },
    Known { words: &["codex"], names: &[], ids: &["openai.codex"] },
    Known { words: &["claude"], names: &[], ids: &["claude_", "anthropic"] },
    Known { words: &["antigravity"], names: &["gemini", "google gemini"], ids: &[] },
    Known { words: &["copilot"], names: &[], ids: &["microsoft.copilot"] },
    Known { words: &["perplexity"], names: &[], ids: &[] },
    Known { words: &["deepseek"], names: &[], ids: &[] },
    Known { words: &[], names: &["le chat", "mistral", "mistral ai"], ids: &[] },
];
/// Tyle ikon mieści się w wyborze bez przewijania go w nieskończoność.
const MOST: usize = 12;
const SIZE: i32 = 96;

/// Miejsce na liście `KNOWN` albo nic, gdy to nie asystent.
fn known(item: &Item) -> Option<usize> {
    let name = item.name.trim().to_lowercase();
    let id = item.target.rsplit('\\').next().unwrap_or_default().to_lowercase();
    let words: Vec<_> = name.split(|c: char| !c.is_alphanumeric()).collect();
    KNOWN.iter().position(|one| {
        one.words.iter().any(|word| words.contains(word)) || one.names.contains(&name.as_str()) || one.ids.iter().any(|start| id.starts_with(start))
    })
}

/// Sami asystenci, w stałej kolejności, każdy program raz.
fn assistants(apps: Vec<Item>) -> Vec<Item> {
    let mut found: Vec<_> = apps.into_iter().filter_map(|item| Some((known(&item)?, item))).collect();
    found.sort_by(|(a, one), (b, other)| a.cmp(b).then_with(|| one.name.to_lowercase().cmp(&other.name.to_lowercase())));
    found.dedup_by(|(_, one), (_, other)| one.name.to_lowercase() == other.name.to_lowercase());
    found.into_iter().map(|(_, item)| item).take(MOST).collect()
}

#[derive(Serialize)]
pub struct Assistant {
    #[serde(flatten)]
    item: Item,
    icon: String,
}

/// Asystenci zainstalowani na tym komputerze razem z ikonami. Czyta je sam Windows, tak jak dla półki.
#[tauri::command]
pub async fn agent_apps() -> Reply<Vec<Assistant>> {
    let read = || {
        let apps = assistants(shell::list_apps().map_err(|e| e.message())?);
        Ok(apps.into_iter().filter(|item| shell::is_there(&item.target)).filter_map(|item| Some(Assistant { icon: shell::data_uri(&shell::icon_png(&item.target, SIZE).ok()?), item })).collect())
    };
    spawn_blocking(read).await.map_err(|e| e.to_string())?
}

fn put(app: &AppHandle, change: impl FnOnce(&mut Mark, &mut Picture)) -> Reply<()> {
    app.state::<Store>().update(|config| change(&mut config.agent_sign, &mut config.agent_picture))?;
    look::repaint(app);
    Ok(())
}

#[tauri::command]
pub async fn agent_sign(app: AppHandle, mark: Mark) -> Reply<()> {
    let work = move || {
        if mark.file().is_some_and(|name| !start_icon::file(&app, name).exists()) {
            return Err(words::pick("Najpierw wybierz obrazek.", "First choose a picture.").into());
        }
        put(&app, |sign, _| *sign = mark)
    };
    spawn_blocking(work).await.map_err(|e| e.to_string())?
}

/// Zapisuje obrazek i od razu go stawia; `source` to program, z którego jest. Bez `image` usuwa obrazek człowieka.
#[tauri::command]
pub async fn agent_own(app: AppHandle, image: Option<String>, source: Option<String>) -> Reply<()> {
    static WRITING: Mutex<()> = Mutex::new(()); // dwa szybkie wybory mogą zapisywać naraz
    let work = move || {
        let _one = WRITING.lock().unwrap();
        let mark = if source.is_some() { Mark::App } else { Mark::Own };
        let name = mark.file().unwrap();
        match &image {
            Some(image) => start_icon::keep(&app, name, image)?,
            None => fs::remove_file(start_icon::file(&app, name))
                .or_else(|e| if e.kind() == ErrorKind::NotFound { Ok(()) } else { Err(e) })
                .map_err(|e| words::say!("Nie udało się usunąć obrazka: {e}", "The picture could not be removed: {e}"))?,
        }
        put(&app, |sign, picture| settle(sign, picture, mark, image.is_some(), source))
    };
    spawn_blocking(work).await.map_err(|e| e.to_string())?
}

fn settle(sign: &mut Mark, picture: &mut Picture, mark: Mark, there: bool, source: Option<String>) {
    picture.stamp = picture.stamp.wrapping_add(1);
    if there {
        *sign = mark;
    } else if *sign == mark {
        *sign = Mark::default();
    }
    if let Some(source) = source {
        picture.app = source;
    }
}

/// Zapisany obrazek. Brak pliku i plik zepsuty to dla strony to samo: rysuje domyślny znak.
#[tauri::command]
pub async fn agent_picture(app: AppHandle, mark: Mark) -> Option<String> {
    let read = move || start_icon::kept(&app, mark.file()?).filter(|uri| start_icon::picture(uri).is_ok());
    spawn_blocking(read).await.ok().flatten()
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

    #[test]
    fn a_broken_picture_does_not_take_other_settings_with_it() {
        let read = |picture: &str| serde_json::from_str::<Config>(&format!(r#"{{ "always_visible": true, "agent_sign": "app", "agent_picture": {picture} }}"#)).unwrap();
        assert_eq!(read(r#"{ "stamp": 3, "app": "x" }"#).agent_picture, Picture { stamp: 3, app: "x".into() });
        for broken in [r#"{ "stamp": -1 }"#, r#"{ "app": 5 }"#, "7", "null", "[]"] {
            let config = read(broken);
            assert!(config.always_visible && config.agent_sign == Mark::App && config.agent_picture == Picture::default(), "{broken}");
        }
    }

    /// Strona rysuje to, co tu jest do wyboru, i w obu miejscach domyślny jest ten sam.
    #[test]
    fn the_page_draws_every_mark() {
        let page = include_str!("../ui/agent-sign.js");
        let drawn: Vec<_> = page.lines().filter_map(|line| line.strip_prefix("  [\"")?.split('"').next()).collect();
        let known: Vec<Mark> = drawn.iter().map(|name| serde_json::from_value(serde_json::json!(name)).expect(name)).collect();
        assert_eq!(known.len(), Mark::Ball as usize + 1);
        assert!(known.iter().enumerate().all(|(at, mark)| *mark as usize == at) && known[0] == Mark::default());
        assert!(page.contains(r#"const PICTURES = ["own", "app"];"#));
    }

    #[test]
    fn only_known_assistants_are_offered() {
        let item = |name: &str, id: &str| Item { name: name.into(), target: format!("{}\\{id}", shell::APPS_FOLDER) };
        let apps = vec![
            item("Notatnik", "notepad"),
            item("Claude", "Claude_abc!Claude"),
            item("ChatGPT", "OpenAI.Codex_abc!App"),
            item("Electron", "app.openbot.desktop.dev"),
            item("Grok Bot", "electron.app.Grok Bot"),
            item("OpenBot", "app.openbot.desktop"),
            item("OPENBOT", "drugi.skrot"),
            item("Muse", "Chrome._crx_abc"),
            item("MuseScore 4", "musescore"),
            item("Muse Hub", "musehub"),
            item("Gemini", "Chrome._crx_def"),
            item("Gemini Photo Cleaner", "photo"),
            item("Grokking Algorithms", "book"),
        ];
        let names: Vec<_> = assistants(apps).into_iter().map(|one| one.name).collect();
        assert_eq!(names, ["OpenBot", "Grok Bot", "Muse", "ChatGPT", "Claude", "Gemini"]);
        assert_eq!(assistants((0..40).map(|n| item(&format!("Grok {n}"), "x")).collect()).len(), MOST);
    }

    #[test]
    fn removing_a_picture_brings_the_usual_mark_back() {
        let (mut sign, mut picture) = (Mark::Comet, Picture::default());
        settle(&mut sign, &mut picture, Mark::App, true, Some("openbot".into()));
        assert_eq!((sign, &picture), (Mark::App, &Picture { stamp: 1, app: "openbot".into() }));
        settle(&mut sign, &mut picture, Mark::Own, false, None); // wybrany jest inny, więc zostaje
        assert_eq!((sign, picture.stamp), (Mark::App, 2));
        settle(&mut sign, &mut picture, Mark::Own, true, None);
        assert_eq!(sign, Mark::Own);
        settle(&mut sign, &mut picture, Mark::Own, false, None);
        assert_eq!((sign, picture), (Mark::Buddy, Picture { stamp: 4, app: "openbot".into() }));
    }

    /// Prawdziwe programy z tego komputera; niczego nie zapisuje.
    #[test]
    #[ignore]
    fn real_assistants_have_icons() {
        for one in tauri::async_runtime::block_on(agent_apps()).unwrap() {
            println!("{} | {} | {}", one.item.name, one.item.target, one.icon);
            assert!(start_icon::picture(&one.icon).is_ok(), "{}", one.item.name);
        }
    }
}
