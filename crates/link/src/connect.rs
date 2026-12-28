//! Podłączanie Dockyard do Claude Code i Claude Desktop, dla ekranu ustawień.

use serde_json::{json, Map, Value};
use std::{
    env, fs,
    io::{self, ErrorKind, Read, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc::{channel, Receiver},
    thread,
    time::{Duration, Instant, SystemTime},
};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

/// Pod tą nazwą Claude widzi nasze narzędzia.
const NAME: &str = "dockyard";
const FLAG: &str = "--mcp";
const DESKTOP_FILE: &str = "claude_desktop_config.json";
const CLI_LIMIT: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum App {
    ClaudeCode,
    ClaudeDesktop,
}

#[derive(Clone, Debug)]
pub struct Connection {
    pub app: App,
    pub installed: bool,
    /// Claude uruchamia dokładnie ten program, o który pytamy.
    pub connected: bool,
    /// Zdanie dla użytkownika.
    pub detail: String,
}

/// Czyta tylko pliki, więc można pytać często.
pub fn connections(exe: &Path) -> Vec<Connection> {
    let places = Places::current();
    vec![places.code(exe), places.desktop(exe)]
}

/// Może potrwać kilka sekund, więc nie wywołuj z wątku okna.
pub fn connect(app: App, exe: &Path) -> Result<(), String> {
    let places = Places::current();
    match app {
        App::ClaudeCode => places.connect_code(exe),
        App::ClaudeDesktop => places.connect_desktop(exe),
    }
}

pub fn disconnect(app: App) -> Result<(), String> {
    let places = Places::current();
    match app {
        App::ClaudeCode => places.disconnect_code(),
        App::ClaudeDesktop => places.disconnect_desktop(),
    }
}

/// Gdzie szukać Claude. W testach wszystko wskazuje na katalog tymczasowy.
struct Places {
    home: PathBuf,
    roaming: PathBuf,
    local: PathBuf,
    /// Katalogi z PATH.
    path: Vec<PathBuf>,
    /// `CLAUDE_CONFIG_DIR`, jeśli użytkownik przeniósł ustawienia Claude Code.
    code_dir: Option<PathBuf>,
}

impl Places {
    fn current() -> Self {
        let dir = |name| env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
        let home = dir("USERPROFILE").unwrap_or_default();
        Self {
            roaming: dir("APPDATA").unwrap_or_else(|| home.join(r"AppData\Roaming")),
            local: dir("LOCALAPPDATA").unwrap_or_else(|| home.join(r"AppData\Local")),
            path: env::var_os("PATH").map_or_else(Vec::new, |p| env::split_paths(&p).collect()),
            code_dir: dir("CLAUDE_CONFIG_DIR"),
            home,
        }
    }

    // ---- Claude Code

    fn claude(&self) -> Option<PathBuf> {
        let own = self.home.join(r".local\bin");
        let dirs = std::iter::once(&own).chain(&self.path);
        dirs.flat_map(|dir| ["claude.exe", "claude.cmd"].map(|name| dir.join(name)))
            .find(|file| file.is_absolute() && file.is_file())
            // Świeżo postawionego przez winget nie ma jeszcze w naszym PATH.
            .or_else(|| agent_api::winget::find_from(&self.local, "Anthropic.ClaudeCode", "claude"))
    }

    /// Nasz wpis w ustawieniach Claude Code. Tylko czytamy: ten plik zmienia wyłącznie `claude`.
    fn code_entry(&self) -> Result<Option<Value>, String> {
        let file = self.code_dir.as_ref().unwrap_or(&self.home).join(".claude.json");
        Ok(read_json(&file)?.and_then(|all| entry(&all).cloned()))
    }

    fn code(&self, exe: &Path) -> Connection {
        let installed = self.claude().is_some();
        let entry = self.code_entry();
        let connected = installed && matches!(&entry, Ok(Some(e)) if points_to(e, exe));
        let detail = match entry {
            _ if !installed => words::pick("Nie znaleziono Claude Code na tym komputerze.", "Claude Code was not found on this computer.").into(),
            Err(why) => why,
            Ok(_) if connected => {
                words::pick("Połączono. Narzędzia pojawią się w nowej sesji Claude Code.", "Connected. The tools will appear in a new Claude Code session.").into()
            }
            Ok(Some(_)) => outdated().into(),
            Ok(None) => words::pick("Nie połączono.", "Not connected.").into(),
        };
        Connection { app: App::ClaudeCode, installed, connected, detail }
    }

    fn connect_code(&self, exe: &Path) -> Result<(), String> {
        let claude = self.claude().ok_or(no_code())?;
        match self.code_entry()? {
            Some(entry) if points_to(&entry, exe) => return Ok(()),
            // `claude mcp add` nie nadpisuje istniejącego wpisu.
            Some(_) => self.run(&claude, remove_args())?,
            None => {}
        }
        self.run(&claude, add_args(exe)?)
    }

    fn disconnect_code(&self) -> Result<(), String> {
        if self.code_entry()?.is_none() {
            return Ok(());
        }
        self.run(&self.claude().ok_or(no_code())?, remove_args())
    }

    fn run(&self, claude: &Path, args: Vec<String>) -> Result<(), String> {
        // Katalog domowy, żeby nie zadziałały ustawienia projektu, w którym akurat jesteśmy.
        run(claude, &args, &self.home, CLI_LIMIT)
    }

    // ---- Claude Desktop

    /// Katalogi danych Claude Desktop. Zależnie od wersji leżą w trzech różnych miejscach,
    /// a po przeprowadzce w starym zostaje tylko znacznik `.user-data-left…`.
    fn desktop_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = children(&self.local.join("Claude-Data"));
        let packages = children(&self.local.join("Packages"));
        dirs.extend(packages.iter().map(|dir| dir.join(r"LocalCache\Roaming\Claude")));
        dirs.push(self.roaming.join("Claude"));
        dirs.retain(|dir| dir.is_dir() && !abandoned(dir));
        dirs
    }

    /// Plik ustawień działającej wersji. Claude często go zapisuje, więc przy kilku
    /// instalacjach używany jest ten najświeższy.
    fn desktop_file(&self) -> Option<PathBuf> {
        let files: Vec<_> = self.desktop_dirs().iter().map(|dir| dir.join(DESKTOP_FILE)).collect();
        let age = |file: &PathBuf| fs::metadata(file).and_then(|m| m.modified()).ok();
        let newest: Option<(SystemTime, &PathBuf)> =
            files.iter().rev().filter_map(|file| Some((age(file)?, file))).max();
        newest.map(|(_, file)| file).or(files.first()).cloned()
    }

    fn desktop(&self, exe: &Path) -> Connection {
        let file = self.desktop_file();
        let installed = file.is_some();
        let (connected, detail) = match file.map(|file| read_json(&file)) {
            None => (false, words::pick("Nie znaleziono Claude Desktop na tym komputerze.", "Claude Desktop was not found on this computer.").into()),
            Some(Err(why)) => (false, why),
            Some(Ok(all)) => match all.as_ref().and_then(entry) {
                Some(entry) if points_to(entry, exe) => (
                    true,
                    words::pick("Połączono. Jeśli narzędzi nie widać, zamknij Claude całkiem i otwórz ponownie.", "Connected. If you cannot see the tools, close Claude completely and open it again.")
                        .into(),
                ),
                Some(_) => (false, outdated().into()),
                None => (false, words::pick("Nie połączono.", "Not connected.").into()),
            },
        };
        Connection { app: App::ClaudeDesktop, installed, connected, detail }
    }

    fn connect_desktop(&self, exe: &Path) -> Result<(), String> {
        let file = self
            .desktop_file()
            .ok_or(words::pick("Nie znaleziono Claude Desktop. Zainstaluj go i uruchom choć raz.", "Claude Desktop was not found. Install it and run it at least once."))?;
        let command = text(exe)?;
        edit(&file, |all| {
            let servers = all.entry("mcpServers").or_insert_with(|| json!({}));
            let servers = servers.as_object_mut().ok_or_else(|| broken(&file))?;
            servers.insert(NAME.into(), json!({ "command": command, "args": [FLAG] }));
            Ok(())
        })
    }

    fn disconnect_desktop(&self) -> Result<(), String> {
        // Wpis mógł zostać także w miejscu, z którego Claude już nie korzysta.
        for file in self.desktop_dirs().iter().map(|dir| dir.join(DESKTOP_FILE)) {
            edit(&file, |all| {
                if let Some(servers) = all.get_mut("mcpServers").and_then(Value::as_object_mut) {
                    // Zwykłe `remove` przestawiłoby kolejność pozostałych wpisów.
                    servers.shift_remove(NAME);
                }
                Ok(())
            })?;
        }
        Ok(())
    }
}

/// Teksty dla człowieka zależą od języka, więc są funkcjami, nie stałymi.
fn no_code() -> &'static str {
    words::pick("Nie znaleziono Claude Code. Zainstaluj go i spróbuj ponownie.", "Claude Code was not found. Install it and try again.")
}

fn outdated() -> &'static str {
    words::pick("Claude uruchamia inną kopię Dockyard. Połącz ponownie, żeby to naprawić.", "Claude is running another copy of Dockyard. Connect again to fix it.")
}

fn add_args(exe: &Path) -> Result<Vec<String>, String> {
    Ok(["mcp", "add", "--scope", "user", NAME, "--", text(exe)?, FLAG].map(String::from).into())
}

fn remove_args() -> Vec<String> {
    ["mcp", "remove", "--scope", "user", NAME].map(String::from).into()
}

fn text(exe: &Path) -> Result<&str, String> {
    exe.to_str().ok_or_else(|| words::pick("Ścieżka do Dockyard ma znaki, których Claude nie odczyta.", "The path to Dockyard has characters that Claude cannot read.").into())
}

fn entry(all: &Value) -> Option<&Value> {
    all.get("mcpServers")?.get(NAME)
}

fn points_to(entry: &Value, exe: &Path) -> bool {
    let same = |a: &str, b: &str| {
        a.replace('/', "\\").to_lowercase() == b.replace('/', "\\").to_lowercase()
    };
    let command = entry["command"].as_str().unwrap_or_default();
    let flag = entry["args"].as_array().is_some_and(|args| args.iter().any(|a| a == FLAG));
    flag && same(command, &exe.to_string_lossy())
}

/// Podkatalogi pakietów Claude, np. `Claude_pzs8sxrjxfjjc`.
fn children(dir: &Path) -> Vec<PathBuf> {
    let ours = |name: String| name.to_ascii_lowercase().starts_with("claude_");
    let list = fs::read_dir(dir).into_iter().flatten().flatten();
    list.filter(|e| ours(e.file_name().to_string_lossy().into_owned())).map(|e| e.path()).collect()
}

fn abandoned(dir: &Path) -> bool {
    let left = |name: String| name.starts_with(".user-data-left");
    let mut list = fs::read_dir(dir).into_iter().flatten().flatten();
    list.any(|e| left(e.file_name().to_string_lossy().into_owned()))
}

/// `None`, gdy pliku nie ma. Pusty plik to pusty obiekt.
fn parse(bytes: &[u8], file: &Path) -> Result<Value, String> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    if bytes.trim_ascii().is_empty() {
        return Ok(json!({}));
    }
    match serde_json::from_slice(bytes) {
        Ok(all @ Value::Object(_)) => Ok(all),
        _ => Err(broken(file)),
    }
}

fn read_json(file: &Path) -> Result<Option<Value>, String> {
    read(file)?.map(|bytes| parse(&bytes, file)).transpose()
}

fn read(file: &Path) -> Result<Option<Vec<u8>>, String> {
    match patiently(|| fs::read(file)) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(words::say!("Nie udało się odczytać ustawień Claude: {e}", "Could not read Claude's settings: {e}")),
    }
}

fn broken(file: &Path) -> String {
    words::say!(
        "Plik ustawień Claude jest uszkodzony, więc go nie zmieniam. Popraw go lub usuń: {}",
        "Claude's settings file is damaged, so I will not change it. Fix it or delete it: {}",
        file.display()
    )
}

/// Zmienia plik ustawień Claude Desktop: cała reszta zostaje, obok powstaje kopia `.bak`.
fn edit(
    file: &Path,
    change: impl Fn(&mut Map<String, Value>) -> Result<(), String>,
) -> Result<(), String> {
    let failed = |e: io::Error| words::say!("Nie udało się zapisać ustawień Claude: {e}", "Could not save Claude's settings: {e}");
    for _ in 0..5 {
        let before = read(file)?;
        let old = before.as_deref().map_or_else(|| Ok(json!({})), |bytes| parse(bytes, file))?;
        let mut new = old.clone();
        change(new.as_object_mut().expect("parse zwraca tylko obiekty"))?;
        if new == old {
            return Ok(());
        }

        let tmp = beside(file, ".dockyard.tmp");
        let mut out = fs::File::create(&tmp).map_err(failed)?;
        let bytes = serde_json::to_vec_pretty(&new).map_err(|e| failed(e.into()))?;
        out.write_all(&bytes).and_then(|()| out.sync_all()).map_err(failed)?;
        drop(out);

        // Działający Claude sam zapisuje ten plik. Jego świeżych zmian nie wolno zgubić.
        if read(file)? != before {
            continue;
        }
        if let Some(before) = &before {
            fs::write(beside(file, ".bak"), before).map_err(failed)?;
        }
        return patiently(|| fs::rename(&tmp, file)).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            failed(e)
        });
    }
    let _ = fs::remove_file(beside(file, ".dockyard.tmp"));
    Err(words::pick("Claude właśnie zapisuje swoje ustawienia. Spróbuj ponownie za chwilę.", "Claude is saving its settings right now. Try again in a moment.").into())
}

fn beside(file: &Path, suffix: &str) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

/// Plik bywa chwilowo zajęty przez samego Claude albo antywirusa.
fn patiently<T>(action: impl Fn() -> io::Result<T>) -> io::Result<T> {
    let mut tries = 0;
    loop {
        match action() {
            Err(e) if e.kind() != ErrorKind::NotFound && tries < 10 => tries += 1,
            result => return result,
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn run(program: &Path, args: &[String], dir: &Path, limit: Duration) -> Result<(), String> {
    let mut child = Command::new(program)
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()
        .map_err(|e| words::say!("Nie udało się uruchomić Claude Code: {e}", "Could not start Claude Code: {e}"))?;
    let errors = collect(child.stderr.take());
    let texts = collect(child.stdout.take());

    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() < limit => thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(words::pick("Claude Code nie odpowiada. Spróbuj ponownie za chwilę.", "Claude Code is not responding. Try again in a moment.").into());
            }
        }
    };
    if status.success() {
        return Ok(());
    }
    // Potomek programu mógł zostać i trzymać wyjście, stąd limit także tutaj.
    let read =
        |from: Receiver<String>| from.recv_timeout(Duration::from_secs(1)).unwrap_or_default();
    let said = format!("{}\n{}", read(errors), read(texts));
    let why = said.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or(words::pick("nie podał przyczyny", "no reason given"));
    Err(words::say!("Claude Code zgłosił błąd: {why}", "Claude Code reported an error: {why}"))
}

fn collect(stream: Option<impl Read + Send + 'static>) -> Receiver<String> {
    let (tell, text) = channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut stream) = stream {
            let _ = stream.read_to_end(&mut bytes);
        }
        let _ = tell.send(String::from_utf8_lossy(&bytes).into_owned());
    });
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str = r"C:\Program Files\Półka\Dockyard.exe";

    fn places(name: &str) -> Places {
        let root = env::temp_dir().join(format!("dockyard-link-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let places = Places {
            home: root.join("dom"),
            roaming: root.join("roaming"),
            local: root.join("local"),
            path: vec![root.join("bin")],
            code_dir: None,
        };
        for dir in [&places.home, &places.roaming, &places.local, &places.path[0]] {
            fs::create_dir_all(dir).unwrap();
        }
        places
    }

    fn desktop(places: &Places, content: &str) -> PathBuf {
        let dir = places.roaming.join("Claude");
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join(DESKTOP_FILE);
        fs::write(&file, content).unwrap();
        file
    }

    /// Udawany `claude`: zapisuje argumenty i robi to, co każe `body`.
    fn fake_claude(places: &Places, body: &str) -> PathBuf {
        let log = places.path[0].join("log.txt");
        let script = format!("@echo off\r\n>>\"{}\" echo %*\r\n{body}\r\n", log.display());
        fs::write(places.path[0].join("claude.cmd"), script).unwrap();
        log
    }

    #[test]
    fn claude_code_from_winget_is_found_before_a_restart() {
        let places = places("winget");
        assert_eq!(places.claude(), None);
        let folder = places.local.join(r"Microsoft\WinGet\Packages\Anthropic.ClaudeCode_x");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("claude.exe"), "").unwrap();
        assert_eq!(places.claude(), Some(folder.join("claude.exe")));
        assert!(places.code(Path::new(EXE)).installed);
    }

    #[test]
    fn arguments_match_claude_cli() {
        let add = add_args(Path::new(EXE)).unwrap();
        assert_eq!(add, ["mcp", "add", "--scope", "user", "dockyard", "--", EXE, "--mcp"]);
        assert_eq!(remove_args(), ["mcp", "remove", "--scope", "user", "dockyard"]);
    }

    #[test]
    fn nothing_installed() {
        let places = places("brak");
        let exe = Path::new(EXE);
        assert!(!places.code(exe).installed);
        assert!(!places.desktop(exe).installed);
        assert_eq!(places.connect_code(exe).unwrap_err(), no_code());
        assert!(places.connect_desktop(exe).is_err());
        places.disconnect_code().unwrap();
        places.disconnect_desktop().unwrap();
    }

    #[test]
    fn desktop_keeps_everything_else_in_order() {
        let places = places("kolejnosc");
        let before = r#"{
  "zebra": 1.10,
  "mcpServers": {
    "b": {
      "command": "node",
      "env": {
        "Ż": "ó"
      }
    },
    "a": {
      "command": "x"
    }
  },
  "alfa": 12345678901234567890,
  "beta": [
    0.1,
    null
  ]
}"#;
        let file = desktop(&places, before);
        let exe = Path::new(EXE);
        places.connect_desktop(exe).unwrap();
        assert_eq!(fs::read_to_string(beside(&file, ".bak")).unwrap(), before);
        let state = places.desktop(exe);
        assert!(state.installed && state.connected, "{state:?}");
        assert!(!places.desktop(Path::new(r"D:\inna\Dockyard.exe")).connected);

        let after = fs::read_to_string(&file).unwrap();
        let order: Vec<_> = ["zebra", "\"b\"", "\"a\"", "\"dockyard\"", "alfa", "beta"]
            .map(|key| after.find(key).unwrap())
            .into();
        assert!(order.is_sorted(), "{after}");

        places.disconnect_desktop().unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), before.replace("1.10", "1.1"));
        assert!(!places.desktop(exe).connected);
        let names: Vec<_> = fs::read_dir(file.parent().unwrap()).unwrap().flatten().collect();
        assert_eq!(names.len(), 2, "został plik tymczasowy: {names:?}");
    }

    #[test]
    fn repeated_connect_writes_nothing() {
        let places = places("powtorka");
        let file = desktop(&places, "{}");
        places.connect_desktop(Path::new(EXE)).unwrap();
        fs::remove_file(beside(&file, ".bak")).unwrap();
        places.connect_desktop(Path::new(EXE)).unwrap();
        assert!(!beside(&file, ".bak").exists());
    }

    #[test]
    fn missing_empty_and_bom_files_are_fine() {
        let places = places("pusty");
        let file = desktop(&places, "");
        let exe = Path::new(EXE);
        for content in [Some(""), Some("\u{feff}{\"x\":1}"), None] {
            match content {
                Some(content) => fs::write(&file, content).unwrap(),
                None => fs::remove_file(&file).unwrap(),
            }
            places.connect_desktop(exe).unwrap();
            assert!(places.desktop(exe).connected);
        }
    }

    #[test]
    fn broken_desktop_file_is_left_alone() {
        let places = places("uszkodzony");
        for content in ["{ nie json", "[]", r#"{"mcpServers": 5}"#] {
            let file = desktop(&places, content);
            assert!(places.connect_desktop(Path::new(EXE)).unwrap_err().contains("uszkodzony"));
            assert_eq!(fs::read_to_string(&file).unwrap(), content);
            assert!(!beside(&file, ".bak").exists());
        }
    }

    #[test]
    fn desktop_file_is_found_wherever_claude_keeps_it() {
        let places = places("miejsca");
        let old = places.local.join(r"Packages\Claude_abc\LocalCache\Roaming\Claude");
        fs::create_dir_all(&old).unwrap();
        assert_eq!(places.desktop_file().unwrap(), old.join(DESKTOP_FILE));

        // Po przeprowadzce liczy się nowe miejsce, nawet gdy w starym coś zostało.
        let new = places.local.join(r"Claude-Data\claude_abc");
        fs::create_dir_all(&new).unwrap();
        fs::write(new.join(DESKTOP_FILE), "{}").unwrap();
        fs::write(old.join(DESKTOP_FILE), "{}").unwrap();
        fs::write(old.join(".user-data-left.claude_abc"), "").unwrap();
        assert_eq!(places.desktop_file().unwrap(), new.join(DESKTOP_FILE));

        // Z dwóch żywych wersji wygrywa ta, której plik jest świeższy.
        let classic = desktop(&places, "{}");
        let later = SystemTime::now() + Duration::from_secs(60);
        fs::File::options().write(true).open(&classic).unwrap().set_modified(later).unwrap();
        assert_eq!(places.desktop_file().unwrap(), classic);
    }

    #[test]
    fn code_is_connected_through_its_cli() {
        let places = places("cli");
        let log = fake_claude(&places, "exit /b 0");
        let exe = Path::new(r"C:\Program Files\Dockyard\Dockyard.exe");
        assert!(places.code(exe).installed && !places.code(exe).connected);
        places.connect_code(exe).unwrap();
        let said = fs::read_to_string(&log).unwrap();
        assert!(
            said.contains(
                r#"mcp add --scope user dockyard -- "C:\Program Files\Dockyard\Dockyard.exe" --mcp"#
            ) || said.contains(r#""--" "C:\Program Files\Dockyard\Dockyard.exe" "--mcp""#),
            "{said}"
        );

        let entry = |command: &str| {
            json!({ "mcpServers": { "dockyard": { "type": "stdio", "command": command, "args": ["--mcp"] } } })
                .to_string()
        };
        let config = places.home.join(".claude.json");
        fs::write(&config, entry(&exe.to_string_lossy())).unwrap();
        assert!(places.code(exe).connected);
        fs::remove_file(&log).unwrap();
        places.connect_code(exe).unwrap();
        assert!(!log.exists()); // już połączone, nie ma czego uruchamiać

        // Stary wpis najpierw znika, bo `claude mcp add` go nie nadpisze.
        fs::write(&config, entry(r"D:\stara\Dockyard.exe")).unwrap();
        assert!(!places.code(exe).connected);
        places.connect_code(exe).unwrap();
        let said = fs::read_to_string(&log).unwrap();
        assert!(said.find("remove").unwrap() < said.find("add").unwrap(), "{said}");
        places.disconnect_code().unwrap();
    }

    #[test]
    fn cli_failure_and_silence_are_reported() {
        let places = places("awaria");
        fake_claude(&places, "echo Nie wolno 1>&2\r\nexit /b 1");
        let why = places.connect_code(Path::new(EXE)).unwrap_err();
        assert_eq!(why, "Claude Code zgłosił błąd: Nie wolno");

        fake_claude(&places, "ping -n 6 127.0.0.1 >nul");
        let (claude, start) = (places.claude().unwrap(), Instant::now());
        let why = run(&claude, &[], &places.home, Duration::from_millis(300)).unwrap_err();
        assert!(why.contains("nie odpowiada"));
        assert!(start.elapsed() < Duration::from_secs(3));
    }
}
