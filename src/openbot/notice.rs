//! Karteczki przy pasku: agent OpenBota odpowiedział, czeka na człowieka albo skończył pracę. Okno powstaje dopiero
//! z pierwszą karteczką, nie zabiera klawiatury i znika, gdy długo nie jest potrzebne (`spare`).

use super::{chats, is_open, name_of, talks, OpenBot};
use crate::{bar_line, config::Store, middle_of, overlay, pill, preview::Area, show_popup_about, spare, win::{self, Screen}, Line, Popup, PopupTurn, Reply};
use ::openbot::{server::Stage, Agent, Status};
use serde::Serialize;
use std::{sync::Mutex, thread};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use windows::Win32::{
    Foundation::{HWND, RECT},
    UI::Shell::{SHQueryUserNotificationState, QUNS_ACCEPTS_NOTIFICATIONS},
};

/// Tak nazywa się też strona: ui/openbot-notice.html.
pub const LABEL: &str = "openbot-notice";
/// Miejsce na wszystkie karteczki naraz, w wyspie każda z przyciskiem do odpowiedzi.
const SIZE: (f64, f64) = (340.0, 500.0);
/// Pod pigułką karteczka jest szersza, bo da się z niej odpisać.
const WIDE: f64 = 470.0;
const MOST: usize = 3;
/// Tyle liter wystarcza na trzy wiersze.
const SHORT: usize = 220;

static NOTES: Mutex<Vec<Note>> = Mutex::new(Vec::new());
/// Wysokość wszystkich karteczek, ostatnio podana przez stronę.
static HEIGHT: Mutex<f64> = Mutex::new(0.0);

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Kind {
    Answer,
    NeedsPerson,
    Failed,
    Finished,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Note {
    /// Nowsza karteczka tego samego agenta zastępuje starszą.
    id: String,
    name: Option<String>,
    kind: Kind,
    text: Option<String>,
    number: u32,
}

/// Odpowiedź na polecenie wysłane stąd.
pub fn answered(app: &AppHandle, agent: &str, stage: &Stage) {
    let (kind, text) = match stage {
        Stage::Done(text) => (Kind::Answer, text.as_deref().map(short)),
        Stage::NeedsPerson => (Kind::NeedsPerson, None),
        Stage::Failed => (Kind::Failed, None),
        Stage::Going => return,
    };
    show(app, agent, kind, text);
}

/// Ostatnie słowa agenta, który właśnie skończył.
pub fn said(app: &AppHandle, agent: &str, text: Option<String>) {
    show(app, agent, Kind::Answer, text.as_deref().map(short));
}

pub fn finished(app: &AppHandle, agent: &str) {
    show(app, agent, Kind::Finished, None);
}

/// Porównuje dwie kolejne listy agentów.
pub fn compare(app: &AppHandle, before: &[Agent], now: &[Agent]) {
    for (id, kind) in news(before, now) {
        // Gdy widać rozmowy, zamiast „Praca skończona” lepiej pokazać, co agent powiedział.
        if !talks::is_ours(app, id) && !(kind == Kind::Finished && chats::ends(app, id)) {
            show(app, id, kind, None);
        }
    }
}

fn news<'a>(before: &[Agent], now: &'a [Agent]) -> Vec<(&'a str, Kind)> {
    let was = |id: &str| before.iter().find(|agent| agent.id == id)?.status;
    now.iter()
        .filter_map(|agent| {
            let kind = match (was(&agent.id)?, agent.status?) {
                (before, Status::NeedsPerson) if before != Status::NeedsPerson => Kind::NeedsPerson,
                (Status::Working, Status::Ready) => Kind::Finished,
                _ => return None,
            };
            Some((agent.id.as_str(), kind))
        })
        .collect()
}

/// Początek odpowiedzi jednym ciągiem, bez znaków, którymi modele oznaczają pogrubienia i nagłówki.
pub fn short(text: &str) -> String {
    let plain = text.replace(['*', '`', '#'], "");
    let line = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= SHORT { line } else { line.chars().take(SHORT).chain(['…']).collect() }
}

fn show(app: &AppHandle, agent: &str, kind: Kind, text: Option<String>) {
    static NEXT: Mutex<u32> = Mutex::new(0);
    // Otwarte okienko pokazuje to samo na żywo, a w grze i na pełnym ekranie nikt nie chce karteczek.
    if !app.state::<Store>().peek(|config| config.openbot_notices) || is_open(app) || !accepts() {
        return;
    }
    let number = {
        let mut next = NEXT.lock().unwrap();
        *next = next.wrapping_add(1);
        *next
    };
    put(&mut NOTES.lock().unwrap(), Note { id: agent.into(), name: name_of(app, agent), kind, text, number });
    let app = app.clone();
    thread::spawn(move || {
        spare::unused(&app, LABEL);
        let made = {
            let turn = app.state::<PopupTurn>();
            let _turn = turn.0.lock().unwrap();
            app.get_webview_window(LABEL).map_or_else(|| overlay(&app, LABEL, words::pick("Wiadomości od agentów", "Messages from agents"), SIZE, false).map(drop), |_| Ok(()))
        };
        match made {
            Ok(()) => tell(&app), // świeża strona i tak zapyta sama
            Err(e) => eprintln!("karteczka: {e}"),
        }
    });
}

fn put(notes: &mut Vec<Note>, note: Note) {
    notes.retain(|other| other.id != note.id);
    notes.push(note);
    let extra = notes.len().saturating_sub(MOST);
    notes.drain(..extra);
}

fn tell(app: &AppHandle) {
    let notes = NOTES.lock().unwrap().clone();
    let _ = app.emit_to(LABEL, "openbot-notes", notes);
}

/// Otwarte okienko pokazuje to samo, a karteczki by je zasłaniały.
pub fn clear(app: &AppHandle) {
    let some = !std::mem::take(&mut *NOTES.lock().unwrap()).is_empty();
    if some {
        tell(app);
    }
}

/// Windows wie, czy trwa gra, prezentacja albo film na pełnym ekranie.
fn accepts() -> bool {
    unsafe { SHQueryUserNotificationState() }.map_or(true, |state| state == QUNS_ACCEPTS_NOTIFICATIONS)
}

#[tauri::command]
pub fn openbot_notes() -> Vec<Note> {
    NOTES.lock().unwrap().clone()
}

/// Karteczka zniknęła: sama albo zamknął ją człowiek.
#[tauri::command]
pub fn openbot_note_gone(app: AppHandle, number: u32) {
    NOTES.lock().unwrap().retain(|note| note.number != number);
    tell(&app);
}

/// Strona podaje wysokość wszystkich karteczek, a zero, gdy żadnej nie ma.
#[tauri::command]
pub fn openbot_notes_shape(window: WebviewWindow, height: f64) {
    let app = window.app_handle();
    *HEIGHT.lock().unwrap() = height;
    if height > 0.0 {
        return stand(app);
    }
    if let Ok(hwnd) = window.hwnd() {
        win::set_visible(HWND(hwnd.0), false);
        spare::unused(app, LABEL);
    }
}

/// Ustawia karteczki od nowa, o ile jakieś są. W wyspie wychodzą spod pigułki, a gdy urosło z niej okienko albo stoi tam wyspa
/// asystenta, ustępują mu miejsca. Zawsze na wątku okien: wysokość trzeba czytać tam, gdzie znikające karteczki ją zerują.
pub fn stand(app: &AppHandle) {
    let here = app.clone();
    let _ = app.run_on_main_thread(move || {
        let (app, height) = (&here, *HEIGHT.lock().unwrap());
        if height <= 0.0 {
            return;
        }
        let (Some(window), Some(screen)) = (app.get_webview_window(LABEL), win::primary_screen()) else { return };
        let Ok(hwnd) = window.hwnd() else { return };
        let hwnd = HWND(hwnd.0);
        let middle = pill::is_alone(app) && !crate::island::is_seen(app);
        let (area, seen) = spot(&screen, bar_line(app, &screen), middle, height);
        win::place(hwnd, &area);
        win::clip(hwnd, &seen);
        win::raise(hwnd);
    });
}

/// Miejsce okna i to, co z niego widać: przy pasku z prawej strony ekranu albo na środku pod pigułką.
fn spot(screen: &Screen, line: Line, middle: bool, height: f64) -> (RECT, RECT) {
    let px = |v: f64| (v * screen.scale).round() as i32;
    let (width, whole) = (px(if middle { WIDE } else { SIZE.0 } + 2.0 * Popup::ROOM.0), px(SIZE.1 + 2.0 * Popup::ROOM.1));
    let height = px(height + 2.0 * Popup::ROOM.1).min(whole);
    let (top, from) = match line {
        Line::Above(floor) => (floor - whole, whole - height),
        Line::Below(ceiling) => (ceiling, 0),
    };
    let left = if middle { (screen.monitor.left + screen.monitor.right - width) / 2 } else { screen.work.right - width };
    (RECT { left, top, right: left + width, bottom: top + whole }, RECT { left: 0, top: from, right: width, bottom: from + height })
}

/// Otwiera okienko OpenBota od razu na rozmowie z tym agentem, w miejscu klikniętej karteczki (`area`).
#[tauri::command]
pub async fn openbot_show(window: WebviewWindow, agent: String, area: Area) -> Reply<()> {
    let app = window.app_handle().clone();
    // Z agentem na tym komputerze nie da się tu rozmawiać, więc okienko pokazuje listę i jest o nikim.
    let about = app.state::<OpenBot>().link.lock().unwrap().is_some().then_some(agent);
    if is_open(&app) && *app.state::<OpenBot>().about.lock().unwrap() == about {
        return Ok(()); // drugie otwarcie by je zamknęło
    }
    let (screen, center) = middle_of(&window, Some(area));
    show_popup_about(&app, Popup::Openbot, about, screen, center).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn openbot_notices_state(app: AppHandle) -> bool {
    app.state::<Store>().peek(|config| config.openbot_notices)
}

#[tauri::command]
pub fn openbot_notices_set(app: AppHandle, on: bool) -> Reply<()> {
    app.state::<Store>().update(|config| config.openbot_notices = on).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crew(states: &[Option<Status>]) -> Vec<Agent> {
        states.iter().enumerate().map(|(i, status)| Agent { id: i.to_string(), name: None, status: *status, since: None, routines: Vec::new(), unsure: false }).collect()
    }

    #[test]
    fn only_known_changes_are_news() {
        use Status::*;
        let before = crew(&[Some(Working), Some(Working), None, Some(NeedsPerson), Some(Ready), Some(Working)]);
        let now = crew(&[Some(Ready), Some(NeedsPerson), Some(NeedsPerson), Some(NeedsPerson), Some(Working), None, Some(NeedsPerson)]);
        assert_eq!(news(&before, &now), [("0", Kind::Finished), ("1", Kind::NeedsPerson)]);
        assert!(news(&[], &now).is_empty(), "pierwsza lista niczego nie zmienia");
    }

    #[test]
    fn notes_stand_at_the_side_or_under_the_pill() {
        let monitor = RECT { left: 0, top: 0, right: 2560, bottom: 1440 };
        let screen = Screen { monitor, work: RECT { top: 48, ..monitor }, scale: 1.0 };
        let (side, seen) = spot(&screen, Line::Above(1360), false, 80.0);
        assert_eq!((side.right, side.bottom, seen.bottom - seen.top), (2560, 1360, 100));
        assert_eq!(seen.bottom, side.bottom - side.top, "przy dolnym pasku widać dół okna");
        let (middle, seen) = spot(&screen, Line::Below(50), true, 80.0);
        assert_eq!((middle.left + middle.right, middle.top, seen.top), (2560, 50, 0));
        assert_eq!(f64::from(middle.right - middle.left), WIDE + 2.0 * Popup::ROOM.0);
    }

    #[test]
    fn one_note_for_an_agent_and_only_a_few() {
        let note = |id: &str, number| Note { id: id.into(), name: None, kind: Kind::Answer, text: None, number };
        let mut notes = Vec::new();
        for (id, number) in [("a", 1), ("b", 2), ("a", 3), ("c", 4), ("d", 5)] {
            put(&mut notes, note(id, number));
        }
        assert_eq!(notes.iter().map(|note| note.number).collect::<Vec<_>>(), [3, 4, 5]);
    }

    #[test]
    fn an_answer_is_shortened_to_plain_words() {
        assert_eq!(short("## Raport\n\n**Gotowe**: `a.txt`"), "Raport Gotowe: a.txt");
        assert_eq!(short(&"ż".repeat(SHORT + 9)).chars().count(), SHORT + 1);
    }
}
