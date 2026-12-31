//! Karteczki przy pasku: agent OpenBota odpowiedział, czeka na człowieka albo skończył pracę. Rysuje je `face::openbot::notice`.
//! Okno powstaje dopiero z pierwszą karteczką i nie zabiera klawiatury.

use super::{chats, is_open, name_of, talks, OpenBot};
use crate::{bar_line, config::Store, faces, middle_of, pane::Pane, pill, popups::{self, Order}, preview::Area, show_popup_about, win::{self, Screen}, Line, Popup, Reply};
use ::openbot::{server::Stage, Agent, Status};
use canvas::host::Spec;
use face::openbot::notice::{Act, Kind, Note, Notice, ROOM, WIDE, WIDTH};
use std::{rc::Rc, sync::Mutex};
use tauri::{async_runtime::spawn, AppHandle, Manager};
use windows::Win32::{
    Foundation::{HWND, RECT},
    UI::Shell::{SHQueryUserNotificationState, QUNS_ACCEPTS_NOTIFICATIONS},
};

const LABEL: &str = "openbot-notice";
/// Miejsce na wszystkie karteczki naraz, w wyspie każda z przyciskiem do odpowiedzi.
const HEIGHT: f64 = 500.0;
const MOST: usize = 3;
/// Tyle liter wystarcza na trzy wiersze.
const SHORT: usize = 220;

static NOTES: Mutex<Vec<Note>> = Mutex::new(Vec::new());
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
    let owner = app.clone();
    let spec = Spec::overlay(LABEL, words::pick("Wiadomości od agentów", "Messages from agents"), RECT { right: 400, bottom: 400, ..Default::default() });
    if faces::open(app, spec, move || Notice::new(Rc::new(move |act| popups::order(&owner, Order::Notice(act))))).is_some() {
        stand(app);
        tell(app);
    }
}

fn put(notes: &mut Vec<Note>, note: Note) {
    notes.retain(|other| other.id != note.id);
    notes.push(note);
    let extra = notes.len().saturating_sub(MOST);
    notes.drain(..extra);
}

fn tell(app: &AppHandle) {
    let notes = NOTES.lock().unwrap(); // do końca, żeby starsza lista nie przyszła po nowszej
    let list = notes.clone();
    faces::post(app, move |host| {
        let some = !list.is_empty();
        host.with::<Notice, _>(LABEL, |stage| stage.view.set(list));
        if let Some(hwnd) = host.hwnd(LABEL).filter(|_| some) {
            host.show(LABEL, true);
            win::raise(hwnd);
        }
    });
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

/// O co proszą karteczki.
pub fn take(app: &AppHandle, act: Act) {
    match act {
        Act::Open { agent, area } => {
            if let Some(pane) = Pane::of(app, LABEL) {
                spawn(async move {
                    if let Err(e) = open(&pane, agent, area.into()) {
                        eprintln!("okienko: {e}");
                    }
                });
            }
        }
        Act::Gone(number) => {
            NOTES.lock().unwrap().retain(|note| note.number != number);
            tell(app);
        }
        // Tymczasem mogła przyjść następna.
        Act::Empty if NOTES.lock().unwrap().is_empty() => faces::post(app, |host| host.show(LABEL, false)),
        Act::Empty => {}
    }
}

/// Ustawia karteczki od nowa. W wyspie wychodzą spod pigułki, a gdy urosło z niej okienko albo stoi tam wyspa asystenta,
/// ustępują mu miejsca.
pub fn stand(app: &AppHandle) {
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN.lock().unwrap(); // ostatnie wołanie widzi najnowszy układ i ma też być ostatnie w kolejce
    let (Some(hwnd), Some(screen)) = (faces::hwnd(app, LABEL), win::primary_screen()) else { return };
    let area = spot(&screen, bar_line(app, &screen), pill::is_alone(app) && !crate::agent::panes::is_seen());
    let raw = hwnd.0 as isize;
    faces::post(app, move |_| (0..2).for_each(|_| win::place(HWND(raw as _), &area))); // drugi raz, bo skala mogła się zmienić
}

/// Miejsce okna: przy pasku z prawej strony ekranu albo na środku pod pigułką.
fn spot(screen: &Screen, line: Line, middle: bool) -> RECT {
    let px = |v: f64| (v * screen.scale).round() as i32;
    let (width, height) = (px(f64::from(if middle { WIDE } else { WIDTH } + 2.0 * ROOM.w)), px(HEIGHT + 2.0 * f64::from(ROOM.h)));
    let top = match line {
        Line::Above(floor) => floor - height,
        Line::Below(ceiling) => ceiling,
    };
    let left = if middle { (screen.monitor.left + screen.monitor.right - width) / 2 } else { screen.work.right - width };
    RECT { left, top, right: left + width, bottom: top + height }
}

/// Otwiera okienko OpenBota od razu na rozmowie z tym agentem, w miejscu klikniętej karteczki (`area`).
fn open(pane: &Pane, agent: String, area: Area) -> tauri::Result<()> {
    let app = pane.app();
    // Z agentem na tym komputerze nie da się tu rozmawiać, więc okienko pokazuje listę i jest o nikim.
    let about = app.state::<OpenBot>().link.lock().unwrap().is_some().then_some(agent);
    if is_open(app) && *app.state::<OpenBot>().about.lock().unwrap() == about {
        return Ok(()); // drugie otwarcie by je zamknęło
    }
    let (screen, center) = middle_of(pane, Some(area));
    show_popup_about(app, Popup::Openbot, about, screen, center)
}

pub fn openbot_notices_state(app: AppHandle) -> bool {
    app.state::<Store>().peek(|config| config.openbot_notices)
}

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
        let side = spot(&screen, Line::Above(1360), false);
        assert_eq!((side.right, side.bottom), (2560, 1360));
        let middle = spot(&screen, Line::Below(50), true);
        assert_eq!((middle.left + middle.right, middle.top, middle.right - middle.left), (2560, 50, 486));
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
