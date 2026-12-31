//! Okna asystenta: rozmowa, wyspa u góry ekranu, która zastępuje ją, gdy jest schowana, poświata spływająca od górnej
//! krawędzi i krąg w miejscu, które asystent właśnie klika. O tym, co widać na wyspie i kiedy, decyduje jej widok.
//! Powstają przy pierwszej potrzebie i zostają: schowane nie trzymają żadnego obrazu, a słyszą wszystko, co się dzieje.

use super::{agent, agent_answer, agent_reset, agent_send, agent_state, agent_stop, assistant_settings, toggle_assistant, Agent, LABEL};
use crate::{
    bar_line,
    bars::to,
    faces,
    pane::Pane,
    popup_area,
    popups::{self, Order},
    tip,
    voice::{voice_dictate, voice_state, voice_talk},
    win::{self, Screen},
    Line, Popup, Side,
};
use canvas::{
    host::{Host, Spec},
    stage::{Cx, Stage, View},
};
use face::{
    assistant::{
        self,
        aura::{Aura, Glow},
        event::Event,
        island::{self, Island},
        touch::Touch,
        Assistant,
    },
    popup::Popup as _,
};
use serde_json::Value;
use std::{
    rc::Rc,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc,
    },
};
use tauri::{async_runtime::spawn, AppHandle, Manager};
use windows::Win32::Foundation::{HWND, POINT, RECT};

const ISLAND: &str = "island";
const TOUCH: &str = "touch";
const AURA: &str = "aura";
/// Karta rozmowy i największa wyspa.
const TALK: (f64, f64) = (400.0, 720.0);
const SIZE: (f64, f64) = (340.0, 350.0);
/// Poświata zajmuje tyle szerokości ekranu, ale nie więcej niż tyle pikseli.
const GLOW: (f64, f64, f64) = (0.7, 1500.0, 240.0);
/// Bok kwadratowego okna z kręgiem.
const RING: f64 = 72.0;

/// Czy wyspa jest teraz na ekranie. Okno chowa się i pokazuje z opóźnieniem, więc nie ma co go o to pytać.
static SEEN: AtomicBool = AtomicBool::new(false);

pub fn is_seen() -> bool {
    SEEN.load(Relaxed)
}

/// Ekran, na którym asystent pokazuje się sam. Próby mają swój, z dala od prawdziwych.
fn stage() -> Option<Screen> {
    if cfg!(test) {
        let monitor = RECT { left: -20000, top: -20000, right: -18080, bottom: -18920 };
        return Some(Screen { monitor, work: monitor, scale: 1.0 });
    }
    win::primary_screen()
}

fn spec(label: &str, title: &str) -> Spec {
    Spec::overlay(label, title, win::AWAY)
}

/* ---- rozmowa ---- */

/// Okno rozmowy. Nowe wczytuje to, co już w niej jest.
pub fn talk(app: &AppHandle) -> Option<HWND> {
    if let Some(hwnd) = faces::hwnd(app, LABEL) {
        return Some(hwnd);
    }
    let owner = app.clone();
    let spec = Spec { quiet: false, ..spec(LABEL, words::pick("Asystent", "Assistant")) };
    let hwnd = faces::open(app, spec, move || Assistant::new(Rc::new(move |act| popups::order(&owner, Order::Assistant(act)))))?;
    load(app);
    Some(hwnd)
}

fn load(app: &AppHandle) {
    if let Some(state) = to(&agent_state(app.clone())) {
        say(app, move |view, cx| view.load(state, cx));
    }
}

fn say(app: &AppHandle, work: impl FnOnce(&mut Assistant, &mut Cx) + Send + 'static) {
    faces::post(app, move |host| put(host, LABEL, work));
}

fn put<V: View>(host: &mut Host, label: &str, work: impl FnOnce(&mut V, &mut Cx)) {
    host.with(label, |stage: &mut Stage<V>| work(&mut stage.view, &mut stage.cx));
}

/// Stawia okno przy pasku na tym monitorze.
pub fn settle(app: &AppHandle, hwnd: HWND, screen: &Screen) {
    let area = popup_area(screen, TALK, Side::Right, bar_line(app, screen));
    // Na monitorze o innej skali Windows sam zmienia rozmiar przenoszonego okna, stąd drugi raz.
    win::place(hwnd, &area);
    win::place(hwnd, &area);
}

/// Okno stoi już na miejscu, więc karta może się pojawić. Klawiaturę daje mu dopiero ten, kto woła.
pub fn appear(app: &AppHandle) {
    let title = words::pick("Asystent", "Assistant"); // język mógł się zmienić
    faces::ask(app, move |host| {
        put(host, LABEL, |view: &mut Assistant, cx| {
            view.frame().open(None, cx);
            view.opened(cx);
        });
        if let Some(hwnd) = host.hwnd(LABEL) {
            win::set_title(hwnd, title);
        }
        host.show(LABEL, true);
    });
}

/// Karta gaśnie. Samo okno schowa `put_away`.
pub fn vanish(app: &AppHandle) {
    tip::hide(app);
    say(app, |view, cx| {
        view.frame().close(cx);
        view.closed(cx);
    });
}

pub fn put_away(app: &AppHandle) {
    faces::post(app, |host| host.show(LABEL, false));
}

pub fn take(app: &AppHandle, act: assistant::Act) {
    use assistant::Act;
    let app = app.clone();
    match act {
        Act::Send(text) => drop(spawn(async move {
            if agent_send(app.clone(), text.clone()).await.is_err() {
                say(&app, move |view, cx| view.unsent(&text, cx)); // powód pokazało już zdarzenie
            }
        })),
        Act::Stop => drop(spawn(agent_stop(app))),
        Act::Reset => drop(spawn(agent_reset(app))),
        Act::Answer { id, yes } => agent_answer(app, id, yes),
        Act::State => load(&app),
        Act::Speech => drop(spawn(async move {
            let speech = voice_state(app.clone()).await.ok().and_then(|state| to(&state));
            say(&app, move |view, cx| view.speech(speech, cx));
        })),
        Act::Talk(on) => drop(spawn(async move { heard(&app, voice_talk(app.clone(), on).await) })),
        Act::Dictate { on, keep } => drop(spawn(async move { heard(&app, voice_dictate(app.clone(), on, Some(keep)).await) })),
        Act::Settings { voice } => drop(spawn(async move {
            if let Err(why) = assistant_settings(app.clone(), Some(voice)).await {
                say(&app, move |view, cx| view.trouble(why, cx));
            }
        })),
        Act::Close => agent(&app).hide(),
    }
}

fn heard(app: &AppHandle, done: Result<(), String>) {
    if let Err(why) = done {
        say(app, move |view, cx| view.unheard(why, cx));
    }
}

/* ---- zdarzenia ---- */

/// Zdarzenie rozmowy dla wszystkich okien. Nie czeka, więc wolno je wołać spod każdej blokady.
pub fn hear(app: &AppHandle, event: &Value) {
    let Some(event) = to::<Event>(event) else { return };
    let owner = app.clone();
    faces::post(app, move |host| {
        // Wyspa powstaje dopiero wtedy, gdy ma co pokazać.
        let starts = match &event {
            Event::User { .. } | Event::Step { .. } | Event::Text { .. } | Event::Outside { on: true, .. } => true,
            Event::Voice(voice) => voice.phase.talks(),
            _ => false,
        };
        if starts && host.hwnd(ISLAND).is_none() {
            make_island(&owner, host);
        }
        put(host, LABEL, |view: &mut Assistant, cx| view.hear(event.clone(), cx));
        put(host, AURA, |view: &mut Aura, cx| view.hear(&event, cx));
        put(host, ISLAND, |view: &mut Island, cx| view.hear(event, cx));
    });
}

/* ---- wyspa i poświata ---- */

fn make_island(app: &AppHandle, host: &mut Host) {
    let owner = app.clone();
    faces::build(app, host, spec(ISLAND, words::pick("Wyspa asystenta", "Assistant's island")), move || Island::new(Rc::new(move |act| popups::order(&owner, Order::Island(act)))));
    let shown = app.try_state::<Arc<Agent>>().is_some_and(|agent| agent.is_shown());
    put(host, ISLAND, |view: &mut Island, cx| view.hear(Event::Window { shown }, cx));
}

pub fn take_island(app: &AppHandle, act: island::Act) {
    use island::Act;
    match act {
        Act::Shown(on) => show_island(app, on),
        Act::Aura(glow) => light(app, glow),
        Act::Open => {
            if let Some(pane) = Pane::of(app, ISLAND) {
                spawn(async move {
                    if let Err(e) = toggle_assistant(pane).await {
                        eprintln!("asystent: {e}");
                    }
                });
            }
        }
        Act::Warm => drop(talk(app)),
        Act::Stop => drop(spawn(agent_stop(app.clone()))),
        Act::Hush => drop(spawn(voice_talk(app.clone(), false))),
    }
}

/// Okno ma stały rozmiar, a łapie kursor tylko na samej wyspie.
fn show_island(app: &AppHandle, on: bool) {
    if let (true, Some(hwnd), Some(screen)) = (on, faces::hwnd(app, ISLAND), stage()) {
        let px = |v: f64| (v * screen.scale).round() as i32;
        let (width, height) = (px(SIZE.0 + 2.0 * Popup::ROOM.0), px(SIZE.1 + 2.0 * Popup::ROOM.1));
        // Pod paskiem, także wtedy, gdy nie zabiera on miejsca oknom.
        let top = if let Line::Below(top) = bar_line(app, &screen) { top } else { screen.work.top };
        let left = (screen.work.left + screen.work.right - width) / 2;
        let area = RECT { left, top, right: left + width, bottom: top + height };
        win::place(hwnd, &area);
        win::place(hwnd, &area);
    }
    faces::post(app, move |host| {
        host.show(ISLAND, on);
        if let Some(hwnd) = host.hwnd(ISLAND).filter(|_| on) {
            win::raise(hwnd);
        }
    });
    if SEEN.swap(on, Relaxed) != on {
        crate::openbot::notice::stand(app); // karteczki agentów schodzą jej z drogi albo wracają na środek
    }
}

/// Zapala poświatę w podanym nastroju; bez nastroju każe jej zgasnąć.
fn light(app: &AppHandle, glow: Option<Glow>) {
    if faces::hwnd(app, AURA).is_none() && glow.is_none() {
        return;
    }
    let owner = app.clone();
    let made = faces::open(app, Spec { ghost: true, ..spec(AURA, words::pick("Poświata asystenta", "Assistant's glow")) }, move || {
        Aura::new(Rc::new(move |_| put_out(&owner, AURA, Aura::is_out)))
    });
    if let (Some(hwnd), Some(screen), Some(_)) = (made, stage(), glow) {
        let area = screen.work;
        let width = ((f64::from(area.right - area.left) * GLOW.0).min(GLOW.1 * screen.scale)) as i32;
        let (left, height) = ((area.left + area.right - width) / 2, (GLOW.2 * screen.scale) as i32);
        win::place(hwnd, &RECT { left, top: area.top, right: left + width, bottom: area.top + height });
    }
    faces::post(app, move |host| {
        put(host, AURA, |view: &mut Aura, cx| view.set(glow, cx));
        if glow.is_none() {
            return;
        }
        host.show(AURA, true);
        // Wyspa zostaje nad swoją poświatą.
        let island = host.hwnd(ISLAND).filter(|_| SEEN.load(Relaxed));
        host.hwnd(AURA).into_iter().chain(island).for_each(win::raise);
    });
}

/// Chowa okno, które zgasło, chyba że tymczasem ktoś zapalił je od nowa.
fn put_out<V: View>(app: &AppHandle, label: &'static str, is_out: fn(&V) -> bool) {
    faces::post(app, move |host| {
        if host.with(label, |stage: &mut Stage<V>| is_out(&stage.view)) == Some(true) {
            host.show(label, false);
        }
    });
}

/// Pokazuje krąg na środku prostokąta. Nie czeka na okno, żeby nie opóźnić kliknięcia.
pub fn touch(app: &AppHandle, [left, top, right, bottom]: [i32; 4]) {
    let owner = app.clone();
    faces::post(app, move |host| {
        let center = POINT { x: (left + right) / 2, y: (top + bottom) / 2 };
        let Some(screen) = win::screen_at(center) else { return };
        // Przepuszcza kliknięcia, bo pojawia się dokładnie tam, gdzie asystent zaraz kliknie.
        let spec = Spec { ghost: true, ..spec(TOUCH, words::pick("Miejsce kliknięcia", "Click spot")) };
        let ear = owner.clone();
        let Some(hwnd) = faces::build(&owner, host, spec, move || Touch::new(Rc::new(move |_| put_out(&ear, TOUCH, Touch::is_out)))) else { return };
        let side = (RING * screen.scale) as i32;
        let (left, top) = (center.x - side / 2, center.y - side / 2);
        let area = RECT { left, top, right: left + side, bottom: top + side };
        win::place(hwnd, &area);
        win::place(hwnd, &area);
        put(host, TOUCH, |view: &mut Touch, cx| view.play(cx));
        host.show(TOUCH, true);
        win::raise(hwnd);
    });
}
