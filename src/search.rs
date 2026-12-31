//! Wyszukiwanie plików w indeksie Windows i lista ostatnio otwieranych.

use crate::shell::Com;
use serde::Serialize;
use std::{collections::HashSet, fs, os::windows::ffi::OsStrExt, path::{Path, PathBuf}};
use windows::{
    core::{h, Interface, Result, HSTRING, PCWSTR},
    Storage::{
        Search::{FolderDepth, IndexerOption, QueryOptions, SortEntry},
        StorageFolder, StorageItemTypes,
    },
    Win32::{
        Storage::FileSystem::GetDriveTypeW,
        System::{
            Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ},
            WindowsProgramming::DRIVE_FIXED,
        },
        UI::Shell::{IShellLinkW, ShellLink},
    },
};

const LIMIT: usize = 8;
/// Tyle trafień przeglądamy, żeby po odsianiu wnętrz programów coś zostało.
const LOOK_THROUGH: u32 = 60;

#[derive(Serialize)]
pub struct Found {
    pub name: String,
    pub target: String,
    /// Folder, w którym leży; skrócony, gdy to folder użytkownika.
    pub place: String,
}

impl Found {
    fn new(path: &Path, home: &Path) -> Option<Self> {
        let parent = path.parent()?;
        Some(Found {
            name: path.file_name()?.to_string_lossy().into_owned(),
            target: path.to_str()?.to_owned(),
            place: parent.strip_prefix(home).unwrap_or(parent).to_string_lossy().into_owned(),
        })
    }
}

fn home() -> PathBuf {
    std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default()
}

/// `$<` to początek słowa w nazwie (szybkie, bo indeks trzyma słowa), `~~` dowolny fragment.
const WORD_START: &str = "$<";
const ANYWHERE: &str = "~~";

/// Wszystkie słowa muszą wystąpić w nazwie. Cudzysłowy odpadają, bo zamknęłyby wartość w zapytaniu.
fn condition(query: &str, operator: &str) -> Option<String> {
    let words: Vec<String> = query
        .replace('"', " ")
        .split_whitespace()
        .map(|word| format!("System.ItemNameDisplay:{operator}\"{word}\""))
        .collect();
    (!words.is_empty()).then(|| words.join(" AND "))
}

/// Pliki i foldery pasujące nazwą, od ostatnio zmienianych. Pytamy wyłącznie indeks,
/// więc odpowiedź jest szybka, ale obejmuje tylko miejsca, które Windows indeksuje.
pub fn files(query: &str) -> Vec<Found> {
    let _com = Com::new();
    let mut found = matching(query, WORD_START);
    if found.len() < LIMIT {
        // „umowa” w środku słowa („podsumowanie”) liczy się dopiero, gdy brakuje lepszych trafień.
        let known: HashSet<String> = found.iter().map(|f| f.target.clone()).collect();
        found.extend(matching(query, ANYWHERE).into_iter().filter(|f| !known.contains(&f.target)));
        found.truncate(LIMIT);
    }
    found
}

fn matching(query: &str, operator: &str) -> Vec<Found> {
    let Some(condition) = condition(query, operator) else { return Vec::new() };
    let home = home();
    let system = home.components().next().map(|c| c.as_os_str().to_ascii_uppercase());
    let others = ('A'..='Z')
        .map(|letter| format!("{letter}:"))
        .filter(|drive| Some(drive.as_ref()) != system.as_deref())
        .map(|drive| format!("{drive}\\"))
        .filter(|root| unsafe { GetDriveTypeW(&HSTRING::from(root)) } == DRIVE_FIXED)
        .map(PathBuf::from);

    let mut found: Vec<(i64, Found)> = std::iter::once(home.clone())
        .chain(others)
        .flat_map(|root| look_in(&root, &condition).unwrap_or_default())
        .filter_map(|(changed, path)| Some((changed, Found::new(&path, &home)?)))
        .collect();
    found.sort_by_key(|(changed, _)| std::cmp::Reverse(*changed));
    found.into_iter().map(|(_, file)| file).take(LIMIT).collect()
}

/// Wnętrza programów i projektów, których człowiek nie szuka po nazwie.
fn is_internal(path: &Path) -> bool {
    path.parent().into_iter().flat_map(Path::components).any(|part| {
        let name = part.as_os_str().to_string_lossy();
        name.starts_with(['.', '$']) || ["node_modules", "AppData", "__pycache__"].iter().any(|n| name == *n)
    })
}

fn look_in(root: &Path, condition: &str) -> Result<Vec<(i64, PathBuf)>> {
    let options = QueryOptions::new()?;
    options.SetFolderDepth(FolderDepth::Deep)?;
    options.SetIndexerOption(IndexerOption::OnlyUseIndexer)?;
    options.SetApplicationSearchFilter(&HSTRING::from(condition))?;
    let order = options.SortOrder()?;
    order.Clear()?;
    order.Append(&SortEntry { PropertyName: h!("System.DateModified").clone(), AscendingOrder: false })?;

    let folder = StorageFolder::GetFolderFromPathAsync(&HSTRING::from(root))?.get()?;
    let items = folder.CreateItemQueryWithOptions(&options)?.GetItemsAsync(0, LOOK_THROUGH)?.get()?;
    let mut found = Vec::new();
    for item in items {
        if found.len() == LIMIT {
            break;
        }
        // Zawartość archiwum ZIP też udaje folder, ale nie ma własnej ścieżki.
        let path = PathBuf::from(item.Path()?.to_os_string());
        if !is_internal(&path) && (item.IsOfType(StorageItemTypes::File)? || path.is_dir()) {
            let changed = item.GetBasicPropertiesAsync()?.get()?.DateModified()?.UniversalTime;
            found.push((changed, path));
        }
    }
    Ok(found)
}

/// Ostatnio otwierane pliki, tak jak zapamiętuje je Windows.
pub fn recent() -> Vec<Found> {
    let _com = Com::new();
    let Some(data) = std::env::var_os("APPDATA") else { return Vec::new() };
    let folder = Path::new(&data).join(r"Microsoft\Windows\Recent");
    let mut links: Vec<_> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")))
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .collect();
    links.sort_by(|a, b| b.cmp(a));

    let home = home();
    let mut seen = HashSet::new();
    links
        .iter()
        .take(60)
        .filter_map(|(_, link)| link_target(link).ok())
        // Dysk sieciowy, który nie odpowiada, zatrzymałby całą listę.
        .filter(|path| !path.starts_with(r"\\") && path.is_file() && seen.insert(path.clone()))
        .filter_map(|path| Found::new(&path, &home))
        .take(LIMIT)
        .collect()
}

fn link_target(link: &Path) -> Result<PathBuf> {
    let wide: Vec<u16> = link.as_os_str().encode_wide().chain([0]).collect();
    let mut path = [0u16; 1024];
    unsafe {
        let shortcut: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        shortcut.cast::<IPersistFile>()?.Load(PCWSTR(wide.as_ptr()), STGM_READ)?;
        shortcut.GetPath(&mut path, std::ptr::null_mut(), 0)?;
    }
    let length = path.iter().position(|c| *c == 0).unwrap_or(path.len());
    Ok(PathBuf::from(String::from_utf16_lossy(&path[..length])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn our_windows_read_what_was_found() {
        let found = Found { name: "umowa.pdf".into(), target: r"C:\a\umowa.pdf".into(), place: "Dokumenty".into() };
        let read = crate::bars::to::<face::find::File>(&found).unwrap();
        assert_eq!((read.name, read.target, read.place), (found.name, found.target, found.place));
    }

    #[test]
    fn condition_keeps_every_word_and_drops_quotes() {
        assert_eq!(condition("  \" ", ANYWHERE), None);
        assert_eq!(
            condition("umowa \"2026", ANYWHERE).unwrap(),
            "System.ItemNameDisplay:~~\"umowa\" AND System.ItemNameDisplay:~~\"2026\""
        );
    }

    #[test]
    fn place_is_relative_to_home() {
        let home = Path::new(r"C:\Users\Jan");
        let own = Found::new(Path::new(r"C:\Users\Jan\Desktop\a.pdf"), home).unwrap();
        assert_eq!((own.name.as_str(), own.place.as_str()), ("a.pdf", "Desktop"));
        assert_eq!(Found::new(Path::new(r"D:\Zdjęcia\b.jpg"), home).unwrap().place, r"D:\Zdjęcia");
    }

    /// Zależy od plików na tym komputerze: `cargo test live_index -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_index() {
        let _com = Com::new();
        for operator in [WORD_START, ANYWHERE] {
            let start = std::time::Instant::now();
            let found = matching("umowa", operator);
            println!("{operator} {} trafień w {:?}", found.len(), start.elapsed());
            for root in [home(), PathBuf::from("F:\\"), PathBuf::from("D:\\")] {
                let start = std::time::Instant::now();
                let n = look_in(&root, &condition("umowa", operator).unwrap()).map(|v| v.len());
                println!("   {} {n:?} {:?}", root.display(), start.elapsed());
            }
        }
        assert!(files("umowa").len() <= LIMIT);
    }

    #[test]
    fn recent_files_exist() {
        assert!(recent().iter().all(|f| Path::new(&f.target).is_file()));
    }
}
