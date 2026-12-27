//! Narzędzia asystenta: sterowanie oknami z crate `desktop` i do tego sam Dockyard.

use crate::{agent::Agent, center::{self, Part}, center_window, computer, consent::{self, Weight}, file_orders, look, music, pins, publish, shell, show_popup, store_place, weather, Item, Located, Popup, Store};
use agent_api::{Host, Output, Tool, Toolbox};
use desktop::Desktop;
use serde_json::{json, Value};
use std::{
    path::Path,
    sync::{Arc, Mutex, MutexGuard, OnceLock, TryLockError},
    thread,
    time::Duration,
};
use tauri::{AppHandle, Manager};

const NAME: &str = "dockyard";
const UNANSWERED: &str = "A question about consent is waiting on the user's screen and nothing else can be clicked until then. \
    Tell the user to answer it by clicking, and then to repeat this request.";
const WRONG_ORDER: &str = "Use play, pause, next, previous or open in \"what\". To play a given song, artist or video, call \
    {\"do\":\"music\",\"what\":\"play\",\"query\":\"Queen Bohemian Rhapsody\"}.";

pub struct Tools {
    app: AppHandle,
    desktop: Desktop,
    /// Klika zawsze jeden: model i Dockyard mogą pracować naraz, ale mysz i aktywne okno są wspólne.
    turn: Mutex<()>,
    /// Osobne sterowanie dla zadań Dockyard: model pamięta okno, w którym pracuje, i nie może nagle trafić do innego.
    alone: OnceLock<Desktop>,
}

impl Tools {
    pub fn new(app: AppHandle, desktop: Desktop) -> Self {
        Self { app, desktop, turn: Default::default(), alone: OnceLock::new() }
    }

    /// Wykonuje polecenie dla paska bez modelu, być może w trakcie jego pracy.
    pub fn alone(&self, args: &Value, host: &dyn Host) -> Output {
        if self.alone.get().is_none() {
            match Desktop::new() {
                Ok(desktop) => drop(self.alone.set(desktop)),
                Err(e) => return Output::error(e.message()),
            }
        }
        let desktop = self.alone.get().unwrap_or(&self.desktop);
        self.own(desktop, args, host)
    }

    fn own(&self, desktop: &Desktop, args: &Value, host: &dyn Host) -> Output {
        // Tylko szukanie utworu klika; pauza nie ma na co czekać.
        let clicks = args["do"] == "music" && !args["query"].is_null();
        // Pytania nie omijamy: po zgodzie tamto kliknięcie trafiłoby w okno, które właśnie otworzyliśmy.
        let asking = || self.app.try_state::<Arc<Agent>>().is_some_and(|agent| agent.asking());
        let turn = clicks.then(|| self.turn(host, &asking));
        if matches!(turn, Some(None)) && !host.stopped() {
            return Output::error(UNANSWERED);
        }
        match host.stopped() {
            true => Output::error("Stopped by the user."),
            false => self.run(desktop, args, host).map_or_else(Output::error, Output::text),
        }
    }

    /// Czeka na swoją kolej; `None`, gdy ktoś w tym czasie to zatrzymał albo nie ma po co czekać.
    fn turn(&self, host: &dyn Host, futile: &dyn Fn() -> bool) -> Option<MutexGuard<'_, ()>> {
        loop {
            match self.turn.try_lock() {
                Ok(turn) => return Some(turn),
                Err(TryLockError::Poisoned(turn)) => return Some(turn.into_inner()),
                Err(TryLockError::WouldBlock) if host.stopped() || futile() => return None,
                Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(30)),
            }
        }
    }

    fn run(&self, desktop: &Desktop, args: &Value, host: &dyn Host) -> Result<String, String> {
        let what = args["what"].as_str().unwrap_or_default().trim();
        let store = self.app.state::<Store>();
        match args["do"].as_str().unwrap_or("state") {
            "state" => Ok(self.state()),
            "add" => {
                host.step(&words::say!("Dodaję „{what}” na półkę", "Adding “{what}” to the shelf"));
                let item = find_item(what)?;
                let name = item.name.clone();
                if !store.get().items.iter().any(|i| i.target == item.target) {
                    publish(&self.app, store.update(|c| c.items.push(item))?);
                }
                Ok(format!("\"{name}\" is on the shelf."))
            }
            "remove" => {
                let item = named(&programs(store.get().items), what)?;
                host.step(&words::say!("Zdejmuję „{}” z półki", "Removing “{}” from the shelf", item.name));
                crate::drop_item(&self.app, &item.target)?;
                Ok(format!("Removed \"{}\" from the shelf.", item.name))
            }
            "order" => {
                host.step(words::pick("Układam półkę", "Arranging the shelf"));
                let items = programs(store.get().items);
                let names = args["names"].as_array().ok_or("Give the item names in \"names\".")?;
                let wanted: Vec<String> = names
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|name| named(&items, name).map(|item| item.target))
                    .collect::<Result<_, _>>()?;
                let wanted = store.peek(|config| pins::around_gaps(config, &wanted));
                crate::reorder(self.app.clone(), wanted)?;
                Ok(self.state())
            }
            "show" => {
                let shown = shown(what).ok_or_else(|| format!("Use one of: {SHOWN}."))?;
                host.step(match shown {
                    Shown::Center => words::pick("Otwieram Centrum Dockyard", "Opening Dockyard Center"),
                    _ => words::pick("Otwieram okienko", "Opening a pop-up"),
                });
                match shown {
                    Shown::Assistant => {
                        crate::agent::awake(&self.app)?;
                        let agent = self.app.state::<Arc<Agent>>();
                        agent.show(None, false).map_err(|e| e.to_string())?;
                    }
                    Shown::Center => center_window::open(&self.app, None)?,
                    Shown::Popup(popup) => show_popup(&self.app, popup, None, None).map_err(|e| e.to_string())?,
                }
                Ok("Shown.".into())
            }
            "music" => {
                let text = |name: &str| args[name].as_str().map(str::trim).filter(|text| !text.is_empty());
                if let Some(query) = text("query").filter(|_| matches!(what, "" | "play" | "open")) {
                    return music::play_song(&self.app, desktop, query, text("with"), host);
                }
                let order = match what {
                    "play" => (words::pick("Puszczam muzykę", "Playing music"), music::Press::Play),
                    "pause" => (words::pick("Wstrzymuję muzykę", "Pausing music"), music::Press::Pause),
                    "next" => (words::pick("Następny utwór", "Next track"), music::Press::Next),
                    "previous" => (words::pick("Poprzedni utwór", "Previous track"), music::Press::Previous),
                    "open" => {
                        host.step(words::pick("Otwieram YouTube Music", "Opening YouTube Music"));
                        music::open_chosen(&self.app)?;
                        return Ok(format!("YouTube Music is open. {}", music::now(&self.app)));
                    }
                    "" => return Ok(music::now(&self.app)),
                    _ => return Err(WRONG_ORDER.into()),
                };
                host.step(order.0);
                music::order(&self.app, order.1, &|| host.stopped())
            }
            "weather" => {
                host.step(words::pick("Zmieniam miejsce pogody", "Changing the weather place"));
                let place = match what {
                    "here" | "" => weather::locate(&self.app.state::<Located>())?,
                    town => weather::search(town)?.into_iter().next().ok_or("No such town.")?,
                };
                let name = place.name.clone();
                store_place(&self.app, place)?;
                Ok(format!("Weather is now shown for {name}."))
            }
            "style" if what.trim().is_empty() => Ok(self.state()),
            "style" => {
                host.step(words::pick("Zmieniam styl", "Changing the style"));
                let choice = look::shelf(&self.app).named(what).map_err(|names| format!("There is no such style. There is: {names}"))?;
                look::choose(&self.app, choice)?;
                Ok(self.state())
            }
            order @ ("on" | "off") => {
                let part = Part::named(what).filter(|part| *part != Part::Assistant);
                let part = part.ok_or_else(|| format!("Use one of: {}.", parts().join(", ")))?;
                host.step(words::pick("Zmieniam ustawienia paska", "Changing the bar settings"));
                center::set(&self.app, part, order == "on")?;
                Ok(self.state())
            }
            other => Err(format!("Unknown \"do\": {other}")),
        }
    }

    fn state(&self) -> String {
        let config = self.app.state::<Store>().get();
        let names: Vec<&str> = config.items.iter().map(|i| if pins::is_gap(&i.target) { "|" } else { i.name.as_str() }).collect();
        let place = config.place.as_ref().map_or("not set".into(), |p| p.name.clone());
        format!(
            "Shelf, left to right: {}\nStyle: {}\nWeather place: {place}\nSwitched on: {}\nSwitched off: {}",
            if names.is_empty() { "empty".into() } else { names.join(", ") },
            config.look.style().name,
            self.switched(true),
            self.switched(false),
        )
    }

    fn switched(&self, on: bool) -> String {
        let state = center::state(&self.app);
        let some: Vec<String> = parts().into_iter().filter(|name| state[name] == on).collect();
        if some.is_empty() { "nothing".into() } else { some.join(", ") }
    }
}

/// Pytanie, które przed tym poleceniem dostaje człowiek, gdy zleca je obcy program. Nasz asystent robi to od ręki.
fn strange(name: &str, args: &Value) -> Option<String> {
    let text = match (name, args["do"].as_str()) {
        ("windows", Some("close_all")) => words::pick("Zamknąć otwarte okna?", "Close the open windows?"),
        ("windows", Some("minimize_all")) => words::pick("Zminimalizować otwarte okna?", "Minimise the open windows?"),
        ("screenshot", _) if args["save"] == true => words::pick("Zapisać zrzut ekranu w folderze Obrazy?", "Save a screenshot in the Pictures folder?"),
        _ => return None,
    };
    Some(text.into())
}

/// Co może przełączać asystent. Siebie nie, bo wyłączenie urwałoby rozmowę w połowie polecenia.
fn parts() -> Vec<String> {
    Part::ALL.into_iter().filter(|part| *part != Part::Assistant).map(Part::name).collect()
}

/// Czy chodzi o samo YouTube Music, a nie o konkretny utwór czy stronę w nim.
fn is_music(what: &str) -> bool {
    let what = what.trim().to_lowercase();
    let page = what.trim_start_matches("https://").trim_end_matches('/');
    let name: String = what.chars().filter(|c| c.is_alphanumeric()).collect();
    page == "music.youtube.com" || ["youtubemusic", "ytmusic", "aeri", "ytmrs"].contains(&name.as_str())
}

/// Półka bez separatorów. Je stawia i przesuwa tylko człowiek.
fn programs(items: Vec<Item>) -> Vec<Item> {
    items.into_iter().filter(|item| !pins::is_gap(&item.target)).collect()
}

/// Pozycja, której nazwa jest taka jak podana albo ją zawiera.
fn named(items: &[Item], name: &str) -> Result<Item, String> {
    let wanted = name.trim().to_lowercase();
    let exact = items.iter().find(|i| i.name.to_lowercase() == wanted);
    exact
        .or_else(|| items.iter().find(|i| !wanted.is_empty() && i.name.to_lowercase().contains(&wanted)))
        .cloned()
        .ok_or_else(|| {
            let names: Vec<&str> = items.iter().map(|i| i.name.as_str()).take(30).collect();
            format!("Nothing is called \"{name}\". There is: {}", names.join(", "))
        })
}

/// Program z menu Start po nazwie albo plik lub folder po pełnej ścieżce.
fn find_item(what: &str) -> Result<Item, String> {
    // Samo sprawdzenie takiej ścieżki logowałoby się na cudzy serwer.
    if what.replace('/', r"\").starts_with(r"\\") {
        return Err("Network paths cannot be added this way. The user can drag the item onto the shelf.".into());
    }
    let path = Path::new(what);
    if path.is_absolute() && path.exists() {
        let name = path.file_stem().unwrap_or(path.as_os_str()).to_string_lossy().into_owned();
        return Ok(Item { name, target: what.into() });
    }
    named(&shell::list_apps().map_err(|e| e.message())?, what)
}

impl Toolbox for Tools {
    fn tools(&self) -> Vec<Tool> {
        let mut tools = self.desktop.tools();
        tools.push(Tool {
            name: NAME,
            description: "Control Dockyard, the user's own taskbar: the shelf of pinned apps above it, its popups, \
                music playback, the weather place and settings. \
                To play any song, artist or video the user names, call it once with \
                {\"do\":\"music\",\"what\":\"play\",\"query\":\"Queen Bohemian Rhapsody\"}: it finds it, starts it in the user's \
                own browser and returns what is really playing.",
            schema: json!({
                "type": "object",
                "properties": {
                    "do": {
                        "type": "string",
                        "enum": ["state", "add", "remove", "order", "show", "music", "weather", "style", "on", "off"],
                        // Czyta to model, bez tłumaczenia od tego miejsca
                        "description": "state: list the shelf (“|” is a separator line, not an app; only the user adds or moves those) and settings; add/remove: pin or unpin `what`; \
                            order: arrange the shelf by `names`; show: open the popup or window `what`; \
                            music: play, pause, next, previous or open the user's YouTube Music (`what`), play with `query` finds and starts that song or video; without `what` tells what is playing; \
                            weather: town in `what`, or \"here\" for the user's location; \
                            style: switch the look of the bar to `what`, e.g. Dockyard (bar at the bottom) or macOS (thin bar at the top and a dock), or the user's own by name; \
                            on/off: switch a part in `what`: bar (the whole custom taskbar; off brings the Windows one back), \
                            shelf, always (keep the shelf over windows), trash (the Recycle Bin at the right end of the shelf; only shows or hides it, never empties it), start, search, quick (Centrum sterowania: sound, microphone, Wi-Fi, \
                            brightness), calendar (off: the Windows version opens instead), launchpad (full-screen grid of apps in the macOS style), \
                            winkey (the Windows key opens our menu), files (folders open in our own Pliki window), fileskey (Win+E opens it too), preview (window thumbnails), weather, music, github, meters, limits (how much of the Claude, Codex and Gemini plans is used), openbot (whether the OpenBot app is running, the agents that allow local scripts, what each of them is doing now and their next routine, or the agents of a server connected in Dockyard Center; only shows, never controls it) \
                            (widgets on the bar), autostart"
                        // bez tłumaczenia do tego miejsca
                    },
                    "what": {
                        "type": "string",
                        "description": format!("App name or full path; to show: {SHOWN}; a music command; a town; or a part to switch")
                    },
                    "query": {
                        "type": "string",
                        "description": "music: what to play, in the user's words: title, artist or both. Ordinary control of \
                            the user's own player, like pressing play"
                    },
                    "with": { "type": "string", "description": "music with `query`: browser, only if the user named one, e.g. \"Brave\"" },
                    "names": { "type": "array", "items": { "type": "string" } }
                },
                "required": ["do"]
            }),
            read_only: false,
        });
        tools.extend([computer::tool(), file_orders::tool()]);
        tools
    }

    fn call(&self, name: &str, args: &Value, host: &dyn Host) -> Output {
        // Człowiek wybrał, w czym ma się otwierać YouTube Music, i to samo dostaje, gdy poprosi o to asystenta.
        let plain = ["with", "then", "profile"].iter().all(|key| args[*key].is_null());
        let music = name == "open" && plain && is_music(args["what"].as_str().unwrap_or_default());
        if name != NAME && !music {
            let reads = self.desktop.tools().iter().any(|tool| tool.name == name && tool.read_only);
            // Własne narzędzia nie klikają, ale pytają, a w okno z pytaniem nikt w tym czasie nie może kliknąć.
            let mut turn = (!reads).then(|| self.turn(host, &|| false));
            return match name {
                computer::NAME => computer::call(&self.app, args, host),
                file_orders::NAME => file_orders::call(&self.app, args, host, &mut || drop(turn.take())),
                _ => match strange(name, args) {
                    Some(question) => match consent::ask(Weight::Ordinary, &question, host) {
                        Ok(()) => self.desktop.call(name, args, host),
                        Err(why) => Output::error(why),
                    },
                    None => self.desktop.call(name, args, host),
                },
            };
        }
        let args = if music { &json!({ "do": "music", "what": "open" }) } else { args };
        self.own(&self.desktop, args, host)
    }
}

/// To, co otwiera `show`. Czyta to model, a test sprawdza, czy każda z tych nazw naprawdę coś otwiera.
const SHOWN: &str = "start, search, launchpad, weather, calendar, github, limits, openbot, center (Dockyard Center: all switches in one window), assistant";

enum Shown {
    Assistant,
    Center,
    Popup(Popup),
}

fn shown(what: &str) -> Option<Shown> {
    match what {
        "assistant" => Some(Shown::Assistant),
        "center" => Some(Shown::Center),
        _ => serde_json::from_value(json!(what))
            .ok()
            .filter(|popup| *popup != Popup::Notices) // powiadomienia są prywatne, więc asystent nie ma do nich drogi
            .map(Shown::Popup),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_the_tool_offers_to_show_can_be_shown() {
        for name in SHOWN.split(", ").map(|name| name.split(" (").next().unwrap()) {
            assert!(shown(name).is_some(), "{name}");
        }
        assert!(matches!(shown("center"), Some(Shown::Center)));
        for name in ["notices", "", "lodówka"] {
            assert!(shown(name).is_none(), "{name}");
        }
    }

    #[test]
    fn youtube_music_is_told_apart_from_songs_and_youtube() {
        for what in ["YouTube Music", "yt music", "Youtube  music", "ytm-rs", "Aeri", "https://music.youtube.com/"] {
            assert!(is_music(what), "{what}");
        }
        for what in ["YouTube", "https://www.youtube.com", "https://music.youtube.com/watch?v=x", "muzyka", "", "Music"] {
            assert!(!is_music(what), "{what}");
        }
    }

    #[test]
    fn strangers_are_asked_about_all_windows_and_saved_pictures() {
        for (name, args, asks) in [
            ("windows", json!({ "do": "close_all" }), true),
            ("windows", json!({ "do": "minimize_all", "except": ["Word"] }), true),
            ("windows", json!({ "do": "list" }), false),
            ("windows", json!({}), false),
            ("screenshot", json!({ "save": true }), true),
            ("screenshot", json!({ "save": false }), false),
            ("screenshot", json!({}), false),
            ("act", json!({ "do": "close_all" }), false),
        ] {
            assert_eq!(strange(name, &args).is_some(), asks, "{name} {args}");
        }
    }

    #[test]
    fn separators_are_not_programs() {
        let item = |name: &str, target: &str| Item { name: name.into(), target: target.into() };
        let items = programs(vec![item("Notatnik", "a"), item("Separator", "dockyard:gap:1"), item("Kod", "b")]);
        assert_eq!(items.iter().map(|item| item.name.as_str()).collect::<Vec<_>>(), ["Notatnik", "Kod"]);
        assert!(named(&items, "separator").is_err());
    }

    #[test]
    fn exact_name_wins_over_a_part() {
        let item = |name: &str| Item { name: name.into(), target: format!("cel {name}") };
        let items = [item("Discord Canary"), item("Discord"), item("Notatnik")];
        assert_eq!(named(&items, "discord").unwrap().name, "Discord");
        assert_eq!(named(&items, "canary").unwrap().name, "Discord Canary");
        assert!(named(&items, "").is_err());
        assert!(named(&items, "Paint").err().unwrap().contains("Notatnik"));
    }
}
