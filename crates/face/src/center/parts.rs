//! Części programu, które się włącza i wyłącza: nazwy, opisy i znaki. Te same nazwy zna `src/center.rs`.

use crate::{bell, look::Piece, openbot::words::SIGN as BOT};
use serde::Deserialize;
use std::collections::HashMap;
use words::pick;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Part {
    Bar,
    Shelf,
    Always,
    Trash,
    Start,
    Search,
    Quick,
    Calendar,
    Launchpad,
    Winkey,
    Files,
    Fileskey,
    Preview,
    Weather,
    Music,
    Github,
    Meters,
    Limits,
    Openbot,
    Notices,
    Assistant,
    Autostart,
}

const TABLE: [(Part, &str, &str); 22] = [
    (Part::Bar, "bar", r#"<rect x="2.5" y="4" width="15" height="12" rx="2.2"/><path d="M5.5 13h2M9 13h2M12.5 13h2"/>"#),
    (Part::Shelf, "shelf", r#"<path d="M3 15.5h14"/><rect x="4" y="8.5" width="4.4" height="4.4" rx="1.2"/><rect x="11.6" y="8.5" width="4.4" height="4.4" rx="1.2"/>"#),
    (Part::Always, "always", r#"<rect x="3" y="3.5" width="11" height="8.5" rx="1.8"/><rect x="6.5" y="9.5" width="10.5" height="7" rx="1.8" fill="currentColor" stroke="none"/>"#),
    (Part::Trash, "trash", r#"<path d="M4 5.8h12M8 5.6V4.2c0-.6.4-1 1-1h2c.6 0 1 .4 1 1v1.4M5.6 6l.7 9.3c.1.9.7 1.5 1.6 1.5h4.2c.9 0 1.5-.6 1.6-1.5l.7-9.3M8.5 8.8l.2 5M11.5 8.8l-.2 5"/>"#),
    (Part::Start, "start", r#"<rect x="3.5" y="3.5" width="5.4" height="5.4" rx="1.5"/><rect x="11.1" y="3.5" width="5.4" height="5.4" rx="1.5"/><rect x="3.5" y="11.1" width="5.4" height="5.4" rx="1.5"/><rect x="11.1" y="11.1" width="5.4" height="5.4" rx="1.5"/>"#),
    (Part::Search, "search", r#"<circle cx="8.8" cy="8.8" r="5.3"/><path d="m12.8 12.8 4 4"/>"#),
    (Part::Quick, "quick", r#"<path d="M3.5 6.5h7M15 6.5h1.5M3.5 13.5H5M9.5 13.5h7"/><circle cx="12.7" cy="6.5" r="2.2"/><circle cx="7.2" cy="13.5" r="2.2"/>"#),
    (Part::Calendar, "calendar", r#"<rect x="3.2" y="4.5" width="13.6" height="12" rx="2.2"/><path d="M3.2 8.5h13.6M7 3v3M13 3v3"/>"#),
    (Part::Launchpad, "launchpad", r#"<rect x="3.4" y="3.4" width="3.4" height="3.4" rx="1"/><rect x="8.3" y="3.4" width="3.4" height="3.4" rx="1"/><rect x="13.2" y="3.4" width="3.4" height="3.4" rx="1"/><rect x="3.4" y="8.3" width="3.4" height="3.4" rx="1"/><rect x="8.3" y="8.3" width="3.4" height="3.4" rx="1"/><rect x="13.2" y="8.3" width="3.4" height="3.4" rx="1"/><rect x="3.4" y="13.2" width="3.4" height="3.4" rx="1"/><rect x="8.3" y="13.2" width="3.4" height="3.4" rx="1"/><rect x="13.2" y="13.2" width="3.4" height="3.4" rx="1"/>"#),
    (Part::Winkey, "winkey", r#"<rect x="3" y="3" width="14" height="14" rx="3.2"/><path d="M7 7h2.4v2.4H7zM10.9 7h2.4v2.4h-2.4zM7 10.9h2.4v2.4H7zM10.9 10.9h2.4v2.4h-2.4z"/>"#),
    (Part::Files, "files", r#"<path d="M3 6.2c0-1 .8-1.7 1.7-1.7h3l1.7 2h5.9c1 0 1.7.8 1.7 1.7v5.6c0 1-.8 1.7-1.7 1.7H4.7c-1 0-1.7-.8-1.7-1.7Z"/><path d="M3 9.3h14"/>"#),
    (Part::Fileskey, "fileskey", r#"<rect x="2.5" y="5" width="15" height="10" rx="2.2"/><path d="M5.5 8h.1M8.5 8h.1M11.5 8h.1M14.5 8h.1M7 12h6"/>"#),
    (Part::Preview, "preview", r#"<rect x="2.8" y="4.5" width="6.6" height="7" rx="1.5"/><rect x="10.8" y="4.5" width="6.6" height="7" rx="1.5"/><path d="M7 15.5h6"/>"#),
    (Part::Weather, "weather", r#"<path d="M6 15.5h8a3.3 3.3 0 0 0 .4-6.5 4.7 4.7 0 0 0-9-.8A3.7 3.7 0 0 0 6 15.5Z"/>"#),
    (Part::Music, "music", r#"<path d="M7.6 14.4V5.6l7-1.6v8.6"/><circle cx="5.7" cy="14.4" r="1.9"/><circle cx="12.7" cy="12.6" r="1.9"/>"#),
    (Part::Github, "github", r#"<circle cx="6" cy="5" r="1.9"/><circle cx="6" cy="15" r="1.9"/><circle cx="14" cy="7" r="1.9"/><path d="M6 6.9v6.2M14 8.9c0 2.6-3.6 2.4-7.4 4"/>"#),
    (Part::Meters, "meters", r#"<path d="M4.6 15a7 7 0 1 1 10.8 0"/><path d="m10 11 3-3.4"/>"#),
    (Part::Limits, "limits", LIMITS),
    (Part::Openbot, "openbot", BOT),
    (Part::Notices, "notices", bell::DRAWING),
    (Part::Assistant, "assistant", r#"<path d="M10 3c.6 4.2 2.8 6.4 7 7-4.2.6-6.4 2.8-7 7-.6-4.2-2.8-6.4-7-7 4.2-.6 6.4-2.8 7-7Z"/>"#),
    (Part::Autostart, "autostart", r#"<path d="M10 3v6.5"/><path d="M6 5.4a6 6 0 1 0 8 0"/>"#),
];
const LIMITS: &str = r#"<path d="M10 2.800a7.200 7.200 0 1 1-6.700 4.600"/><path d="M10 6.300a3.700 3.700 0 1 1-3.500 4.900"/>"#;

impl Part {
    pub fn all() -> impl Iterator<Item = Part> {
        TABLE.iter().map(|one| one.0)
    }
    fn row(self) -> &'static (Part, &'static str, &'static str) {
        &TABLE[self as usize]
    }
    /// Nazwa, jaką część ma w programie.
    pub fn key(self) -> &'static str {
        self.row().1
    }
    /// Środek rysunku 20 × 20.
    pub fn icon(self) -> &'static str {
        self.row().2
    }

    pub fn name(self) -> &'static str {
        match self {
            Part::Bar => pick("Pasek", "Bar"),
            Part::Shelf => pick("Półka", "Shelf"),
            Part::Always => pick("Półka na wierzchu", "Shelf on top"),
            Part::Trash => pick("Kosz", "Recycle Bin"),
            Part::Start => "Start",
            Part::Search => pick("Szukajka", "Search"),
            Part::Quick => pick("Centrum sterowania", "Control center"),
            Part::Calendar => pick("Kalendarz", "Calendar"),
            Part::Launchpad => "Launchpad",
            Part::Winkey => pick("Klawisz Windows", "Windows key"),
            Part::Files => pick("Pliki", "Files"),
            Part::Fileskey => pick("Klawisze Win+E", "Win+E keys"),
            Part::Preview => pick("Podgląd okien", "Window previews"),
            Part::Weather => pick("Pogoda", "Weather"),
            Part::Music => pick("Muzyka", "Music"),
            Part::Github => "GitHub",
            Part::Meters => pick("Obciążenie", "Load"),
            Part::Limits => pick("Limity", "Limits"),
            Part::Openbot => "OpenBot",
            Part::Notices => pick("Powiadomienia", "Notifications"),
            Part::Assistant => pick("Asystent", "Assistant"),
            Part::Autostart => pick("Autostart", "Start with Windows"),
        }
    }

    /// Co znaczy włączona albo wyłączona.
    pub fn about(self, on: bool) -> &'static str {
        let (yes, no) = match self {
            Part::Bar => (pick("Zamiast paska Windows", "Instead of the Windows bar"), pick("Działa pasek Windows", "The Windows bar works")),
            Part::Shelf => (pick("Skróty zawsze pod ręką", "Shortcuts always at hand"), pick("Schowana", "Hidden")),
            Part::Always => (pick("Nie chowa się pod oknami", "Stays above windows"), pick("Chowa się pod oknami", "Hides under windows")),
            Part::Trash => (pick("Na prawym końcu półki", "At the right end of the shelf"), pick("Nie ma go na półce", "Not on the shelf")),
            Part::Start => (pick("Menu od Dockyard", "Dockyard's menu"), pick("Menu z Windows", "Windows menu")),
            Part::Search => (pick("Szukanie od Dockyard", "Searching from Dockyard"), pick("Szukanie z Windows", "Searching from Windows")),
            Part::Quick => (pick("Dźwięk, mikrofon, sieć", "Sound, microphone, network"), pick("Panel z Windows", "Windows panel")),
            Part::Calendar => (pick("Miesiąc pod zegarem", "Month under the clock"), pick("Kalendarz z Windows", "Windows calendar")),
            Part::Launchpad => (pick("Siatka programów w stylu macOS", "Grid of programs in the macOS style"), pick("Wyłączony", "Off")),
            Part::Winkey => (pick("Otwiera menu od Dockyard", "Opens Dockyard's menu"), pick("Otwiera menu z Windows", "Opens the Windows menu")),
            Part::Files => (pick("Foldery w oknie Dockyard", "Folders in a Dockyard window"), pick("Foldery w Eksploratorze", "Folders in File Explorer")),
            Part::Fileskey => (pick("Otwierają Pliki", "Open Files"), pick("Otwierają Eksplorator", "Open File Explorer")),
            Part::Preview => (pick("Miniatury przy pasku", "Thumbnails by the bar"), pick("Bez miniatur", "No thumbnails")),
            Part::Weather => (pick("Widoczna na pasku", "Shown on the bar"), pick("Schowana", "Hidden")),
            Part::Music => (pick("Utwór i sterowanie", "Track and controls"), pick("Schowana", "Hidden")),
            Part::Github => (pick("Zmiany w repozytoriach", "Changes in repositories"), pick("Schowany", "Hidden")),
            Part::Meters => (pick("Procesor, pamięć, dysk", "Processor, memory, disk"), pick("W ukrytych ikonach", "In hidden icons")),
            Part::Limits => (pick("Claude, Codex i Gemini", "Claude, Codex and Gemini"), pick("Schowane", "Hidden")),
            Part::Openbot => (pick("Agenci i ich zadania", "Agents and their routines"), pick("Schowany", "Hidden")),
            Part::Notices => (pick("Dzwonek przy zegarze", "A bell next to the clock"), pick("Bez dzwonka", "No bell")),
            Part::Assistant => (pick("Rozmowa i sterowanie", "Talk and control"), pick("Nie słucha i nie działa", "Not listening or working")),
            Part::Autostart => (pick("Rusza razem z Windows", "Starts with Windows"), pick("Uruchamiasz ręcznie", "You start it yourself")),
        };
        if on { yes } else { no }
    }

    /// Część, bez której przełącznik na razie nic nie zmienia.
    pub fn needs(self) -> Option<Part> {
        match self {
            Part::Bar | Part::Shelf | Part::Files | Part::Assistant | Part::Autostart => None,
            Part::Always | Part::Trash => Some(Part::Shelf),
            Part::Fileskey => Some(Part::Files),
            _ => Some(Part::Bar),
        }
    }

    /// Element paska, za którym stoi ten przełącznik.
    pub fn of(piece: Piece) -> Option<Part> {
        Some(match piece {
            Piece::Start => Part::Start,
            Piece::Search => Part::Search,
            Piece::Assistant => Part::Assistant,
            Piece::Apps => Part::Preview,
            Piece::Weather => Part::Weather,
            Piece::Music => Part::Music,
            Piece::Github => Part::Github,
            Piece::Meters => Part::Meters,
            Piece::Limits => Part::Limits,
            Piece::Openbot => Part::Openbot,
            Piece::Status => Part::Quick,
            Piece::Notices => Part::Notices,
            Piece::Clock => Part::Calendar,
            Piece::Tray | Piece::Title | Piece::Desktop => return None,
        })
    }
}

/// Które części są włączone (`center_state`, zdarzenie `parts`).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Parts(HashMap<Part, bool>);

impl Parts {
    /// Nieznanych nazw nie bierze: nowszy program może mieć ich więcej.
    pub fn read(all: &serde_json::Value) -> Self {
        Parts(Part::all().filter_map(|part| Some((part, all.get(part.key())?.as_bool()?))).collect())
    }
    /// Zanim program odpowie, wszystko uchodzi za włączone.
    pub fn on(&self, part: Part) -> bool {
        self.0.get(&part).copied().unwrap_or(true)
    }
    /// `None`: jeszcze nie wiadomo.
    pub fn get(&self, part: Part) -> Option<bool> {
        self.0.get(&part).copied()
    }
    pub fn set(&mut self, part: Part, on: bool) {
        self.0.insert(part, on);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_has_its_row_and_its_name_in_the_program() {
        for part in Part::all() {
            assert_eq!(serde_json::from_value::<Part>(part.key().into()).unwrap(), part);
            assert_eq!(part.row().0, part, "kolejność w tabeli");
        }
        assert_eq!(Part::all().count(), 22);
    }

    #[test]
    fn a_state_is_read_and_a_missing_part_counts_as_on() {
        let parts = Parts::read(&serde_json::json!({ "bar": true, "shelf": false, "future": true }));
        assert_eq!((parts.get(Part::Bar), parts.on(Part::Shelf), parts.get(Part::Music), parts.on(Part::Music)), (Some(true), false, None, true));
    }
}
