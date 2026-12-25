//! YouTube Music w przeglądarce człowieka, czyli tam, gdzie jest już zalogowany. Otwiera się jako osobne
//! okno bez kart i adresu. Niczego z przeglądarki nie czytamy poza nazwą i tytułem tego okna.

use crate::{shell::Com, taskbar, win};
use std::{path::PathBuf, process::Command, sync::OnceLock};
use windows::{
    core::{w, BOOL, HSTRING, PCWSTR},
    Win32::{
        Foundation::{HWND, LPARAM, TRUE},
        Graphics::Dwm::DWM_CLOAKED_SHELL,
        System::Registry::{RegGetValueW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ},
        UI::WindowsAndMessaging::{EnumWindows, GetWindow, GW_OWNER},
    },
};

const NAME: &str = "YouTube Music";
const HOST: &str = "music.youtube.com";
/// YouTube Music zainstalowane z przeglądarki jako aplikacja.
const INSTALLED: &str = "_crx_cinhimbnkkaeohfgghhklpknlkffjgod";
/// Krótszy skrót tej nazwy przestałby być jednoznaczny.
const SHORTEST: usize = 20;
/// Klasa okien przeglądarek z rodziny Chrome.
const CLASS: &str = "Chrome_WidgetWin_";

pub struct Browser {
    pub id: &'static str,
    pub name: &'static str,
    exe: &'static str,
    /// Tak przedstawia się Windows jako przeglądarka domyślna.
    class: &'static str,
    /// Tym zaczyna się jej nazwa wśród odtwarzaczy.
    session: &'static str,
}

const KNOWN: [Browser; 3] = [
    Browser { id: "chrome", name: "Chrome", exe: "chrome.exe", class: "ChromeHTML", session: "chrome" },
    Browser { id: "brave", name: "Brave", exe: "brave.exe", class: "BraveHTML", session: "brave" },
    Browser { id: "edge", name: "Edge", exe: "msedge.exe", class: "MSEdgeHTM", session: "msedge" },
];

impl Browser {
    fn path(&self) -> Option<PathBuf> {
        let key = format!(r"Software\Microsoft\Windows\CurrentVersion\App Paths\{}", self.exe);
        let found = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter().find_map(|root| read(root, &key, PCWSTR::null()));
        found.map(|path| PathBuf::from(path.trim_matches('"'))).filter(|path| path.is_file())
    }

    /// Jej okno z YouTube Music, jeśli jest otwarte.
    pub fn window(&self) -> Option<HWND> {
        windows().into_iter().find(|window| self.goes_by(&window.app)).map(|window| window.hwnd)
    }

    /// Czy to ona kryje się pod nazwą `app`. Dalej bywa po kropce konto, strona albo `exe`,
    /// a `msedgewebview2.exe` to już okna wbudowane w inne programy.
    fn goes_by(&self, app: &str) -> bool {
        app.to_lowercase().strip_prefix(self.session).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
    }

    /// Osobne okno z tą stroną, na koncie, z którego człowiek ostatnio w niej korzystał.
    pub fn open(&self, url: &str) -> bool {
        let Some(path) = self.path() else { return false };
        win::claim_foreground();
        Command::new(path).arg(format!("--app={url}")).spawn().inspect_err(|e| eprintln!("{}: {e}", self.name)).is_ok()
    }
}

/// Plik przeglądarki, która wśród odtwarzaczy nazywa się `app`.
pub fn exe_of(app: &str) -> Option<&'static str> {
    KNOWN.iter().find(|browser| browser.goes_by(app)).map(|browser| browser.exe)
}

/// Przeglądarki, które są na tym komputerze.
pub fn installed() -> &'static [&'static Browser] {
    static FOUND: OnceLock<Vec<&Browser>> = OnceLock::new();
    FOUND.get_or_init(|| KNOWN.iter().filter(|browser| browser.path().is_some()).collect())
}

pub fn find(id: &str) -> Option<&'static Browser> {
    installed().iter().copied().find(|browser| browser.id == id)
}

/// Ta, w której Windows otwiera odnośniki.
pub fn usual() -> Option<&'static Browser> {
    let key = r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice";
    let class = read(HKEY_CURRENT_USER, key, w!("ProgId"))?;
    installed().iter().copied().find(|browser| class.starts_with(browser.class))
}

pub fn read(root: HKEY, key: &str, name: PCWSTR) -> Option<String> {
    let mut text = [0u16; 512];
    let mut size = size_of_val(&text) as u32;
    let slot = Some(text.as_mut_ptr().cast());
    unsafe { RegGetValueW(root, &HSTRING::from(key), name, RRF_RT_REG_SZ, None, slot, Some(&mut size)) }.ok().ok()?;
    let length = text.iter().position(|c| *c == 0).unwrap_or(text.len());
    Some(String::from_utf16_lossy(&text[..length])).filter(|text| !text.is_empty())
}

/// Czy okno o takiej nazwie (AppUserModelID) pokazuje YouTube Music.
pub fn is_music(app: &str) -> bool {
    app.contains(HOST) || app.split('.').any(is_installed)
}

/// Długiej nazwie przeglądarka wycina środek. Ile zostaje, zależy od liczby członów: 31 znaków na głównym
/// profilu, 20 na kolejnych.
fn is_installed(part: &str) -> bool {
    let length = part.len();
    let (start, end) = (length / 2, length.div_ceil(2));
    (SHORTEST..=INSTALLED.len()).contains(&length)
        && part.is_ascii()
        && INSTALLED.starts_with(&part[..start])
        && INSTALLED.ends_with(&part[length - end..])
}

/// Okno przeglądarki z YouTube Music.
pub struct Window {
    pub hwnd: HWND,
    pub app: String,
    pub title: String,
}

impl Window {
    /// Czy odtwarzacz o tej nazwie to przeglądarka, do której należy to okno.
    pub fn belongs(&self, app: &str) -> bool {
        KNOWN.iter().any(|browser| browser.goes_by(app) && browser.goes_by(&self.app))
    }

    /// Czy to, co gra w programie `app`, gra właśnie tutaj. Przeglądarka zgłasza Windowsowi jedną nazwę
    /// dla wszystkich kart, więc film z sąsiedniej odróżnia dopiero tytuł.
    pub fn plays(&self, app: &str, song: &str) -> bool {
        self.belongs(app) && shows(&self.title, song)
    }
}

/// Czy tytuł okna mówi o tym utworze: „Utwór - YouTube Music”, a w zainstalowanej aplikacji jeszcze
/// z nazwą na początku. Za utworem może stać tylko dopisek po kresce, więc „On” to nie „On My Way”.
fn shows(title: &str, song: &str) -> bool {
    let plain = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mark = |c: char| "-–—|•·".contains(c);
    let (title, song) = (plain(title), plain(song));
    let title = title.strip_prefix(NAME).and_then(|rest| rest.strip_prefix(" - ")).unwrap_or(&title);
    let title = title.strip_suffix(NAME).unwrap_or(title).trim_end().trim_end_matches(mark).trim_end();
    let rest = title.strip_prefix(&song).filter(|_| !song.is_empty());
    rest.is_some_and(|rest| rest.is_empty() || rest.strip_prefix(' ').is_some_and(|rest| rest.starts_with(mark)))
}

/// Okna, w których gra ten utwór. Gdy żaden tytuł nie pasuje, wszystkie z tej przeglądarki.
pub fn holding<'a>(windows: &'a [Window], app: &str, song: &str) -> Vec<&'a Window> {
    let playing: Vec<_> = windows.iter().filter(|window| window.plays(app, song)).collect();
    if playing.is_empty() { windows.iter().filter(|window| window.belongs(app)).collect() } else { playing }
}

/// Okna przeglądarek z YouTube Music, od wierzchu, także z innych pulpitów wirtualnych.
pub fn windows() -> Vec<Window> {
    let _com = Com::new();
    let mut handles: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&mut handles as *mut Vec<HWND> as isize)) };
    let named = |hwnd| {
        let app = taskbar::window_app_id(hwnd).filter(|app| is_music(app))?;
        Some(Window { hwnd, app, title: taskbar::title(hwnd) }).filter(|window| !window.title.is_empty())
    };
    handles.into_iter().filter_map(named).collect()
}

unsafe extern "system" fn collect(hwnd: HWND, param: LPARAM) -> BOOL {
    let owned = GetWindow(hwnd, GW_OWNER).is_ok_and(|owner| !owner.is_invalid());
    if win::is_visible(hwnd) && !owned && is_open(win::cloak(hwnd)) && win::class_name(hwnd).starts_with(CLASS) {
        (*(param.0 as *mut Vec<HWND>)).push(hwnd);
    }
    TRUE
}

/// Okno z innego pulpitu zakrywa powłoka i ono dalej jest otwarte; schowane przez sam program już nie.
fn is_open(cloak: u32) -> bool {
    cloak & !DWM_CLOAKED_SHELL == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    const BRAVE: &str = "Brave.HHP3I3UA7ZRLD35D3DJUZQRU54";

    fn window(app: &str, title: &str) -> Window {
        Window { hwnd: HWND::default(), app: app.into(), title: title.into() }
    }

    #[test]
    fn music_windows_are_known_by_name() {
        for app in [
            "Chrome.music.youtube.com_/",
            "Brave.HHP3I3UA7ZRLD35D3DJUZQRU54.music.youtube.com_/",
            "Chrome._crx_cinhimbnkkaeohfgghhklpknlkffjgod",
            "Chrome._crx_cinhimbnkkghhklpknlkffjgod",
            "Brave._crx_cinhimbnkkghhklpknlkffjgod",
            "Chrome._crx_cinhiknlkffjgod.Profile1",
        ] {
            assert!(is_music(app), "{app}");
        }
        for app in [
            "Chrome",
            BRAVE,
            "Chrome.www.youtube.com_/",
            "",
            "Chrome._crx_kajebgjangfejcanhanjmmbcfd",
            "Chrome._crx_cinhimbnkkfejcanhanjmmbcfd",
            "Chrome._crx_cinhimbnkk",
            "Chrome._crx_",
        ] {
            assert!(!is_music(app), "{app}");
        }
    }

    /// Prawdziwa para z tego komputera: identyfikator aplikacji i nazwa, którą dostało jej okno.
    #[test]
    fn the_middle_is_cut_out_as_browsers_do_it() {
        let (whole, real) = ("_crx_kajebgjangihfbkjfejcanhanjmmbcfd", "_crx_kajebgjangfejcanhanjmmbcfd");
        let short = |name: &str, length: usize| format!("{}{}", &name[..length / 2], &name[name.len() - length.div_ceil(2)..]);
        assert_eq!(short(whole, 31), real);
        assert_eq!(short(INSTALLED, 31), "_crx_cinhimbnkkghhklpknlkffjgod");
        assert!(is_installed(&short(INSTALLED, 31)) && !is_installed(real));
    }

    #[test]
    fn a_film_in_another_tab_is_not_the_music_window() {
        let brave = window("Brave.music.youtube.com_/", "Nocny pociąg - YouTube Music");
        assert!(brave.plays(BRAVE, "Nocny pociąg"));
        assert!(!brave.plays(BRAVE, "Śmieszne koty"));
        assert!(!brave.plays("Chrome", "Nocny pociąg"), "inna przeglądarka");
        assert!(!brave.plays("Spotify.exe", "Nocny pociąg"));
    }

    #[test]
    fn the_title_must_be_this_song() {
        for (title, song) in [
            ("Nocny pociąg - YouTube Music", "Nocny pociąg"),
            ("Nocny pociąg | YouTube Music", "Nocny pociąg"),
            ("Nocny pociąg", "Nocny pociąg"),
            ("YouTube Music - Nocny pociąg - YouTube Music", "Nocny pociąg"),
            ("Nocny pociąg • Zespół - YouTube Music", "Nocny  pociąg "),
            ("Raz - dwa - YouTube Music", "Raz - dwa"),
            ("Music - YouTube Music", "Music"),
        ] {
            assert!(shows(title, song), "{title} / {song}");
        }
        for (title, song) in [
            ("YouTube Music", ""),
            ("YouTube Music", "Music"),
            ("YouTube Music", "YouTube"),
            ("Nocny pociąg - YouTube Music", "Music"),
            ("Nocny pociąg - YouTube Music", "pociąg"),
            ("Nocny pociąg - YouTube Music", "Noc"),
            ("On My Way - YouTube Music", "On"),
            ("Nocny pociąg - YouTube Music", ""),
        ] {
            assert!(!shows(title, song), "{title} / {song}");
        }
    }

    #[test]
    fn embedded_windows_are_not_a_browser() {
        let is_browser = |app: &str| KNOWN.iter().any(|browser| browser.goes_by(app));
        for app in ["Chrome", "chrome.exe", BRAVE, "MSEdge", "msedge.exe", "Chrome.Profile1"] {
            assert!(is_browser(app), "{app}");
        }
        for app in ["msedgewebview2.exe", "Spotify.exe", "chromedriver.exe", ""] {
            assert!(!is_browser(app), "{app}");
        }
    }

    #[test]
    fn windows_on_other_desktops_count() {
        use windows::Win32::Graphics::Dwm::{DWM_CLOAKED_APP, DWM_CLOAKED_INHERITED};
        assert!(is_open(0) && is_open(DWM_CLOAKED_SHELL));
        assert!(!is_open(DWM_CLOAKED_APP) && !is_open(DWM_CLOAKED_INHERITED | DWM_CLOAKED_SHELL));
    }

    #[test]
    fn the_playing_window_goes_first() {
        let list = [
            window("Chrome.music.youtube.com_/", "YouTube Music"),
            window("Chrome.music.youtube.com_/", "Nocny pociąg - YouTube Music"),
            window("MSEdge.music.youtube.com_/", "Inny - YouTube Music"),
        ];
        let titles = |app, song| holding(&list, app, song).iter().map(|window| window.title.as_str()).collect::<Vec<_>>();
        assert_eq!(titles("Chrome", "Nocny pociąg"), ["Nocny pociąg - YouTube Music"]);
        assert_eq!(titles("Chrome", "Nieznany").len(), 2, "nie wiadomo, które, ale na pewno w Chrome");
        assert_eq!(titles("MSEdge", "Nieznany"), ["Inny - YouTube Music"]);
        assert!(titles(BRAVE, "Nocny pociąg").is_empty());
    }

    #[test]
    fn browsers_are_found_on_this_computer() {
        // Edge jest w każdym Windowsie 11, a domyślna, jeśli ją znamy, musi być zainstalowana.
        assert!(find("edge").is_some() && find("own").is_none());
        assert!(usual().is_none_or(|browser| find(browser.id).is_some()));
    }
}
