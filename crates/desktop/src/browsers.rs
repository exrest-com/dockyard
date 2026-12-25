//! Otwieranie stron w wybranej przeglądarce i profilu. Z plików przeglądarki czytamy tylko nazwy
//! i katalogi profili.

use crate::{launch::Start, view::fold};
use serde_json::Value;
use std::path::PathBuf;
use windows::{
    core::{HSTRING, PCWSTR},
    Win32::System::Registry::{RegGetValueW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ},
};

pub struct Browser {
    pub name: &'static str,
    pub exe: &'static str,
    /// Początek identyfikatora, pod którym Windows pamięta przeglądarkę domyślną.
    id: &'static str,
    /// Zmienna z folderem i ścieżka danych; puste, gdy to nie Chromium.
    data: (&'static str, &'static str),
}

const BROWSERS: &[Browser] = &[
    Browser { name: "Chrome", exe: "chrome.exe", id: "ChromeHTML", data: ("LOCALAPPDATA", r"Google\Chrome\User Data") },
    Browser { name: "Edge", exe: "msedge.exe", id: "MSEdge", data: ("LOCALAPPDATA", r"Microsoft\Edge\User Data") },
    Browser { name: "Brave", exe: "brave.exe", id: "Brave", data: ("LOCALAPPDATA", r"BraveSoftware\Brave-Browser\User Data") },
    Browser { name: "Vivaldi", exe: "vivaldi.exe", id: "Vivaldi", data: ("LOCALAPPDATA", r"Vivaldi\User Data") },
    Browser { name: "Opera", exe: "opera.exe", id: "Opera", data: ("APPDATA", r"Opera Software\Opera Stable") },
    Browser { name: "Firefox", exe: "firefox.exe", id: "Firefox", data: ("", "") },
    Browser { name: "Arc", exe: "arc.exe", id: "Arc", data: ("", "") },
    Browser { name: "LibreWolf", exe: "librewolf.exe", id: "LibreWolf", data: ("", "") },
    Browser { name: "Zen", exe: "zen.exe", id: "Zen", data: ("", "") },
    Browser { name: "Waterfox", exe: "waterfox.exe", id: "Waterfox", data: ("", "") },
];

/// Przeglądarki, których nie otwieramy po nazwie, ale ich okna mają te same zasady. Opera GX to też `opera.exe`.
const OTHERS: &[&str] = &[
    "chromium.exe", "thorium.exe", "palemoon.exe", "floorp.exe", "seamonkey.exe", "iexplore.exe", "duckduckgo.exe",
    "comet.exe",
];

pub const KNOWN: &str = "Chrome, Edge, Brave, Vivaldi, Opera, Firefox, Arc, LibreWolf, Zen or Waterfox";

pub fn is_browser(program: &str) -> bool {
    BROWSERS.iter().map(|b| &b.exe).chain(OTHERS).any(|exe| exe.eq_ignore_ascii_case(program))
}

/// „Google Chrome”, „chrome” i „chrome.exe” to ta sama przeglądarka.
pub fn named(name: &str) -> Option<&'static Browser> {
    let name = fold(name);
    let words = || name.split(|c: char| !c.is_alphanumeric());
    let known = |b: &&Browser| words().any(|w| w == fold(b.name)) || name == b.exe || name == b.exe.trim_end_matches(".exe");
    BROWSERS.iter().find(known)
}

pub fn default() -> Option<&'static Browser> {
    let key = r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice";
    let id = registry(HKEY_CURRENT_USER, key, "ProgId")?;
    BROWSERS.iter().find(|b| id.starts_with(b.id))
}

impl Browser {
    /// Uruchomienie z adresem, plikiem albo samej przeglądarki oraz dopisek dla modelu o profilach.
    pub fn start(&self, what: Option<&str>, profile: Option<&str>) -> Result<(Start, String), String> {
        let exe = self.exe_path().ok_or_else(|| format!("{} is not installed", self.name))?;
        let state = self.state();
        let chosen = match (&state, profile) {
            (Some(state), _) => choose(state, profile)?,
            (None, None) => Profile::default(),
            (None, Some(_)) => return Err(format!("{} has no profiles to choose from", self.name)),
        };
        let folder = chosen.folder.map(|folder| format!("--profile-directory={folder}"));
        let args = folder.into_iter().chain(what.map(argument)).collect();
        let note = chosen.note.map(|note| format!("{} {note}\n", self.name)).unwrap_or_default();
        Ok((Start::Program { exe, args }, note))
    }

    fn state(&self) -> Option<Value> {
        let (variable, path) = self.data;
        let folder = PathBuf::from(std::env::var(variable).ok()?).join(path);
        serde_json::from_slice(&std::fs::read(folder.join("Local State")).ok()?).ok()
    }

    fn exe_path(&self) -> Option<PathBuf> {
        let key = format!(r"Software\Microsoft\Windows\CurrentVersion\App Paths\{}", self.exe);
        let found = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter().filter_map(|root| registry(root, &key, ""));
        found.map(|path| PathBuf::from(path.trim_matches('"'))).find(|path| path.is_file())
    }
}

/// Adres jako jeden argument programu. Znaki, które mogłyby go zakończyć i dopisać własną opcję, kodujemy.
fn argument(what: &str) -> String {
    if !what.contains("://") {
        return what.to_owned();
    }
    let unsafe_char = |c: char| c.is_control() || c.is_whitespace() || matches!(c, '"' | '\\' | '<' | '>' | '`');
    let mut out = String::new();
    for c in what.chars() {
        if unsafe_char(c) {
            c.encode_utf8(&mut [0; 4]).bytes().for_each(|byte| out += &format!("%{byte:02X}"));
        } else {
            out.push(c);
        }
    }
    out
}

#[derive(Debug, Default, PartialEq)]
struct Profile {
    folder: Option<String>,
    note: Option<String>,
}

/// Profil o podanej nazwie albo ostatnio używany, żeby przeglądarka nie pytała o niego na starcie.
fn choose(state: &Value, wanted: Option<&str>) -> Result<Profile, String> {
    let cache = state["profile"]["info_cache"].as_object();
    let plain = |folder: &str| !folder.is_empty() && !folder.contains(['"', '/', '\\']);
    let profiles: Vec<(&str, String)> = cache
        .into_iter()
        .flatten()
        .filter(|(folder, _)| plain(folder))
        .map(|(folder, info)| (folder.as_str(), info["name"].as_str().unwrap_or(folder).trim().to_owned()))
        .collect();
    // Nazwą profilu bywa adres e-mail; modelowi wystarczy wtedy nazwa katalogu.
    let shown = |(folder, name): &(&str, String)| if name.contains('@') { folder.to_string() } else { name.clone() };
    let listed = || profiles.iter().map(|p| format!("\"{}\"", shown(p))).collect::<Vec<_>>().join(", ");
    let Some(wanted) = wanted else {
        let last = state["profile"]["last_used"].as_str().unwrap_or("Default");
        let used = profiles.iter().find(|(folder, _)| *folder == last).or(profiles.first());
        let note = used.filter(|_| profiles.len() > 1);
        let note = note.map(|p| format!("profile used: \"{}\". Available profiles: {}.", shown(p), listed()));
        return Ok(Profile { folder: used.map(|(folder, _)| folder.to_string()), note });
    };
    let needle = fold(wanted.trim());
    // Cała nazwa albo katalog, potem początek nazwy, na końcu jej część.
    let fits = |level: usize, folder: &str, name: &str| match level {
        0 => name == needle || folder == needle,
        1 => name.starts_with(&needle),
        _ => name.contains(&needle),
    };
    let at = |level| profiles.iter().filter(|(folder, name)| fits(level, &fold(folder), &fold(name))).collect::<Vec<_>>();
    let found = (0..3).map(at).find(|found| !found.is_empty()).unwrap_or_default();
    match found.as_slice() {
        [(folder, _)] => Ok(Profile { folder: Some(folder.to_string()), note: None }),
        [] => Err(format!("there is no such browser profile; available: {}", listed())),
        _ => Err(format!("more than one browser profile matches; available: {}", listed())),
    }
}

fn registry(root: HKEY, key: &str, name: &str) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut size = std::mem::size_of_val(&buffer) as u32;
    let name = HSTRING::from(name);
    let slot = Some(buffer.as_mut_ptr() as *mut _);
    let read = unsafe {
        RegGetValueW(root, &HSTRING::from(key), PCWSTR(name.as_ptr()), RRF_RT_REG_SZ, None, slot, Some(&mut size))
    };
    read.is_ok().then(|| String::from_utf16_lossy(&buffer[..(size as usize / 2).saturating_sub(1)]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn state() -> Value {
        json!({ "profile": { "last_used": "Profile 1", "info_cache": {
            "Default": { "name": "Dom", "user_name": "ktos@example.com" },
            "Profile 1": { "name": "Praca Żółw" },
            "Profile 2": { "name": "Praca druga" },
            "Profile 3": { "name": "inny@example.com" }
        } } })
    }

    #[test]
    fn matches_profiles_like_a_person() {
        let folder = |wanted| choose(&state(), Some(wanted)).unwrap().folder.unwrap();
        assert_eq!(folder("dom"), "Default");
        assert_eq!(folder("zolw"), "Profile 1");
        assert_eq!(folder("praca dr"), "Profile 2");
        assert_eq!(folder("profile 3"), "Profile 3");
        for wanted in ["praca", "szkoła"] {
            let error = choose(&state(), Some(wanted)).unwrap_err();
            assert!(error.contains("\"Dom\"") && error.contains("\"Profile 3\"") && !error.contains('@'), "{error}");
        }
    }

    #[test]
    fn last_used_profile_by_default() {
        let chosen = choose(&state(), None).unwrap();
        assert_eq!(chosen.folder.as_deref(), Some("Profile 1"));
        let note = chosen.note.unwrap();
        assert!(note.contains("\"Praca Żółw\"") && note.contains("\"Dom\"") && !note.contains('@'));
        let single = json!({ "profile": { "info_cache": { "Default": { "name": "Ja" } } } });
        assert_eq!(choose(&single, None).unwrap(), Profile { folder: Some("Default".into()), note: None });
        assert_eq!(choose(&json!({}), None).unwrap(), Profile::default());
        let bad = json!({ "profile": { "info_cache": { "x\" --renderer": { "name": "Zły" } } } });
        assert!(choose(&bad, Some("zły")).is_err());
    }

    #[test]
    fn recognizes_browsers() {
        assert_eq!(named("Google Chrome").unwrap().exe, "chrome.exe");
        assert_eq!(named("msedge").unwrap().name, "Edge");
        assert!(named("Notatnik").is_none() && named("chromebook").is_none());
        assert!(is_browser("Chrome.exe") && !is_browser("Code.exe") && named("Zen").is_some());
        // Opera GX to też `opera.exe`.
        for exe in ["Arc.exe", "librewolf.exe", "zen.exe", "vivaldi.exe", "opera.exe", "waterfox.exe", "chromium.exe"] {
            assert!(is_browser(exe), "{exe}");
        }
    }

    #[test]
    fn address_stays_one_argument() {
        assert_eq!(argument("https://a.pl/?q=ż\" --x"), "https://a.pl/?q=ż%22%20--x");
        assert_eq!(argument(r"C:\Moje pliki\a.html"), r"C:\Moje pliki\a.html");
    }
}
