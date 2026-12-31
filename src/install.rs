//! Programy, z których Dockyard korzysta, a których może tu nie być: instaluje je i aktualizuje, ale tylko po kliknięciu człowieka.
//!
//! Programy agentów stawia winget (firmowy menedżer Windows, który sprawdza sumę pliku), a już zainstalowane odświeżają się
//! własnym poleceniem. Aeri nie ma w winget, więc bierzemy je z wydań autorów na GitHubie i sprawdzamy sumę podaną tam.
//! Lista jest zamknięta: żaden widok ani styl nie poda tu własnej nazwy ani adresu.
//!
//! Widoki dowiadują się, na jakim etapie jest instalacja i ile już pobrano, ale tylko wtedy, gdy naprawdę to wiadomo.

mod terminal;

use crate::{aeri, config::Store, limits, music, openbot, shell::Com, Reply};

use agent_api::winget::{megabytes, Reader, Stage, Step};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap},
    env, fs,
    io::{self, Read},
    os::windows::{fs::OpenOptionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::channel,
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use crate::events::Emitter;
use tauri::{AppHandle, Manager};
use windows::{
    core::HSTRING,
    Foundation::Uri,
    Storage::Streams::DataReader,
    Web::Http::{HttpClient, HttpProgress},
    Win32::{Storage::FileSystem::FILE_SHARE_READ, System::Threading::CREATE_NO_WINDOW},
};
use windows_future::{AsyncOperationProgressHandler, AsyncStatus};

/// Czy jest coś nowszego, pytamy najwyżej tak często i tylko wtedy, gdy ktoś otworzy okienko albo Centrum.
const EVERY: Duration = Duration::from_secs(24 * 60 * 60);
/// Nieudane pytanie (na przykład bez internetu) nie zabiera całej doby.
const AGAIN: Duration = Duration::from_secs(10 * 60);
const ASKING: Duration = Duration::from_secs(40);
/// Instalator bywa duży, a po drodze Windows może zapytać o zgodę. Po tym czasie mówimy, że to trwa długo, ale czekamy dalej.
const INSTALLING: Duration = Duration::from_secs(20 * 60);
/// Na pobranie całego instalatora Aeri.
const DOWNLOADING: Duration = Duration::from_secs(15 * 60);
/// Większy plik na pewno nie jest instalatorem Aeri.
const LARGEST: u64 = 150 * 1024 * 1024;
/// Postęp zmienia się bez przerwy, a widokom wystarczy tyle.
const OFTEN: Duration = Duration::from_millis(200);
/// Tyle po udanej instalacji stoi przy programie, że się udało.
const FRESH: Duration = Duration::from_secs(2 * 60);
const AERI: &str = "grapedjuice/aeri";

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    Claude,
    Codex,
    Gemini,
    Openbot,
    Aeri,
}

const ALL: [Tool; 5] = [Tool::Claude, Tool::Codex, Tool::Gemini, Tool::Openbot, Tool::Aeri];

/// Jak odświeżyć program, który już jest.
#[derive(Clone, Debug, PartialEq)]
enum Way {
    /// Postawił go winget, więc winget go też podmienia.
    Winget(&'static str),
    /// Ma na to własne polecenie.
    Own(PathBuf),
}

impl Tool {
    fn package(self) -> Option<&'static str> {
        match self {
            Tool::Claude => Some("Anthropic.ClaudeCode"),
            Tool::Codex => Some("OpenAI.Codex"),
            Tool::Gemini => Some("Google.AntigravityCLI"),
            Tool::Openbot => Some("SynthetifyLabs.OpenBot"),
            Tool::Aeri => None,
        }
    }

    fn find(self) -> Option<PathBuf> {
        match self {
            Tool::Claude => chat::find_claude(),
            Tool::Codex => codex::find_codex(),
            Tool::Gemini => chat::gemini::find_agy(),
            Tool::Openbot => ::openbot::find(),
            Tool::Aeri => aeri::path(),
        }
    }

    /// `None`: program odświeża się sam albo razem z aplikacją, do której należy.
    fn way(self, exe: &Path) -> Option<Way> {
        self.way_in(exe, &env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default())
    }

    fn way_in(self, exe: &Path, local: &Path) -> Option<Way> {
        let path = exe.to_string_lossy().to_lowercase();
        let chatgpt = format!(r"{}\openai\codex\bin\", local.to_string_lossy().to_lowercase());
        match self {
            Tool::Openbot | Tool::Aeri => None,
            _ if path.contains(r"\microsoft\winget\") => self.package().map(Way::Winget),
            // Ten Codex jest częścią aplikacji ChatGPT i to ona go wymienia.
            Tool::Codex if path.starts_with(&chatgpt) => None,
            _ => Some(Way::Own(exe.to_owned())),
        }
    }
}

#[derive(Default)]
struct State {
    busy: bool,
    /// Co się nie udało, a w trakcie instalowania: na co trzeba jeszcze poczekać.
    trouble: Option<String>,
    /// Najnowsza wersja, o której wiemy.
    newest: Option<String>,
    version: Option<String>,
    /// Od kiedy wolno znowu zapytać o najnowszą.
    next: Option<Instant>,
    /// Co się teraz dzieje i co z tego wiedzą już widoki.
    step: Option<Step>,
    sent: Option<(Instant, Step)>,
    ended: Option<(Instant, Ended)>,
}

/// Jak skończyła się udana instalacja.
#[derive(Clone, Serialize, Debug, PartialEq)]
struct Ended {
    what: What,
    version: Option<String>,
}

#[derive(Clone, Copy, Serialize, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
enum What {
    Installed,
    Updated,
    /// Była odświeżana, ale wersja jest ta sama.
    Same,
    /// Program nie podał wersji sprzed albo po, więc nie wiadomo, czy coś się zmieniło.
    Done,
}

#[derive(Default)]
pub struct Install {
    states: Mutex<HashMap<Tool, State>>,
    checking: Mutex<()>,
    /// Ostatnio podana lista. Przy postępie zmieniają się w niej tylko liczby, więc programów nie trzeba szukać na nowo.
    last: Mutex<Vec<View>>,
    /// Dwa instalatory naraz weszłyby sobie w drogę.
    turn: Mutex<()>,
}

#[derive(Clone, Serialize, Debug, PartialEq)]
pub struct View {
    id: Tool,
    there: bool,
    /// Da się go odświeżyć stąd.
    can: bool,
    /// Numer nowszej wersji, gdy taka jest.
    newer: Option<String>,
    busy: bool,
    trouble: Option<String>,
    /// Etap instalacji, a przy nim to, co naprawdę wiadomo: część całości i megabajty.
    stage: Option<&'static str>,
    share: Option<f64>,
    done: Option<f64>,
    all: Option<f64>,
    ended: Option<Ended>,
    /// Ile milisekund ma jeszcze stać to, że się udało.
    left: Option<u64>,
}

impl View {
    fn at(&mut self, step: Option<Step>) {
        self.stage = step.map(|step| step.stage.name());
        (self.share, self.done, self.all) = step.map_or((None, None, None), |step| (step.share, step.done, step.all));
    }
}

fn view(app: &AppHandle) -> Vec<View> {
    let found = ALL.map(|tool| (tool, tool.find()));
    let enough = app.state::<Store>().peek(|config| config.enough_versions.clone());
    let install = app.state::<Install>();
    let states = install.states.lock().unwrap();
    let none = State::default();
    let one = |(tool, exe): (Tool, Option<PathBuf>)| {
        let state = states.get(&tool).unwrap_or(&none);
        let can = exe.as_deref().is_some_and(|exe| tool.way(exe).is_some());
        let ended = state.ended.as_ref().and_then(|(at, ended)| Some((ended.clone(), FRESH.checked_sub(at.elapsed())?.as_millis() as u64)));
        let (ended, left) = ended.unzip();
        let newer = newer(state, enough_of(&enough, tool)).filter(|_| can);
        let mut view = View { id: tool, there: exe.is_some(), can, newer, busy: state.busy, trouble: state.trouble.clone(), stage: None, share: None, done: None, all: None, ended, left };
        view.at(state.step.filter(|_| state.busy));
        view
    };
    let views: Vec<View> = found.into_iter().map(one).collect();
    drop(states);
    install.last.lock().unwrap().clone_from(&views);
    views
}

/// Wersja, po której odświeżaniu program nie zmienił się na nowszą (na przykład trzyma się wolniejszego kanału).
/// Nie dopominamy się o nią więcej, także po ponownym uruchomieniu.
fn enough_of(all: &BTreeMap<String, String>, tool: Tool) -> Option<&String> {
    all.get(tool.package()?)
}

fn newer(state: &State, enough: Option<&String>) -> Option<String> {
    let (newest, version) = (state.newest.as_ref()?, state.version.as_ref()?);
    (enough != Some(newest) && numbers(newest) > numbers(version)).then(|| newest.clone())
}

/// Czy jest co robić. Bez tego przypadkowe polecenie widoku uruchomiłoby instalator bez powodu.
/// `stale`: ze starą wersją nie da się odczytać limitów, choć o nowszej nic nie wiadomo.
fn wanted(there: bool, can: bool, newer: bool, stale: bool) -> bool {
    !there || (can && (newer || stale))
}

/// Winget kończy się razem z Dockyard, a przerwany w połowie mógłby zostawić zepsuty program.
pub fn idle(app: &AppHandle) -> Reply<()> {
    match app.state::<Install>().states.lock().unwrap().values().any(|state| state.busy) {
        false => Ok(()),
        true => Err(words::pick("Trwa instalowanie programu. Poczekaj, aż się skończy, i spróbuj jeszcze raz.", "A program is still being installed. Wait until it is done and try again.").into()),
    }
}

fn tell(app: &AppHandle) {
    let _ = app.emit("install", view(app));
}

fn change<T>(app: &AppHandle, tool: Tool, change: impl FnOnce(&mut State) -> T) -> T {
    change(app.state::<Install>().states.lock().unwrap().entry(tool).or_default())
}

/// Tyle, ile człowiek zobaczy: cały procent i cały megabajt, a przy małych plikach dziesiąta część. W dół, żeby nic nie wyglądało na skończone za wcześnie.
fn seen(step: Step) -> Step {
    let size = if step.all.or(step.done).is_some_and(|size| size < 10.0) { 10.0 } else { 1.0 };
    let less = |value: f64| (value * size).floor() / size;
    Step { share: step.share.map(|share| (share * 100.0).floor() / 100.0), done: step.done.map(less), all: step.all.map(|all| (all * size).round() / size), ..step }
}

/// Nowy etap widoki widzą od razu, a same liczby najwyżej co `OFTEN`.
fn due(sent: Option<(Instant, Step)>, step: Step, now: Instant) -> bool {
    sent.is_none_or(|(at, last)| last != step && (last.stage != step.stage || now.duration_since(at) >= OFTEN))
}

/// Coś się ruszyło. Wołane często, a widokom mówi tylko o tym, co widać.
fn advance(app: &AppHandle, tool: Tool, step: Step) {
    let (step, now) = (seen(step), Instant::now());
    let go = change(app, tool, |state| {
        state.step = Some(step);
        let go = due(state.sent, step, now);
        if go {
            state.sent = Some((now, step));
        }
        go
    });
    if !go {
        return;
    }
    let mut last = app.state::<Install>().last.lock().unwrap().clone();
    match last.iter_mut().find(|view| view.id == tool && view.busy) {
        Some(view) => {
            view.at(Some(step));
            let _ = app.emit("install", last);
        }
        None => tell(app),
    }
}

/* ---- winget i polecenia programów ---- */

/// `0.163.0-alpha.10` to 0.163.0; dopisek o wydaniu próbnym się nie liczy.
fn numbers(version: &str) -> Vec<u64> {
    version.split(['-', '+']).next().unwrap_or_default().split('.').map(|part| part.parse().unwrap_or(0)).collect()
}

/// Pierwszy numer wersji w tekście: `2.1.346 (Claude Code)`, `codex-cli 0.163.0`.
fn version_in(text: &str) -> Option<String> {
    let fits = |word: &&str| word.starts_with(|c: char| c.is_ascii_digit()) && word.contains('.');
    text.split_whitespace().map(|word| word.trim_start_matches('v')).find(fits).map(str::to_owned)
}

/// Winget mówi językiem Windows, więc nie szukamy słowa „Version”. Numer stoi w pierwszym wierszu z dwukropkiem.
fn newest_in(text: &str) -> Option<String> {
    let value = |line: &str| line.split_once(": ").map(|(_, value)| value.trim().to_owned());
    text.lines().filter_map(value).find(|value| version_in(value).as_ref() == Some(value))
}

fn winget() -> Reply<PathBuf> {
    let alias = env::var_os("LOCALAPPDATA").map(|local| PathBuf::from(local).join(r"Microsoft\WindowsApps\winget.exe"));
    // To skrót aplikacji z pakietu, a nie zwykły plik, więc `is_file` go nie widzi.
    alias.filter(|path| path.symlink_metadata().is_ok()).ok_or_else(|| {
        words::pick("Brakuje winget, którym Windows instaluje programy. Zainstaluj „Instalator aplikacji” ze sklepu Microsoft.", "winget, which installs programs on Windows, is missing. Install “App Installer” from the Microsoft Store.").into()
    })
}

fn install_args(id: &str) -> Vec<&str> {
    vec!["install", "--id", id, "-e", "-s", "winget", "--silent", "--accept-package-agreements", "--accept-source-agreements", "--disable-interactivity"]
}

fn update_args(id: &str) -> Vec<&str> {
    let mut args = install_args(id);
    args[0] = "upgrade";
    args
}

struct Said {
    code: i32,
    text: String,
}

/// Co zrobić, gdy program nie skończył na czas.
enum Late<'a> {
    Kill,
    /// Powiedzieć o tym raz i czekać dalej: instalator przerwany w połowie zepsułby program, a drugi obok wszedłby mu w drogę.
    Tell(&'a dyn Fn()),
}

/// Uruchamia program bez okna i czeka na koniec.
fn run(program: &Path, args: &[&str], limit: Duration, late: Late) -> io::Result<Said> {
    let mut command = Command::new(program);
    command.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0);
    // Zmienne sesji Claude Code, z której ktoś mógł uruchomić Dockyard, zmieniłyby zachowanie `claude`.
    for (name, _) in env::vars_os().filter(|(name, _)| name.to_string_lossy().to_uppercase().starts_with("CLAUDE")) {
        command.env_remove(name);
    }
    let mut child = command.spawn()?;
    let mut output = child.stdout.take().expect("potok");
    let (sender, answer) = channel();
    thread::spawn(move || {
        let mut text = Vec::new();
        let _ = io::copy(&mut io::Read::take(&mut output, 1 << 20), &mut text);
        let _ = io::copy(&mut output, &mut io::sink());
        let _ = sender.send(String::from_utf8_lossy(&text).into_owned());
    });
    let since = Instant::now();
    let code = loop {
        if let Some(status) = child.try_wait()? {
            break status.code().unwrap_or(-1);
        }
        if since.elapsed() > limit {
            match late {
                Late::Kill => {
                    let _ = child.kill();
                    return Err(io::ErrorKind::TimedOut.into());
                }
                Late::Tell(tell) => {
                    tell();
                    break child.wait()?.code().unwrap_or(-1);
                }
            }
        }
        thread::sleep(Duration::from_millis(100));
    };
    Ok(Said { code, text: answer.recv_timeout(Duration::from_secs(2)).unwrap_or_default() })
}

/// Kody winget są opisane w jego dokumentacji (returnCodes.md). Ten znaczy: gotowe, ale resztę zrobi ponowne uruchomienie komputera.
const RESTART: u32 = 0x8A15_0109;
/// Winget podaje błąd także wtedy, gdy nie ma nic nowszego albo program już jest.
const FINE: [u32; 5] = [0, 0x8A15_002B, 0x8A15_0061, 0x8A15_010D, RESTART];

/// Jak się skończyło. `there`: program widać na tym komputerze.
fn ended(code: i32, there: bool) -> Reply<()> {
    match (code as u32, there) {
        (code, true) if FINE.contains(&code) => Ok(()),
        (RESTART, _) => Err(words::pick("Zainstalowane. Uruchom ponownie komputer, żeby dokończyć.", "Installed. Restart the computer to finish.").into()),
        (code, _) if FINE.contains(&code) => Err(words::pick("Instalacja się skończyła, ale programu jeszcze nie widać. Uruchom Dockyard ponownie.", "The installation has finished, but the program is not visible yet. Start Dockyard again.").into()),
        _ => Err(reason(code)),
    }
}

/// Kody, które mówią coś człowiekowi.
fn reason(code: i32) -> String {
    match code as u32 {
        0x8A15_0008 => words::pick("Nie udało się pobrać programu. Sprawdź internet i spróbuj jeszcze raz.", "The program could not be downloaded. Check your internet and try again.").into(),
        0x8A15_0011 => words::pick("Pobrany plik nie zgadza się z tym, co podał producent, więc nic się nie zmieniło.", "The downloaded file does not match what its maker gave, so nothing has changed.").into(),
        0x8A15_003A => words::pick("Instalowanie jest zablokowane przez ustawienia tego komputera.", "Installing is blocked by the settings of this computer.").into(),
        0x8A15_0101 | 0x8A15_0103 => words::pick("Ten program jest teraz otwarty. Zamknij go i spróbuj jeszcze raz.", "This program is open now. Close it and try again.").into(),
        0x8A15_010C => words::pick("Instalacja została przerwana.", "The installation was cancelled.").into(),
        code => words::say!("Nie udało się (kod {code:X}). Spróbuj jeszcze raz.", "It did not work (code {code:X}). Try again."),
    }
}

fn unanswered(error: io::Error) -> String {
    eprintln!("instalacja: {error}");
    words::pick("Nie udało się uruchomić instalacji.", "The installation could not be started.").into()
}

/// Winget w ukrytej konsoli, bo tylko tam pokazuje, ile już pobrał. Gdy konsoli nie da się zrobić, pracuje bez niej.
fn with_winget(args: &[&str], late: &dyn Fn(), heard: &dyn Fn(Step)) -> Reply<i32> {
    let (winget, mut reader) = (winget()?, Reader::default());
    terminal::run(&winget, args, INSTALLING, late, &mut |piece| heard(reader.feed(piece))).or_else(|error| {
        eprintln!("winget bez konsoli: {error}");
        run(&winget, args, INSTALLING, Late::Tell(late)).map(|said| said.code).map_err(unanswered)
    })
}

/// Stawia brakujący program albo odświeża ten, który jest (`exe`). `late` mówi, że trwa to długo, a `heard`, co się dzieje.
fn work(app: &AppHandle, tool: Tool, exe: Option<&Path>, late: &dyn Fn(), heard: &dyn Fn(Step)) -> Reply<()> {
    let code = match (exe, tool.package()) {
        (None, Some(id)) => with_winget(&install_args(id), late, heard)?,
        (None, None) => return aeri_from_github(app, late, heard),
        (Some(exe), _) => match tool.way(exe) {
            Some(Way::Winget(id)) => with_winget(&update_args(id), late, heard)?,
            Some(Way::Own(exe)) => {
                heard(Stage::Installing.into()); // swojego postępu te polecenia nie podają
                run(&exe, &["update"], INSTALLING, Late::Tell(late)).map_err(unanswered)?.code
            }
            None => return Ok(()),
        },
    };
    ended(code, tool.find().is_some())
}

/// Numer do pokazania po instalacji. Programy z oknem nie odpowiadają na `--version`, więc mówi za nie ich plik.
fn version_of(tool: Tool, exe: &Path) -> Option<String> {
    match tool {
        Tool::Openbot | Tool::Aeri => ::openbot::version(exe),
        _ => version(exe),
    }
}

/// `there`: program już był. `before`: jego wersja sprzed odświeżenia. Winget kończy się dobrze także wtedy, gdy nie ma nic nowszego,
/// więc że coś się zmieniło, mówią dopiero dwie znane i różne wersje.
fn finished(there: bool, before: Option<&String>, version: Option<String>) -> Ended {
    let what = match (before, version.as_ref()) {
        _ if !there => What::Installed,
        (Some(before), Some(version)) if before == version => What::Same,
        (Some(_), Some(_)) => What::Updated,
        _ => What::Done,
    };
    Ended { what, version }
}

fn version(exe: &Path) -> Option<String> {
    version_in(&run(exe, &["--version"], ASKING, Late::Kill).ok()?.text)
}

/// Porównuje to, co jest, z tym, co podaje winget. Bez internetu albo winget po prostu nic nie wiadomo.
fn compare(app: &AppHandle) {
    let Ok(winget) = winget() else { return };
    let mut asked = false;
    for tool in ALL {
        let Some(id) = tool.package() else { continue };
        if change(app, tool, |state| state.busy || state.next.is_some_and(|at| at > Instant::now())) {
            continue;
        }
        let Some(exe) = tool.find().filter(|exe| tool.way(exe).is_some()) else { continue };
        asked = true;
        let args = ["show", "--id", id, "-e", "-s", "winget", "--disable-interactivity"];
        let newest = run(&winget, &args, ASKING, Late::Kill).ok().and_then(|said| newest_in(&said.text));
        let version = version(&exe);
        change(app, tool, |state| {
            if state.busy {
                return; // ktoś właśnie to odświeża, więc ten numer jest już stary
            }
            state.next = Some(Instant::now() + if newest.is_some() && version.is_some() { EVERY } else { AGAIN });
            state.version = version;
            if newest.is_some() {
                state.newest = newest;
            }
        });
    }
    if asked {
        tell(app);
    }
}

/* ---- Aeri ---- */

struct Setup {
    url: String,
    size: u64,
    sum: String,
}

/// Instalator z odpowiedzi GitHuba. Musi mieć znaną nazwę, adres w tym samym repozytorium i podaną sumę.
fn setup_in(release: &Value, arm: bool) -> Option<Setup> {
    let version = release["tag_name"].as_str()?.trim_start_matches('v');
    let name = format!("aeri-setup-{version}{}.exe", if arm { "-arm64" } else { "" });
    let file = release["assets"].as_array()?.iter().find(|file| file["name"] == name.as_str())?;
    let url = file["browser_download_url"].as_str().filter(|url| url.starts_with(&format!("https://github.com/{AERI}/releases/download/")))?;
    let sum = file["digest"].as_str()?.strip_prefix("sha256:").filter(|sum| sum.len() == 64)?;
    let size = file["size"].as_u64().filter(|size| (1..=LARGEST).contains(size))?;
    Some(Setup { url: url.into(), size, sum: sum.into() })
}

fn matches(bytes: &[u8], setup: &Setup) -> bool {
    let sum: String = Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect();
    bytes.len() as u64 == setup.size && sum.eq_ignore_ascii_case(&setup.sum)
}

/// Otwiera zapisany instalator i sprawdza go. Dopóki plik jest otwarty, wolno go tylko czytać,
/// więc uruchomi się dokładnie ten, który pasuje do sumy.
fn held(path: &Path, setup: &Setup) -> io::Result<Option<fs::File>> {
    let mut file = fs::File::options().read(true).share_mode(FILE_SHARE_READ.0).open(path)?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(matches(&bytes, setup).then_some(file))
}

/// `limit` obejmuje całość: połączenie i pobranie do końca. `heard` dostaje co chwilę liczbę pobranych bajtów.
pub fn fetch(url: &str, limit: Duration, heard: &dyn Fn(u64)) -> windows::core::Result<Vec<u8>> {
    let _com = Com::new();
    let client = HttpClient::new()?;
    client.DefaultRequestHeaders()?.UserAgent()?.TryParseAdd(&HSTRING::from("Dockyard"))?; // bez tego GitHub odmawia
    let download = client.GetBufferAsync(&Uri::CreateUri(&HSTRING::from(url))?)?;
    let got = Arc::new(AtomicU64::new(0));
    let bytes = got.clone();
    download.SetProgress(&AsyncOperationProgressHandler::new(move |_, progress: windows::core::Ref<HttpProgress>| {
        if let Some(progress) = progress.as_ref() {
            bytes.store(progress.BytesReceived, Ordering::Relaxed);
        }
        Ok(())
    }))?;
    let since = Instant::now();
    while download.Status()? == AsyncStatus::Started {
        if since.elapsed() > limit {
            let _ = download.Cancel();
            break;
        }
        heard(got.load(Ordering::Relaxed));
        thread::sleep(Duration::from_millis(50));
    }
    let buffer = download.get()?;
    let mut bytes = vec![0; buffer.Length()? as usize];
    DataReader::FromBuffer(&buffer)?.ReadBytes(&mut bytes)?;
    Ok(bytes)
}

fn aeri_from_github(app: &AppHandle, late: &dyn Fn(), heard: &dyn Fn(Step)) -> Reply<()> {
    let offline = |e: windows::core::Error| {
        eprintln!("Aeri: {e:?}");
        words::pick("Nie udało się pobrać Aeri. Sprawdź internet i spróbuj jeszcze raz.", "Aeri could not be downloaded. Check your internet and try again.").to_owned()
    };
    let broken = |e: io::Error| words::say!("Nie udało się zapisać instalatora: {e}", "The installer could not be saved: {e}");
    let release = fetch(&format!("https://api.github.com/repos/{AERI}/releases/latest"), ASKING, &|_| {}).map_err(offline)?;
    let setup = serde_json::from_slice(&release).ok().and_then(|release| setup_in(&release, cfg!(target_arch = "aarch64")));
    let setup = setup.ok_or(words::pick("W najnowszym wydaniu Aeri nie ma instalatora, który da się sprawdzić.", "The newest release of Aeri has no installer that can be checked."))?;
    heard(Stage::Downloading.into());
    let bytes = fetch(&setup.url, DOWNLOADING, &|got| heard(Step::download(megabytes(got.min(setup.size)), Some(megabytes(setup.size))))).map_err(offline)?;
    heard(Stage::Checking.into());
    let dir = app.path().app_local_data_dir().map_err(|e| e.to_string())?.join("instalator");
    fs::create_dir_all(&dir).map_err(broken)?;
    let file = dir.join("aeri-setup.exe");
    fs::write(&file, &bytes).map_err(broken)?;
    let said = held(&file, &setup).map_err(broken).and_then(|held| {
        let _held = held.ok_or_else(|| reason(0x8A15_0011_u32 as i32))?;
        heard(Stage::Installing.into());
        // Instalator Aeri to Inno Setup i nie potrzebuje administratora.
        run(&file, &["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-", "/CURRENTUSER"], INSTALLING, Late::Tell(late)).map_err(unanswered)
    });
    let _ = fs::remove_file(&file);
    ended(said?.code, aeri::path().is_some())
}

/* ---- polecenia widoków ---- */

pub async fn install_state(app: AppHandle) -> Reply<Vec<View>> {
    tauri::async_runtime::spawn_blocking(move || view(&app)).await.map_err(|e| e.to_string())
}

/// Ktoś otworzył okienko albo Centrum: raz na dobę sprawdzamy, czy jest coś nowszego.
pub fn install_check(app: AppHandle) {
    if cfg!(debug_assertions) {
        return;
    }
    thread::spawn(move || {
        if let Ok(_only) = app.state::<Install>().checking.try_lock() {
            compare(&app);
        }
    });
}

/// Zmienia to, co stoi przy programie, i od razu mówi o tym widokom.
fn note(app: &AppHandle, tool: Tool, text: Option<&str>) {
    change(app, tool, |state| state.trouble = text.map(str::to_owned));
    tell(app);
}

/// Szukanie programów trwa, więc wszystko poza sprawdzeniem, czy już się nie instaluje, dzieje się poza wątkiem okien.
pub fn install_start(app: AppHandle, id: Tool, stale: bool) -> Reply<()> {
    if cfg!(debug_assertions) {
        return Err(words::pick("Wersja do prób niczego nie instaluje.", "A test version does not install anything.").into());
    }
    if change(&app, id, |state| std::mem::replace(&mut state.busy, true)) {
        return Ok(());
    }
    thread::spawn(move || {
        let (exe, store) = (id.find(), app.state::<Store>());
        let enough = store.peek(|config| enough_of(&config.enough_versions, id).cloned());
        let fresh = change(&app, id, |state| newer(state, enough.as_ref()).is_some());
        if !wanted(exe.is_some(), exe.as_deref().is_some_and(|exe| id.way(exe).is_some()), fresh, stale) {
            change(&app, id, |state| state.busy = false);
            return tell(&app);
        }
        change(&app, id, |state| (state.step, state.sent, state.ended) = (Some(Stage::Waiting.into()), Some((Instant::now(), Stage::Waiting.into())), None));
        note(&app, id, None);
        // Pytamy teraz, bo zapamiętana wersja mogła się zmienić bez nas albo nigdy nie być znana.
        let before = exe.as_deref().and_then(|exe| version_of(id, exe));
        let install = app.state::<Install>();
        let turn = install.turn.try_lock().unwrap_or_else(|_| {
            note(&app, id, Some(words::pick("Czeka, aż skończy się inna instalacja.", "Waiting for another installation to finish.")));
            let turn = install.turn.lock().unwrap();
            note(&app, id, None);
            turn
        });
        let late = || note(&app, id, Some(words::pick("Trwa to dłużej niż zwykle. Instalacja działa dalej w tle.", "This is taking longer than usual. The installation goes on in the background.")));
        let done = work(&app, id, exe.as_deref(), &late, &|step| advance(&app, id, step));
        drop(turn);
        advance(&app, id, Stage::Finishing.into());
        let version = id.find().and_then(|exe| version_of(id, &exe));
        let still = change(&app, id, |state| {
            state.version = version.clone();
            newer(state, None).filter(|_| done.is_ok())
        });
        if let Some((package, version)) = id.package().zip(still) {
            let kept = store.update(|config| drop(config.enough_versions.insert(package.into(), version)));
            if let Err(message) = kept {
                eprintln!("instalacja: {message}");
            }
        }
        change(&app, id, |state| {
            (state.busy, state.trouble, state.step) = (false, done.as_ref().err().cloned(), None);
            state.ended = done.is_ok().then(|| (Instant::now(), finished(exe.is_some(), before.as_ref(), version)));
        });
        tell(&app);
        if done.is_ok() {
            settle(&app, id);
        }
    });
    Ok(())
}

/// Reszta Dockyard ma od razu zobaczyć nowy program.
fn settle(app: &AppHandle, tool: Tool) {
    match tool {
        Tool::Claude | Tool::Codex | Tool::Gemini => limits::recheck(app),
        Tool::Openbot => openbot::look(app),
        // Kto pobiera Aeri przy wyborze odtwarzacza, ten chce w nim słuchać.
        Tool::Aeri => {
            if let Err(message) = tauri::async_runtime::block_on(music::music_place(app.clone(), aeri::ID.into())) {
                eprintln!("Aeri: {message}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn versions_are_read_from_what_programs_say() {
        assert_eq!(version_in("2.1.346 (Claude Code)").as_deref(), Some("2.1.346"));
        assert_eq!(version_in("codex-cli 0.163.0-alpha.10.2\n").as_deref(), Some("0.163.0-alpha.10.2"));
        assert_eq!(version_in("agy v1.6.4").as_deref(), Some("1.6.4"));
        assert_eq!(version_in("nic tu nie ma."), None);
        let said = "Found Codex CLI [OpenAI.Codex]\r\nVersion: 0.180.0\r\nPublisher: OpenAI, Inc.\r\nRelease Notes Url: https://x/1.2\r\n";
        assert_eq!(newest_in(said).as_deref(), Some("0.180.0"));
        assert_eq!(newest_in("Znaleziono Codex CLI [OpenAI.Codex]\nWersja: 0.180.0\n").as_deref(), Some("0.180.0"));
        assert_eq!(newest_in("No package found matching input criteria."), None);
    }

    #[test]
    fn an_update_is_offered_once_for_a_version() {
        let mut state = State { newest: Some("0.180.0".into()), version: Some("0.163.0-alpha.1".into()), ..State::default() };
        assert_eq!(newer(&state, None).as_deref(), Some("0.180.0"));
        let kept = BTreeMap::from([("OpenAI.Codex".to_owned(), "0.180.0".to_owned())]);
        assert_eq!((enough_of(&kept, Tool::Claude), enough_of(&kept, Tool::Aeri)), (None, None));
        let enough = enough_of(&kept, Tool::Codex);
        assert_eq!(newer(&state, enough), None, "program trzyma się wolniejszego kanału");
        state.newest = Some("0.181.0".into());
        assert!(newer(&state, enough).is_some());
        state.version = Some("0.181.0".into());
        assert_eq!(newer(&state, enough), None);
        assert!(numbers("2.1.100") > numbers("2.1.99") && numbers("2.2") > numbers("2.1.356"));
        assert_eq!(newer(&State { version: None, ..state }, None), None, "bez wersji nic nie obiecujemy");
    }

    #[test]
    fn a_click_does_nothing_when_there_is_nothing_to_do() {
        assert!(!wanted(true, true, false, false), "program jest i nic nowszego nie widać");
        assert!(wanted(false, false, false, false), "brakuje go");
        assert!(wanted(true, true, true, false) && wanted(true, true, false, true));
        assert!(!wanted(true, false, true, true), "odświeża się sam");
    }

    #[test]
    fn an_end_that_is_not_a_failure_does_not_look_like_one() {
        let end = |code: u32, there| ended(code as i32, there);
        for code in FINE {
            assert_eq!(end(code, true), Ok(()));
            assert!(!end(code, false).unwrap_err().contains('('), "{code:X}");
        }
        assert_ne!(end(RESTART, false), end(0, false));
        assert_eq!(end(0x8A15_0101, true), end(0x8A15_0103, false));
        assert!(!end(0x8A15_0101, true).unwrap_err().contains("8A150101"));
        assert!(end(0x8A15_0108, true).unwrap_err().contains("8A150108"));
    }

    #[test]
    fn a_program_is_updated_by_whoever_put_it_there() {
        let way = |tool: Tool, exe: &str| tool.way_in(Path::new(exe), Path::new(r"C:\Users\a\AppData\Local"));
        assert_eq!(way(Tool::Gemini, r"C:\Users\a\AppData\Local\Microsoft\WinGet\Links\agy.exe"), Some(Way::Winget("Google.AntigravityCLI")));
        assert_eq!(way(Tool::Codex, r"C:\Users\a\AppData\local\OpenAI\Codex\bin\1\codex.exe"), None);
        assert!(matches!(way(Tool::Codex, r"D:\praca\OpenAI\Codex\bin\codex.exe"), Some(Way::Own(_))), "to nie jest ten z aplikacji ChatGPT");
        assert!(matches!(way(Tool::Claude, r"C:\Users\a\.local\bin\claude.exe"), Some(Way::Own(_))));
        assert_eq!((way(Tool::Openbot, r"C:\OpenBot.exe"), way(Tool::Aeri, r"C:\Aeri.exe")), (None, None));
    }

    #[test]
    fn winget_gets_an_exact_package_from_its_own_source() {
        for id in ALL.into_iter().filter_map(Tool::package) {
            for args in [install_args(id), update_args(id)] {
                assert_eq!(args[1..6], ["--id", id, "-e", "-s", "winget"]);
                assert!(!args.iter().any(|arg| arg.contains("ignore") || arg.contains("force") || arg.contains("override")));
            }
        }
        assert_eq!((install_args("a")[0], update_args("a")[0]), ("install", "upgrade"));
    }

    #[test]
    fn only_a_checked_installer_of_aeri_counts() {
        let sum = "5".repeat(64);
        let file = |name: &str, url: &str, digest: Value, size: u64| json!({ "tag_name": "v0.5.0", "assets": [{ "name": "ytm-rs-setup-0.5.0.exe" }, { "name": name, "browser_download_url": url, "digest": digest, "size": size }] });
        let (name, url, good) = ("aeri-setup-0.5.0.exe", "https://github.com/grapedjuice/aeri/releases/download/v0.5.0/aeri-setup-0.5.0.exe", json!(format!("sha256:{sum}")));
        let setup = setup_in(&file(name, url, good.clone(), 9), false).unwrap();
        assert_eq!((setup.url.as_str(), setup.size, setup.sum), (url, 9, sum));
        assert!(setup_in(&file(name, url, good.clone(), 9), true).is_none(), "nie dla tego procesora");
        assert!(setup_in(&file(name, "https://example.com/aeri-setup-0.5.0.exe", good.clone(), 9), false).is_none());
        assert!(setup_in(&file(name, url, Value::Null, 9), false).is_none(), "bez sumy nie da się sprawdzić");
        assert!(setup_in(&file(name, url, good, LARGEST + 1), false).is_none());
        let known = Setup { url: String::new(), size: 3, sum: "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD".into() };
        assert!(matches(b"abc", &known) && !matches(b"abd", &known));
    }

    #[test]
    fn a_stubborn_program_is_not_awaited_forever() {
        let cmd = PathBuf::from(env::var_os("ComSpec").unwrap());
        let said = run(&cmd, &["/c", "echo 1.2.3& exit 7"], Duration::from_secs(20), Late::Kill).unwrap();
        assert_eq!((said.code, version_in(&said.text).as_deref()), (7, Some("1.2.3")));
        let late = run(&cmd, &["/c", "ping -n 20 127.0.0.1 >nul"], Duration::from_millis(300), Late::Kill).err().unwrap();
        assert_eq!(late.kind(), io::ErrorKind::TimedOut);
    }

    #[test]
    fn a_slow_installer_is_awaited_to_the_end() {
        let (cmd, told) = (PathBuf::from(env::var_os("ComSpec").unwrap()), std::cell::Cell::new(0));
        let said = run(&cmd, &["/c", "ping -n 3 127.0.0.1 >nul& exit 5"], Duration::from_millis(200), Late::Tell(&|| told.set(told.get() + 1))).unwrap();
        assert_eq!((said.code, told.get()), (5, 1));
    }

    #[test]
    fn a_checked_installer_cannot_be_swapped_before_it_ends() {
        let path = env::temp_dir().join(format!("dockyard-aeri-{}.exe", std::process::id()));
        fs::write(&path, b"abc").unwrap();
        let mut known = Setup { url: String::new(), size: 3, sum: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into() };
        let file = held(&path, &known).unwrap().unwrap();
        assert!(fs::write(&path, b"abd").is_err() && fs::remove_file(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"abc", "czytać go wolno");
        drop(file);
        known.size = 4;
        assert!(held(&path, &known).unwrap().is_none());
        fs::remove_file(&path).unwrap();
    }

    /// Otwarty plik musi się dać uruchomić. Sprawdzamy na kopii programu z Windows, który nic nie zmienia.
    #[test]
    fn a_held_file_still_starts() {
        let path = env::temp_dir().join(format!("dockyard-held-{}.exe", std::process::id()));
        fs::copy(PathBuf::from(env::var_os("SystemRoot").unwrap()).join(r"System32\whoami.exe"), &path).unwrap();
        let bytes = fs::read(&path).unwrap();
        let sum = Sha256::digest(&bytes).iter().map(|byte| format!("{byte:02x}")).collect();
        let file = held(&path, &Setup { url: String::new(), size: bytes.len() as u64, sum }).unwrap();
        assert!(file.is_some());
        assert_eq!(run(&path, &[], ASKING, Late::Kill).unwrap().code, 0);
        drop(file);
        let _ = fs::remove_file(&path);
    }

    /// Serwer, który przyjmuje połączenie i milczy.
    #[test]
    fn a_download_has_an_end() {
        let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let since = Instant::now();
        assert!(fetch(&format!("http://{}/", silent.local_addr().unwrap()), Duration::from_millis(300), &|_| {}).is_err());
        assert!((Duration::from_millis(250)..Duration::from_secs(20)).contains(&since.elapsed()), "{:?}", since.elapsed());
    }

    /// Serwer, który oddaje plik po kawałku.
    #[test]
    fn a_download_says_how_far_it_is() {
        use std::io::Write;
        const PIECE: usize = 256 * 1024;
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = server.local_addr().unwrap();
        thread::spawn(move || {
            let (mut client, _) = server.accept().unwrap();
            let _ = client.read(&mut [0; 4096]);
            write!(client, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", 4 * PIECE).unwrap();
            for _ in 0..4 {
                client.write_all(&vec![7; PIECE]).unwrap();
                thread::sleep(Duration::from_millis(250));
            }
        });
        let heard = std::cell::RefCell::new(Vec::new());
        let bytes = fetch(&format!("http://{address}/"), Duration::from_secs(20), &|got| heard.borrow_mut().push(got)).unwrap();
        let mut heard = heard.into_inner();
        assert_eq!(bytes.len(), 4 * PIECE);
        assert!(heard.is_sorted() && heard.iter().all(|got| *got <= 4 * PIECE as u64), "{heard:?}");
        heard.dedup();
        assert!(heard.iter().filter(|got| **got > 0 && **got < 4 * PIECE as u64).count() >= 2, "{heard:?}");
    }

    #[test]
    fn pages_hear_only_about_what_they_can_show() {
        let (now, ms) = (Instant::now(), Duration::from_millis);
        let at = |done: f64| seen(Step::download(done, Some(48.0)));
        assert!(due(None, at(0.0), now));
        let sent = Some((now, at(12.1)));
        assert!(!due(sent, at(12.2), now + ms(900)), "nadal 12 z 48 MB");
        assert!(!due(sent, at(20.0), now + ms(50)) && due(sent, at(20.0), now + ms(200)));
        assert!(due(sent, Stage::Checking.into(), now + ms(1)), "nowy etap widać od razu");
        assert_eq!((at(47.9).share, at(47.9).done, at(47.9).all), (Some(0.99), Some(47.0), Some(48.0)), "to jeszcze nie koniec");
        assert_eq!((seen(Step::download(1.26, Some(2.51))).done, seen(Step::download(1.26, Some(2.51))).all), (Some(1.2), Some(2.5)));
        assert_eq!(seen(Stage::Installing.into()), Stage::Installing.into());
    }

    #[test]
    fn the_end_says_what_really_happened() {
        let (old, new) = ("1.0".to_owned(), Some("1.1".to_owned()));
        assert_eq!(finished(false, None, new.clone()), Ended { what: What::Installed, version: new.clone() });
        assert_eq!(finished(true, Some(&old), new).what, What::Updated);
        assert_eq!(finished(true, Some(&old), Some(old.clone())).what, What::Same);
        assert_eq!(finished(true, None, None), Ended { what: What::Done, version: None });
        assert_eq!((finished(true, Some(&old), None).what, finished(true, None, Some(old.clone())).what), (What::Done, What::Done));
    }

    #[test]
    fn a_page_gets_plain_fields() {
        let mut view = View { id: Tool::Aeri, there: false, can: false, newer: None, busy: true, trouble: None, stage: None, share: None, done: None, all: None, ended: None, left: None };
        view.at(Some(seen(Step::download(12.4, Some(48.0)))));
        assert_eq!(serde_json::to_value(&view).unwrap(), json!({ "id": "aeri", "there": false, "can": false, "newer": null, "busy": true, "trouble": null, "stage": "downloading", "share": 0.25, "done": 12.0, "all": 48.0, "ended": null, "left": null }));
        (view.ended, view.left) = (Some(finished(false, None, Some("0.5.0".into()))), Some(9));
        view.at(None);
        assert_eq!(serde_json::to_value(&view).unwrap()["ended"], json!({ "what": "installed", "version": "0.5.0" }));
        assert_eq!(view.stage, None);
    }

    /// Tylko czyta: pyta winget i GitHuba o najnowsze wersje, niczego nie pobiera ani nie instaluje.
    #[test]
    #[ignore = "pyta internet"]
    fn asks_the_real_winget_and_github() {
        let winget = winget().unwrap();
        let mut said = Vec::new();
        let code = terminal::run(&winget, &["show", "--id", "OpenAI.Codex", "-e", "-s", "winget", "--disable-interactivity"], ASKING, &|| {}, &mut |piece| said.extend_from_slice(piece)).unwrap();
        assert!(code == 0 && String::from_utf8_lossy(&said).contains("OpenAI.Codex"), "{code}");
        for id in ALL.into_iter().filter_map(Tool::package) {
            let said = run(&winget, &["show", "--id", id, "-e", "-s", "winget", "--disable-interactivity"], ASKING, Late::Kill).unwrap();
            println!("{id}: {:?}", newest_in(&said.text));
            assert!(newest_in(&said.text).is_some(), "{id}");
        }
        for tool in [Tool::Openbot, Tool::Aeri] {
            println!("{tool:?}: plik mówi {:?}", tool.find().and_then(|exe| version_of(tool, &exe)));
        }
        for tool in ALL {
            let exe = tool.find();
            println!("{tool:?}: {} {:?}", exe.is_some(), exe.as_deref().and_then(|exe| tool.way(exe).and_then(|_| version(exe))));
        }
        let release = serde_json::from_slice(&fetch(&format!("https://api.github.com/repos/{AERI}/releases/latest"), ASKING, &|_| {}).unwrap()).unwrap();
        println!("Aeri: {}", setup_in(&release, false).unwrap().url);
    }

    #[test]
    fn the_popup_reads_programs_and_asks_for_them() {
        for tool in ALL {
            let view = View { id: tool, there: true, can: true, newer: Some("2".into()), busy: true, trouble: None, stage: Some("download"), share: Some(0.5), done: Some(1.0), all: Some(2.0), ended: Some(Ended { what: What::Same, version: Some("1".into()) }), left: Some(9) };
            let read = crate::bars::to::<face::install::Program>(&view).unwrap();
            assert_eq!(crate::bars::to::<Tool>(&read.id), Some(tool));
            assert!(read.there && read.can && read.busy && read.stage.as_deref() == Some("download") && read.share == Some(0.5) && read.left == Some(9.0) && read.ended.unwrap().what == face::install::What::Same);
        }
        for what in [What::Installed, What::Updated, What::Same, What::Done] {
            assert_eq!(format!("{:?}", crate::bars::to::<face::install::What>(&what).unwrap()), format!("{what:?}"));
        }
    }
}
