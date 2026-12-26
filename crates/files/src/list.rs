//! Zawartość folderu.

use crate::{bin, com::{self, Com}, ops::quoted, path, places, shell, Reply, BIN, COMPUTER, RECENT};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    fs::{self, Metadata},
    io,
    os::windows::fs::MetadataExt,
    sync::{LazyLock, Mutex, PoisonError},
};
use windows::{
    core::HSTRING,
    Win32::{
        Foundation::{ERROR_ACCESS_DENIED, ERROR_DIRECTORY, ERROR_FILE_NOT_FOUND, ERROR_INVALID_NAME, ERROR_NOT_READY, ERROR_PATH_NOT_FOUND, WIN32_ERROR},
        Storage::FileSystem::{
            FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_SYSTEM,
        },
        UI::Shell::{FOLDERID_Recent, SHGetFileInfoW, SHFILEINFOW, SHGFI_TYPENAME, SHGFI_USEFILEATTRIBUTES, SIGDN_NORMALDISPLAY},
    },
};
use words::{pick, say};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Entry {
    /// Nazwa razem z rozszerzeniem; skrót (`.lnk`) bez niego, jak w Windows.
    pub name: String,
    pub path: String,
    pub folder: bool,
    /// Bajty; folder nie ma rozmiaru.
    pub size: Option<u64>,
    /// Milisekundy od 1970 roku (UTC), jak `Date.now()` w przeglądarce.
    pub changed: Option<i64>,
    /// Rodzaj tak, jak nazywa go Windows w swoim języku, na przykład „Dokument programu Adobe Acrobat”.
    pub kind: String,
    pub hidden: bool,
    /// Skrót albo dowiązanie.
    pub link: bool,
    /// Folder, w którym leży; tylko w wynikach szukania, w ostatnich i w Koszu (tam to miejsce sprzed usunięcia).
    pub place: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Crumb {
    pub name: String,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Listing {
    pub path: String,
    pub name: String,
    /// Droga od dysku do tego folderu włącznie. Miejsca specjalne mają jeden okruszek: siebie.
    pub crumbs: Vec<Crumb>,
    /// Folder wyżej. Nad dyskiem jest `computer:`.
    pub up: Option<String>,
    pub entries: Vec<Entry>,
    /// Wolne i całkowite miejsce na dysku, w bajtach.
    pub free: Option<u64>,
    pub total: Option<u64>,
    /// Czy da się tu coś włożyć: `false` w miejscach specjalnych.
    pub writable: bool,
}

/// Folder na dysku albo jedno z miejsc specjalnych. Bez kolejności: układa strona.
pub fn list(path: &str) -> Reply<Listing> {
    let _com = Com::new();
    let special = |name: &str, entries| Listing {
        path: path.to_owned(),
        name: name.to_owned(),
        crumbs: vec![Crumb { name: name.to_owned(), path: path.to_owned() }],
        up: None,
        entries,
        free: None,
        total: None,
        writable: false,
    };
    match path {
        RECENT => Ok(special(recent_name(), recent())),
        BIN => Ok(special(bin_name(), bin::entries()?)),
        COMPUTER => Ok(special(computer_name(), computer())),
        _ => folder(path),
    }
}

pub fn recent_name() -> &'static str {
    pick("Ostatnie", "Recent")
}

pub fn bin_name() -> &'static str {
    pick("Kosz", "Recycle Bin")
}

pub fn computer_name() -> &'static str {
    pick("Ten komputer", "This PC")
}

fn folder(path: &str) -> Reply<Listing> {
    let path = path::long(&path::normal(path).ok_or_else(|| pick("Tego miejsca nie da się otworzyć.", "This place can't be opened."))?);
    let entries = fs::read_dir(path::raw(&path)).map_err(|e| trouble(&path, &e))?;
    let entries = entries
        .flatten()
        .filter_map(|entry| {
            let about = entry.metadata().ok()?;
            let name = entry.file_name().to_string_lossy().into_owned();
            (!internal(&about)).then(|| self::entry(path::join(&path, &name), &name, &about, None))
        })
        .collect();
    let (free, total) = places::space(&path).unzip();
    let crumbs = crumbs(&path);
    Ok(Listing {
        name: crumbs.last().map_or_else(|| path.clone(), |crumb| crumb.name.clone()),
        crumbs,
        up: Some(path::parent(&path).unwrap_or_else(|| COMPUTER.to_owned())),
        entries,
        free,
        total,
        writable: path::drive_kind(&path) != path::DISC,
        path,
    })
}

/// Dlaczego folder się nie otworzył.
pub fn trouble(path: &str, error: &io::Error) -> String {
    let name = quoted(path);
    match error.raw_os_error().map(|code| WIN32_ERROR(code as u32)) {
        Some(ERROR_ACCESS_DENIED) => say!("Nie masz dostępu do folderu {name}.", "You don't have access to the folder {name}."),
        Some(ERROR_NOT_READY) => say!("Dysk {} nie jest gotowy. Sprawdź, czy jest w nim nośnik.", "Drive {} is not ready. Check that there is a disc or card in it.", path::root(path).trim_end_matches('\\')),
        Some(ERROR_DIRECTORY) => say!("{name} to nie folder.", "{name} is not a folder."),
        Some(ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) if fs::metadata(path::raw(path)).is_ok_and(|about| !about.is_dir()) => say!("{name} to nie folder.", "{name} is not a folder."),
        Some(ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND | ERROR_INVALID_NAME) if path::is_root(path) => say!("Dysk {} nie jest teraz podłączony.", "Drive {} is not connected right now.", path.trim_end_matches('\\')),
        Some(ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND | ERROR_INVALID_NAME) => say!("Folderu {name} już nie ma.", "The folder {name} no longer exists."),
        _ if path.starts_with('\\') => say!("Komputer z folderem {name} nie odpowiada.", "The computer with the folder {name} is not responding."),
        _ => say!("Nie udało się otworzyć folderu {name}.", "Could not open the folder {name}."),
    }
}

/// Ukryte i zarazem systemowe, jak `desktop.ini`: Windows też nigdy ich nie pokazuje.
pub fn internal(about: &Metadata) -> bool {
    let both = FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0;
    about.file_attributes() & both == both
}

/// Czy pokazać przy tym ustawieniu ukrytych plików.
pub fn shown(about: &Metadata, hidden: bool) -> bool {
    !internal(about) && (hidden || about.file_attributes() & FILE_ATTRIBUTE_HIDDEN.0 == 0)
}

pub fn is_folder(about: &Metadata) -> bool {
    about.file_attributes() & FILE_ATTRIBUTE_DIRECTORY.0 != 0
}

/// Wszystko o wpisie wiadomo z samego wyliczenia folderu, więc żadnego pliku nie trzeba otwierać.
pub fn entry(path: String, name: &str, about: &Metadata, place: Option<String>) -> Entry {
    let folder = is_folder(about);
    let short = without_ending(name).filter(|_| !folder);
    Entry {
        name: match short {
            Some(short) => short.to_owned(),
            None if folder => shown_name(&path, name, about),
            None => name.to_owned(),
        },
        folder,
        size: (!folder).then(|| about.file_size()),
        changed: millis(about.last_write_time()),
        kind: kind(name, folder),
        hidden: about.file_attributes() & FILE_ATTRIBUTE_HIDDEN.0 != 0,
        link: short.is_some() || about.file_type().is_symlink(),
        place,
        path,
    }
}

/// Skróty Windows pokazuje bez rozszerzenia.
pub fn without_ending(name: &str) -> Option<&str> {
    name.rsplit_once('.').filter(|(start, end)| !start.is_empty() && ["lnk", "url"].iter().any(|e| end.eq_ignore_ascii_case(e))).map(|(start, _)| start)
}

/// Folder może mieć w Windows inną nazwę niż na dysku: „Pobrane” to `Downloads`. Mówi o tym jego `desktop.ini`, który
/// Windows czyta tylko przy tych dwóch atrybutach.
fn shown_name(path: &str, name: &str, about: &Metadata) -> String {
    let special = about.file_attributes() & (FILE_ATTRIBUTE_READONLY.0 | FILE_ATTRIBUTE_SYSTEM.0) != 0;
    let named = || {
        let settings = path::raw(path).join("desktop.ini");
        fs::symlink_metadata(settings).ok()?;
        com::shown(&com::item(path).ok()?, SIGDN_NORMALDISPLAY)
    };
    special.then(named).flatten().unwrap_or_else(|| name.to_owned())
}

fn crumbs(path: &str) -> Vec<Crumb> {
    let mut crumbs = Vec::new();
    let mut next = Some(path.to_owned());
    while let Some(path) = next {
        next = path::parent(&path);
        crumbs.push(Crumb { name: name_of(&path), path });
    }
    crumbs.reverse();
    crumbs
}

/// Nazwa folderu albo dysku do pokazania.
pub fn name_of(path: &str) -> String {
    if path::is_root(path) {
        return places::drive_name(path);
    }
    let name = path::last(path);
    fs::symlink_metadata(path::raw(path)).map_or_else(|_| name.to_owned(), |about| shown_name(path, name, &about))
}

/// Czas z Windows (setki nanosekund od 1601 roku) na milisekundy od 1970.
pub fn millis(ticks: u64) -> Option<i64> {
    const EPOCH: i64 = 116_444_736_000_000_000;
    (ticks != 0).then(|| i64::try_from(ticks).ok()?.checked_sub(EPOCH)?.checked_div(10_000)).flatten()
}

/// Rodzaj zależy tylko od rozszerzenia, więc pytamy o każde raz. Pusty zostaje w pamięci pusty: nasze słowo zależy od języka programu.
pub fn kind(name: &str, folder: bool) -> String {
    static KNOWN: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Mutex::default);
    let named = |kind: String| match kind.is_empty() {
        true if folder => pick("Folder plików", "File folder").to_owned(),
        true => pick("Plik", "File").to_owned(),
        false => kind,
    };
    let ending = if folder { "\\".to_owned() } else { path::extension(name) };
    if let Some(kind) = KNOWN.lock().unwrap_or_else(PoisonError::into_inner).get(&ending) {
        return named(kind.clone());
    }
    let (sample, attributes) = if folder { ("folder".to_owned(), FILE_ATTRIBUTE_DIRECTORY) } else { (format!("plik.{ending}"), FILE_ATTRIBUTE_NORMAL) }; // bez tłumaczenia
    let mut about = SHFILEINFOW::default();
    let size = size_of::<SHFILEINFOW>() as u32;
    let asked = unsafe { SHGetFileInfoW(&HSTRING::from(sample), attributes, Some(&mut about), size, SHGFI_TYPENAME | SHGFI_USEFILEATTRIBUTES) };
    let kind = if asked == 0 { String::new() } else { String::from_utf16_lossy(about.szTypeName.split(|c| *c == 0).next().unwrap_or_default()) };
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    // Folder z tysiącami przypadkowych rozszerzeń nie może puchnąć w pamięci na zawsze.
    if known.len() > 2000 {
        known.clear();
    }
    known.insert(ending, kind.clone());
    named(kind)
}

/// Dyski jako foldery.
fn computer() -> Vec<Entry> {
    let entry = |drive: places::Drive| Entry {
        kind: drive.kind.words().to_owned(),
        name: drive.name,
        path: drive.path,
        folder: true,
        size: None,
        changed: None,
        hidden: false,
        link: false,
        place: None,
    };
    places::drives().into_iter().map(entry).collect()
}

const RECENT_LIMIT: usize = 60;

/// Ostatnio otwierane pliki, od najnowszego otwarcia. `changed` to data samego pliku.
fn recent() -> Vec<Entry> {
    let Some(folder) = places::known(&FOLDERID_Recent) else { return Vec::new() };
    let mut links: Vec<_> = fs::read_dir(path::raw(&folder))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")))
        .filter_map(|entry| Some((entry.metadata().ok()?.last_write_time(), path::join(&folder, &entry.file_name().to_string_lossy()))))
        .collect();
    links.sort_by(|a, b| b.cmp(a));

    let mut seen = HashSet::new();
    links
        .iter()
        .filter_map(|(_, link)| path::normal(&shell::target_of(link)?))
        // Dysk sieciowy, który nie odpowiada, zatrzymałby całą listę.
        .filter(|path| path::drive_kind(path) != path::NETWORK && seen.insert(path.to_lowercase()))
        .filter_map(|path| {
            let about = fs::metadata(path::raw(&path)).ok().filter(|about| about.is_file())?;
            let (name, place) = (path::last(&path).to_owned(), path::parent(&path));
            Some(entry(path, &name, &about, place))
        })
        .take(RECENT_LIMIT)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temp::Temp;
    use std::process::Command;

    fn attributes(path: &str, change: &str) {
        assert!(Command::new("attrib").args(change.split(' ')).arg(path).status().unwrap().success());
    }

    #[test]
    fn folder_shows_what_windows_shows() {
        let temp = Temp::new("lista");
        temp.folder("Zdjęcia 😀");
        temp.file("Umowa żółć.PDF", "12345");
        temp.file("Program.lnk", "");
        attributes(&temp.file("ukryty.txt", ""), "+h");
        attributes(&temp.file("desktop.ini", ""), "+h +s");
        let found = list(&temp.0).unwrap();
        let by = |name: &str| found.entries.iter().find(|entry| entry.name == name).unwrap_or_else(|| panic!("{name}: {:?}", found.entries));
        assert_eq!(found.entries.len(), 4);
        assert_eq!((by("Zdjęcia 😀").folder, by("Zdjęcia 😀").size), (true, None));
        let pdf = by("Umowa żółć.PDF");
        assert_eq!((pdf.size, pdf.path.as_str(), pdf.hidden, pdf.link), (Some(5), temp.at("Umowa żółć.PDF").as_str(), false, false));
        assert!(!pdf.kind.is_empty() && by("Zdjęcia 😀").kind != pdf.kind);
        let age = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64 - pdf.changed.unwrap();
        assert!((-1000..60_000).contains(&age), "{age}");
        assert!(by("Program").link && by("Program").path.ends_with(".lnk"));
        assert!(by("ukryty.txt").hidden);
        assert!(found.writable && found.free.unwrap() <= found.total.unwrap());
    }

    #[test]
    fn way_from_the_drive() {
        let temp = Temp::new("droga");
        let found = list(&temp.folder(r"a\b")).unwrap();
        assert_eq!(found.up, Some(temp.at("a")));
        assert_eq!((found.crumbs[0].path.len(), found.crumbs.last().unwrap()), (3, &Crumb { name: "b".into(), path: temp.at(r"a\b") }));
        assert_eq!(list(&found.crumbs[0].path).unwrap().up.as_deref(), Some(COMPUTER));
    }

    #[test]
    fn missing_and_forbidden_are_told_apart() {
        let temp = Temp::new("brak");
        let gone = list(&temp.at("nie ma")).unwrap_err();
        assert_eq!(gone, "Folderu „nie ma” już nie ma.");
        assert_eq!(list(&temp.file("a.txt", "")).unwrap_err(), "„a.txt” to nie folder.");
        assert!(list(r"C:\System Volume Information").unwrap_err().contains("Nie masz dostępu"));
        assert!(list("cokolwiek:").is_err());
    }

    #[test]
    fn junction_is_a_folder_and_a_link() {
        let temp = Temp::new("dowiązanie");
        let (link, goal) = (temp.at("tam"), temp.folder("cel"));
        assert!(Command::new("cmd").args(["/c", "mklink", "/J", &link, &goal]).output().unwrap().status.success());
        let found = list(&temp.0).unwrap().entries;
        let link = found.iter().find(|entry| entry.name == "tam").unwrap();
        assert!(link.folder && link.link);
    }

    #[test]
    fn long_paths_and_thousands_of_files() {
        let temp = Temp::new("długie");
        let deep = temp.folder(&format!("{}{}", "x".repeat(90), format!("\\{}", "ż".repeat(90)).repeat(3)));
        for i in 0..3000 {
            fs::write(path::raw(&path::join(&deep, &format!("{i}.txt"))), "").unwrap();
        }
        let start = std::time::Instant::now();
        let found = list(&deep).unwrap();
        println!("3000 plików: {:?}", start.elapsed());
        assert_eq!((found.entries.len(), found.crumbs.last().unwrap().path == deep), (3000, true));
        assert!(start.elapsed().as_millis() < 1500);
    }

    #[test]
    fn known_folders_have_their_windows_names() {
        let downloads = places::known(&windows::Win32::UI::Shell::FOLDERID_Downloads).unwrap();
        let found = list(&downloads).unwrap();
        println!("{} -> {}, {} plików", found.path, found.name, found.entries.len());
        assert_eq!(found.path, downloads);
        assert!(!found.name.is_empty());
    }

    #[test]
    fn special_places_open() {
        let recent = list(RECENT).unwrap();
        assert!(recent.entries.len() <= RECENT_LIMIT && recent.entries.iter().all(|entry| !entry.folder && entry.place.is_some()));
        assert!(!list(COMPUTER).unwrap().entries.is_empty());
        assert!(!list(BIN).unwrap().writable);
    }

    #[test]
    fn dates_and_endings() {
        assert_eq!((millis(0), millis(116_444_736_000_000_000), millis(u64::MAX)), (None, Some(0), None));
        assert_eq!((without_ending("a.b.LNK"), without_ending(".lnk"), without_ending("a.txt"), without_ending("ż")), (Some("a.b"), None, None, None));
    }
}
