//! Panel boczny: ulubione miejsca i dyski.

use crate::{com, list, path, RECENT};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    fs,
    sync::{Condvar, Mutex, MutexGuard, OnceLock, PoisonError},
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::{Owned, GUID, HSTRING},
    Win32::{
        Storage::FileSystem::{
            BusType1394, BusTypeMmc, BusTypeSd, BusTypeUsb, CreateFileW, GetDiskFreeSpaceExW, GetLogicalDrives, GetVolumeInformationW, FILE_FLAGS_AND_ATTRIBUTES,
            FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
        },
        System::{
            Diagnostics::Debug::{SetThreadErrorMode, SEM_FAILCRITICALERRORS, THREAD_ERROR_MODE},
            Ioctl::{PropertyStandardQuery, StorageDeviceProperty, IOCTL_STORAGE_QUERY_PROPERTY, STORAGE_DEVICE_DESCRIPTOR, STORAGE_PROPERTY_QUERY},
            IO::DeviceIoControl,
        },
        UI::Shell::{
            FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Videos,
            SHGetKnownFolderPath, KF_FLAG_DONT_VERIFY,
        },
    },
};
use words::{pick, say};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Place {
    /// `recent`, `desktop`, `documents`, `downloads`, `pictures`, `music`, `videos`; od tego zależy ikona.
    pub id: &'static str,
    pub name: String,
    pub path: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DriveKind {
    Fixed,
    Removable,
    Network,
    Disc,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Drive {
    /// Etykieta dysku, a bez niej „Dysk C:”.
    pub name: String,
    pub path: String,
    pub kind: DriveKind,
    /// Dysk na kablu albo karta. Windows ma go za zwykły (`Fixed`), a człowiek odłącza.
    pub portable: bool,
    pub free: Option<u64>,
    pub total: Option<u64>,
    /// Jeszcze nigdy nie odpowiedział. Gdy to zrobi, usłyszy o tym `on_drive`.
    pub asked: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Places {
    pub favorites: Vec<Place>,
    pub drives: Vec<Drive>,
}

/// Foldery człowieka: znak rozpoznawczy, nazwa i to, pod czym zna je Windows.
pub fn folders() -> [(&'static str, &'static str, GUID); 6] {
    [
        ("desktop", pick("Pulpit", "Desktop"), FOLDERID_Desktop),
        ("documents", pick("Dokumenty", "Documents"), FOLDERID_Documents),
        ("downloads", pick("Pobrane", "Downloads"), FOLDERID_Downloads),
        ("pictures", pick("Obrazy", "Pictures"), FOLDERID_Pictures),
        ("music", pick("Muzyka", "Music"), FOLDERID_Music),
        ("videos", pick("Wideo", "Videos"), FOLDERID_Videos),
    ]
}

/// Dysk sieciowy, który nie odpowiada, nie może zatrzymać reszty.
pub fn places() -> Places {
    let recent = Place { id: "recent", name: list::recent_name().into(), path: RECENT.into() };
    let known = folders().into_iter().filter_map(|(id, name, folder)| {
        let path = known(&folder)?;
        // O folder przeniesiony do sieci nie pytamy, bo odpowiedź mogłaby nie przyjść.
        let there = path::drive_kind(&path) == path::NETWORK || fs::metadata(path::raw(&path)).is_ok_and(|about| about.is_dir());
        there.then(|| Place { id, name: name.into(), path })
    });
    Places { favorites: [recent].into_iter().chain(known).collect(), drives: drives() }
}

/// Folder znany Windows, tam gdzie naprawdę leży: może być przeniesiony, na przykład do OneDrive.
pub fn known(folder: &GUID) -> Option<String> {
    let path = unsafe { SHGetKnownFolderPath(folder, KF_FLAG_DONT_VERIFY, None) }.ok().map(com::take)?;
    path::normal(&path)
}

impl Drive {
    pub fn words(&self) -> &'static str {
        match self.kind {
            DriveKind::Fixed if self.portable => pick("Dysk przenośny", "Portable drive"),
            DriveKind::Fixed => pick("Dysk lokalny", "Local drive"),
            DriveKind::Removable => pick("Dysk wymienny", "Removable drive"),
            DriveKind::Network => pick("Dysk sieciowy", "Network drive"),
            DriveKind::Disc => pick("Napęd płyt", "Disc drive"),
        }
    }
}

/// Tyle czekamy na wszystkie dyski razem. Zdrowe odpowiadają dużo szybciej, więc lista od razu jest cała, a kto się spóźni,
/// tego odpowiedź przyniesie `on_drive`.
const GRACE: Duration = Duration::from_millis(150);

/// Co dysk o sobie powiedział.
#[derive(Clone)]
struct Answer {
    label: Option<String>,
    space: Option<(u64, u64)>,
    portable: bool,
}

struct Question {
    since: Instant,
    /// Ktoś pytał jeszcze raz, więc odpowiedź w drodze może być już stara.
    again: bool,
}

/// Dysku, który milczy, nie pytamy drugi raz, bo każde pytanie to kolejny wiszący wątek.
struct Board {
    known: BTreeMap<String, Answer>,
    asked: BTreeMap<String, Question>,
}

static BOARD: Mutex<Board> = Mutex::new(Board { known: BTreeMap::new(), asked: BTreeMap::new() });
static ANSWERED: Condvar = Condvar::new();
type Tell = Box<dyn Fn(&str, Option<Drive>) + Send + Sync>;
static LATE: OnceLock<Tell> = OnceLock::new();

fn board() -> MutexGuard<'static, Board> {
    BOARD.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Kto ma usłyszeć spóźnioną odpowiedź: ścieżka dysku i on sam albo nic, gdy to czytnik bez karty. Ustawia się raz.
pub fn on_drive(tell: impl Fn(&str, Option<Drive>) + Send + Sync + 'static) {
    let _ = LATE.set(Box::new(tell));
}

/// Dyski, które widzi Windows. Same litery są od ręki, a o nazwę i miejsce każdy dysk pytamy na osobnym wątku.
pub fn drives() -> Vec<Drive> {
    let letters = unsafe { GetLogicalDrives() };
    let kind = |path: String| {
        let kind = match path::drive_kind(&path) {
            path::REMOVABLE => DriveKind::Removable,
            path::NETWORK => DriveKind::Network,
            path::DISC => DriveKind::Disc,
            0 | 1 => return None, // litera bez dysku
            _ => DriveKind::Fixed,
        };
        Some((path, kind))
    };
    let roots: Vec<(String, DriveKind)> = (0..26u8).filter(|i| letters >> i & 1 == 1).filter_map(|i| kind(format!("{}:\\", (b'A' + i) as char))).collect();

    let mut board = board();
    board.known.retain(|path, _| roots.iter().any(|(root, _)| root == path)); // pod tą literą może stanąć inny dysk
    for (path, kind) in &roots {
        if let Some(question) = board.asked.get_mut(path) {
            question.again = true;
            continue;
        }
        let (path, kind) = (path.clone(), *kind);
        let started = thread::Builder::new().name("pliki: dysk".into()).spawn({ // bez tłumaczenia
            let path = path.clone();
            move || ask(&path, kind)
        });
        if started.is_ok() {
            board.asked.insert(path, Question { since: Instant::now(), again: false });
        }
    }
    // Ten, na kogo ktoś już się nie doczekał, nie wstrzymuje następnych.
    let fresh = |board: &mut Board| roots.iter().any(|(path, _)| board.asked.get(path).is_some_and(|question| question.since.elapsed() < GRACE));
    let (board, _) = ANSWERED.wait_timeout_while(board, GRACE, fresh).unwrap_or_else(PoisonError::into_inner);
    roots.iter().filter_map(|(path, kind)| drive(path, *kind, board.known.get(path))).collect()
}

/// Pyta dysk i zapisuje odpowiedź.
fn ask(path: &str, kind: DriveKind) {
    loop {
        let answer = Answer { label: label(path), space: space(path), portable: kind == DriveKind::Fixed && on_cable(path) };
        let mut board = board();
        board.known.insert(path.to_owned(), answer.clone());
        let Some(question) = board.asked.get_mut(path) else { return };
        let (late, again) = (question.since.elapsed() >= GRACE, std::mem::take(&mut question.again));
        if !again {
            board.asked.remove(path);
        }
        drop(board);
        ANSWERED.notify_all();
        if let Some(tell) = LATE.get().filter(|_| late) {
            tell(path, drive(path, kind, Some(&answer)));
        }
        if !again {
            return;
        }
    }
}

/// Nic, gdy to czytnik kart bez karty: Windows też go nie pokazuje.
fn drive(path: &str, kind: DriveKind, answer: Option<&Answer>) -> Option<Drive> {
    let space = answer.and_then(|answer| answer.space);
    if answer.is_some() && space.is_none() && kind == DriveKind::Removable {
        return None;
    }
    let (free, total) = space.unzip();
    Some(Drive {
        name: answer.and_then(|answer| answer.label.clone()).unwrap_or_else(|| plain_name(path)),
        path: path.to_owned(),
        kind,
        portable: answer.is_some_and(|answer| answer.portable),
        free,
        total,
        asked: answer.is_none(),
    })
}

/// Czy dysk wisi na kablu albo jest kartą. Pytamy sterownik, a nie dysk, więc uśpiony się nie budzi. Nie trzeba uprawnień.
fn on_cable(root: &str) -> bool {
    let _calm = Calm::new();
    let device = HSTRING::from(format!(r"\\.\{}", root.trim_end_matches('\\')));
    let about = || unsafe {
        let device = Owned::new(CreateFileW(&device, 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None)?);
        let query = STORAGE_PROPERTY_QUERY { PropertyId: StorageDeviceProperty, QueryType: PropertyStandardQuery, AdditionalParameters: [0] };
        let mut about = STORAGE_DEVICE_DESCRIPTOR::default();
        let size = |size: usize| size as u32;
        DeviceIoControl(*device, IOCTL_STORAGE_QUERY_PROPERTY, Some(&query as *const _ as _), size(size_of_val(&query)), Some(&mut about as *mut _ as _), size(size_of_val(&about)), Some(&mut 0), None)?;
        Ok::<_, windows::core::Error>(about.BusType)
    };
    about().is_ok_and(|bus| [BusTypeUsb, BusType1394, BusTypeSd, BusTypeMmc].contains(&bus))
}

fn plain_name(root: &str) -> String {
    match root.strip_prefix(r"\\").and_then(|net| net.split_once('\\')) {
        Some((server, share)) => format!("{share} ({server})"),
        None => say!("Dysk {}", "Drive {}", root.trim_end_matches('\\')),
    }
}

/// Etykieta dysku, a bez niej „Dysk C:”.
pub fn drive_name(root: &str) -> String {
    label(root).unwrap_or_else(|| plain_name(root))
}

fn label(root: &str) -> Option<String> {
    let _calm = Calm::new();
    let mut name = [0u16; 261];
    unsafe { GetVolumeInformationW(&HSTRING::from(path::join(root, "")), Some(&mut name), None, None, None, None) }.ok()?;
    let name = String::from_utf16_lossy(name.split(|c| *c == 0).next().unwrap_or_default());
    (!name.trim().is_empty()).then_some(name)
}

/// Wolne i całkowite miejsce na dysku, na którym leży folder.
pub fn space(folder: &str) -> Option<(u64, u64)> {
    let _calm = Calm::new();
    let (mut free, mut total) = (0, 0);
    let folder = HSTRING::from(path::join(&path::raw(folder).to_string_lossy(), ""));
    unsafe { GetDiskFreeSpaceExW(&folder, Some(&mut free), Some(&mut total), None) }.ok()?;
    Some((free, total))
}

/// Bez okienka „Włóż dysk do stacji” na czas pytania.
struct Calm(THREAD_ERROR_MODE);

impl Calm {
    fn new() -> Self {
        let mut before = THREAD_ERROR_MODE::default();
        let _ = unsafe { SetThreadErrorMode(SEM_FAILCRITICALERRORS, Some(&mut before)) };
        Calm(before)
    }
}

impl Drop for Calm {
    fn drop(&mut self) {
        let _ = unsafe { SetThreadErrorMode(self.0, None) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Zajęty komputer może nie zdążyć w `GRACE`, więc pytamy, aż odpowiedzą wszystkie poza siecią.
    fn answered() -> Vec<Drive> {
        let start = Instant::now();
        loop {
            let drives = drives();
            if drives.iter().all(|drive| !drive.asked || drive.kind == DriveKind::Network) || start.elapsed() > Duration::from_secs(10) {
                return drives;
            }
        }
    }

    #[test]
    fn favorites_and_drives_of_this_computer() {
        answered();
        let start = Instant::now();
        let places = places();
        println!("{places:#?} {:?}", start.elapsed());
        assert!(start.elapsed() < GRACE + Duration::from_millis(500));
        assert_eq!((places.favorites[0].id, places.favorites[0].path.as_str()), ("recent", RECENT));
        assert!(places.favorites.iter().any(|place| place.id == "downloads" && place.name == "Pobrane"));
        let system = places.drives.iter().find(|drive| drive.path == r"C:\").unwrap();
        assert!(system.kind == DriveKind::Fixed && system.free.unwrap() < system.total.unwrap() && !system.name.is_empty() && !system.asked);
    }

    /// Numer zamiast litery: takiego dysku nie ma, więc test nie wchodzi w drogę pytaniom o prawdziwe.
    #[test]
    fn silent_drive_is_asked_once_and_told_late() {
        static TOLD: Mutex<Vec<(String, bool)>> = Mutex::new(Vec::new());
        on_drive(|path, drive| if path.starts_with('1') { TOLD.lock().unwrap().push((path.to_owned(), drive.is_some())) });
        let question = |ago: Duration, again| Question { since: Instant::now() - ago, again };
        board().asked.insert(r"1:\".into(), question(GRACE * 2, true)); // spóźniony, a w tym czasie ktoś spytał znowu
        ask(r"1:\", DriveKind::Network);
        board().asked.insert(r"1:\".into(), question(Duration::ZERO, false)); // na czas, więc wystarczy lista
        ask(r"1:\", DriveKind::Network);
        assert_eq!(*TOLD.lock().unwrap(), [(r"1:\".to_owned(), true), (r"1:\".to_owned(), true)]);
        assert!(!board().asked.contains_key(r"1:\"));
    }

    #[test]
    fn a_drive_shows_before_it_answers() {
        let silent = Answer { label: None, space: None, portable: false };
        let full = Answer { label: Some("Foto".into()), space: Some((1, 4)), portable: true };
        let first = drive(r"E:\", DriveKind::Removable, None).unwrap();
        assert_eq!((first.name.as_str(), first.asked, first.total), ("Dysk E:", true, None));
        assert_eq!(drive(r"E:\", DriveKind::Removable, Some(&silent)), None); // czytnik bez karty
        assert!(drive(r"Z:\", DriveKind::Network, Some(&silent)).is_some_and(|drive| !drive.asked && drive.total.is_none()));
        let drive = drive(r"E:\", DriveKind::Fixed, Some(&full)).unwrap();
        assert_eq!((drive.name.as_str(), drive.free, drive.total, drive.words()), ("Foto", Some(1), Some(4), "Dysk przenośny"));
    }

    #[test]
    fn drives_without_a_label() {
        assert_eq!((plain_name(r"D:\"), plain_name(r"\\nas\foto")), ("Dysk D:".into(), "foto (nas)".into()));
        assert_eq!(drive_name(r"\\?\brak"), r"brak (?)");
    }
}
