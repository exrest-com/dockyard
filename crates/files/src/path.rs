//! Ścieżki takie, jakie przychodzą ze strony: sprawdzone i w jednej postaci, zanim cokolwiek dotknie dysku.

use std::{
    collections::HashSet,
    fs::{self, DirEntry, Metadata},
    iter,
    path::PathBuf,
};
use windows::{
    core::HSTRING,
    Win32::Storage::FileSystem::{GetDriveTypeW, GetLongPathNameW},
};

/// Rodzaje dysków z `GetDriveTypeW`.
pub const REMOVABLE: u32 = 2;
pub const FIXED: u32 = 3;
pub const NETWORK: u32 = 4;
pub const DISC: u32 = 5;

/// Pełna ścieżka na dysku: `C:\`, `C:\folder\plik` albo `\\serwer\zasób\plik`. Nic, gdy to coś innego, na przykład
/// ścieżka względna, urządzenie albo strumień schowany w pliku (`plik.txt:ukryty`).
pub fn normal(path: &str) -> Option<String> {
    let mut path = path.replace('/', "\\");
    if let Some(rest) = path.strip_prefix(r"\\?\UNC\") {
        path = format!(r"\\{rest}");
    } else if let Some(rest) = path.strip_prefix(r"\\?\") {
        path = rest.to_owned();
    }
    let (root, rest) = if let Some(net) = path.strip_prefix(r"\\") {
        let mut parts = net.splitn(3, '\\');
        let (server, share) = (parts.next()?, parts.next()?);
        if server.is_empty() || share.is_empty() || [".", "?"].contains(&server) {
            return None;
        }
        (format!(r"\\{server}\{share}"), parts.next().unwrap_or_default())
    } else {
        let (letter, rest) = path.split_once(':')?;
        let letter = letter.chars().next().filter(|c| letter.len() == 1 && c.is_ascii_alphabetic())?;
        if !rest.is_empty() && !rest.starts_with('\\') {
            return None; // `C:plik` zależy od folderu, w którym akurat stoi program
        }
        (format!(r"{}:\", letter.to_ascii_uppercase()), rest)
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in rest.split('\\') {
        match part {
            "" | "." => {}
            ".." => drop(parts.pop()),
            _ => parts.push(part),
        }
    }
    let odd = |text: &str| text.contains([':', '*', '?', '"', '<', '>', '|', '\0']);
    if parts.iter().any(|part| odd(part)) || root.starts_with('\\') && odd(&root) {
        return None;
    }
    Some(parts.iter().fold(root, |path, part| join(&path, part)))
}

pub fn join(folder: &str, name: &str) -> String {
    format!("{}\\{name}", folder.trim_end_matches('\\'))
}

/// Początek ścieżki, nad którym nie ma już folderu: `C:\` albo `\\serwer\zasób`.
pub fn root(path: &str) -> &str {
    match path.strip_prefix(r"\\") {
        Some(net) => net.match_indices('\\').nth(1).map_or(path, |(at, _)| &path[..at + 2]),
        None => path.get(..3).unwrap_or(path),
    }
}

pub fn is_root(path: &str) -> bool {
    root(path).len() == path.len()
}

pub fn parent(path: &str) -> Option<String> {
    let (up, _) = path.rsplit_once('\\').filter(|_| !is_root(path))?;
    Some(if up.len() < root(path).len() { root(path).to_owned() } else { up.to_owned() })
}

/// Nazwa bez folderu; dla dysku cała ścieżka.
pub fn last(path: &str) -> &str {
    if is_root(path) { path } else { path.rsplit('\\').next().unwrap_or(path) }
}

/// Rozszerzenie małymi literami, bez kropki.
pub fn extension(name: &str) -> String {
    name.rsplit_once('.').map(|(_, end)| end.to_lowercase()).unwrap_or_default()
}

pub fn same(a: &str, b: &str) -> bool {
    a == b || a.to_lowercase() == b.to_lowercase()
}

/// Czy `path` to ten folder albo coś w nim.
pub fn inside(path: &str, folder: &str) -> bool {
    let (path, folder) = (path.to_lowercase(), folder.to_lowercase());
    path == folder || path.starts_with(&join(&folder, ""))
}

/// Czy coś nad tą ścieżką jest w zbiorze. Jedno i drugie małymi literami.
pub fn under(path: &str, folders: &HashSet<String>) -> bool {
    iter::successors(parent(path), |up| parent(up)).any(|up| folders.contains(&up))
}

/// Nazwa z kropką albo spacją na końcu. Powłoka gubi taką końcówkę, więc `dane.` byłoby dla niej plikiem `dane`.
pub fn slippery(path: &str) -> Option<&str> {
    path.strip_prefix(root(path))?.split('\\').find(|name| name.ends_with(['.', ' ']))
}

/// Pełne nazwy zamiast krótkich (`C:\PROGRA~1`), bo takie podaje potem Windows. Czego nie ma na dysku, zostaje bez zmian.
pub fn long(path: &str) -> String {
    if !path.contains('~') {
        return path.to_owned();
    }
    let given = HSTRING::from(raw(path).as_path());
    let mut found = vec![0u16; 1 << 15];
    let length = unsafe { GetLongPathNameW(&given, Some(&mut found)) } as usize;
    match found.get(..length).filter(|found| !found.is_empty()).and_then(|found| normal(&String::from_utf16_lossy(found))) {
        Some(found) => found,
        None => parent(path).map_or_else(|| path.to_owned(), |up| join(&long(&up), last(path))),
    }
}

/// Wszystko w folderze, bez wchodzenia w dowiązania i punkty połączenia. Foldery z OneDrive też są dla Windows punktami
/// specjalnymi, ale mają zwykłą zawartość. `each` przerywa, zwracając `false`; wynik mówi, czy przejrzeliśmy całość.
pub fn walk(folder: PathBuf, mut each: impl FnMut(&DirEntry, &Metadata) -> bool) -> bool {
    let (mut left, mut whole) = (vec![folder], true);
    while let Some(folder) = left.pop() {
        let Ok(entries) = fs::read_dir(folder) else {
            whole = false;
            continue;
        };
        for entry in entries {
            let Ok((entry, about)) = entry.and_then(|entry| entry.metadata().map(|about| (entry, about))) else {
                whole = false;
                break;
            };
            if !each(&entry, &about) {
                return false;
            }
            if about.is_dir() {
                left.push(entry.path());
            }
        }
    }
    whole
}

/// Postać, której Windows nie skraca do 260 znaków i nie „poprawia” (kropka albo spacja na końcu nazwy).
pub fn raw(path: &str) -> PathBuf {
    PathBuf::from(match path.strip_prefix(r"\\") {
        Some(net) => format!(r"\\?\UNC\{net}"),
        None => format!(r"\\?\{path}"),
    })
}

/// Samo istnienie wpisu, bez podążania za dowiązaniem.
pub fn exists(path: &str) -> bool {
    fs::symlink_metadata(raw(path)).is_ok()
}

/// Folder po rozwinięciu dowiązań, liter z `subst` i krótkich nazw, żeby dało się porównać dwie drogi do tego samego miejsca.
pub fn real(folder: &str) -> String {
    let found = fs::canonicalize(raw(folder)).ok();
    found.and_then(|path| normal(&path.to_string_lossy())).unwrap_or_else(|| folder.to_owned())
}

/// Miejsce samego wpisu: dowiązanie zostaje sobą, rozwijamy tylko folder, w którym leży.
pub fn real_place(path: &str) -> String {
    match parent(path) {
        Some(up) => join(&real(&up), last(path)),
        None => real(path),
    }
}

pub fn drive_kind(path: &str) -> u32 {
    if path.starts_with('\\') {
        return NETWORK;
    }
    unsafe { GetDriveTypeW(&HSTRING::from(root(path))) }
}

/// Wnętrze Kosza. Usunięcie stąd byłoby już na stałe.
pub fn in_bin(path: &str) -> bool {
    let inside = |path: &str| path.split('\\').any(|part| part.eq_ignore_ascii_case("$recycle.bin"));
    inside(path) || inside(&real_place(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_places_pass() {
        for (given, clean) in [
            (r"c:\", r"C:\"),
            ("d:", r"D:\"),
            ("C:/Users//Jan/./a/../b/", r"C:\Users\Jan\b"),
            (r"\\?\C:\długa\ścieżka", r"C:\długa\ścieżka"),
            (r"\\?\UNC\nas\foto\a", r"\\nas\foto\a"),
            (r"\\nas\foto\", r"\\nas\foto"),
            (r"C:\..\..\a", r"C:\a"),
        ] {
            assert_eq!(normal(given).as_deref(), Some(clean), "{given}");
        }
        for wrong in ["", "a.txt", r"\a", "C:a.txt", r"C:\a.txt:ukryty", r"\\nas", r"\\.\C:\a", r"\\?\GLOBALROOT\a", "bin:", "shell:Downloads", r"C:\*.txt", "::{645FF040}", "https://a.pl/b", "ł:\\a"] {
            assert_eq!(normal(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn climbs_up_to_the_drive() {
        assert_eq!(parent(r"C:\a\b").as_deref(), Some(r"C:\a"));
        assert_eq!(parent(r"C:\a").as_deref(), Some(r"C:\"));
        assert_eq!(parent(r"C:\"), None);
        assert_eq!(parent(r"\\nas\foto\a").as_deref(), Some(r"\\nas\foto"));
        assert_eq!(parent(r"\\nas\foto"), None);
        assert_eq!((last(r"C:\a\b.txt"), last(r"C:\"), last(r"\\nas\foto")), ("b.txt", r"C:\", r"\\nas\foto"));
        assert_eq!(join(r"C:\", "a"), r"C:\a");
    }

    #[test]
    fn names_windows_would_change_are_seen() {
        assert_eq!((slippery(r"C:\a\dane."), slippery(r"C:\b \c"), slippery(r"\\nas\foto\x.")), (Some("dane."), Some("b "), Some("x.")));
        for fine in [r"C:\", r"C:\a.b\ c.txt", r"\\nas\foto"] {
            assert_eq!(slippery(fine), None, "{fine}");
        }
    }

    #[test]
    fn short_names_become_long() {
        // Krótkie nazwy bywają wyłączone, a ta istnieje prawie zawsze.
        if exists(r"C:\PROGRA~1") {
            let long_one = long(r"C:\PROGRA~1");
            assert!(!long_one.contains('~') && same(&real(r"C:\PROGRA~1"), &long_one), "{long_one}");
            assert_eq!(long(r"C:\PROGRA~1\nie ma\x~1.txt"), format!(r"{long_one}\nie ma\x~1.txt"));
        }
        assert_eq!(long(r"C:\nie ma\A~1"), r"C:\nie ma\A~1");
        assert_eq!(long(r"C:\progra."), r"C:\progra.");
    }

    #[test]
    fn inside_means_whole_names() {
        assert!(inside(r"C:\Zdjęcia\a", r"c:\ZDJĘCIA"));
        assert!(inside(r"C:\a", r"C:\"));
        assert!(!inside(r"C:\Zdjęcia 2", r"C:\Zdjęcia"));
        assert!(in_bin(r"C:\$RECYCLE.BIN\S-1\$RABC.txt"));
        assert!(!in_bin(r"C:\Windows"));
    }
}
