//! Otwieranie programów z menu Start, plików, folderów i stron.

use crate::{
    files::{self, Kind},
    input,
    link::Weight,
    risk,
    view::fold,
    window,
};
use std::{
    ffi::c_void,
    mem::size_of,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use windows::{
    core::{Result, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::{CloseHandle, ERROR_CANCELLED, ERROR_NOT_FOUND, HWND},
        Storage::{
            EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_Link_Arguments, PKEY_Link_TargetParsingPath, PKEY_Link_TargetUrl},
            Packaging::Appx::GetApplicationUserModelId,
        },
        System::{
            Com::CoTaskMemFree,
            Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
        },
        UI::{
            Shell::{
                AssocQueryStringW, ASSOCF_NONE, ASSOCSTR, ASSOCSTR_APPID, ASSOCSTR_EXECUTABLE, BHID_EnumItems, IEnumShellItems, IShellItem, IShellItem2,
                PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow},
                SHCreateItemFromParsingName, ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC,
                SHELLEXECUTEINFOW, SIGDN, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
            },
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
};

const APPS_FOLDER: &str = "shell:AppsFolder";

#[derive(Clone, Debug, PartialEq)]
pub struct App {
    pub name: String,
    /// AppUserModelID albo ścieżka programu, tak jak widzi go menu Start; skrót z pulpitu ma tu swoją ścieżkę.
    pub id: String,
}

/// Co model chce otworzyć.
#[derive(Debug, PartialEq)]
pub enum Target {
    /// Strona albo ustawienia Windows.
    Address(String),
    Path(String),
    App(String),
}

/// Sposób otwarcia.
#[derive(Debug, PartialEq)]
pub enum Start {
    /// Tak jak podwójne kliknięcie w Eksploratorze.
    Shell(String),
    /// Program z argumentami, bez udziału powłoki.
    Program { exe: PathBuf, args: Vec<String> },
}

/// Rozpoznaje rodzaj celu. Inne protokoły odrzucamy, bo potrafią uruchamiać programy z parametrami.
pub fn classify(what: &str) -> std::result::Result<Target, String> {
    let what = what.trim().trim_matches('"');
    let lower = what.to_lowercase();
    if what.is_empty() {
        return Err("\"what\" is empty".into());
    }
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("ms-settings:") {
        return Ok(Target::Address(what.to_owned()));
    }
    let path = expand(what);
    let absolute = Path::new(&path).is_absolute() || path.starts_with(r"\\");
    if absolute {
        return Ok(Target::Path(path));
    }
    if what.contains("://") || lower.starts_with("shell:") || lower.starts_with("javascript:") {
        return Err(format!("\"{what}\" is not supported; use an app name, a full path or an http(s) address"));
    }
    Ok(Target::App(what.to_owned()))
}

/// Zamienia `~` i `%ZMIENNA%` na ścieżki.
fn expand(path: &str) -> String {
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    let mut path = match path.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with(['\\', '/']) => home + rest,
        _ => path.to_owned(),
    };
    // Z limitem, bo wartość zmiennej może sama zawierać znak procentu.
    for _ in 0..8 {
        let Some((before, rest)) = path.split_once('%') else { break };
        let Some((name, after)) = rest.split_once('%') else { break };
        let Ok(value) = std::env::var(name) else { break };
        path = format!("{before}{value}{after}");
    }
    path.replace('/', "\\")
}

/// Pytanie do człowieka, gdy otwarcie ścieżki uruchamia kod albo łączy się z cudzym serwerem.
pub fn question(path: &str) -> Option<String> {
    if path.starts_with(r"\\") {
        return Some(words::say!("Otworzyć zasób sieciowy „{path}”?", "Open the network resource “{path}”?"));
    }
    if Path::new(path).is_dir() {
        return None;
    }
    match files::by_extension(path) {
        Kind::Folder | Kind::Document => None,
        Kind::Program => Some(words::say!("Uruchomić „{path}”?", "Run “{path}”?")),
        Kind::Unknown => Some(words::say!("Otworzyć „{path}”? Nie wiadomo, jaki to rodzaj pliku.", "Open “{path}”? It is not known what kind of file this is.")),
    }
}

/// Waga pytania o otwarcie tego pliku. Zwykły jest zainstalowany program, skrót z pulpitu do takiego programu
/// i plik nieznanego rodzaju z własnego dysku, o ile nie wykona go żaden interpreter. Wymaga wątku STA.
pub fn weight(path: &Path) -> Weight {
    if window::are_we_elevated() {
        return Weight::Serious;
    }
    let Some(real) = files::on_own_disk(path).filter(|real| real.is_file() && !files::is_from_outside(real)) else {
        return Weight::Serious;
    };
    let text = real.to_string_lossy().into_owned();
    let name = real.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let lower = fold(&text);
    let usual = match files::by_extension(&name) {
        Kind::Program if lower.ends_with(".exe") => is_in_program_folder(&lower) && is_installed(&text) && !risk::is_installer(&name),
        Kind::Program => {
            let app = App { name, id: text };
            let shown = files::desktop().iter().filter_map(|folder| files::on_own_disk(folder)).any(|d| real.parent() == Some(&d));
            shown && app.is_shortcut() && shortcut_question(&app).is_none()
        }
        Kind::Unknown => real.extension().is_none_or(|kind| {
            let opens = Program::default_for(&format!(".{}", kind.to_string_lossy())).and_then(|program| program.exe);
            opens.is_none_or(|exe| !risk::runs_files(&exe.file_name().unwrap_or_default().to_string_lossy()))
        }),
        Kind::Folder | Kind::Document => true,
    };
    if usual { Weight::Basic } else { Weight::Serious }
}

/// Folder, do którego programy trafiają przez instalację.
fn is_in_program_folder(path: &str) -> bool {
    let folder = |name: &str, below: &str| std::env::var(name).ok().map(|dir| fold(&dir) + below);
    let known = [folder("ProgramFiles", r"\"), folder("ProgramFiles(x86)", r"\"), folder("LOCALAPPDATA", r"\programs\")];
    known.into_iter().flatten().any(|dir| path.starts_with(&dir))
}

/// Czy Enter na tym tekście w pasku adresu Eksploratora albo w wyszukiwarce Start otworzy coś zwykłego,
/// a nie wykona polecenia.
pub fn is_plain(text: &str, installed: impl FnOnce(&str) -> bool) -> bool {
    match classify(text) {
        Ok(Target::Address(_)) => true,
        // Samo sprawdzenie, czy zasób istnieje, połączyłoby się już z cudzym serwerem.
        Ok(Target::Path(path)) => !path.starts_with(r"\\") && Path::new(&path).exists() && question(&path).is_none(),
        Ok(Target::App(name)) => {
            // Nazwa z parametrami albo ścieżką to już polecenie.
            let command = name.contains(['/', '\\', '&', '|', '<', '>', ';', '"', '`', '$', '=', '^']) || name.contains(" -");
            files::is_known_folder(&name) || (!command && !risk::is_executable(&name) && installed(&name))
        }
        Err(_) => false,
    }
}

/// Najlepiej pasująca aplikacja: pełna nazwa, początek, całe słowa, a na końcu identyfikator,
/// dzięki któremu „notepad” znajdzie „Notatnik”.
pub fn best<'a>(apps: &'a [App], wanted: &str) -> Option<&'a App> {
    let wanted = fold(wanted);
    let compact: String = wanted.split_whitespace().collect();
    let score = |app: &App| {
        let name = fold(&app.name);
        let words = |text: &str| -> Vec<String> {
            text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_owned).collect()
        };
        let own = words(&name);
        if name == wanted {
            Some(0)
        } else if name.starts_with(&wanted) {
            Some(1)
        } else if words(&wanted).iter().all(|w| own.iter().any(|o| o.starts_with(w))) {
            Some(2)
        } else if compact.len() >= 4 && fold(&app.id).contains(&compact) {
            Some(3)
        } else {
            None
        }
    };
    let ranked = apps.iter().filter_map(|app| score(app).map(|s| ((s, app.name.len()), app)));
    ranked.min_by_key(|(rank, _)| *rank).map(|(_, app)| app)
}

/// Jak `best`, ale wybacza tak jak człowiek: „uruchom Discorda”, „grę CS2”, „calc.exe”, „open bot”.
/// Tylko do otwierania po nazwie; o tym, co wolno wpisać w wyszukiwarkę, decyduje `best`.
pub fn find<'a>(apps: &'a [App], wanted: &str) -> Option<&'a App> {
    ranked(apps, wanted).map(|(_, app)| app)
}

/// Najgorsze trafienie: nazwa z literówką.
const TYPO: u8 = 8;

/// Najlepsze trafienie i jego miejsce, od zera. Początek dłuższego słowa nie wystarcza, bo „Teams” to nie
/// TeamSpeak, a numer musi się zgadzać, bo „Farming Simulator 22” to nie część 25. Wtedy lepiej oddać
/// modelowi listę nazw.
fn ranked<'a>(apps: &'a [App], wanted: &str) -> Option<(u8, &'a App)> {
    let wanted = bare(wanted);
    let (asked, short) = (arabic(words(&wanted)), compact(&wanted));
    if short.is_empty() {
        return None;
    }
    let plain = asked.concat();
    let score = |app: &App| {
        let name = fold(&app.name);
        let own = arabic(words(&name));
        let joined = compact(&name);
        if joined == short || own.concat() == plain {
            return Some(0);
        }
        if short.len() < 2 || !same_numbers(&own, &asked) {
            return None;
        }
        let initials = |words: &[String]| words.iter().filter_map(|word| initial(word)).collect::<String>();
        let (first, raw) = (initials(&own), initials(&words(&name)));
        let is_first = |short: &str| [&first, &raw].iter().any(|i| *i == short || (short.len() >= 3 && i.starts_with(short)));
        let whole = |w: &String| own.contains(w);
        let starts = |w: &String| own.iter().any(|o| o.starts_with(w.as_str()));
        let anchored = asked.len() > 1 && asked.iter().any(|w| w.len() >= 3 && whole(w));
        if (1..own.len()).any(|n| own[..n].concat() == plain) {
            Some(1)
        } else if asked.iter().all(whole) {
            Some(2)
        } else if anchored && asked.iter().all(starts) {
            Some(3)
        } else if own.len() > 1 && (is_first(&short) || is_first(&plain)) {
            Some(4)
        } else if asked.len() > 1 && asked.iter().all(|w| starts(w) || (w.len() > 1 && first.contains(w.as_str()))) {
            Some(5)
        } else if asked.iter().all(|w| own.iter().any(|o| inflected(o, w))) {
            Some(6)
        } else if short.len() >= 4 && !app.is_shortcut() && !joined.contains(&short) && fold(&app.id).contains(&short) {
            Some(7)
        } else if short.len() >= 5 && distance(&joined, &short) <= short.len() / 7 + 1 {
            Some(TYPO)
        } else {
            None
        }
    };
    let ranked = apps.iter().filter_map(|app| score(app).map(|s| ((s, app.name.len()), app)));
    ranked.min_by_key(|(rank, _)| *rank).map(|((score, _), app)| (score, app))
}

/// Sama nazwa: bez słów „program” czy „gra” na początku i bez rozszerzenia pliku.
fn bare(wanted: &str) -> String {
    const FILLERS: &[&str] = &["program", "programu", "aplikacja", "aplikacje", "gra", "gre", "app", "the"]; // bez tłumaczenia
    let folded = fold(wanted.trim());
    let name = [".exe", ".lnk", ".url"].iter().find_map(|end| folded.strip_suffix(end)).unwrap_or(&folded);
    match name.split_once(' ') {
        Some((first, rest)) if FILLERS.contains(&first) => rest.trim().to_owned(),
        _ => name.to_owned(),
    }
}

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_owned).collect()
}

fn compact(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).collect()
}

/// „Euro Truck Simulator 2” to „ets2”: litera ze słowa, a liczba w całości.
fn initial(word: &str) -> Option<String> {
    let number = word.chars().all(|c| c.is_ascii_digit());
    if number { Some(word.to_owned()) } else { word.chars().next().map(String::from) }
}

/// „Diablo IV” to „Diablo 4”. Samo „vi” to jeszcze nie numer.
fn arabic(words: Vec<String>) -> Vec<String> {
    const NUMBERS: [&str; 9] = ["i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix"];
    if words.len() < 2 {
        return words;
    }
    let number = |word: String| match NUMBERS.iter().position(|roman| *roman == word) {
        Some(at) => (at + 1).to_string(),
        None => word,
    };
    words.into_iter().map(number).collect()
}

/// Czy każdy numer z prośby jest też w nazwie programu.
fn same_numbers(own: &[String], asked: &[String]) -> bool {
    fn number(word: &str) -> &str {
        &word[word.trim_end_matches(|c: char| c.is_ascii_digit()).len()..]
    }
    asked.iter().all(|word| {
        // „mp3” to początek „MP3tag”, a nie trzecia część czegoś.
        let part_of_word = number(word) != word && own.iter().any(|o| o.starts_with(word.as_str()));
        number(word).is_empty() || part_of_word || own.iter().any(|o| number(o) == number(word))
    })
}

/// To samo słowo w innym przypadku: „kalkulatorem” i „kalkulator”.
fn inflected(own: &str, word: &str) -> bool {
    let shared = own.chars().zip(word.chars()).take_while(|(a, b)| a == b).count();
    let longest = own.chars().count().max(word.chars().count());
    own == word || shared >= longest.saturating_sub(2).max(4)
}

/// Ile liter trzeba zmienić, dodać lub usunąć.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, from) in a.chars().enumerate() {
        let mut corner = std::mem::replace(&mut row[0], i + 1);
        for (j, to) in b.iter().enumerate() {
            let changed = corner + usize::from(from != *to);
            corner = row[j + 1];
            row[j + 1] = changed.min(corner + 1).min(row[j] + 1);
        }
    }
    row[b.len()]
}

/// Nazwy, z których model może wybrać, gdy ta podana do niczego nie pasuje. Najpierw skróty z pulpitu,
/// bo po nie człowiek sięga najczęściej.
pub fn names(apps: &[App]) -> String {
    let mut names: Vec<(bool, &str)> = apps.iter().map(|app| (!app.is_shortcut(), app.name.as_str())).collect();
    names.sort_unstable();
    names.dedup();
    let mut text = String::new();
    for (_, name) in names.into_iter().filter(|(_, name)| name.len() <= 48) {
        if text.len() > 7_000 {
            break;
        }
        text += if text.is_empty() { "" } else { ", " };
        text += name;
    }
    text
}

/// Narzędzia Windows, których menu Start nie zawsze wymienia. Lista jest zamknięta, bo w tym samym
/// folderze leżą też programy, które np. od razu wylogowują.
pub fn built_in(name: &str) -> Option<String> {
    let file = match fold(name.trim()).trim_end_matches(".exe") {
        "explorer" | "file explorer" | "windows explorer" | "eksplorator" | "eksplorator plikow" => "explorer.exe",
        "taskmgr" | "task manager" | "menedzer zadan" => r"System32\Taskmgr.exe",
        "cmd" | "command prompt" | "wiersz polecenia" => r"System32\cmd.exe",
        "control" | "control panel" | "panel sterowania" => r"System32\control.exe",
        _ => return None,
    };
    Some(format!(r"{}\{file}", std::env::var("WINDIR").ok()?))
}

impl App {
    /// Skrót z pulpitu. Menu Start też podaje czasem pełną ścieżkę, ale wtedy samego programu.
    fn is_shortcut(&self) -> bool {
        let id = self.id.to_lowercase();
        Path::new(&self.id).is_absolute() && (id.ends_with(".lnk") || id.ends_with(".url"))
    }
}

/// Menu Start i skróty z pulpitu: gry i część programów zostawiają skrót tylko tam.
pub fn all() -> Result<Vec<App>> {
    let mut found = apps()?;
    for shortcut in files::desktop().iter().filter_map(|folder| std::fs::read_dir(folder).ok()).flatten().flatten() {
        let path = shortcut.path();
        let Some(name) = path.file_stem().map(|name| name.to_string_lossy().into_owned()) else { continue };
        let app = App { name, id: path.to_string_lossy().into_owned() };
        if app.is_shortcut() && !found.iter().any(|other| fold(&other.name) == fold(&app.name)) {
            found.push(app);
        }
    }
    Ok(found)
}

/// Pytanie do człowieka przed otwarciem skrótu z pulpitu. Skrót do zwykłego, zainstalowanego programu albo
/// gry otwieramy od razu, bo człowiek sam o niego poprosił. Każdy inny mógłby wykonać polecenie.
pub fn shortcut_question(app: &App) -> Option<String> {
    if !app.is_shortcut() {
        return None;
    }
    let question = words::say!("Otworzyć skrót „{}” z pulpitu?", "Open the shortcut “{}” from the desktop?", app.name);
    let own = files::on_own_disk(Path::new(&app.id)).is_some_and(|path| !files::is_from_outside(&path));
    let plain = own && match link_target(app) {
        Some(target) if app.id.to_lowercase().ends_with(".url") => is_game_or_page(&target),
        Some(target) => is_installed(&target),
        None => false,
    };
    match arguments(app) {
        _ if !plain => Some(question),
        Ok(added) if are_usual(&added) => None,
        Ok(added) => Some(words::say!("{question} Przekazuje programowi: „{}”.", "{question} It passes this to the program: “{}”.", added.chars().take(120).collect::<String>())),
        Err(()) => Some(question),
    }
}

/// Parametry, które skrót dokłada programowi.
fn arguments(app: &App) -> std::result::Result<String, ()> {
    let path = HSTRING::from(app_path(app));
    let read = unsafe { SHCreateItemFromParsingName::<_, _, IShellItem2>(&path, None).and_then(|item| item.GetString(&PKEY_Link_Arguments)) };
    match read {
        Ok(raw) => Ok(unsafe { take(raw) }.trim().to_owned()),
        Err(e) if e.code() == ERROR_NOT_FOUND.to_hresult() => Ok(String::new()),
        Err(_) => Err(()),
    }
}

/// Tylko to, co instalatory same wpisują w skróty. Inne parametry potrafią np. wgrać przeglądarce
/// obce rozszerzenie albo otworzyć obcy plik.
fn are_usual(arguments: &str) -> bool {
    const USUAL: &[&str] = &[
        "--processstart", "--source-shortcut-location", "--profile-directory", "--app-id", "--open", "--launch-product",
        "--launch-patchline",
    ];
    let plain = arguments.chars().all(|c| c.is_alphanumeric() || " -_.=\"".contains(c));
    let mut switches = arguments.split(' ').filter(|part| part.starts_with('-')).map(|part| part.split('=').next().unwrap_or(part).to_lowercase());
    let named = arguments.is_empty() || arguments.starts_with('-');
    plain && named && switches.all(|switch| USUAL.contains(&switch.as_str()))
}

/// Program, do którego prowadzi skrót z pulpitu, a którego już nie ma, np. odinstalowana gra.
pub fn missing(app: &App) -> Option<String> {
    let target = link_target(app).filter(|_| app.is_shortcut())?;
    let gone = Path::new(&target).is_absolute() && !target.starts_with(r"\\") && !Path::new(&target).exists();
    gone.then_some(target)
}

fn is_game_or_page(address: &str) -> bool {
    const PLAIN: &[&str] = &["steam://rungameid/", "com.epicgames.launcher://apps/", "https://", "http://"];
    let address = address.to_lowercase();
    PLAIN.iter().any(|start| address.starts_with(start))
}

/// Zwykły program na dysku. Te z samego Windows i interpretery potrafią wykonać to, co dostaną
/// w parametrach skrótu, a w pobranych i tymczasowych leży cokolwiek.
fn is_installed(target: &str) -> bool {
    let (path, lower) = (Path::new(target), fold(target));
    let file = path.file_name().map(|name| fold(&name.to_string_lossy())).unwrap_or_default();
    let fresh = [r"\downloads\", r"\temp\", r"\desktop\"].iter().any(|folder| lower.contains(folder));
    let windows = std::env::var("WINDIR").is_ok_and(|dir| lower.starts_with(&fold(&dir)));
    let usual = !lower.starts_with(r"\\") && !fresh && !windows && file.ends_with(".exe") && !risk::runs_files(&file);
    usual && files::on_own_disk(path).is_some_and(|real| real.is_file() && !files::is_from_outside(&real))
}

/// Program podany ścieżką, który człowiek i tak ma w menu Start albo na pulpicie; model tak zgaduje
/// np. Kalkulator. Otwieramy go wtedy jak po nazwie, bez podanej ścieżki.
pub fn known_at<'a>(apps: &'a [App], path: &str) -> Option<&'a App> {
    // Aplikacje ze Sklepu mają w folderze Windows tylko zaślepki.
    let stub = match Path::new(path).file_stem().map(|name| fold(&name.to_string_lossy()))?.as_str() {
        "calc" => Some("calc"),
        "notepad" => Some("notepad"),
        "mspaint" => Some("paint"),
        "snippingtool" => Some("screensketch"),
        _ => None,
    };
    let folder = Path::new(path).parent().map(|folder| fold(&folder.to_string_lossy()))?;
    let windows = fold(&std::env::var("WINDIR").ok()?);
    if stub.is_some() && (folder == windows || folder == format!(r"{windows}\system32")) {
        return best(apps, stub?);
    }
    if !is_installed(path) {
        return None;
    }
    let same = |app: &&App| link_target(app).is_some_and(|target| fold(&target) == fold(path));
    // Ten sam program bywa też stroną albo grą uruchamianą z parametrami.
    apps.iter().filter(same).min_by_key(|app| arguments(app).map_or(usize::MAX, |added| added.len()))
}

/// To samo, co „Wszystkie aplikacje” w menu Start, bez deinstalatorów.
pub fn apps() -> Result<Vec<App>> {
    let mut apps = Vec::new();
    unsafe {
        let folder: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(APPS_FOLDER), None)?;
        let entries: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            let mut slot = [None];
            let mut fetched = 0;
            let _ = entries.Next(&mut slot, Some(&mut fetched));
            let Some(item) = slot[0].take().filter(|_| fetched == 1) else { break };
            let names = (display_name(&item, SIGDN_NORMALDISPLAY), display_name(&item, SIGDN_PARENTRELATIVEPARSING));
            if let (Ok(name), Ok(id)) = names {
                let lower = fold(&name);
                if !["uninstall", "odinstaluj", "deinstal"].iter().any(|w| lower.contains(w)) {
                    apps.push(App { name, id });
                }
            }
        }
    }
    Ok(apps)
}

unsafe fn display_name(item: &IShellItem, kind: SIGDN) -> Result<String> {
    item.GetDisplayName(kind).map(|raw| take(raw))
}

/// Kopiuje tekst z powłoki i zwalnia jej pamięć.
unsafe fn take(raw: PWSTR) -> String {
    let text = String::from_utf16_lossy(raw.as_wide());
    CoTaskMemFree(Some(raw.0 as *const c_void));
    text
}

/// Program, którego okna spodziewamy się po otwarciu czegoś.
#[derive(Clone, Debug, Default)]
pub struct Program {
    /// AppUserModelID.
    id: Option<String>,
    exe: Option<PathBuf>,
}

impl Program {
    pub fn of_exe(exe: impl Into<PathBuf>) -> Self {
        Program { id: None, exe: Some(exe.into()) }
    }

    pub fn of_app(app: &App) -> Self {
        let exe = link_target(app).filter(|target| !target.contains("://")).map(PathBuf::from);
        Program { id: (!app.is_shortcut()).then(|| app.id.clone()), exe }
    }

    /// Domyślny program dla rodzaju pliku (`.pdf`) albo protokołu (`ms-settings`).
    fn default_for(kind: &str) -> Option<Self> {
        let (id, exe) = (association(ASSOCSTR_APPID, kind), association(ASSOCSTR_EXECUTABLE, kind));
        // Okno „Otwórz za pomocą” oznacza, że nie ma programu domyślnego.
        let exe = exe.map(PathBuf::from).filter(|p| !p.ends_with("OpenWith.exe"));
        (id.is_some() || exe.is_some()).then_some(Program { id, exe })
    }

    /// Program, który otworzy ten cel w powłoce; `None`, gdy nie wiadomo.
    pub fn opening(target: &Target) -> Option<Self> {
        match target {
            Target::Address(address) if address.contains("://") => {
                crate::browsers::default().map(|b| Program::of_exe(b.exe)).or_else(|| Program::default_for("https"))
            }
            Target::Address(_) => Program::default_for("ms-settings"),
            Target::Path(path) if Path::new(path).is_dir() => Some(Program::of_exe("explorer.exe")),
            Target::Path(path) if risk::is_executable(path) => Some(Program::of_exe(path)),
            Target::Path(path) => Program::default_for(&format!(".{}", Path::new(path).extension()?.to_string_lossy())),
            Target::App(_) => None,
        }
    }

    pub fn owns(&self, hwnd: HWND) -> bool {
        let process = window::pid(hwnd);
        // Strony zainstalowane z przeglądarki mają wspólny exe, więc identyfikator ma pierwszeństwo.
        let id = window_app_id(hwnd).or_else(|| package_id(process));
        if self.id.is_some() && id == self.id {
            return true;
        }
        let Some(exe) = &self.exe else { return false };
        window::exe_path(process).is_some_and(|path| is_same_program(exe, Path::new(&path)))
    }
}

/// Ten sam program albo program z jego folderu: część aplikacji startuje przez własny aktualizator.
fn is_same_program(expected: &Path, path: &Path) -> bool {
    let text = |p: &Path| fold(&p.to_string_lossy());
    if expected.file_name().map(|n| fold(&n.to_string_lossy())) == path.file_name().map(|n| fold(&n.to_string_lossy())) {
        return true;
    }
    let shared = |folder: &str| {
        let depth = folder.split('\\').filter(|part| !part.is_empty()).count();
        depth < 3 || folder.contains(r"\windows") || folder.ends_with(r"\downloads") || folder.ends_with(r"\desktop")
    };
    let folder = expected.parent().map(text).unwrap_or_default();
    !shared(&folder) && text(path).starts_with(&format!("{folder}\\"))
}

fn association(what: ASSOCSTR, kind: &str) -> Option<String> {
    let kind = HSTRING::from(kind);
    let mut buffer = [0u16; 1024];
    let mut len = buffer.len() as u32;
    let slot = Some(PWSTR(buffer.as_mut_ptr()));
    unsafe { AssocQueryStringW(ASSOCF_NONE, what, &kind, PCWSTR::null(), slot, &mut len) }.ok().ok()?;
    let text = buffer.iter().position(|c| *c == 0).map(|end| String::from_utf16_lossy(&buffer[..end]))?;
    Some(text).filter(|t| !t.is_empty())
}

/// Okno działającej już aplikacji, najwyższe na ekranie.
pub fn running(app: &App) -> Option<isize> {
    let exe = link_target(app).map(|path| fold(&path));
    let belongs = |hwnd: &HWND| {
        let process = window::pid(*hwnd);
        match window_app_id(*hwnd).or_else(|| package_id(process)) {
            Some(id) if !app.is_shortcut() => id == app.id,
            _ => exe.is_some() && window::exe_path(process).map(|path| fold(&path)) == exe,
        }
    };
    window::list().iter().find(|h| belongs(h)).map(|h| window::id(*h))
}

fn link_target(app: &App) -> Option<String> {
    unsafe {
        let path = HSTRING::from(app_path(app));
        let item: IShellItem2 = SHCreateItemFromParsingName(&path, None).ok()?;
        let target = [PKEY_Link_TargetParsingPath, PKEY_Link_TargetUrl].iter().find_map(|key| item.GetString(key).ok());
        target.map(|raw| take(raw))
    }
}

fn window_app_id(hwnd: HWND) -> Option<String> {
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd).ok()?;
        let value = store.GetValue(&PKEY_AppUserModel_ID).ok()?.to_string();
        Some(value).filter(|v| !v.is_empty())
    }
}

fn package_id(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = [0u16; 256];
        let mut len = buffer.len() as u32;
        let read = GetApplicationUserModelId(process, &mut len, Some(PWSTR(buffer.as_mut_ptr())));
        let _ = CloseHandle(process);
        read.is_ok().then(|| String::from_utf16_lossy(&buffer[..len.saturating_sub(1) as usize]))
    }
}

pub fn app_path(app: &App) -> String {
    if app.is_shortcut() {
        return app.id.clone();
    }
    format!("{APPS_FOLDER}\\{}", app.id)
}

/// Plik programu z menu Start; aplikacje ze Sklepu go nie mają.
pub fn exe_of(apps: &[App], name: &str) -> Option<PathBuf> {
    // Tu bez zgadywania literówek, bo plik trafiłby do innego programu.
    let app = ranked(apps, name).filter(|(score, _)| *score < TYPO).map(|(_, app)| app);
    let path = app.and_then(link_target).or_else(|| built_in(name))?;
    Some(PathBuf::from(path)).filter(|p| p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")))
}

pub fn start(what: &Start) -> std::result::Result<(), String> {
    let (exe, args) = match what {
        Start::Shell(target) => return execute(target),
        Start::Program { exe, args } => (exe, args),
    };
    input::claim_foreground();
    let folder = exe.parent().unwrap_or(Path::new("C:\\"));
    let mut command = Command::new(exe);
    command.args(args).current_dir(folder).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    command.spawn().map(drop).map_err(|e| format!("could not start \"{}\": {e}", exe.display()))
}

/// Otwiera cel tak, jakby kliknięto go dwa razy w Eksploratorze.
fn execute(target: &str) -> std::result::Result<(), String> {
    let file = HSTRING::from(target);
    let folder = Path::new(target)
        .parent()
        .filter(|p| !target.contains("://") && !target.starts_with("shell:") && p.is_dir())
        .map(|p| HSTRING::from(p.as_os_str()));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpFile: PCWSTR(file.as_ptr()),
        lpDirectory: folder.as_ref().map_or(PCWSTR::null(), |f| PCWSTR(f.as_ptr())),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    input::claim_foreground();
    unsafe { ShellExecuteExW(&mut info) }.map_err(|e| {
        if e.code() == ERROR_CANCELLED.to_hresult() {
            "the user declined the administrator prompt".to_owned()
        } else {
            format!("could not open \"{target}\": {}", e.message())
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, id: &str) -> App {
        App { name: name.into(), id: id.into() }
    }

    #[test]
    fn matches_like_a_person() {
        let apps = [
            app("Notatnik", "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App"),
            app("Word", "Microsoft.Office.WINWORD.EXE.15"),
            app("WordPad", "wordpad.exe"),
            app("Visual Studio Code", "Microsoft.VisualStudioCode"),
            app("Eksplorator plików", "Microsoft.Windows.Explorer"),
        ];
        let name = |wanted: &str| best(&apps, wanted).map(|a| a.name.as_str());
        assert_eq!(name("notatnik"), Some("Notatnik"));
        assert_eq!(name("Notepad"), Some("Notatnik"));
        assert_eq!(name("word"), Some("Word"));
        assert_eq!(name("vis code"), Some("Visual Studio Code"));
        assert_eq!(name("eksplorator plikow"), Some("Eksplorator plików"));
        assert_eq!(name("photoshop"), None);
    }

    #[test]
    fn finds_what_the_owner_asked_for() {
        let apps = [
            app("Kalkulator", "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"),
            app("Notatnik", "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App"),
            app("Discord", "com.squirrel.Discord.Discord"),
            app("Discord Canary", "com.squirrel.DiscordCanary.DiscordCanary"),
            app("OpenBot", "OpenBot"),
            app("Word", "Microsoft.Office.WINWORD.EXE.15"),
            app("WordCraft", "wordcraft"),
            app("World of Tanks EU", "wot"),
            app("Counter-Strike 2", "steam-2"),
            app("Counter-Strike Global Offensive", "steam-go"),
            app("Euro Truck Simulator 2", "steam-ets"),
            app("Grand Theft Auto V Legacy", r"C:\Pulpit\Grand Theft Auto V Legacy.lnk"),
            app("FiveM", r"C:\Pulpit\FiveM.lnk"),
            app("Epic Games Launcher", "epic"),
            app("Google Chrome", "Chrome"),
            app("Visual Studio Code - Insiders", "code"),
            app("Farming Simulator 25", "fs25"),
            app("Diablo IV", r"C:\Pulpit\Diablo IV.lnk"),
            app("TeamSpeak 3 Client", "TeamSpeak.Client"),
            app("SignalRgb", "WhirlwindFX.SignalRgb"),
            app("Riot Client", "riot"),
            app("MP3tag", "mp3tag"),
        ];
        for (wanted, name) in [
            ("Farming Simulator", "Farming Simulator 25"),
            ("farming simulatora 25", "Farming Simulator 25"),
            ("Diablo 4", "Diablo IV"),
            ("Diablo", "Diablo IV"),
            ("gta v", "Grand Theft Auto V Legacy"),
            ("gtav", "Grand Theft Auto V Legacy"),
            ("GTA5", "Grand Theft Auto V Legacy"),
            ("counter strike 2", "Counter-Strike 2"),
            ("team speak", "TeamSpeak 3 Client"),
            ("signal rgb", "SignalRgb"),
            ("Epica", "Epic Games Launcher"),
            ("epic games", "Epic Games Launcher"),
            ("Riota", "Riot Client"),
            ("vis code", "Visual Studio Code - Insiders"),
            ("mp3 tag", "MP3tag"),
            ("kalkulator", "Kalkulator"),
            ("calc.exe", "Kalkulator"),
            ("Calculator", "Kalkulator"),
            ("kalkulatora", "Kalkulator"),
            ("notepad.exe", "Notatnik"),
            ("Discorda", "Discord"),
            ("discord canary", "Discord Canary"),
            ("diskord", "Discord"),
            ("open bot", "OpenBot"),
            ("Open Bota", "OpenBot"),
            ("program Word", "Word"),
            ("CS2", "Counter-Strike 2"),
            ("CS GO", "Counter-Strike Global Offensive"),
            ("ets2", "Euro Truck Simulator 2"),
            ("GTA", "Grand Theft Auto V Legacy"),
            ("gta 5", "Grand Theft Auto V Legacy"),
            ("Five M", "FiveM"),
            ("grę FiveM", "FiveM"),
            ("chroma", "Google Chrome"),
            ("vs code", "Visual Studio Code - Insiders"),
            ("World of Tanks", "World of Tanks EU"),
        ] {
            assert_eq!(find(&apps, wanted).map(|app| app.name.as_str()), Some(name), "{wanted}");
        }
        for wanted in [
            "photoshop", "metin", "a", "", ".exe", "-", "program", "Teams", "Microsoft Teams", "Signal", "Farming Simulator 22",
            "farming simulator 2", "Diablo 2", "diablo 3", "Counter-Strike 1.6", "GTA 6", "gta4", "cs3", "kalk",
        ] {
            assert_eq!(find(&apps, wanted), None, "{wanted}");
        }
        assert!(names(&apps).starts_with("Diablo IV, FiveM, Grand Theft Auto V Legacy, Counter-Strike 2, "));
    }

    #[test]
    fn asks_about_shortcuts_that_could_run_anything() {
        assert!(app("a", r"C:\x\a.lnk").is_shortcut() && app("a", r"C:\x\a.URL").is_shortcut());
        assert!(!app("a", r"C:\x\a.exe").is_shortcut() && !app("a", "steam://a.url").is_shortcut());
        assert!(shortcut_question(&app("a", r"C:\nie ma\a.lnk")).is_some());
        assert!(shortcut_question(&app("a", "Chrome")).is_none());
        for plain in ["steam://rungameid/730", "https://example.com", "com.epicgames.launcher://apps/x?action=launch"] {
            assert!(is_game_or_page(plain), "{plain}");
        }
        for other in ["file:///C:/x.exe", "steam://run/730//-x", "ms-msdt:/id", r"C:\x.exe", ""] {
            assert!(!is_game_or_page(other), "{other}");
        }
        for other in [
            r"C:\Windows\System32\cmd.exe", r"C:\Windows\System32\rundll32.exe", r"C:\nie ma.exe", r"\\serwer\a.exe",
            r"C:\Users\x\Downloads\setup.exe", "",
        ] {
            assert!(!is_installed(other), "{other}");
        }
    }

    #[test]
    fn unusual_shortcut_parameters_ask() {
        for usual in [
            "", "--processStart Discord.exe", "--source-shortcut-location=desktop", "--open",
            "--profile-directory=Default --app-id=jcenkgcnbklfphmndhcifehhmhfagcme", "--profile-directory=\"Profile 1\"",
            "--launch-product=valorant --launch-patchline=live",
        ] {
            assert!(are_usual(usual), "{usual}");
        }
        for other in [
            "--load-extension=C:\\x", "--open --no-sandbox", "https://example.com", r"C:\x\a.js", "/c del", "x.js", "--app-id=a --proxy-server=x",
            "--processStart a.exe --process-start-args \"x\"", "--open;x",
        ] {
            assert!(!are_usual(other), "{other}");
        }
    }

    #[test]
    fn a_path_opens_only_what_is_in_the_start_menu() {
        let apps = [
            app("Kalkulator", "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"),
            app("Paint", "Microsoft.Paint_8wekyb3d8bbwe!App"),
            app("Install Additional Tools", r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\cmd.exe"),
        ];
        let windows = std::env::var("WINDIR").unwrap();
        let name = |path: &str| known_at(&apps, path).map(|app| app.name.as_str());
        assert_eq!(name(&format!(r"{windows}\System32\calc.exe")), Some("Kalkulator"));
        assert_eq!(name(&format!(r"{windows}\System32\mspaint.exe")), Some("Paint"));
        for other in [r"System32\cmd.exe", r"System32\shutdown.exe", r"Temp\calc.exe", r"System32\..\Temp\calc.exe"] {
            assert_eq!(name(&format!(r"{windows}\{other}")), None, "{other}");
        }
        assert_eq!(name(r"C:\x\calc.exe"), None);
    }

    #[test]
    #[ignore = "zależy od zainstalowanych programów"]
    fn finds_shortcuts_on_the_desktop() {
        let _com = crate::link::Com::new(crate::link::Apartment::Single);
        let start = std::time::Instant::now();
        let apps = all().unwrap();
        println!("{} programów, {} ms, nazwy: {} znaków", apps.len(), start.elapsed().as_millis(), names(&apps).len());
        for wanted in std::env::var("DOCKYARD_TEST_APPS").unwrap_or_default().split(';').filter(|name| !name.is_empty()) {
            let app = if wanted.contains('\\') { known_at(&apps, wanted) } else { find(&apps, wanted) };
            println!("{wanted} -> {:?}, pytanie: {:?}", app.map(|app| &app.name), app.and_then(shortcut_question));
        }
        println!("ze skrótów pytają:");
        for app in &apps {
            if let Some(question) = shortcut_question(app) {
                println!("  {question} {:?} {:?}, nie ma: {:?}", link_target(app), arguments(app), missing(app));
            }
        }
    }

    #[test]
    fn unusual_files_stay_serious() {
        let _com = crate::link::Com::new(crate::link::Apartment::Single);
        // Nie obok kodu: projekt może leżeć w folderze tymczasowym albo pobranych, a tam każdy plik jest poważny.
        let folder = PathBuf::from(std::env::var("LOCALAPPDATA").unwrap()).join(format!("dockyard-wagi-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = |name: &str| {
            let path = folder.join(name);
            std::fs::write(&path, "x").unwrap();
            path
        };
        let own = if window::are_we_elevated() { Weight::Serious } else { Weight::Basic };
        assert_eq!((weight(&file("dane.dockyard-x")), weight(&file("bez rozszerzenia"))), (own, own));
        let marked = file("pobrane.dockyard-x");
        std::fs::write(format!("{}:Zone.Identifier", marked.display()), "[ZoneTransfer]\r\nZoneId=3").unwrap();
        let mut serious: Vec<PathBuf> = ["a.exe", "setup.exe", "a.bat", "a.msi", "a.lnk", "a.reg", "a.docm"].map(file).into();
        serious.push(marked);
        serious.extend(
            [r"C:\Windows\System32\cmd.exe", r"C:\Windows\regedit.exe", r"\\localhost\C$\a.dat", r"C:\nie ma.dat", r"C:\Windows"]
                .map(PathBuf::from),
        );
        // Kropka na końcu nie może schować rozszerzenia.
        serious.push(folder.join("a.exe."));
        let found: Vec<_> = serious.iter().map(|path| (path, weight(path))).collect();
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(found.iter().all(|(_, weight)| *weight == Weight::Serious), "{found:?}");
    }

    #[test]
    fn built_in_tools_exist() {
        for name in ["Explorer", "Eksplorator plików", "task manager", "cmd.exe", "Panel sterowania"] {
            assert!(Path::new(&built_in(name).unwrap()).is_file(), "{name}");
        }
        assert_eq!(built_in("logoff"), None);
    }

    #[test]
    fn tells_targets_apart() {
        assert!(matches!(classify("https://example.com"), Ok(Target::Address(_))));
        assert!(matches!(classify("ms-settings:display"), Ok(Target::Address(_))));
        assert_eq!(classify("C:/Users"), Ok(Target::Path(r"C:\Users".into())));
        assert_eq!(classify("Spotify"), Ok(Target::App("Spotify".into())));
        assert!(matches!(classify("%USERPROFILE%\\Downloads"), Ok(Target::Path(p)) if !p.contains('%')));
        assert!(matches!(classify("~\\Desktop"), Ok(Target::Path(p)) if p.ends_with("\\Desktop")));
        for bad in ["file://x/y", "search-ms://q", "shell:startup", ""] {
            assert!(classify(bad).is_err(), "{bad}");
        }
    }

    #[test]
    #[ignore = "zależy od zainstalowanych programów"]
    fn finds_installed_and_running_apps() {
        let _com = crate::link::Com::new(crate::link::Apartment::Single);
        let start = std::time::Instant::now();
        let apps = apps().unwrap();
        let found = best(&apps, "notepad").unwrap();
        println!("{} aplikacji, {found:?}, {} ms", apps.len(), start.elapsed().as_millis());
        let start = std::time::Instant::now();
        let running = apps.iter().filter(|app| running(app).is_some()).count();
        println!("{running} działa, {} ms", start.elapsed().as_millis());
        assert!(running > 0);
    }

    #[test]
    fn tells_commands_from_apps_and_folders() {
        let plain = |text: &str| is_plain(text, |name| best(&[app("Notatnik", "notepad.exe"), app("Python", "py")], name).is_some());
        for text in ["https://example.com", r"C:\Windows", "%WINDIR%", "~", "Notatnik", "notat", "Pobrane", "Ten komputer"] {
            assert!(plain(text), "{text}");
        }
        for text in ["cmd /c del x", "powershell", r"C:\Windows\System32\cmd.exe", r"C:\Windows\notepad.exe C:\x", "notepad.exe",
                     "python -c import", r"\\serwer\udzial", "shell:startup", "calc & del", "notatnik /p", ""] {
            assert!(!plain(text), "{text}");
        }
    }

    #[test]
    fn knows_whose_window_it_is() {
        let same = |a: &str, b: &str| is_same_program(Path::new(a), Path::new(b));
        assert!(same("chrome.exe", r"C:\Program Files\Google\Chrome\Application\chrome.exe"));
        assert!(same(r"C:\Users\x\AppData\Local\Discord\Update.exe", r"C:\Users\x\AppData\Local\Discord\app-1.0\Discord.exe"));
        assert!(!same(r"C:\Windows\System32\cmd.exe", r"C:\Windows\System32\notepad.exe"));
        assert!(!same(r"C:\Users\x\Downloads\a.exe", r"C:\Users\x\Downloads\b.exe"));
        assert!(!same("chrome.exe", r"C:\Program Files\Mozilla Firefox\firefox.exe"));
        let folder = Program::opening(&Target::Path(r"C:\Windows".into())).unwrap();
        assert_eq!(folder.exe, Some("explorer.exe".into()));
        assert!(Program::opening(&Target::Path(r"C:\x\a.txt".into())).is_some());
    }

    #[test]
    fn asks_before_running_code() {
        assert!(question(r"C:\x\setup.exe").is_some());
        assert!(question(r"\\serwer\udzial\a.txt").is_some());
        for file in ["a.application", "a.appref-ms", "a.msixbundle", "a.msu", "a.msp", "a.chm", "a.xll", "a.img", "a.docm", "a.dziwny", "bez"] {
            assert!(question(&format!(r"C:\x\{file}")).is_some(), "{file}");
        }
        for path in [r"C:\x\faktura.pdf", r"C:\x\film.mp4", r"C:\Windows"] {
            assert!(question(path).is_none(), "{path}");
        }
    }
}
