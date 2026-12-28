//! Lista przypiętych aplikacji i ustawienia, trzymane w jednym pliku JSON.

use crate::{agent::Options, weather::Place};
use serde::{de::DeserializeOwned, Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
use std::{
    collections::BTreeMap,
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    sync::Mutex,
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// `target` to ścieżka pliku/folderu albo `shell:AppsFolder\<id>`. Jest też identyfikatorem pozycji.
#[derive(Clone, Serialize, Deserialize)]
pub struct Item {
    pub name: String,
    pub target: String,
}

/// Części programu, które można wyłączyć w centrum. Nowy program ma włączone prawie wszystko.
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Parts {
    pub shelf: bool,
    /// Kosz na prawym końcu półki.
    pub trash: bool,
    pub start: bool,
    pub search: bool,
    pub quick: bool,
    pub calendar: bool,
    pub preview: bool,
    pub weather: bool,
    pub music: bool,
    pub assistant: bool,
    /// Siatka programów na całym ekranie, w stylach, które ją mają.
    pub launchpad: bool,
    /// Klawisz Win otwiera nasze menu, a nie windowsowe.
    pub winkey: bool,
    /// Foldery otwierają się w naszym oknie Pliki.
    pub files: bool,
    /// Win+E też.
    pub fileskey: bool,
    /// Limity na pasku. Wyłączone, bo pytanie o nie uruchamia Claude Code, Codexa i Antigravity CLI.
    pub limits: bool,
    /// OpenBot na pasku. Wyłączony, bo to osobny program, którego mało kto ma.
    pub openbot: bool,
    /// Dzwonek z powiadomieniami na pasku.
    pub notices: bool,
}

impl Default for Parts {
    fn default() -> Self {
        Self { shelf: true, trash: true, start: true, search: true, quick: true, calendar: true, preview: true, weather: true, music: true, assistant: true, launchpad: true, winkey: true, files: true, fileskey: false, limits: false, openbot: false, notices: true }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    #[serde(deserialize_with = "language_from_file")]
    pub language: words::Language,
    /// Własny pasek zadań zamiast windowsowego.
    pub replace_taskbar: bool,
    /// Półka nie chowa się, gdy zasłania okno.
    pub always_visible: bool,
    pub parts: Parts,
    /// Zegary obciążenia mają własne pole na pasku; inaczej są w okienku z ukrytymi ikonami.
    pub meters: bool,
    /// Które zegary są widoczne.
    #[serde(deserialize_with = "crate::load::shown_from_file")]
    pub gauges: crate::load::Shown,
    /// Zmiany z GitHuba na pasku.
    pub github: bool,
    /// Kiedy człowiek ostatnio zaglądał do zmian z GitHuba.
    pub github_seen: String,
    /// Dodane organizacje i przypięte repozytoria.
    #[serde(deserialize_with = "crate::github::owners::options_from_file")]
    pub github_more: crate::github::owners::Options,
    /// Czyje limity są na pasku i co przy nich widać.
    #[serde(deserialize_with = "crate::limits::options_from_file")]
    pub limits: crate::limits::Options,
    /// Karteczki od agentów OpenBota.
    pub openbot_notices: bool,
    /// Folder z obrazkami dla agentów OpenBota, którym nikt nie wybrał własnego.
    #[serde(deserialize_with = "lenient")]
    pub openbot_folder: Option<std::path::PathBuf>,
    /// Dzwonek z powiadomieniami Windows. Ich treści tu nie ma i nie może być.
    #[serde(deserialize_with = "crate::notices::options_from_file")]
    pub notices: crate::notices::Options,
    /// Połączone kalendarze, bez adresów: te są tajne i leżą w Menedżerze poświadczeń.
    #[serde(deserialize_with = "crate::calendars::list_from_file")]
    pub calendars: Vec<crate::calendars::Entry>,
    /// Gdzie ostatnio stało duże okno GitHuba.
    pub github_frame: Option<crate::win::Frame>,
    /// Miejscowość dla pogody.
    pub place: Option<Place>,
    /// Czy pogoda podpisuje się nazwą miejscowości.
    pub show_place: bool,
    /// Jednostka pogody, co stoi obok stopni i co pokazuje okienko.
    #[serde(deserialize_with = "crate::weather::options_from_file")]
    pub weather_look: crate::weather::Options,
    pub agent: Options,
    pub voice: crate::voice::Options,
    pub music: crate::music::Options,
    /// Krzywa wentylatorów, które nie mają własnej.
    #[serde(deserialize_with = "crate::fans::curve_from_file")]
    pub curve: fans::Curve,
    #[serde(deserialize_with = "crate::fans::options_from_file")]
    pub fans: crate::fans::Options,
    /// Układ i wygląd paska.
    #[serde(deserialize_with = "crate::style::choice_from_file")]
    pub look: crate::style::Choice,
    /// Znak na przycisku Start.
    #[serde(deserialize_with = "crate::start_icon::from_file")]
    pub start_sign: crate::start_icon::Sign,
    /// Znak asystenta.
    #[serde(deserialize_with = "crate::agent_sign::from_file")]
    pub agent_sign: crate::agent_sign::Mark,
    /// Obrazek zamiast rysunku asystenta; sam leży obok, w folderze ustawień.
    #[serde(deserialize_with = "crate::agent_sign::picture_from_file")]
    pub agent_picture: crate::agent_sign::Picture,
    /// Układ programów w Launchpadzie.
    #[serde(deserialize_with = "crate::launchpad::slots_from_file")]
    pub launchpad: Vec<crate::launchpad::Slot>,
    /// Ile kolumn i wierszy ma Launchpad i jak duże są w nim ikony.
    pub launchpad_grid: crate::launchpad::Grid,
    /// Jak wyglądają listy w oknie Pliki i gdzie to okno ostatnio stało.
    #[serde(deserialize_with = "crate::files::options_from_file")]
    pub files: crate::files::Options,
    pub files_frame: Option<crate::win::Frame>,
    /// Gdzie ostatnio stało okno Centrum.
    #[serde(deserialize_with = "lenient")]
    pub center_frame: Option<crate::win::Frame>,
    pub items: Vec<Item>,
    /// Wersje programów, o które już się nie dopominamy: pakiet winget i numer (src/install.rs).
    #[serde(deserialize_with = "enough_from_file")]
    pub enough_versions: BTreeMap<String, String>,
    /// Okienka, których człowiek używa: czekają gotowe, także zaraz po starcie (src/spare.rs).
    #[serde(deserialize_with = "crate::spare::ready_from_file")]
    pub ready: Vec<crate::Popup>,
    /// Ikony Pliki i Launchpad trafiły już na półkę. Raz: usunięte mają nie wracać.
    pub own_tiles: bool,
}

/// Czyta pole, które może być zepsute. Bez tego jeden zły wpis zabrałby ze sobą wszystkie inne ustawienia.
pub fn lenient<'de, D: Deserializer<'de>, T: DeserializeOwned>(from: D) -> Result<Option<T>, D::Error> {
    Ok(serde_json::from_value(serde_json::Value::deserialize(from)?).ok())
}

fn language_from_file<'de, D: Deserializer<'de>>(from: D) -> Result<words::Language, D::Error> {
    Ok(lenient(from)?.unwrap_or_default())
}

fn enough_from_file<'de, D: Deserializer<'de>>(from: D) -> Result<BTreeMap<String, String>, D::Error> {
    Ok(lenient(from)?.unwrap_or_default())
}

impl Default for Config {
    fn default() -> Self {
        Self { language: Default::default(), replace_taskbar: true, always_visible: false, parts: Parts::default(), meters: true, gauges: Default::default(), github: true, github_seen: String::new(), github_more: Default::default(), limits: Default::default(), openbot_notices: true, openbot_folder: None, notices: Default::default(), calendars: Vec::new(), github_frame: None, place: None, show_place: true, weather_look: Default::default(), agent: Options::default(), voice: Default::default(), music: Default::default(), curve: Default::default(), fans: Default::default(), look: Default::default(), start_sign: Default::default(), agent_sign: Default::default(), agent_picture: Default::default(), launchpad: Vec::new(), launchpad_grid: Default::default(), files: Default::default(), files_frame: None, center_frame: None, items: Vec::new(), enough_versions: BTreeMap::new(), ready: Vec::new(), own_tiles: false }
    }
}

/// Wynik upuszczenia pliku na pasek.
pub struct Added {
    pub config: Config,
    pub target: String,
    /// `false`, gdy taka pozycja już była na półce.
    pub is_new: bool,
}

pub struct Store {
    dir: PathBuf,
    writable: bool,
    /// Czego z pliku ta wersja nie zna. Wraca do pliku przy każdym zapisie, żeby po powrocie do nowszej wersji nic nie zginęło.
    foreign: Option<Value>,
    data: Mutex<Config>,
}

/// To, co jest w `file`, a czego nie ma w `known`, z zachowaniem miejsca. Z list liczą się same napisy, bo tak zapisany jest układ paska.
fn foreign(file: &Value, known: &Value) -> Option<Value> {
    match (file, known) {
        (Value::Object(file), Value::Object(known)) => {
            let rest: Map<_, _> = file.iter().filter_map(|(key, value)| Some((key.clone(), known.get(key).map_or_else(|| Some(value.clone()), |known| foreign(value, known))?))).collect();
            (!rest.is_empty()).then_some(Value::Object(rest))
        }
        // Obcy napis z listy pamiętamy razem z miejscem: `{ "3": "zegar" }`.
        (Value::Array(file), Value::Array(known)) => {
            let rest: Map<_, _> = file.iter().enumerate().filter(|(_, one)| one.is_string() && !known.contains(one)).map(|(at, one)| (at.to_string(), one.clone())).collect();
            (!rest.is_empty()).then_some(Value::Object(rest))
        }
        _ => None,
    }
}

/// Wkłada z powrotem to, co odłożyła `foreign`. Niczego, co jest w `into`, nie zmienia.
fn give_back(into: &mut Value, rest: &Value) {
    let Value::Object(rest) = rest else { return };
    match into {
        Value::Object(into) => {
            for (key, value) in rest {
                match into.get_mut(key) {
                    Some(known) => give_back(known, value),
                    None => drop(into.insert(key.clone(), value.clone())),
                }
            }
        }
        Value::Array(into) => {
            let mut places: Vec<_> = rest.iter().filter_map(|(at, one)| Some((at.parse::<usize>().ok()?, one))).collect();
            places.sort_by_key(|(at, _)| *at);
            for (at, one) in places {
                into.insert(at.min(into.len()), one.clone());
            }
        }
        _ => {}
    }
}

/// Co z pliku odłożyć na później.
fn worth_keeping(file: &Value, data: &Config) -> Option<Value> {
    let mut rest = foreign(file, &serde_json::to_value(data).ok()?)?;
    // Gniazdo bez krzywej odrzucamy celowo. Oddane do pliku przejęłoby wentylator, gdy tylko krzywa się pojawi.
    if let Some(Value::Object(fans)) = rest.get_mut("fans") {
        fans.remove("sockets");
    }
    Some(rest)
}

/// Ustawienia razem z tym, co odłożyła `foreign`. Ona nie odróżnia nieznanego od zepsutego, a zepsuty wpis w pliku kasowałby
/// przy każdym starcie całą swoją część. Dlatego każdą część czytamy na próbę i dopisujemy tylko to, z czym nic się nie zmienia.
fn with_foreign(config: &Config, rest: &Value) -> serde_json::Result<Value> {
    let mut all = serde_json::to_value(config)?;
    for (key, value) in rest.as_object().into_iter().flatten() {
        let Some(own) = all.get(key) else {
            all[key] = value.clone();
            continue;
        };
        let mut whole = own.clone();
        give_back(&mut whole, value);
        let read = serde_json::from_value::<Config>(Value::Object(Map::from_iter([(key.clone(), whole.clone())])));
        if read.and_then(serde_json::to_value).is_ok_and(|read| read.get(key) == Some(own)) {
            all[key] = whole;
        }
    }
    Ok(all)
}

/// Ustawienia z pliku, w którym coś ma zły kształt: przepada tylko to, a nie wszystko. Oddaje też sam plik bez tych wpisów.
fn salvage(bytes: &[u8]) -> Option<(Config, Value)> {
    let Ok(Value::Object(file)) = serde_json::from_slice(bytes) else { return None };
    let reads = |key: &str, value: &Value| serde_json::from_value::<Config>(Value::Object(Map::from_iter([(key.to_owned(), value.clone())]))).is_ok();
    let sound = file.into_iter().filter_map(|(key, value)| Some((key.clone(), sift(value, &|value| reads(&key, value))?))).collect();
    let sound = Value::Object(sound);
    Some((serde_json::from_value(sound.clone()).ok()?, sound))
}

/// Zostawia z wartości to, co da się odczytać. Zły element listy albo grupy odpada sam, bez pozostałych.
fn sift(value: Value, reads: &dyn Fn(&Value) -> bool) -> Option<Value> {
    if reads(&value) {
        return Some(value);
    }
    let rest = match value {
        Value::Array(all) => Value::Array(all.into_iter().filter(|one| reads(&Value::Array(vec![one.clone()]))).collect()),
        Value::Object(all) => Value::Object(all.into_iter().filter(|(key, one)| reads(&Value::Object(Map::from_iter([(key.clone(), one.clone())])))).collect()),
        _ => return None,
    };
    reads(&rest).then_some(rest)
}

impl Store {
    pub fn open(dir: PathBuf) -> Self {
        let mut saved = true;
        let (data, writable, file) = match read_patiently(&dir.join("config.json")) {
            Ok(Some(bytes)) => match serde_json::from_slice(&bytes) {
                Ok(config) => (config, true, serde_json::from_slice(&bytes).ok()),
                // Uszkodzonego pliku nie nadpisujemy, żeby dało się go odratować.
                Err(_) => match salvage(&bytes) {
                    Some((config, sound)) => {
                        saved = false;
                        (config, fs::copy(dir.join("config.json"), aside(&dir)).is_ok(), Some(sound))
                    }
                    None => (Config::default(), fs::rename(dir.join("config.json"), aside(&dir)).is_ok(), None),
                },
            },
            Ok(None) => (Config::default(), true, None),
            // Plik jest, ale nie da się go odczytać. Zapis skasowałby całą półkę.
            Err(_) => (Config::default(), false, None),
        };
        let foreign = file.and_then(|file: Value| worth_keeping(&file, &data));
        let store = Self { dir, writable, foreign, data: Mutex::new(data) };
        // Uratowane ustawienia od razu wracają do pliku. Gdy to się nie uda, zostaje ten zepsuty i następny start uratuje je tak samo.
        if !saved && writable {
            if let Err(e) = store.write(&store.get()) {
                eprintln!("ustawienia: {e}");
            }
        }
        store
    }

    /// Zagląda do ustawień bez kopiowania; dla pętli, które robią to wiele razy na sekundę.
    pub fn peek<T>(&self, look: impl FnOnce(&Config) -> T) -> T {
        look(&self.data.lock().unwrap())
    }

    pub fn get(&self) -> Config {
        self.data.lock().unwrap().clone()
    }

    /// Zmienia konfigurację i zapisuje ją na dysk. Gdy zapis się nie uda, stan w pamięci zostaje stary.
    pub fn update(&self, change: impl FnOnce(&mut Config)) -> Result<Config, String> {
        if !self.writable {
            return Err(words::pick("Nie udało się odczytać ustawień. Uruchom Dockyard ponownie.", "The settings could not be read. Start Dockyard again.").into());
        }
        let mut data = self.data.lock().unwrap();
        let mut next = data.clone();
        change(&mut next);
        self.write(&next).map_err(|e| words::say!("Nie udało się zapisać ustawień: {e}", "The settings could not be saved: {e}"))?;
        *data = next.clone();
        Ok(next)
    }

    fn write(&self, config: &Config) -> std::io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        let config = with_foreign(config, self.foreign.as_ref().unwrap_or(&Value::Null))?;
        let tmp = self.dir.join("config.json.tmp");
        let mut file = fs::File::create(&tmp)?;
        file.write_all(&serde_json::to_vec_pretty(&config)?)?;
        file.sync_all()?;
        drop(file);
        fs::rename(tmp, self.dir.join("config.json"))
    }

    pub fn folder(&self) -> &Path {
        &self.dir
    }

    fn shortcuts(&self) -> PathBuf {
        self.dir.join("shortcuts")
    }

    /// Plik z obrazkiem własnego skrótu. Windows potrafi szukać ikony skrótu nawet 10 sekund,
    /// więc zapamiętujemy tę, którą było widać przy upuszczaniu.
    pub fn icon_file(&self, target: &str) -> Option<PathBuf> {
        let own = Path::new(target).starts_with(self.shortcuts());
        own.then(|| PathBuf::from(format!("{target}.png")))
    }

    /// Dodaje plik, folder lub skrót upuszczony na pasek, w miejscu `index` albo na końcu.
    pub fn add_path(&self, path: &Path, index: Option<usize>) -> Result<Added, String> {
        let is_link = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
        let label = if path.is_dir() { path.file_name() } else { path.file_stem() };
        let name = label.unwrap_or(path.as_os_str()).to_string_lossy().into_owned();

        // Skrót kopiujemy do siebie: ten z pulpitu można potem skasować, a pozycja dalej działa.
        let target = if is_link {
            self.keep_link(path, &name)
                .map_err(|e| words::say!("Nie udało się skopiować skrótu: {e}", "The shortcut could not be copied: {e}"))?
        } else {
            path.to_path_buf()
        };
        let target = target.to_string_lossy().into_owned();

        let twin = |i: &&Item| i.target.eq_ignore_ascii_case(&target);
        let config = self.get();
        if let Some(existing) = config.items.iter().find(twin) {
            let target = existing.target.clone();
            return Ok(Added { config, target, is_new: false });
        }
        let config = self.update(|c| {
            let at = index.unwrap_or(usize::MAX).min(c.items.len());
            c.items.insert(at, Item { name, target: target.clone() });
        })?;
        Ok(Added { config, target, is_new: true })
    }

    /// Kopiuje skrót do siebie. Inny skrót o tej samej nazwie dostaje kolejny numer.
    fn keep_link(&self, path: &Path, name: &str) -> std::io::Result<PathBuf> {
        fs::create_dir_all(self.shortcuts())?;
        let content = fs::read(path)?;
        for n in 1.. {
            let suffix = if n == 1 { String::new() } else { format!(" ({n})") };
            let copy = self.shortcuts().join(format!("{name}{suffix}.lnk"));
            match fs::read(&copy) {
                Ok(existing) if existing == content => return Ok(copy),
                Ok(_) => continue,
                Err(_) => return fs::write(&copy, content).map(|_| copy),
            }
        }
        unreachable!()
    }

    pub fn remove(&self, target: &str) -> Result<Config, String> {
        let config = self.update(|c| c.items.retain(|i| i.target != target))?;
        if Path::new(target).starts_with(self.shortcuts()) {
            let _ = fs::remove_file(target);
            let _ = fs::remove_file(format!("{target}.png"));
        }
        Ok(config)
    }
}

/// Przy starcie systemu plik bywa chwilowo zajęty przez antywirusa lub kopię zapasową.
pub fn read_patiently(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
    let mut tries = 0;
    loop {
        match fs::read(path) {
            Ok(bytes) => return Ok(Some(bytes)),
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) if tries == 10 => return Err(e),
            Err(_) => tries += 1,
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/// Pod taką nazwą zostaje obok uszkodzony plik.
fn aside(dir: &Path) -> PathBuf {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_secs());
    dir.join(format!("config.uszkodzony-{stamp}.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("dockyard-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn settings_survive_restart() {
        let dir = temp_dir("restart");
        let store = Store::open(dir.clone());
        assert!(store.get().replace_taskbar);
        store.update(|c| c.always_visible = true).unwrap();
        assert!(Store::open(dir).get().always_visible);
    }

    #[test]
    fn old_settings_load_unchanged() {
        let dir = temp_dir("stare");
        let old = r#"{ "always_visible": true, "place": null, "items": [{ "name": "Gra", "target": "C:\\gra.exe" }] }"#;
        fs::write(dir.join("config.json"), old).unwrap();
        let config = Store::open(dir).get();
        assert!(config.always_visible && config.replace_taskbar && !config.music.others);
        assert!(config.parts.shelf && config.parts.trash && config.parts.start && config.parts.assistant); // nic samo nie zniknęło
        assert!(config.parts.winkey && config.parts.files && !config.parts.fileskey && !config.parts.limits && !config.parts.openbot && config.parts.notices);
        assert_eq!((config.items.len(), config.music.last), (1, None));
    }

    /// Tak wygląda powrót do starszej wersji po nieudanej aktualizacji.
    #[test]
    fn an_older_version_keeps_what_only_a_newer_one_knows() {
        let dir = temp_dir("nowsze");
        let newer = r#"{ "always_visible": false, "later": { "on": true }, "parts": { "music": false, "radio": true }, "look": { "base": "macos", "style": {
            "bar": { "edge": "top", "left": ["start", "radio", "weather"], "right": ["github", "notes", "clock", "last"] }, "widths": { "github": 260, "radio": 130 } } } }"#;
        fs::write(dir.join("config.json"), newer).unwrap();
        Store::open(dir.clone()).update(|config| config.always_visible = true).unwrap();
        let store = Store::open(dir.clone());
        store.update(|config| config.parts.weather = false).unwrap(); // drugi zapis niczego nie podwaja
        let saved: Value = serde_json::from_slice(&fs::read(dir.join("config.json")).unwrap()).unwrap();
        let bar = &saved["look"]["style"]["bar"];
        let at = |side: &str, name: &str| bar[side].as_array().unwrap().iter().position(|one| one == name);
        assert_eq!((at("left", "radio"), at("right", "notes"), at("right", "last")), (Some(1), Some(1), Some(3)));
        assert_eq!(bar.to_string().matches("radio").count(), 1);
        assert_eq!((&saved["later"]["on"], &saved["parts"]["radio"], &saved["parts"]["weather"], &saved["always_visible"]), (&true.into(), &true.into(), &false.into(), &true.into()));
        assert_eq!(saved["look"]["style"]["widths"]["radio"], 130);
        // Wybór wbudowanego stylu nie wskrzesza starego.
        store.update(|config| config.look = Default::default()).unwrap();
        let saved: Value = serde_json::from_slice(&fs::read(dir.join("config.json")).unwrap()).unwrap();
        assert!(saved["look"]["style"].is_null());
    }

    /// Zepsuty wpis ma przepaść przy pierwszym zapisie, a nie kasować ustawienie przy każdym starcie.
    #[test]
    fn a_broken_entry_does_not_come_back() {
        let dir = temp_dir("zly-wpis");
        let file = r#"{ "later": 1, "parts": { "radio": true }, "limits": { "show": { "claude": "tak" }, "brand": true }, "enough_versions": { "a": 7 },
            "fans": { "on": true, "sockets": ["board/x/fan1"], "later": 2 } }"#;
        fs::write(dir.join("config.json"), file).unwrap();
        let read = || serde_json::from_slice::<Value>(&fs::read(dir.join("config.json")).unwrap()).unwrap();
        let mut limits = serde_json::to_value(crate::limits::Options::default()).unwrap();
        limits["show"]["codex"] = false.into();
        let limits: crate::limits::Options = serde_json::from_value(limits).unwrap();
        Store::open(dir.clone()).update(|config| config.limits = limits.clone()).unwrap();
        assert_eq!(read()["limits"]["show"], serde_json::json!({ "codex": false }));
        assert!(Store::open(dir.clone()).get().limits == limits, "wybór zostaje po ponownym uruchomieniu");
        let saved = read();
        assert_eq!((&saved["later"], &saved["parts"]["radio"], &saved["fans"]["later"]), (&1.into(), &true.into(), &2.into()), "nieznane zostaje");
        assert_eq!(saved["fans"]["sockets"], serde_json::json!([]));
        // Zły wpis przy ustawieniu, którego nikt nie zmienił, niczego nie psuje i znika przy pierwszej zmianie.
        Store::open(dir.clone()).update(|config| drop(config.enough_versions.insert("b".into(), "1.2".into()))).unwrap();
        assert_eq!(read()["enough_versions"], serde_json::json!({ "b": "1.2" }));
    }

    #[test]
    fn a_new_switch_does_not_forget_the_old_ones() {
        let dir = temp_dir("czesci");
        fs::write(dir.join("config.json"), r#"{ "parts": { "music": false } }"#).unwrap();
        let parts = Store::open(dir).get().parts;
        assert!(!parts.music && parts.weather && parts.preview);
    }

    #[test]
    fn a_broken_place_of_the_center_forgets_only_itself() {
        let dir = temp_dir("centrum");
        fs::write(dir.join("config.json"), r#"{ "always_visible": true, "center_frame": { "left": "obok" } }"#).unwrap();
        let store = Store::open(dir.clone());
        assert!(store.get().always_visible && store.get().center_frame.is_none());
        let frame = crate::win::Frame { left: 10, top: 20, right: 1200, bottom: 800, maximized: true };
        store.update(|c| c.center_frame = Some(frame)).unwrap();
        assert!(Store::open(dir).get().center_frame == Some(frame));
    }

    #[test]
    fn dropped_shortcut_works_after_original_is_deleted() {
        let dir = temp_dir("skrot");
        let link = dir.join("Żółta gra.lnk");
        fs::write(&link, b"lnk").unwrap();
        let store = Store::open(dir.join("dane"));
        assert!(store.add_path(&link, None).unwrap().is_new);
        let again = store.add_path(&link, None).unwrap(); // drugi raz nic nie dubluje
        assert!(!again.is_new);
        let items = again.config.items;
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "Żółta gra");

        fs::remove_file(&link).unwrap();
        assert!(Path::new(&items[0].target).exists());
        assert!(store.remove(&items[0].target).unwrap().items.is_empty());
        assert!(!Path::new(&items[0].target).exists());
    }

    #[test]
    fn removing_item_never_deletes_users_file() {
        let dir = temp_dir("plik");
        let file = dir.join("program.exe");
        fs::write(&file, b"exe").unwrap();
        let store = Store::open(dir.join("dane"));
        let target = store.add_path(&file, None).unwrap().target;
        store.remove(&target).unwrap();
        assert!(file.exists());
    }

    #[test]
    fn dropped_file_lands_where_it_was_released() {
        let dir = temp_dir("miejsce");
        let store = Store::open(dir.join("dane"));
        for (name, index) in [("a", None), ("c", None), ("b", Some(1)), ("d", Some(99))] {
            let file = dir.join(format!("{name}.exe"));
            fs::write(&file, b"exe").unwrap();
            store.add_path(&file, index).unwrap();
        }
        let names: Vec<_> = store.get().items.into_iter().map(|i| i.name).collect();
        assert_eq!(names, ["a", "b", "c", "d"]);
    }

    /// Wcześniej jedna taka wartość zabierała półkę, styl i krzywe wentylatorów.
    #[test]
    fn a_value_of_the_wrong_kind_takes_only_itself() {
        let dir = temp_dir("zla-wartosc");
        let file = r#"{ "always_visible": true, "meters": "tak", "github_frame": 7, "voice": { "engine": "gołąb", "wake": true }, "agent": { "ask_first": 3, "trust_basic": true },
            "place": { "name": "Gdzieś" }, "parts": { "music": "nie", "weather": false }, "look": { "base": "macos" }, "later": 5,
            "items": [{ "name": "Gra", "target": "C:\\gra.exe" }, { "name": "Bez celu" }, 4, { "name": "Druga", "target": "C:\\druga.exe" }] }"#;
        fs::write(dir.join("config.json"), file).unwrap();
        let store = Store::open(dir.clone());
        let config = store.get();
        assert!(config.always_visible && config.meters && config.github_frame.is_none() && config.place.is_none());
        assert!(config.voice.wake && config.voice.engine == Default::default() && config.agent.ask_first && config.agent.trust_basic);
        assert!(config.parts.music && !config.parts.weather);
        assert_eq!(serde_json::to_value(&config.look).unwrap()["base"], "macos");
        assert_eq!(config.items.iter().map(|item| item.name.as_str()).collect::<Vec<_>>(), ["Gra", "Druga"]);
        // Uratowane zostaje także wtedy, gdy nikt niczego nie zmieni przed następnym uruchomieniem.
        assert_eq!(serde_json::to_value(Store::open(dir.clone()).get()).unwrap(), serde_json::to_value(&config).unwrap());
        // Cały plik leży obok, a nowy ma też to, czego ta wersja nie zna.
        store.update(|config| config.meters = false).unwrap();
        let names: Vec<_> = fs::read_dir(&dir).unwrap().flatten().map(|one| one.file_name().to_string_lossy().into_owned()).collect();
        let aside = names.iter().find(|name| name.starts_with("config.uszkodzony-")).expect("odłożony plik");
        assert_eq!(fs::read(dir.join(aside)).unwrap(), file.as_bytes());
        let saved: Value = serde_json::from_slice(&fs::read(dir.join("config.json")).unwrap()).unwrap();
        assert_eq!((&saved["later"], &saved["meters"], saved["items"].as_array().unwrap().len()), (&5.into(), &false.into(), 2));
    }

    #[test]
    fn broken_settings_are_kept_aside() {
        let dir = temp_dir("uszkodzony");
        fs::write(dir.join("config.json"), b"{ nie json").unwrap();
        assert!(Store::open(dir.clone()).get().items.is_empty());
        let kept = fs::read_dir(&dir).unwrap().flatten().next().unwrap();
        assert!(kept.file_name().to_string_lossy().starts_with("config.uszkodzony-"));
        assert_eq!(fs::read(kept.path()).unwrap(), b"{ nie json");
    }

    #[test]
    fn unreadable_settings_are_never_overwritten() {
        let dir = temp_dir("zablokowany");
        fs::create_dir(dir.join("config.json")).unwrap(); // katalogu nie da się odczytać jak pliku
        let store = Store::open(dir);
        assert!(store.update(|c| c.always_visible = true).is_err());
    }

    #[test]
    fn different_shortcuts_with_same_name_coexist() {
        let dir = temp_dir("kolizja");
        let store = Store::open(dir.join("dane"));
        for (folder, content) in [("a", b"jeden"), ("b", b"dwa__")] {
            fs::create_dir(dir.join(folder)).unwrap();
            let link = dir.join(folder).join("Gra.lnk");
            fs::write(&link, content).unwrap();
            assert!(store.add_path(&link, None).unwrap().is_new);
        }
        let items = store.get().items;
        assert_eq!(items.len(), 2);
        assert_eq!(fs::read(&items[0].target).unwrap(), b"jeden");
        assert_eq!(fs::read(&items[1].target).unwrap(), b"dwa__");
    }
}
