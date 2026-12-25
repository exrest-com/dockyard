//! Okienka powstają na chwilę przed otwarciem i znikają, gdy długo nikt ich nie potrzebuje. Uśpiona strona trzyma
//! w pamięci cały swój obraz, także na karcie graficznej, a nawet pusta i mała waży kilkanaście megabajtów.
//! Na stałe zostaje tylko menu, które otwiera klawisz Windows: jego nie zapowiada żaden ruch myszy.

use crate::{agent::{self, Agent}, center, island, launchpad, page, preview, voice::Voice, win, Dock, Popup, PopupTurn};
use serde_json::Value;
use std::{
    collections::HashMap,
    sync::{mpsc::channel, Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager, WebviewWindow};
use windows::Win32::Foundation::HWND;

/// Tyle żyje schowane okienko, żeby otwierane raz za razem nie wczytywało się za każdym razem.
const SPARE: Duration = Duration::from_secs(if cfg!(test) { 3 } else { 120 });
/// Tyle ma strona na pierwsze wczytanie, zanim zaśnie.
const LOADED: Duration = Duration::from_secs(8);
/// Tyle trwa, zanim przeglądarka odda obraz zmniejszonego okna.
const SHRUNK: Duration = Duration::from_millis(300);

#[derive(Default)]
struct Waiting {
    /// Od kiedy schowane okno nie jest potrzebne.
    since: HashMap<&'static str, Instant>,
    swept: bool,
}

#[derive(Default)]
pub struct Spare {
    waiting: Mutex<Waiting>,
    /// To, co strona chce zastać po powrocie: niedokończone polecenie, ostatnia sekcja.
    notes: Mutex<HashMap<String, Value>>,
}

/// Menu, które ma się otworzyć od razu także po klawiszu.
pub fn kept(app: &AppHandle) -> Option<Popup> {
    if launchpad::is_on(app) {
        return Some(Popup::Launchpad);
    }
    Popup::Start.native().is_some_and(|(part, _)| center::is_on(app, part)).then_some(Popup::Start)
}

fn is_open(app: &AppHandle, label: &str) -> bool {
    if let Some(wanted) = island::wanted(app, label) {
        return wanted;
    }
    if label == preview::LABEL {
        return app.get_webview_window(label).and_then(|window| window.hwnd().ok()).is_some_and(|hwnd| win::is_visible(HWND(hwnd.0)));
    }
    if label == agent::LABEL {
        // Logowanie konta i pobieranie rozpoznawania mowy trwają dalej za zamkniętym oknem, a tylko ono umie je przerwać.
        let agent = app.state::<Arc<Agent>>();
        return agent.is_shown() || agent.is_signing_in() || app.state::<Voice>().is_loading();
    }
    app.state::<Dock>().popup.lock().unwrap().is_some_and(|popup| popup.shape().0 == label)
}

/// Po starcie i po zmianie stylu: wczytuje menu, które ma być zawsze gotowe, a poprzednie oddaje.
pub fn settle(app: &AppHandle) {
    let kept = kept(app);
    for popup in Popup::ALL.into_iter().filter(|popup| Some(*popup) != kept) {
        if app.get_webview_window(popup.shape().0).is_some() {
            unused(app, popup.shape().0);
        }
    }
    let Some(popup) = kept.filter(|popup| app.get_webview_window(popup.shape().0).is_none()) else { return };
    let app = app.clone();
    thread::spawn(move || {
        if let Err(e) = make(&app, popup) {
            return eprintln!("okienko: {e}");
        }
        thread::sleep(LOADED);
        put_away(&app, popup);
    });
}

fn make(app: &AppHandle, popup: Popup) -> tauri::Result<WebviewWindow> {
    let turn = app.state::<PopupTurn>();
    let _turn = turn.0.lock().unwrap();
    popup.window(app)
}

/// Czeka, aż wątek okien jest wolny. Otwarte menu zatrzymuje go, a nikt nie może w tym czasie trzymać `PopupTurn`.
fn when_free(app: &AppHandle) {
    let (free, wait) = channel();
    let tell = move || {
        let _ = free.send(());
    };
    if app.run_on_main_thread(tell).is_ok() {
        let _ = wait.recv();
    }
}

/// Kursor wszedł na przycisk, więc zaraz może paść kliknięcie. Do tego czasu strona zdąży się wczytać.
/// Wołane poza wątkiem okien, bo na niego czeka.
pub fn warm(app: &AppHandle, label: &str) -> tauri::Result<()> {
    when_free(app);
    if label == agent::LABEL {
        if agent::awake(app).is_ok() {
            let turn = app.state::<PopupTurn>();
            let _turn = turn.0.lock().unwrap();
            app.state::<Arc<Agent>>().window()?;
            unused(app, agent::LABEL);
        }
        return Ok(());
    }
    let Some(popup) = Popup::ALL.into_iter().find(|popup| popup.shape().0 == label) else { return Ok(()) };
    if popup.native().is_some_and(|(part, _)| !center::is_on(app, part)) {
        return Ok(()); // otworzy się okienko Windows
    }
    make(app, popup)?;
    if kept(app) != Some(popup) {
        unused(app, popup.shape().0);
    }
    Ok(())
}

#[tauri::command]
pub async fn warm_popup(app: AppHandle, name: String) {
    if let Err(e) = warm(&app, &name) {
        eprintln!("okienko: {e}");
    }
}

/// Usypia okienko, jeśli nadal jest zamknięte.
pub fn put_away(app: &AppHandle, popup: Popup) {
    let label = popup.shape().0;
    let closed = |act: &dyn Fn(&WebviewWindow)| {
        // Pod blokadą, żeby nie schować okienka, które właśnie ktoś otworzył ponownie.
        let turn = app.state::<PopupTurn>();
        let _turn = turn.0.lock().unwrap();
        if let Some(window) = app.get_webview_window(label).filter(|_| !is_open(app, label)) {
            act(&window);
        }
    };
    if kept(app) == Some(popup) {
        // Zostaje na stałe, więc oddaje chociaż obraz. Przy otwarciu i tak staje na swoim miejscu.
        closed(&|window| {
            let _ = window.hide();
            if let Ok(hwnd) = window.hwnd() {
                win::shrink(HWND(hwnd.0));
            }
        });
        thread::sleep(SHRUNK);
    }
    closed(&|window| {
        let _ = window.hide();
        page::sleep(window, true);
        if kept(app) != Some(popup) {
            unused(app, label);
        }
    });
}

/// Od teraz liczy się czas, po którym schowane okno zniknie. Otwartego nikt nie ruszy.
pub fn unused(app: &AppHandle, label: &'static str) {
    let spare = app.state::<Spare>();
    let mut waiting = spare.waiting.lock().unwrap();
    waiting.since.insert(label, Instant::now());
    if !std::mem::replace(&mut waiting.swept, true) {
        let app = app.clone();
        thread::spawn(move || sweep(&app));
    }
}

/// Zamyka okna, na które przyszła pora. Kończy się razem z ostatnim, więc na co dzień nic się nie budzi.
fn sweep(app: &AppHandle) {
    let spare = app.state::<Spare>();
    loop {
        let next = {
            let mut waiting = spare.waiting.lock().unwrap();
            match waiting.since.values().min() {
                Some(since) => *since + SPARE,
                None => return waiting.swept = false,
            }
        };
        thread::sleep(next.saturating_duration_since(Instant::now()));
        when_free(app);
        let turn = app.state::<PopupTurn>();
        let _turn = turn.0.lock().unwrap();
        let due = due(&mut spare.waiting.lock().unwrap().since, Instant::now());
        for label in due {
            let Some(window) = app.get_webview_window(label) else { continue };
            if kept(app).is_some_and(|popup| popup.shape().0 == label) {
                continue;
            }
            if is_open(app, label) {
                unused(app, label); // zajrzymy tu jeszcze raz, bo nie każde okno mówi, że skończyło
                continue;
            }
            island::leaving(label);
            close(app, &window);
        }
    }
}

fn due(since: &mut HashMap<&'static str, Instant>, now: Instant) -> Vec<&'static str> {
    since.extract_if(|_, since| *since + SPARE <= now).map(|(label, _)| label).collect()
}

/// Czeka, aż okno naprawdę zniknie. Inaczej ktoś dostałby do otwarcia takie, którego zaraz nie będzie.
fn close(app: &AppHandle, window: &WebviewWindow) {
    if let Err(e) = window.destroy() {
        return eprintln!("okienko: {e}");
    }
    let since = Instant::now();
    while app.get_webview_window(window.label()).is_some() && since.elapsed() < Duration::from_secs(30) {
        thread::sleep(Duration::from_millis(5));
    }
}

/// Dopisuje do tego, co już leży. Ustawienia otwierane z centrum nie mogą skasować zaczętego polecenia.
pub fn note(app: &AppHandle, label: &str, note: Value) {
    add(app.state::<Spare>().notes.lock().unwrap().entry(label.to_owned()).or_default(), note);
}

fn add(kept: &mut Value, note: Value) {
    match (kept, note) {
        (Value::Object(kept), Value::Object(note)) => kept.extend(note),
        (kept, note) => *kept = note,
    }
}

/// Strona zostawia coś na swój powrót.
#[tauri::command]
pub fn leave_note(window: WebviewWindow, note: Value) {
    self::note(window.app_handle(), window.label(), note);
}

#[tauri::command]
pub fn left_note(window: WebviewWindow) -> Option<Value> {
    window.state::<Spare>().notes.lock().unwrap().get(window.label()).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_windows_unused_for_long_enough_are_closed() {
        let start = Instant::now();
        let mut since = HashMap::from([("weather", start), ("quick", start + Duration::from_secs(1))]);
        assert!(due(&mut since, start + SPARE - Duration::from_secs(1)).is_empty());
        assert_eq!(due(&mut since, start + SPARE), ["weather"]);
        assert_eq!(since.into_keys().collect::<Vec<_>>(), ["quick"]);
    }

    #[test]
    fn a_new_note_keeps_what_it_does_not_mention() {
        let mut kept = Value::default();
        add(&mut kept, json!({ "text": "Otwórz", "settings": false }));
        add(&mut kept, json!({ "settings": true }));
        assert_eq!(kept, json!({ "text": "Otwórz", "settings": true }));
    }
}
