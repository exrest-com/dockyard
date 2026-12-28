//! Okienko, którego jeszcze nie ma, widać dopiero po ćwierci sekundy, a wczytane i uśpione po 30 ms. Każde waży jednak
//! około 16 MB, nawet puste i małe. Dlatego gotowe czekają tylko te, których człowiek naprawdę używa, także zaraz po
//! starcie, i menu, które otwiera klawisz Windows. Inne powstają na chwilę przed otwarciem i znikają, gdy długo nikt ich nie potrzebuje.

use crate::{agent::{self, Agent}, center::{self, Part}, center_window, config::{lenient, Store}, files, island, launchpad, openbot, own, page, preview, tip, win, Dock, Popup, PopupTurn};
use serde::Deserializer;
use serde_json::Value;
use std::{
    collections::HashMap,
    sync::{mpsc::channel, Arc, Mutex, OnceLock},
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager, WebviewWindow};
use windows::Win32::Foundation::HWND;

/// Tyle okienek może czekać gotowych, a na komputerze z małą pamięcią tyle.
const READY: (usize, usize) = (8, 2);
/// Od tylu bajtów pamięci komputer nie jest mały. Mniej niż 16 GB, bo część zabiera karta graficzna.
const ROOMY: u64 = 14 << 30;
/// Odstęp między wczytywanymi po starcie, żeby nie zająć komputera na raz.
const BREATH: Duration = Duration::from_millis(400);
/// Tyle żyje schowane okienko, którego nikt nie używa, żeby otwierane raz za razem nie wczytywało się za każdym razem.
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
    /// Ostatnio otwierane, od najnowszego. W ustawieniach są te same, ale tamta kolejność może być starsza.
    recent: Mutex<Vec<Popup>>,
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

fn is_roomy() -> bool {
    static ROOM: OnceLock<bool> = OnceLock::new();
    *ROOM.get_or_init(|| controls::load::total_memory() >= ROOMY)
}

/// Otwierane przez człowieka, więc następnym razem ma być od razu.
fn is_ready(app: &AppHandle, label: &str) -> bool {
    if kept(app).is_some_and(|popup| popup.shape().0 == label) {
        return true;
    }
    if [tip::LABEL, preview::LABEL].contains(&label) {
        return is_roomy(); // wystarczy przejechać myszą po pasku, więc znikałyby tylko po to, żeby zaraz wrócić
    }
    let popup = app.state::<Spare>().recent.lock().unwrap().iter().copied().find(|popup| popup.shape().0 == label);
    popup.is_some_and(|popup| has_button(app, popup))
}

/// Czy jest skąd otworzyć to okienko: widget wyłączony albo zdjęty z paska już go nie potrzebuje.
fn has_button(app: &AppHandle, popup: Popup) -> bool {
    let part = match popup {
        Popup::Weather => Part::Weather,
        Popup::Music => Part::Music,
        Popup::Github => Part::Github,
        Popup::Limits => Part::Limits,
        Popup::Openbot => Part::Openbot,
        Popup::Notices => Part::Notices,
        Popup::Tray => Part::Bar,
        Popup::Launchpad => return false, // gdy styl go ma, jest zawsze
        Popup::Picker => return true,
        Popup::Start | Popup::Search | Popup::Quick | Popup::Calendar => return is_ours(app, popup), // te otwiera też skrót Windows
    };
    center::is_on(app, part) && popup.piece().is_none_or(|piece| app.state::<Store>().peek(|config| config.look.style().holds(piece).is_some()))
}

/// Wyłączone w Centrum otwiera okienko Windows.
fn is_ours(app: &AppHandle, popup: Popup) -> bool {
    popup.native().is_none_or(|(part, _)| center::is_on(app, part))
}

/// Człowiek otworzył to okienko. Do ustawień trafia tylko zmiana składu, a nie każde kliknięcie.
pub fn used(app: &AppHandle, popup: Popup) {
    if popup == Popup::Launchpad || kept(app) == Some(popup) {
        return; // menu, które styl ma, czeka zawsze
    }
    let (recent, gone) = {
        let spare = app.state::<Spare>();
        let mut recent = spare.recent.lock().unwrap();
        let gone = put_first(&mut recent, popup, if is_roomy() { READY.0 } else { READY.1 });
        (recent.clone(), gone)
    };
    gone.into_iter().for_each(|popup| unused(app, popup.shape().0));
    let same = app.state::<Store>().peek(|config| config.ready.len() == recent.len() && recent.iter().all(|popup| config.ready.contains(popup)));
    if !same {
        let app = app.clone();
        // Zapis na dysk nie może opóźnić okienka, które właśnie się otwiera.
        thread::spawn(move || {
            static SAVING: Mutex<()> = Mutex::new(());
            let _turn = SAVING.lock().unwrap();
            let recent = app.state::<Spare>().recent.lock().unwrap().clone(); // tymczasem mogło dojść następne
            if let Err(e) = app.state::<Store>().update(|config| config.ready = recent) {
                eprintln!("okienka: {e}");
            }
        });
    }
}

/// Oddaje te, które się już nie mieszczą.
fn put_first(recent: &mut Vec<Popup>, popup: Popup, most: usize) -> Vec<Popup> {
    recent.retain(|other| *other != popup);
    recent.insert(0, popup);
    recent.split_off(most.min(recent.len()))
}

/// Lista z pliku. Nieznane okienko, na przykład z nowszej wersji, nie zabiera ze sobą reszty.
pub fn ready_from_file<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<Popup>, D::Error> {
    let all: Vec<Value> = lenient(from)?.unwrap_or_default();
    let mut ready = Vec::new();
    for popup in all.into_iter().filter_map(|one| serde_json::from_value(one).ok()) {
        if !ready.contains(&popup) {
            ready.push(popup);
        }
    }
    ready.truncate(READY.0);
    Ok(ready)
}

/// Raz po starcie: wczytuje to, co człowiek otwierał ostatnio.
pub fn start(app: &AppHandle) {
    let mut ready = app.state::<Store>().peek(|config| config.ready.clone());
    ready.truncate(if is_roomy() { READY.0 } else { READY.1 });
    *app.state::<Spare>().recent.lock().unwrap() = ready.clone();
    settle(app);
    let made: Vec<_> = ready
        .into_iter()
        .filter(|popup| has_button(app, *popup) && app.get_webview_window(popup.shape().0).is_none())
        .filter(|popup| {
            thread::sleep(BREATH);
            when_free(app);
            make(app, *popup).inspect_err(|e| eprintln!("okienko: {e}")).is_ok()
        })
        .collect();
    if !made.is_empty() {
        thread::sleep(LOADED);
        made.into_iter().for_each(|popup| put_away(app, popup));
    }
}

fn is_open(app: &AppHandle, label: &str) -> bool {
    if let Some(wanted) = island::wanted(app, label) {
        return wanted;
    }
    if [preview::LABEL, tip::LABEL, openbot::notice::LABEL].contains(&label) {
        return app.get_webview_window(label).and_then(|window| window.hwnd().ok()).is_some_and(|hwnd| win::is_visible(HWND(hwnd.0)));
    }
    if label == agent::LABEL {
        return app.state::<Arc<Agent>>().is_shown();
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
/// Po wyborze z menu wraca dopiero wtedy, gdy menu oddało już pierwszy plan (`popup` w src/main.rs), więc nasze okno zostaje na wierzchu.
pub fn when_free(app: &AppHandle) {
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
    if let Some(own) = own::labeled(label) {
        match label {
            center_window::LABEL => center_window::prepare(app)?,
            _ if label == files::WINDOW.label => files::prepare(app)?,
            _ => return Ok(()),
        }
        unused(app, own.label);
        return Ok(());
    }
    let Some(popup) = Popup::ALL.into_iter().find(|popup| popup.shape().0 == label) else { return Ok(()) };
    if !is_ours(app, popup) {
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
        let (large, small): (Vec<_>, Vec<_>) = due(&mut spare.waiting.lock().unwrap().since, Instant::now()).into_iter().partition(|label| own::labeled(label).is_some());
        // Duże mają własną blokadę, a trwa ona tak długo, jak budowa okna. Okienka nie mogą na to czekać.
        for own in large.into_iter().filter_map(own::labeled) {
            own.give_up(app, |window| close(app, window)); // otwarte zamyka tylko człowiek
        }
        let turn = app.state::<PopupTurn>();
        let _turn = turn.0.lock().unwrap();
        for label in small {
            let Some(window) = app.get_webview_window(label) else { continue };
            if is_ready(app, label) {
                // Zostaje, a gdy przestanie być potrzebne, ktoś powie to jeszcze raz. Zrobione tylko przez najechanie jeszcze nie śpi.
                if Popup::ALL.iter().any(|popup| popup.shape().0 == label) && !is_open(app, label) {
                    page::sleep(&window, true);
                }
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

/// Dopisuje do tego, co już leży. Kłopot z logowaniem nie może skasować działu, w którym było Centrum.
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
    fn the_popups_in_use_stay_and_the_oldest_makes_room() {
        let mut recent = Vec::new();
        for popup in [Popup::Weather, Popup::Calendar, Popup::Weather] {
            assert!(put_first(&mut recent, popup, 2).is_empty());
        }
        assert!(recent == [Popup::Weather, Popup::Calendar]);
        assert!(put_first(&mut recent, Popup::Limits, 2) == [Popup::Calendar] && recent == [Popup::Limits, Popup::Weather]);
    }

    #[test]
    fn a_strange_popup_in_the_file_takes_nothing_with_it() {
        let read = |ready: Value| serde_json::from_value::<crate::config::Config>(json!({ "ready": ready })).unwrap().ready;
        assert!(read(json!(["weather", "z przyszłości", 7, "weather", "limits"])) == [Popup::Weather, Popup::Limits]);
        assert!(read(json!("zepsute")).is_empty() && read(Value::Null).is_empty());
    }

    #[test]
    fn a_new_note_keeps_what_it_does_not_mention() {
        let mut kept = Value::default();
        add(&mut kept, json!({ "section": 4, "trouble": null }));
        add(&mut kept, json!({ "trouble": "Brak sieci" }));
        assert_eq!(kept, json!({ "section": 4, "trouble": "Brak sieci" }));
    }
}
