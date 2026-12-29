//! Wyspa: asystent u góry ekranu, gdy okno rozmowy jest schowane. Mówi, co robi, i słucha.
//! Rysuje ją i sama o sobie decyduje strona; tutaj jest tylko okno przycięte do jej kształtu.
//! Obok poświata spływająca od górnej krawędzi i krąg, który pokazuje miejsce klikane przez asystenta.
//! Wszystkie trzy powstają, gdy asystent zaczyna pracę, a gdy długo nic nie robi, znikają (`spare`).
//! Wyspa i poświata zostają, dopóki asystent czeka na hasło: utworzenie okna trwa zbyt długo, żeby na nie odpowiedzieć.

use crate::{agent::Agent, bar_line, overlay, spare, voice::Voice, win, Line, Popup, PopupTurn};
use serde_json::Value;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use windows::Win32::Foundation::{HWND, POINT, RECT};

const ISLAND: &str = "island";
const TOUCH: &str = "touch";
pub const AURA: &str = "aura";
/// Największa wyspa, jaką może pokazać strona.
const SIZE: (f64, f64) = (340.0, 350.0);
/// Poświata zajmuje tyle szerokości ekranu, ale nie więcej niż tyle pikseli.
const GLOW: (f64, f64, f64) = (0.7, 1500.0, 240.0);
/// Jak ma świecić poświata; `None`, gdy wcale. Pyta o to także jej strona, gdy się wczyta.
static MOOD: Mutex<Option<String>> = Mutex::new(None);
/// To, co działo się, zanim strona wyspy się wczytała. `None` znaczy, że już słucha.
static MISSED: Mutex<Option<Vec<Value>>> = Mutex::new(Some(Vec::new()));

/// Więcej zdarzeń czeka na stronę tylko wtedy, gdy się zepsuła.
const PATIENCE: usize = 200;
/// Ostatnie kliknięcie asystenta: strona kręgu mogła się jeszcze wczytywać.
static TOUCHED: Mutex<Option<([i32; 4], Instant)>> = Mutex::new(None);
/// Później krąg pokazywałby coś, co już dawno się stało.
const LATE: Duration = Duration::from_millis(700);

/// Bok kwadratowego okna z kręgiem, taki sam jak w ui/touch.html.
const RING: f64 = 72.0;

fn create(app: &AppHandle, label: &str) -> tauri::Result<()> {
    if app.get_webview_window(label).is_some() {
        return Ok(());
    }
    match label {
        // Poświata trzyma też mikrofon i głośnik rozmowy na żywo.
        AURA => crate::live::guard_microphone(&overlay(app, AURA, words::pick("Poświata asystenta", "Assistant's glow"), (1.0, 1.0), true)?),
        ISLAND => overlay(app, ISLAND, words::pick("Wyspa asystenta", "Assistant's island"), (SIZE.0 + 2.0 * Popup::ROOM.0, SIZE.1 + 2.0 * Popup::ROOM.1), false).map(drop),
        // Krąg przepuszcza kliknięcia, bo pojawia się dokładnie tam, gdzie asystent zaraz kliknie.
        _ => overlay(app, TOUCH, words::pick("Miejsce kliknięcia", "Click spot"), (RING, RING), true).map(drop),
    }
}

/// Zdarzenie rozmowy dla wyspy. Pierwsze, po którym jest co pokazać, tworzy ją razem z poświatą i kręgiem;
/// wcześniejszych i tych sprzed wczytania strona dowie się z `island_ready`. Nie czeka.
pub fn hear(app: &AppHandle, event: &Value) {
    let phase = event["phase"].as_str().unwrap_or("off");
    let works = match event["kind"].as_str() {
        Some("user" | "step" | "text") => true,
        Some("outside") => event["on"] == true,
        Some("voice") => matches!(phase, "connecting" | "listening" | "thinking" | "speaking"),
        _ => false,
    };
    match MISSED.lock().unwrap().as_mut() {
        None => drop(app.emit_to(ISLAND, "island", event)),
        Some(missed) if works || !missed.is_empty() => {
            if missed.len() == PATIENCE {
                missed.remove(0);
            }
            missed.push(event.clone());
        }
        Some(_) => {}
    }
    if works {
        rouse(app, &[ISLAND, AURA, TOUCH]);
    } else if event["kind"] == "voice" && phase != "off" {
        // Odpowiedź na hasło ma być widać od razu. Pierwsze połączenie też trwa długo, więc strona robi je na zapas.
        rouse(app, &[ISLAND, AURA]);
    }
}

/// Okna, które zaraz będą potrzebne.
pub fn rouse(app: &AppHandle, labels: &'static [&'static str]) {
    labels.iter().for_each(|label| spare::unused(app, label));
    let deaf = labels.contains(&ISLAND) && MISSED.lock().unwrap().is_some();
    if !deaf && labels.iter().all(|label| app.get_webview_window(label).is_some()) {
        return;
    }
    let app = app.clone();
    thread::spawn(move || {
        for label in labels {
            let made = {
                let turn = app.state::<PopupTurn>();
                let _turn = turn.0.lock().unwrap();
                create(&app, label)
            };
            if let Err(e) = made {
                eprintln!("wyspa: {e}");
            }
            // Tworzenie następnych okien zatrzymałoby stronę wyspy, a to ona ma się pokazać pierwsza.
            let since = Instant::now();
            while *label == ISLAND && MISSED.lock().unwrap().is_some() && since.elapsed() < LATE {
                thread::sleep(Duration::from_millis(5));
            }
        }
    });
}

/// Rozmowa na żywo zaraz się zacznie i toczy się w oknie poświaty. Wołane poza wątkiem okien.
pub fn host_talk(app: &AppHandle) -> tauri::Result<()> {
    let turn = app.state::<PopupTurn>();
    let _turn = turn.0.lock().unwrap();
    spare::unused(app, AURA);
    create(app, AURA)
}

/// Czy okno jest jednym z tych tutaj, a jeśli tak, czy coś jeszcze robi.
pub fn wanted(app: &AppHandle, label: &str) -> Option<bool> {
    if ![ISLAND, AURA, TOUCH].contains(&label) {
        return None;
    }
    let (agent, voice) = (app.try_state::<Arc<Agent>>(), app.try_state::<Voice>());
    let works = overlay_of(app, ISLAND).is_some_and(win::is_visible)
        || agent.as_ref().is_some_and(|agent| agent.is_busy())
        || voice.as_ref().is_some_and(|voice| voice.is_talking());
    let listens = voice.is_some_and(|voice| voice.is_on());
    let shown = agent.is_some_and(|agent| agent.is_shown());
    Some(works || label != TOUCH && listens || label == AURA && shown)
}

/// Okno zaraz zniknie, więc od teraz znowu zbieramy to, co je omija.
pub fn leaving(label: &str) {
    if label == ISLAND {
        *MISSED.lock().unwrap() = Some(Vec::new());
    }
}

/// Strona wyspy już słucha: dostaje to, co ją ominęło, i to, czy widać okno rozmowy.
#[tauri::command]
pub fn island_ready(app: AppHandle) -> (Vec<Value>, bool) {
    let missed = MISSED.lock().unwrap().take().unwrap_or_default();
    (missed, app.try_state::<Arc<Agent>>().is_some_and(|agent| agent.is_shown()))
}

/// Strona podaje rozmiar wyspy przed każdą zmianą kształtu; zero ją chowa.
/// Okno ma stały rozmiar i tylko zmienia obrys, dzięki czemu nic przy tym nie miga.
#[tauri::command]
pub fn island_shape(window: WebviewWindow, width: f64, height: f64) {
    let (Ok(hwnd), Some(screen)) = (window.hwnd(), win::primary_screen()) else { return };
    let hwnd = HWND(hwnd.0);
    let app = window.app_handle();
    if width <= 0.0 || height <= 0.0 {
        win::set_visible(hwnd, false);
        SEEN.store(false, Relaxed);
        return crate::openbot::notice::stand(app); // karteczki agentów mogą wrócić na środek
    }
    let px = |v: f64| (v * screen.scale).round() as i32;
    let whole = |size: (f64, f64)| (px(size.0 + 2.0 * Popup::ROOM.0), px(size.1 + 2.0 * Popup::ROOM.1));
    let ((full_width, full_height), (width, height)) = (whole(SIZE), whole((width, height)));
    // Pod paskiem, także wtedy, gdy nie zabiera on miejsca oknom.
    let top = if let Line::Below(top) = bar_line(app, &screen) { top } else { screen.work.top };
    let left = (screen.work.left + screen.work.right - full_width) / 2;
    win::place(hwnd, &RECT { left, top, right: left + full_width, bottom: top + full_height });
    let side = (full_width - width) / 2;
    win::clip(hwnd, &RECT { left: side, top: 0, right: side + width, bottom: height });
    win::raise(hwnd);
    if !SEEN.swap(true, Relaxed) {
        crate::openbot::notice::stand(app);
    }
}

/// Okno chowa się i pokazuje z opóźnieniem, więc zaraz po poleceniu nie ma co go o to pytać.
static SEEN: AtomicBool = AtomicBool::new(false);

/// Czy wyspa asystenta jest teraz na ekranie.
pub fn is_seen(app: &AppHandle) -> bool {
    SEEN.load(Relaxed) && overlay_of(app, ISLAND).is_some()
}

/// Zapala poświatę w podanym nastroju; bez nastroju każe jej zgasnąć.
#[tauri::command]
pub fn aura(app: AppHandle, mood: Option<String>) {
    MOOD.lock().unwrap().clone_from(&mood);
    if let (Some(aura), Some(screen), true) = (overlay_of(&app, AURA), win::primary_screen(), mood.is_some()) {
        let area = screen.work;
        let width = (((area.right - area.left) as f64 * GLOW.0).min(GLOW.1 * screen.scale)) as i32;
        let (left, height) = ((area.left + area.right - width) / 2, (GLOW.2 * screen.scale) as i32);
        win::place(aura, &RECT { left, top: area.top, right: left + width, bottom: area.top + height });
        win::raise(aura);
        // Wyspa zostaje nad swoją poświatą.
        if let Some(island) = overlay_of(&app, ISLAND).filter(|island| win::is_visible(*island)) {
            win::raise(island);
        }
    }
    let _ = app.emit_to(AURA, "aura", mood);
}

/// Strona poświaty już słucha.
#[tauri::command]
pub fn aura_ready(app: AppHandle) {
    let mood = MOOD.lock().unwrap().clone();
    if mood.is_some() {
        aura(app, mood);
    }
}

/// Spóźnione „już zgasłam” nie może schować poświaty zapalonej od nowa.
#[tauri::command]
pub fn aura_over(app: AppHandle) {
    if let Some(aura) = overlay_of(&app, AURA).filter(|_| MOOD.lock().unwrap().is_none()) {
        win::set_visible(aura, false);
        win::shrink(aura);
    }
}

fn overlay_of(app: &AppHandle, label: &str) -> Option<HWND> {
    Some(HWND(app.get_webview_window(label)?.hwnd().ok()?.0))
}

/// Pokazuje krąg na środku prostokąta. Nie czeka na okno, żeby nie opóźnić kliknięcia.
pub fn touch(app: &AppHandle, area: [i32; 4]) {
    *TOUCHED.lock().unwrap() = Some((area, Instant::now()));
    rouse(app, &[TOUCH]);
    ring(app, area);
}

/// Strona kręgu już słucha.
#[tauri::command]
pub fn touch_ready(app: AppHandle) {
    let last = *TOUCHED.lock().unwrap();
    if let Some((area, _)) = last.filter(|(_, at)| at.elapsed() < LATE) {
        ring(&app, area);
    }
}

fn ring(app: &AppHandle, [left, top, right, bottom]: [i32; 4]) {
    let Some(window) = app.get_webview_window(TOUCH) else { return };
    let center = POINT { x: (left + right) / 2, y: (top + bottom) / 2 };
    let (Ok(hwnd), Some(screen)) = (window.hwnd(), win::screen_at(center)) else { return };
    win::show_at(HWND(hwnd.0), (center.x, center.y), (RING * screen.scale) as i32);
    let _ = app.emit_to(TOUCH, "touch", ());
}

#[tauri::command]
pub fn touch_over(window: WebviewWindow) {
    if let Ok(hwnd) = window.hwnd() {
        win::set_visible(HWND(hwnd.0), false);
    }
}
