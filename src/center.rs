//! Centrum Dockyard: jedno miejsce, w którym włącza się i wyłącza każdą część programu.
//! Tych samych przełączników używają okno centrum, menu paska i asystent.

use crate::{agent, autostart, center_window, config::{Config, Store}, github, keys, limits, look, notices, openbot, spare, trash, win, Dock, Popup, Reply};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::sync::Mutex;
use tauri::{async_runtime::spawn_blocking, AppHandle, Emitter, Manager, WebviewWindow};
use windows::Win32::Foundation::HWND;

/// To, co da się włączyć i wyłączyć. Nazwy zna też ui/center.js.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Part {
    /// Własny pasek zamiast windowsowego.
    Bar,
    Shelf,
    /// Półka nie chowa się pod oknami.
    Always,
    /// Kosz na prawym końcu półki.
    Trash,
    // Bez tych czterech przyciski na pasku otwierają to, co ma Windows.
    Start,
    Search,
    Quick,
    Calendar,
    /// Siatka programów na całym ekranie. Pokazuje się tylko w stylach, które ją mają.
    Launchpad,
    /// Klawisz Win otwiera nasz Start albo Launchpad.
    Winkey,
    /// Foldery otwierają się w oknie Pliki, a nie w Eksploratorze Windows.
    Files,
    /// Win+E otwiera Pliki.
    Fileskey,
    /// Miniatury okien po najechaniu na program.
    Preview,
    Weather,
    Music,
    Github,
    Meters,
    /// Ile zostało z limitów Claude.
    Limits,
    /// OpenBot i jego agenci.
    Openbot,
    /// Dzwonek z powiadomieniami przy zegarze.
    Notices,
    Assistant,
    Autostart,
}

impl Part {
    pub const ALL: [Part; 22] = {
        use Part::*;
        [Bar, Shelf, Always, Trash, Start, Search, Quick, Calendar, Launchpad, Winkey, Files, Fileskey, Preview, Weather, Music, Github, Meters, Limits, Openbot, Notices, Assistant, Autostart]
    };

    /// Miejsce w ustawieniach. Autostart pamięta sam Windows, zobacz `autostart`.
    fn slot(self, config: &mut Config) -> Option<&mut bool> {
        let parts = &mut config.parts;
        Some(match self {
            Part::Bar => &mut config.replace_taskbar,
            Part::Shelf => &mut parts.shelf,
            Part::Always => &mut config.always_visible,
            Part::Trash => &mut parts.trash,
            Part::Start => &mut parts.start,
            Part::Search => &mut parts.search,
            Part::Quick => &mut parts.quick,
            Part::Calendar => &mut parts.calendar,
            Part::Launchpad => &mut parts.launchpad,
            Part::Winkey => &mut parts.winkey,
            Part::Files => &mut parts.files,
            Part::Fileskey => &mut parts.fileskey,
            Part::Preview => &mut parts.preview,
            Part::Weather => &mut parts.weather,
            Part::Music => &mut parts.music,
            Part::Github => &mut config.github,
            Part::Meters => &mut config.meters,
            Part::Limits => &mut parts.limits,
            Part::Openbot => &mut parts.openbot,
            Part::Notices => &mut parts.notices,
            Part::Assistant => &mut parts.assistant,
            Part::Autostart => return None,
        })
    }

    pub fn name(self) -> String {
        json!(self).as_str().unwrap_or_default().to_owned()
    }

    pub fn named(name: &str) -> Option<Self> {
        serde_json::from_value(json!(name)).ok()
    }
}

pub fn is_on(app: &AppHandle, part: Part) -> bool {
    read(app, part, &mut app.state::<Store>().get())
}

fn read(app: &AppHandle, part: Part, config: &mut Config) -> bool {
    part.slot(config).map(|on| *on).unwrap_or_else(|| autostart::is_on(app))
}

/// Wszystkie przełączniki: nazwa i czy włączone.
pub fn state(app: &AppHandle) -> Map<String, Value> {
    let mut config = app.state::<Store>().get();
    Part::ALL.map(|part| (part.name(), read(app, part, &mut config).into())).into_iter().collect()
}

/// Szybkie przełączenia idą po kolei, żeby jako ostatni rozszedł się najnowszy stan.
static TURN: Mutex<()> = Mutex::new(());

pub fn set(app: &AppHandle, part: Part, on: bool) -> Reply<()> {
    let _turn = TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if part == Part::Autostart {
        autostart::set(app, on)?;
    } else {
        app.state::<Store>().update(|config| {
            if let Some(slot) = part.slot(config) {
                *slot = on;
            }
        })?;
    }
    match part {
        Part::Github => github::switched(app),
        Part::Limits => limits::look(app),
        Part::Openbot => openbot::look(app),
        Part::Notices => notices::look(app),
        Part::Assistant => agent::switched(app, on)?,
        // Od tych dwóch zależy, gdzie stoją otwarte programy i z której strony otwierają się okienka.
        Part::Bar | Part::Shelf | Part::Launchpad => look::announce(app),
        _ => {
            keys::settle(app);
            spare::settle(app);
        }
    }
    if matches!(part, Part::Shelf | Part::Trash) {
        trash::settle(app);
    }
    app.emit("parts", state(app)).map_err(|e| e.to_string())
}

/// Okienko i duże okno Centrum.
pub const WINDOWS: [&str; 2] = ["center", center_window::LABEL];
/// Które z kolei w menu są te działy. Kolejność ustala `SECTIONS` w ui/center.js.
pub const ASSISTANT: usize = 5;
pub const WIDGETS: usize = 2;
pub const CONNECTIONS: usize = 3;

/// Otwiera Centrum w tym dziale: w dużym oknie, jeśli stoi na ekranie, a inaczej w okienku na tym monitorze.
/// `at` to miejsce w dziale, do którego strona ma się przewinąć.
/// Wołane poza wątkiem okien, bo na niego czeka.
pub fn open_at(app: &AppHandle, section: usize, at: Option<&str>, screen: Option<win::Screen>) -> Reply<()> {
    if center_window::WINDOW.is_seen() {
        spare::note(app, center_window::LABEL, json!({ "at": at }));
        return center_window::open(app, Some(section));
    }
    let (popup, label) = (Popup::Center, WINDOWS[0]);
    spare::note(app, label, json!({ "section": section, "at": at })); // dla strony, która dopiero się wczyta
    let _ = app.emit_to(label, "center-section", section);
    let open = *app.state::<Dock>().popup.lock().unwrap() == Some(popup);
    match app.get_webview_window(label).filter(|_| open) {
        Some(window) => win::activate(HWND(window.hwnd().map_err(|e| e.to_string())?.0)), // drugi raz by je zamknęło
        None => crate::show_popup(app, popup, screen, None).map_err(|e| e.to_string())?,
    }
    Ok(())
}

/// To, czego okienko ma zębatkę. Nazwy znają też `gear` w ui/gear.js i `SPOTS` w ui/center.js.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Widget {
    Music,
    Limits,
    Openbot,
    Notices,
    /// Kalendarz pod zegarem: połączone kalendarze.
    Calendar,
}

impl Widget {
    fn at(self) -> &'static str {
        match self {
            Widget::Music => "music",
            Widget::Limits => "limits",
            Widget::Openbot => "openbot",
            Widget::Notices => "notices",
            Widget::Calendar => "calendar",
        }
    }

    fn section(self) -> usize {
        match self {
            Widget::Calendar => CONNECTIONS,
            _ => WIDGETS,
        }
    }
}

/// Zębatka w okienku: od razu jego ustawienia, na tym samym monitorze.
#[tauri::command]
pub async fn widget_settings(window: WebviewWindow, widget: Widget) -> Reply<()> {
    let app = window.app_handle().clone();
    let screen = window.hwnd().ok().and_then(|h| win::screen_of(HWND(h.0)));
    spawn_blocking(move || open_at(&app, widget.section(), Some(widget.at()), screen)).await.map_err(|e| e.to_string())?
}

/// Wieści o asystencie dla jego ustawień. Osobno od `agent`, bo tam lecą też słowa i głośność, po kilkanaście razy na sekundę.
pub fn tell(app: &AppHandle, event: Value) {
    for label in WINDOWS {
        let _ = app.emit_to(label, "assistant", &event);
    }
}

/// Zmiana z jednego Centrum dla tego drugiego. Samo okno wie już o niej z odpowiedzi.
pub fn tell_other(window: &WebviewWindow, kind: &str) {
    for label in WINDOWS.into_iter().filter(|label| *label != window.label()) {
        let _ = window.app_handle().emit_to(label, "assistant", json!({ "kind": kind }));
    }
}

/// Co się nie udało w tym oknie. Logowanie i pobieranie trwają długo, więc stronę, która je zaczęła, mogła już zastąpić nowa:
/// powód czeka w notatce, a otwarta strona dowiaduje się, żeby po niego sięgnąć.
pub fn failed(window: &WebviewWindow, note: Value) {
    spare::note(window.app_handle(), window.label(), note);
    let _ = window.app_handle().emit_to(window.label(), "assistant", json!({ "kind": "trouble" }));
}

#[tauri::command]
pub async fn center_state(app: AppHandle) -> Map<String, Value> {
    state(&app)
}

#[tauri::command]
pub async fn center_set(app: AppHandle, part: Part, on: bool) -> Reply<()> {
    set(&app, part, on)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_switch_has_its_own_place() {
        for part in Part::ALL {
            let mut config = Config::default();
            let Some(slot) = part.slot(&mut config) else {
                assert_eq!(part, Part::Autostart);
                continue;
            };
            *slot = !*slot;
            let changed = Part::ALL.into_iter().filter(|other| {
                let was = other.slot(&mut Config::default()).copied();
                other.slot(&mut config).copied() != was
            });
            assert_eq!(changed.collect::<Vec<_>>(), [part]);
        }
    }

    /// Numer działu zna strona i program, a rozjechałyby się po cichu.
    #[test]
    fn sections_have_their_places_in_the_menu() {
        let page = include_str!("../ui/center.js");
        let menu = page.split_once("const SECTIONS = [").unwrap().1.split_once("\n];").unwrap().0;
        let names: Vec<_> = menu.lines().filter_map(|line| line.trim().strip_prefix("{ name: t(\"")?.split('"').next()).collect();
        assert_eq!(names, ["Wygląd", "Nakładki", "Widgety", "Połączenia", "Wentylatory", "Asystent", "Program"]);
        assert_eq!((names[ASSISTANT], names[WIDGETS], names[CONNECTIONS]), ("Asystent", "Widgety", "Połączenia"));
    }

    /// Nazwa, której strona nie zna, otworzyłaby dział, ale nie pokazała miejsca.
    #[test]
    fn the_page_knows_where_every_gear_leads() {
        let page = include_str!("../ui/center.js");
        let spots = page.split_once("const SPOTS = {").unwrap().1.split_once("\n};").unwrap().0;
        let names: Vec<_> = spots.lines().filter_map(|line| line.trim().split_once(": ").map(|(name, _)| name)).collect();
        let all = [Widget::Music, Widget::Limits, Widget::Openbot, Widget::Notices, Widget::Calendar];
        for widget in all {
            assert!(names.contains(&widget.at()), "{}", widget.at()); // strona sama prowadzi też w inne miejsca
            assert_eq!(json!(widget), widget.at());
        }
    }

    #[test]
    fn names_go_both_ways() {
        for part in Part::ALL {
            assert_eq!(Part::named(&part.name()), Some(part));
        }
        assert_eq!(Part::named("lodówka"), None);
    }
}
