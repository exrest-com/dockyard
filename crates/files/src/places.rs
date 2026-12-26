//! Panel boczny: ulubione miejsca i dyski.

use crate::{com, list, path, RECENT};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    fs,
    sync::{mpsc, Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::{GUID, HSTRING},
    Win32::{
        Storage::FileSystem::{GetDiskFreeSpaceExW, GetLogicalDrives, GetVolumeInformationW},
        System::Diagnostics::Debug::{SetThreadErrorMode, SEM_FAILCRITICALERRORS, THREAD_ERROR_MODE},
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
    pub free: Option<u64>,
    pub total: Option<u64>,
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

impl DriveKind {
    pub fn words(self) -> &'static str {
        match self {
            DriveKind::Fixed => pick("Dysk lokalny", "Local drive"),
            DriveKind::Removable => pick("Dysk wymienny", "Removable drive"),
            DriveKind::Network => pick("Dysk sieciowy", "Network drive"),
            DriveKind::Disc => pick("Napęd płyt", "Disc drive"),
        }
    }
}

/// Tyle czekamy na wszystkie dyski razem.
const PATIENCE: Duration = Duration::from_millis(900);

pub fn drives() -> Vec<Drive> {
    // Pytania bez odpowiedzi i ich początek. Dysku, który milczy, nie pytamy drugi raz, bo każde pytanie to kolejny
    // wiszący wątek.
    static ASKED: Mutex<BTreeMap<String, Instant>> = Mutex::new(BTreeMap::new());
    let asked = || ASKED.lock().unwrap_or_else(PoisonError::into_inner);

    let letters = unsafe { GetLogicalDrives() };
    let roots = (0..26u8).filter(|i| letters >> i & 1 == 1).map(|i| format!("{}:\\", (b'A' + i) as char));
    let mut drives: Vec<Drive> = roots
        .filter_map(|path| {
            let kind = match path::drive_kind(&path) {
                path::REMOVABLE => DriveKind::Removable,
                path::NETWORK => DriveKind::Network,
                path::DISC => DriveKind::Disc,
                0 | 1 => return None, // litera bez dysku
                _ => DriveKind::Fixed,
            };
            Some(Drive { name: plain_name(&path), path, kind, free: None, total: None })
        })
        .collect();

    let (tell, told) = mpsc::channel();
    let mut waiting = 0;
    for path in drives.iter().map(|drive| drive.path.clone()) {
        if asked().get(&path).is_some_and(|since| since.elapsed() > PATIENCE) {
            continue;
        }
        asked().entry(path.clone()).or_insert_with(Instant::now);
        let tell = tell.clone();
        let question = thread::Builder::new().spawn({
            let path = path.clone();
            move || {
                let answer = (label(&path), space(&path));
                ASKED.lock().unwrap_or_else(PoisonError::into_inner).remove(&path);
                let _ = tell.send((path, answer));
            }
        });
        match question {
            Ok(_) => waiting += 1,
            Err(_) => drop(asked().remove(&path)),
        }
    }
    let deadline = Instant::now() + PATIENCE;
    for _ in 0..waiting {
        let Ok((path, (label, space))) = told.recv_timeout(deadline.saturating_duration_since(Instant::now())) else { break };
        // Czytnik kart bez karty: Windows też go nie pokazuje.
        if space.is_none() {
            drives.retain(|drive| drive.path != path || drive.kind != DriveKind::Removable);
        }
        if let Some(drive) = drives.iter_mut().find(|drive| drive.path == path) {
            drive.name = label.unwrap_or_else(|| plain_name(&path));
            (drive.free, drive.total) = space.unzip();
        }
    }
    drives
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

    #[test]
    fn favorites_and_drives_of_this_computer() {
        let start = Instant::now();
        let places = places();
        println!("{places:#?} {:?}", start.elapsed());
        assert!(start.elapsed() < PATIENCE + Duration::from_millis(500));
        assert_eq!((places.favorites[0].id, places.favorites[0].path.as_str()), ("recent", RECENT));
        assert!(places.favorites.iter().any(|place| place.id == "downloads" && place.name == "Pobrane"));
        let system = places.drives.iter().find(|drive| drive.path == r"C:\").unwrap();
        assert!(system.kind == DriveKind::Fixed && system.free.unwrap() < system.total.unwrap() && !system.name.is_empty());
    }

    #[test]
    fn drives_without_a_label() {
        assert_eq!((plain_name(r"D:\"), plain_name(r"\\nas\foto")), ("Dysk D:".into(), "foto (nas)".into()));
        assert_eq!(drive_name(r"\\?\brak"), r"brak (?)");
    }
}
