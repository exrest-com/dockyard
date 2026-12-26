//! Rozpoznaje, co się stanie po otwarciu pozycji z listy plików. Eksplorator zwykle ukrywa
//! rozszerzenia, więc „faktura.pdf” na ekranie może być programem.

use crate::{risk, view::fold, window};
use std::path::{Path, PathBuf};
use windows::{
    core::{w, Interface, PCWSTR, PWSTR},
    Win32::{
        Foundation::HWND,
        Storage::FileSystem::GetDriveTypeW,
        System::{
            Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL},
            Registry::{
                RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ,
                RRF_RT_REG_DWORD,
            },
            Variant::VARIANT,
        },
        UI::Shell::{
            FOLDERID_Desktop, FOLDERID_Downloads, FOLDERID_PublicDesktop, FOLDERID_Screenshots, IShellWindows, IWebBrowser2,
            PathCreateFromUrlW, SHGetKnownFolderPath, SHGetSetSettings, ShellWindows, KF_FLAG_DEFAULT, KF_FLAG_DONT_VERIFY,
            KNOWN_FOLDER_FLAG, SHELLSTATEA, SSF_DOUBLECLICKINWEBVIEW,
        },
    },
};

/// Dysk wbudowany w komputer, dla `GetDriveTypeW`.
const DRIVE_FIXED: u32 = 3;

/// Od najmniej do najbardziej ryzykownego: przy kilku kandydatach liczy się najgorszy.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub enum Kind {
    Folder,
    Document,
    Unknown,
    Program,
}

const DOCUMENTS: &[&str] = &[
    "txt", "md", "log", "csv", "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods", "odp", "rtf", "jpg",
    "jpeg", "png", "gif", "webp", "bmp", "svg", "tif", "tiff", "heic", "ico", "mp3", "wav", "flac", "ogg", "m4a", "mp4",
    "mkv", "avi", "mov", "webm", "zip", "rar", "7z", "epub", "json", "xml", "yaml", "yml", "html", "htm", "avif",
    "aac", "wma", "wmv", "m4v", "opus", "mobi", "srt", "ics", "tsv", "ini", "toml", "css", "sql", "rs", "c", "h", "cpp",
    "cs", "go",
];

pub fn by_extension(name: &str) -> Kind {
    let extension = name.rsplit_once('.').map(|(_, kind)| kind.to_lowercase()).unwrap_or_default();
    if risk::is_executable(name) {
        Kind::Program
    } else if DOCUMENTS.contains(&extension.as_str()) {
        Kind::Document
    } else {
        Kind::Unknown
    }
}

/// Plik wymieniony w tekście z ekranu, np. „setup.exe Gotowe”. Przy kilku liczy się najgorszy.
pub fn named_in(text: &str) -> Option<(String, Kind)> {
    let mut worst: Option<(String, Kind)> = None;
    for (dot, _) in text.match_indices('.') {
        let rest = &text[dot + 1..];
        let end = rest.find(|c: char| !c.is_ascii_alphanumeric() && c != '-').unwrap_or(rest.len());
        let name = text[..dot + 1 + end].trim();
        let kind = by_extension(name);
        // Nieznane końcówki to zwykle liczby, adresy albo koniec zdania.
        if kind != Kind::Unknown && dot > 0 && worst.as_ref().is_none_or(|(_, w)| kind >= *w) {
            worst = Some((name.to_owned(), kind));
        }
    }
    worst
}

/// Folder nazwany tak, jak pokazuje go Windows, zamiast ścieżką.
pub fn is_known_folder(name: &str) -> bool {
    const NAMES: &[&str] = &[
        "pulpit", "desktop", "dokumenty", "documents", "pobrane", "downloads", "obrazy", "pictures", "muzyka", "music", // bez tłumaczenia
        "wideo", "videos", "galeria", "gallery", "strona glowna", "home", "ustawienia", "settings", "biblioteki", "libraries", // bez tłumaczenia
    ];
    is_place(name) || NAMES.contains(&fold(name).trim())
}

/// Rodzaj z kolumny „Typ”; `None`, gdy to inna kolumna albo nieznany opis.
fn by_type(text: &str) -> Option<Kind> {
    let text = fold(text);
    let text = text.trim();
    let program = matches!(text, "aplikacja" | "application" | "skrot" | "shortcut" | "skrot internetowy" | "internet shortcut") // bez tłumaczenia
        || ["skrypt", "script", "plik wsadowy", "batch file", "instalatora windows", "windows installer", // bez tłumaczenia
            "wygaszacz ekranu", "screen saver", "wpisy rejestru", "registration entries", "aplikacja html", // bez tłumaczenia
            "html application", "obrazu dysku", "disc image", "element panelu sterowania", "control panel item"]
            .iter()
            .any(|part| text.contains(part));
    let folder = matches!(text, "folder plikow" | "file folder" | "dysk lokalny" | "local disk" | "folder systemowy" | "system folder"); // bez tłumaczenia
    if program {
        Some(Kind::Program)
    } else {
        folder.then_some(Kind::Folder)
    }
}

/// Miejsca bez własnego pliku: dyski, Kosz, Ten komputer.
fn is_place(name: &str) -> bool {
    let name = fold(name);
    let name = name.trim();
    let drive = name.strip_suffix(":)").and_then(|n| n.chars().last()).is_some_and(|c| c.is_ascii_alphabetic());
    drive || risk::is_trash(name) || matches!(name, "ten komputer" | "this pc" | "siec" | "network")
}

/// `found` to pliki o tej nazwie naprawdę leżące w folderze, `details` to pozostałe kolumny.
pub fn judge(name: &str, details: &[String], found: &[Kind], extensions_shown: bool) -> Kind {
    let typed = details.iter().filter_map(|d| by_type(d));
    let worst = |kinds: &mut dyn Iterator<Item = Kind>| {
        kinds.fold(None, |worst: Option<Kind>, kind| Some(worst.map_or(kind, |w| if kind > w { kind } else { w })))
    };
    if by_extension(name) == Kind::Program {
        return Kind::Program;
    }
    if let Some(kind) = worst(&mut found.iter().copied()) {
        return kind;
    }
    if let Some(kind) = worst(&mut typed.into_iter()) {
        return kind;
    }
    match by_extension(name) {
        _ if is_place(name) => Kind::Folder,
        // Bez widocznych rozszerzeń „.pdf” w nazwie niczego nie dowodzi.
        Kind::Document if extensions_shown => Kind::Document,
        _ => Kind::Unknown,
    }
}

/// Rodzaje plików i folderów, które na liście mogą się nazywać `name`.
pub fn matching(folders: &[PathBuf], name: &str) -> Vec<Kind> {
    let kind = |path: PathBuf| match path.is_dir() {
        true => Kind::Folder,
        false => by_extension(&path.file_name().unwrap_or_default().to_string_lossy()),
    };
    paths(folders, name).into_iter().map(kind).collect()
}

pub fn paths(folders: &[PathBuf], name: &str) -> Vec<PathBuf> {
    let wanted = name.to_lowercase();
    let same = |path: &Path| {
        let is = |part: Option<&std::ffi::OsStr>| part.is_some_and(|p| p.to_string_lossy().to_lowercase() == wanted);
        is(path.file_name()) || is(path.file_stem())
    };
    let entries = folders.iter().filter_map(|folder| std::fs::read_dir(folder).ok()).flatten().flatten();
    entries.map(|entry| entry.path()).filter(|path| same(path)).collect()
}

/// Prawdziwe położenie pliku albo folderu na wbudowanym dysku; `None` dla sieci, pendrive'ów i strumieni.
pub fn on_own_disk(path: &Path) -> Option<PathBuf> {
    if path.to_string_lossy().starts_with(['\\', '/']) {
        return None;
    }
    // Rozwija dowiązania i kropki na końcu nazwy, którymi można by schować „.exe”.
    let real = std::fs::canonicalize(path).ok()?.to_string_lossy().strip_prefix(r"\\?\")?.to_owned();
    let drive = real.get(..3).filter(|drive| drive.ends_with(r":\"))?;
    let fixed = unsafe { GetDriveTypeW(&windows::core::HSTRING::from(drive)) } == DRIVE_FIXED;
    (fixed && !real[3..].contains(':')).then(|| PathBuf::from(real))
}

/// Plik przyszedł z zewnątrz: leży w pobranych, tymczasowych albo załącznikach, albo Windows oznaczył go
/// jako pobrany z internetu.
pub fn is_from_outside(path: &Path) -> bool {
    let lower = fold(&path.to_string_lossy());
    let named = [r"\downloads\", r"\pobrane\", r"\temp\", r"\tmp\", r"\inetcache\", r"\content.outlook\", r"\attachments\"];
    let downloads = known_folder(&FOLDERID_Downloads, KF_FLAG_DEFAULT).is_none_or(|folder| lower.starts_with(&fold(&folder.to_string_lossy())));
    let mark = std::fs::read(format!("{}:Zone.Identifier", path.display())).map(|m| String::from_utf8_lossy(&m).into_owned());
    let marked = mark.is_ok_and(|mark| mark.contains("ZoneId=3") || mark.contains("ZoneId=4"));
    downloads || marked || named.iter().any(|folder| lower.contains(folder))
}

/// Usunięcie z tych folderów przenosi do Kosza, a nie kasuje na zawsze.
pub fn recycles(folders: &[PathBuf]) -> bool {
    let plain = |folder: &PathBuf| {
        let real = on_own_disk(folder).filter(|real| real.is_dir());
        real.is_some_and(|real| !fold(&real.to_string_lossy()).contains("$recycle.bin"))
    };
    !folders.is_empty() && folders.iter().all(plain) && !skips_bin()
}

/// Człowiek albo administrator wyłączył Kosz choćby na jednym dysku.
fn skips_bin() -> bool {
    let policy = w!(r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer");
    if [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].iter().any(|root| number(*root, policy, w!("NoRecycleFiles")) == Some(1)) {
        return true;
    }
    let volumes = r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume";
    let mut key = HKEY::default();
    unsafe {
        let path = windows::core::HSTRING::from(volumes);
        if RegOpenKeyExW(HKEY_CURRENT_USER, &path, None, KEY_READ, &mut key).is_err() {
            return false; // ustawienia domyślne, czyli z Koszem
        }
        let mut off = false;
        for i in 0..64 {
            let (mut name, mut len) = ([0u16; 128], 128u32);
            if RegEnumKeyExW(key, i, Some(PWSTR(name.as_mut_ptr())), &mut len, None, None, None, None).is_err() {
                break;
            }
            let volume = windows::core::HSTRING::from_wide(&name[..len as usize]);
            off |= number(key, PCWSTR(volume.as_ptr()), w!("NukeOnDelete")) == Some(1);
        }
        let _ = RegCloseKey(key);
        off
    }
}

fn number(root: HKEY, key: PCWSTR, value: PCWSTR) -> Option<u32> {
    let (mut number, mut size) = (0u32, 4u32);
    let slot = Some(&mut number as *mut u32 as *mut _);
    unsafe { RegGetValueW(root, key, value, RRF_RT_REG_DWORD, None, slot, Some(&mut size)) }.is_ok().then_some(number)
}

/// Okna testów udające Eksploratora i ich foldery.
#[cfg(test)]
pub static SHOWN: std::sync::Mutex<Vec<(isize, PathBuf)>> = std::sync::Mutex::new(Vec::new());

/// Foldery pokazane w oknie; kilka, gdy Eksplorator ma otwarte karty. Wymaga wątku STA.
pub fn shown_in(hwnd: HWND) -> Vec<PathBuf> {
    #[cfg(test)]
    if let Some((_, folder)) = SHOWN.lock().unwrap().iter().find(|(id, _)| *id == window::id(hwnd)) {
        return vec![folder.clone()];
    }
    if matches!(window::class_name(hwnd).as_str(), "Progman" | "WorkerW") {
        return desktop();
    }
    unsafe {
        let Ok(windows) = CoCreateInstance::<_, IShellWindows>(&ShellWindows, None, CLSCTX_ALL) else { return Vec::new() };
        let count = windows.Count().unwrap_or(0);
        let folder = |i: i32| -> Option<PathBuf> {
            let browser: IWebBrowser2 = windows.Item(&VARIANT::from(i)).ok()?.cast().ok()?;
            let owner = browser.HWND().ok()?.0;
            (owner == window::id(hwnd)).then(|| browser.LocationURL().ok())?.and_then(|url| url_path(&url.to_string()))
        };
        (0..count).filter_map(folder).collect()
    }
}

unsafe fn url_path(url: &str) -> Option<PathBuf> {
    let mut buffer = [0u16; 2048];
    let mut len = buffer.len() as u32;
    let url = windows::core::HSTRING::from(url);
    PathCreateFromUrlW(&url, PWSTR(buffer.as_mut_ptr()), &mut len, 0).ok()?;
    let path = String::from_utf16_lossy(&buffer[..(len as usize).min(buffer.len())]);
    Some(PathBuf::from(path.trim_end_matches('\0'))).filter(|p| p.is_absolute())
}

/// Pulpit człowieka i wspólny dla wszystkich kont.
pub fn desktop() -> Vec<PathBuf> {
    [FOLDERID_Desktop, FOLDERID_PublicDesktop].iter().filter_map(|id| known_folder(id, KF_FLAG_DEFAULT)).collect()
}

/// Tu zapisuje zrzuty sam Windows. Folder powstaje dopiero przy pierwszym, więc może go jeszcze nie być.
pub fn screenshots() -> Option<PathBuf> {
    known_folder(&FOLDERID_Screenshots, KF_FLAG_DONT_VERIFY)
}

fn known_folder(id: &windows::core::GUID, how: KNOWN_FOLDER_FLAG) -> Option<PathBuf> {
    unsafe {
        let raw = SHGetKnownFolderPath(id, how, None).ok()?;
        let text = String::from_utf16_lossy(raw.as_wide());
        CoTaskMemFree(Some(raw.0 as *const _));
        Some(PathBuf::from(text))
    }
}

/// W Eksploratorze włączono otwieranie jednym kliknięciem.
pub fn open_with_one_click() -> bool {
    const DOUBLE_CLICK: i32 = 1 << 5;
    let mut state = SHELLSTATEA { _bitfield1: DOUBLE_CLICK, ..Default::default() };
    unsafe { SHGetSetSettings(Some(&mut state), SSF_DOUBLECLICKINWEBVIEW, false) };
    state._bitfield1 & DOUBLE_CLICK == 0
}

pub fn extensions_shown() -> bool {
    let key = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced");
    number(HKEY_CURRENT_USER, key, w!("HideFileExt")) == Some(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn details(texts: &[&str]) -> Vec<String> {
        texts.iter().map(|t| t.to_string()).collect()
    }

    #[test]
    fn hidden_extension_is_not_trusted() {
        assert_eq!(judge("setup.exe", &[], &[], false), Kind::Program);
        assert_eq!(judge("faktura.pdf", &[], &[], true), Kind::Document);
        assert_eq!(judge("faktura.pdf", &[], &[], false), Kind::Unknown);
        assert_eq!(judge("faktura.pdf", &[], &[Kind::Program], false), Kind::Program);
        assert_eq!(judge("faktura", &[], &[Kind::Document], false), Kind::Document);
    }

    #[test]
    fn type_column_decides_when_the_folder_is_unknown() {
        for kind in ["Aplikacja", "Application", "Skrypt programu Windows PowerShell", "Pakiet Instalatora Windows",
                     "Skrypt poleceń systemu Windows", "Windows Batch File", "Skrót"] {
            assert_eq!(judge("setup", &details(&["2026-12-01 10:00", kind, "12 KB"]), &[], false), Kind::Program, "{kind}");
        }
        assert_eq!(judge("Projekty", &details(&["Folder plików"]), &[], false), Kind::Folder);
        assert_eq!(judge("notatka", &details(&["Coś dziwnego"]), &[], false), Kind::Unknown);
    }

    #[test]
    fn files_are_found_in_screen_text() {
        let found = |text| named_in(text).map(|(name, kind)| (name, kind == Kind::Program));
        assert_eq!(found("setup.exe Gotowe"), Some(("setup.exe".into(), true)));
        assert_eq!(found("faktura.pdf.js, 2 MB"), Some(("faktura.pdf.js".into(), true)));
        assert_eq!(found("Mój raport.pdf Otwórz plik"), Some(("Mój raport.pdf".into(), false)));
        assert_eq!(found("Wersja 2.5. Koniec."), None);
    }

    #[test]
    fn only_own_disks_have_a_bin() {
        let home = std::env::current_dir().unwrap();
        assert!(on_own_disk(&home).is_some());
        for path in [r"\\localhost\C$", "//localhost/C$", r"C:\nie ma takiego", r"C:\Windows\win.ini:x"] {
            assert!(on_own_disk(Path::new(path)).is_none(), "{path}");
        }
        assert!(!recycles(&[]) && !recycles(&[r"\\localhost\C$".into()]) && !recycles(&[r"C:\Windows\win.ini".into()]));
        assert_eq!(recycles(&[home]), !skips_bin());
        assert!(is_from_outside(Path::new(r"C:\Users\x\Downloads\a.dat")) && !is_from_outside(Path::new(r"C:\dane\a.dat")));
    }

    #[test]
    fn places_open_without_asking() {
        for name in ["Dysk lokalny (C:)", "Kosz", "Ten komputer"] {
            assert_eq!(judge(name, &[], &[], false), Kind::Folder, "{name}");
        }
    }

    #[test]
    fn finds_what_a_name_really_is() {
        let folder = std::env::temp_dir().join(format!("dockyard-files-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("Projekty")).unwrap();
        for file in ["faktura.pdf.exe", "list.docx", "makro.docm", "Projekty.lnk"] {
            std::fs::write(folder.join(file), "").unwrap();
        }
        let at = [folder.clone()];
        let kinds = |name| judge(name, &[], &matching(&at, name), false);
        assert_eq!(kinds("Faktura.pdf"), Kind::Program);
        assert_eq!(kinds("list"), Kind::Document);
        assert_eq!(kinds("makro"), Kind::Program);
        assert_eq!(kinds("Projekty"), Kind::Program); // folder i skrót o tej samej nazwie
        std::fs::remove_dir_all(folder).unwrap();
    }
}
