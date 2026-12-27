//! Skąd są powiadomienia: lista z Windows i znak, że przyszło nowe. Tu nic się nie zapamiętuje ani nie wypisuje.

use super::Toast;
use crate::shell;
use std::{
    collections::HashMap,
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows::{
    core::{w, Error, Result, RuntimeType},
    ApplicationModel::AppInfo,
    Win32::{
        Foundation::{CloseHandle, ERROR_SUCCESS, E_FAIL, HANDLE, WAIT_OBJECT_0},
        System::{
            Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED},
            Registry::{RegCloseKey, RegNotifyChangeKeyValue, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET, REG_NOTIFY_CHANGE_NAME, REG_NOTIFY_THREAD_AGNOSTIC},
            Threading::{CreateEventW, SetEvent, WaitForMultipleObjects, INFINITE},
        },
    },
    UI::Notifications::{
        KnownNotificationBindings,
        Management::{UserNotificationListener, UserNotificationListenerAccessStatus},
        NotificationKinds, UserNotification,
    },
};
use windows_future::{AsyncStatus, IAsyncOperation};

/// Tyle Windows ma na odpowiedź. Zwykle wystarcza mu niecała sekunda.
const LIMIT: Duration = Duration::from_secs(10);
/// Tyle ma człowiek na odpowiedź, gdy Windows pyta go o zgodę.
const PATIENCE: Duration = Duration::from_secs(120);

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Access {
    /// Jeszcze nikt nie pytał.
    #[default]
    Unknown,
    Allowed,
    Denied,
    /// Windows zapyta człowieka dopiero wtedy, gdy o to poprosimy.
    Unasked,
}

/// Praca z Windows na tym wątku. Bez kolejki okien, bo na nią nikt tu nie odpowiada.
pub struct Apartment(bool);

impl Apartment {
    pub fn new() -> Self {
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() }
        }
    }
}

fn wait<T: RuntimeType + 'static>(operation: IAsyncOperation<T>, limit: Duration) -> Result<T> {
    let until = Instant::now() + limit;
    while operation.Status()? == AsyncStatus::Started {
        if Instant::now() >= until {
            let _ = operation.Cancel();
            return Err(Error::from_hresult(E_FAIL));
        }
        thread::sleep(Duration::from_millis(15));
    }
    operation.GetResults()
}

fn named(status: UserNotificationListenerAccessStatus) -> Access {
    match status {
        UserNotificationListenerAccessStatus::Allowed => Access::Allowed,
        UserNotificationListenerAccessStatus::Denied => Access::Denied,
        _ => Access::Unasked,
    }
}

/// Czy Windows pozwala czytać powiadomienia. O nic przy tym nie pyta.
pub fn access() -> Access {
    UserNotificationListener::Current().and_then(|listener| listener.GetAccessStatus()).map_or(Access::Denied, named)
}

/// Prosi Windows o zgodę. Może pokazać pytanie, więc tylko po kliknięciu człowieka i tylko z wątku okien, bo tego wymaga Windows.
pub fn ask() -> Result<IAsyncOperation<UserNotificationListenerAccessStatus>> {
    UserNotificationListener::Current()?.RequestAccessAsync()
}

/// Czeka, aż człowiek odpowie na pytanie Windows.
pub fn answer(asked: Result<IAsyncOperation<UserNotificationListenerAccessStatus>>) -> Access {
    asked.and_then(|asked| wait(asked, PATIENCE)).map_or_else(|_| access(), named)
}

/// Program, od którego jest powiadomienie. Pytamy o niego raz.
#[derive(Clone, Default)]
pub struct App {
    pub name: String,
    /// Adres do otwarcia. `None`: nie ma go w menu Start, jak samego Windows.
    pub target: Option<String>,
}

pub type Apps = HashMap<String, App>;

/// Wszystkie powiadomienia, jakie trzyma Windows. Zepsute pomija.
pub fn read(apps: &mut Apps) -> Result<Vec<Toast>> {
    let listener = UserNotificationListener::Current()?;
    let all = wait(listener.GetNotificationsAsync(NotificationKinds::Toast)?, LIMIT)?;
    Ok(all.into_iter().filter_map(|one| toast(&one, apps).ok()).collect())
}

fn toast(from: &UserNotification, apps: &mut Apps) -> Result<Toast> {
    let info = from.AppInfo();
    let app = info.as_ref().ok().and_then(|info| info.AppUserModelId().ok()).map(|id| id.to_string()).unwrap_or_default();
    if !apps.contains_key(&app) {
        apps.insert(app.clone(), info.map(|info| describe(&app, &info)).unwrap_or_default());
    }
    let visual = from.Notification()?.Visual()?;
    let binding = KnownNotificationBindings::ToastGeneric().and_then(|kind| visual.GetBinding(&kind)).or_else(|_| visual.Bindings()?.GetAt(0));
    // Powiadomienie bez napisów też jest powiadomieniem.
    let texts = binding.and_then(|binding| binding.GetTextElements()).map(|texts| texts.into_iter().filter_map(|text| text.Text().ok()).map(|text| text.to_string()).collect());
    Ok(Toast { id: from.Id()?, when: milliseconds(from.CreationTime()?.UniversalTime), app, texts: texts.unwrap_or_default() })
}

fn describe(id: &str, info: &AppInfo) -> App {
    let shown = info.DisplayInfo();
    let entry = Some(id).filter(|id| !id.is_empty()).and_then(shell::app_by_id);
    let name = shown.and_then(|shown| shown.DisplayName()).ok().map(|name| name.to_string()).filter(|name| !name.trim().is_empty());
    let name = name.or_else(|| entry.as_ref().map(|entry| entry.name.clone())).unwrap_or_default();
    App { name, target: entry.map(|entry| entry.target) }
}

/// Czas Windows, liczony od 1601 roku co 100 nanosekund, jako milisekundy od 1970.
fn milliseconds(windows: i64) -> i64 {
    (windows - 116_444_736_000_000_000) / 10_000
}

/// Usuwa powiadomienie z Windows. Nie da się tego cofnąć.
pub fn remove(ids: &[u32]) {
    if cfg!(test) {
        return; // próby nie ruszają prawdziwych powiadomień
    }
    if let Ok(listener) = UserNotificationListener::Current() {
        for id in ids {
            let _ = listener.RemoveNotification(*id); // mogło już zniknąć samo
        }
    }
}

struct Event(HANDLE);

// SAFETY: uchwyt zdarzenia działa z każdego wątku i zamyka go dopiero właściciel, gdy drugi wątek już skończył.
unsafe impl Send for Event {}
unsafe impl Sync for Event {}

impl Event {
    fn new() -> Result<Self> {
        unsafe { CreateEventW(None, false, false, None) }.map(Self)
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

struct Key(HKEY);

// SAFETY: otwarty klucz rejestru nie należy do żadnego wątku.
unsafe impl Send for Key {}

impl Drop for Key {
    fn drop(&mut self) {
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

/// Mówi, że przyszło nowe powiadomienie, a poza tym śpi. Windows ma do tego zdarzenie, ale tylko dla programów z pakietu
/// (nam odpowiada błędem 0x80070490), a folder z jego bazą milczy, gdy coś przychodzi. Zapisuje za to w rejestrze, kiedy
/// każdy program odezwał się ostatnio. Czekamy na sam zapis i niczego stamtąd nie czytamy.
pub struct Signal {
    stop: std::sync::Arc<Event>,
    thread: Option<JoinHandle<()>>,
}

impl Signal {
    /// `None`: Windows nie ma tego miejsca, więc zostaje pytanie przy otwarciu okienka.
    pub fn new(changed: impl Fn() + Send + 'static) -> Option<Self> {
        let stop = std::sync::Arc::new(Event::new().ok()?);
        let news = Event::new().ok()?;
        let key = open()?;
        let told = stop.clone();
        let watch = move || loop {
            let (key, news) = (&key, &news);
            let flags = REG_NOTIFY_CHANGE_LAST_SET | REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_THREAD_AGNOSTIC;
            if unsafe { RegNotifyChangeKeyValue(key.0, true, flags, Some(news.0), true) } != ERROR_SUCCESS {
                return;
            }
            if unsafe { WaitForMultipleObjects(&[told.0, news.0], false, INFINITE) }.0 != WAIT_OBJECT_0.0 + 1 {
                return;
            }
            changed();
        };
        let thread = thread::Builder::new().name("powiadomienia: zmiany".into()).spawn(watch).ok()?; // bez tłumaczenia
        Some(Self { stop, thread: Some(thread) })
    }
}

fn open() -> Option<Key> {
    let mut key = HKEY::default();
    let path = w!(r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings");
    (unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path, None, KEY_NOTIFY, &mut key) } == ERROR_SUCCESS).then_some(Key(key))
}

impl Drop for Signal {
    fn drop(&mut self) {
        let _ = unsafe { SetEvent(self.stop.0) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_time_becomes_ours() {
        assert_eq!(milliseconds(116_444_736_000_000_000), 0);
        assert_eq!(milliseconds(116_444_736_000_000_000 + 10_000_000), 1000);
    }

    /// Sygnał daje się zatrzymać od razu, także gdy nic nie przyszło.
    #[test]
    fn the_signal_stops_at_once() {
        let since = Instant::now();
        drop(Signal::new(|| {}));
        assert!(since.elapsed() < Duration::from_secs(2));
    }

    /// Prawdziwy Windows, sam odczyt. Wypisuje tylko liczby: cudze powiadomienia są prywatne.
    #[test]
    #[ignore = "czyta prawdziwe powiadomienia"]
    fn reads_what_windows_has() {
        let _apartment = Apartment::new();
        println!("dostęp: {:?}", access());
        let (since, mut apps) = (Instant::now(), Apps::new());
        match read(&mut apps) {
            Ok(toasts) => {
                let count = |has: fn(&App) -> bool| apps.values().filter(|app| has(app)).count();
                println!(
                    "powiadomień: {}, bez napisów: {}, programów: {}, z nazwą: {}, do otwarcia: {}, {:?}",
                    toasts.len(), toasts.iter().filter(|toast| toast.texts.is_empty()).count(), apps.len(),
                    count(|app| !app.name.is_empty()), count(|app| app.target.is_some()), since.elapsed()
                );
            }
            Err(e) => println!("kłopot: {:08x}", e.code().0),
        }
        let since = Instant::now();
        println!("drugi raz: {:?}, {:?}", read(&mut apps).map(|toasts| toasts.len()).ok(), since.elapsed());
    }
}
