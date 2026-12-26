//! Uruchamianie `gh`: jedno pytanie, jedna odpowiedź.

use serde::Serialize;
use serde_json::{json, Value};
use std::{
    env,
    fs::File,
    io::{self, Read, Write},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering::Relaxed},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use words::{pick, say};

/// Tyle czekamy na odpowiedź. Zwykle przychodzi po 1-4 sekundach.
const PATIENCE: Duration = Duration::from_secs(30);
/// Większej odpowiedzi nie bierzemy do pamięci. Zdarza się przy logach testów.
const LIMIT: u64 = 32 * 1024 * 1024;

/// Dlaczego nie ma danych.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", content = "message", rename_all = "camelCase")]
pub enum Trouble {
    /// Nie ma programu `gh`.
    Missing,
    SignedOut,
    Offline,
    Other(String),
}

/// Po polsku i po angielsku, patrz [`Trouble::gone`].
const GONE: [&str; 2] = ["Nie ma tego na GitHubie albo to konto nie ma do tego dostępu.", "This is not on GitHub, or this account has no access to it."]; // bez tłumaczenia

impl Trouble {
    /// GitHub nie rozróżnia tych dwóch rzeczy, żeby nie zdradzać, co jest prywatne.
    pub(crate) fn gone() -> Self {
        Self::Other(pick(GONE[0], GONE[1]).into())
    }

    /// Niezależnie od języka, bo ten mógł się zmienić, zanim przyszła odpowiedź.
    pub(crate) fn is_gone(&self) -> bool {
        matches!(self, Self::Other(told) if GONE.contains(&told.as_str()))
    }
}

/// Ktoś, kto odpowiada na pytania; w testach udaje go lista gotowych odpowiedzi.
pub trait Ask: Send + Sync {
    /// Pytanie GraphQL.
    fn ask(&self, query: &str, variables: Value) -> Result<Value, Trouble>;
    /// Odczyt spod adresu REST w podanej postaci (`Accept`); `None`, gdy GitHub niczego tam nie ma.
    fn read(&self, path: &str, accept: &str) -> Result<Option<Vec<u8>>, Trouble>;
    /// Odczyt logu. Są w nim kolory terminala, których `gh` bez wyraźnej zgody nie odda.
    fn log(&self, path: &str) -> Result<Option<Vec<u8>>, Trouble>;
}

/// Granice pobierania pliku.
#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    pub size: u64,
    /// Tyle może nie przyjść ani jeden bajt.
    pub silence: Duration,
    /// Tyle może trwać całość.
    pub whole: Duration,
}

/// Czy `gh` się udało, co odpowiedziało i na co narzekało.
type Answer = (bool, Vec<u8>, String);

pub struct Gh {
    exe: PathBuf,
}

impl Gh {
    pub fn find() -> Result<Self, Trouble> {
        let path = env::var_os("PATH").unwrap_or_default();
        let usual = env::var_os("ProgramFiles").map(|dir| PathBuf::from(dir).join("GitHub CLI"));
        // Pusty wpis w PATH oznaczałby katalog bieżący, a tam `gh.exe` mógłby być czyjkolwiek.
        let mut places = env::split_paths(&path).chain(usual).filter(|dir| dir.is_absolute()).map(|dir| dir.join("gh.exe"));
        places.find(|exe| exe.is_file()).map(|exe| Self { exe }).ok_or(Trouble::Missing)
    }

    pub(crate) fn command(&self) -> Command {
        let mut command = Command::new(&self.exe);
        command.env("GH_NO_UPDATE_NOTIFIER", "1").env("NO_COLOR", "1");
        command
    }

    /// Jedno wywołanie `gh api`.
    fn api(&self, args: &[&str], body: &str) -> Result<Answer, Trouble> {
        self.run(&[&["api", "--hostname", "github.com"], args].concat(), body)
    }

    /// Jedno wywołanie `gh`, bez okna i bez pytań.
    pub(crate) fn run(&self, args: &[&str], body: &str) -> Result<Answer, Trouble> {
        let other = |e: std::io::Error| Trouble::Other(say!("Nie udało się uruchomić gh: {e}", "Could not start gh: {e}"));
        let mut child = self
            .command()
            .args(args)
            .env("GH_PROMPT_DISABLED", "1")
            .creation_flags(CREATE_NO_WINDOW.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(other)?;
        let (answer, complaint) = (drain(child.stdout.take()), drain(child.stderr.take()));
        // Gdy `gh` od razu kończy z błędem, zapis się nie uda, ale powód poznamy z jego odpowiedzi.
        let _ = child.stdin.take().map(|mut input| input.write_all(body.as_bytes()));

        let since = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().map_err(other)? {
                break status;
            }
            if since.elapsed() > PATIENCE {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Trouble::Offline);
            }
            thread::sleep(Duration::from_millis(25));
        };
        let (answer, complaint) = (answer.join().unwrap_or_default(), complaint.join().unwrap_or_default());
        if answer.len() as u64 > LIMIT {
            return Err(Trouble::Other(pick("To jest za duże, żeby pokazać tutaj. Otwórz na GitHubie.", "This is too large to show here. Open it on GitHub.").into()));
        }
        Ok((status.success(), answer, String::from_utf8_lossy(&complaint).into_owned()))
    }

    /// Plik spod adresu REST prosto na dysk. `seen` co chwilę dostaje liczbę pobranych bajtów i mówi, czy
    /// pobierać dalej. Po błędzie w pliku zostaje to, co zdążyło przyjść.
    pub fn save(&self, path: &str, to: File, bounds: Bounds, seen: &mut dyn FnMut(u64) -> bool) -> Result<u64, Trouble> {
        let other = |e: io::Error| Trouble::Other(say!("Nie udało się uruchomić gh: {e}", "Could not start gh: {e}"));
        let mut child = self
            .command()
            .args(["api", "--hostname", "github.com", "--method", "GET", "--header", "Accept: application/octet-stream", path])
            .env("GH_PROMPT_DISABLED", "1")
            .creation_flags(CREATE_NO_WINDOW.0)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(other)?;
        let complaint = drain(child.stderr.take());
        let (source, done) = (child.stdout.take(), Arc::new(AtomicU64::new(0)));
        let count = done.clone();
        let poured = thread::spawn(move || source.map_or(Ok(()), |source| pour(source, to, bounds.size, &count)));

        let since = Instant::now();
        let (mut moved, mut before) = (since, 0);
        let ended = loop {
            let now = done.load(Relaxed);
            if now != before {
                (moved, before) = (Instant::now(), now);
            }
            if !seen(now) {
                break Err(Trouble::Other(pick("Pobieranie przerwane.", "Download stopped.").into()));
            }
            if moved.elapsed() > bounds.silence || since.elapsed() > bounds.whole {
                break Err(Trouble::Offline);
            }
            match child.try_wait() {
                Ok(None) => thread::sleep(Duration::from_millis(50)),
                Ok(Some(status)) => break Ok(status.success()),
                Err(e) => break Err(other(e)),
            }
        };
        if ended.is_err() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let poured = poured.join().unwrap_or_else(|_| Err(Trouble::Other(pick("Błąd zapisu.", "Could not save.").into())));
        let complaint = complaint.join().unwrap_or_default();
        // Gdy plik się nie zapisuje, `gh` też kończy z błędem, ale powód znamy tylko my.
        let fine = ended.and_then(|fine| poured.map(|()| fine))?;
        received(fine, Vec::new(), &String::from_utf8_lossy(&complaint))?.ok_or_else(Trouble::gone)?;
        Ok(done.load(Relaxed))
    }
}

/// Po przekroczeniu rozmiaru zamyka rurę, więc `gh` samo kończy.
fn pour(mut source: impl Read, mut to: impl Write, size: u64, done: &AtomicU64) -> Result<(), Trouble> {
    let mut chunk = vec![0; 64 * 1024];
    loop {
        let read = match source.read(&mut chunk) {
            Ok(0) => return to.flush().map_err(unsaved),
            Ok(read) => read,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(Trouble::Offline),
        };
        if done.load(Relaxed) + read as u64 > size {
            return Err(Trouble::Other(pick("Plik na GitHubie jest większy, niż powinien.", "The file on GitHub is larger than it should be.").into()));
        }
        to.write_all(&chunk[..read]).map_err(unsaved)?;
        done.fetch_add(read as u64, Relaxed);
    }
}

fn unsaved(e: io::Error) -> Trouble {
    Trouble::Other(match e.kind() {
        io::ErrorKind::StorageFull => pick("Za mało miejsca na dysku.", "Not enough disk space.").into(),
        _ => say!("Nie udało się zapisać pliku: {e}", "Could not save the file: {e}"),
    })
}

impl Ask for Gh {
    fn ask(&self, query: &str, variables: Value) -> Result<Value, Trouble> {
        let body = json!({ "query": query, "variables": variables }).to_string();
        let (_, answer, complaint) = self.api(&["graphql", "--input", "-"], &body)?;
        understand(&String::from_utf8_lossy(&answer), &complaint)
    }

    fn read(&self, path: &str, accept: &str) -> Result<Option<Vec<u8>>, Trouble> {
        let (fine, answer, complaint) = self.api(&["--method", "GET", "--header", &format!("Accept: {accept}"), path], "")?;
        received(fine, answer, &complaint)
    }

    fn log(&self, path: &str) -> Result<Option<Vec<u8>>, Trouble> {
        colorful(path, |args| self.api(args, ""))
    }
}

/// Starsze `gh` nie zna zgody na kolory i oddaje je bez pytania, więc wtedy pytamy jeszcze raz bez niej.
fn colorful(path: &str, api: impl Fn(&[&str]) -> Result<Answer, Trouble>) -> Result<Option<Vec<u8>>, Trouble> {
    let args = ["--allow-escape-sequences", "--method", "GET", path];
    let (mut fine, mut answer, mut complaint) = api(&args)?;
    if !fine && complaint.contains("unknown flag") {
        (fine, answer, complaint) = api(&args[1..])?;
    }
    received(fine, answer, &complaint)
}

/// Po przekroczeniu limitu zamyka rurę, więc `gh` samo kończy, zamiast czekać na nas.
fn drain(pipe: Option<impl Read + Send + 'static>) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = pipe.map(|pipe| pipe.take(LIMIT + 1).read_to_end(&mut bytes));
        bytes
    })
}

/// Odpowiedź REST. Kody poniżej znaczą „nie ma”: usunięte, wygasłe, puste repozytorium, nieznany zapis.
fn received(fine: bool, answer: Vec<u8>, complaint: &str) -> Result<Option<Vec<u8>>, Trouble> {
    if fine {
        return Ok(Some(answer));
    }
    if ["404", "409", "410", "422"].iter().any(|code| complaint.contains(&format!("HTTP {code}"))) {
        return Ok(None);
    }
    Err(trouble(&serde_json::from_slice(&answer).unwrap_or_default(), complaint))
}

/// Część danych bywa niedostępna (np. organizacja wymaga osobnej zgody), a reszta odpowiedzi jest dobra.
/// Sama pustka bez żadnego błędu też jest odpowiedzią: tak GitHub mówi, że nie ma takiego konta.
fn understand(answer: &str, complaint: &str) -> Result<Value, Trouble> {
    let mut answer: Value = serde_json::from_str(answer).unwrap_or_default();
    let faultless = answer["errors"].is_null();
    if answer["data"].as_object().is_some_and(|data| faultless || data.values().any(|part| !part.is_null())) {
        return Ok(answer["data"].take());
    }
    Err(trouble(&answer, complaint))
}

pub(crate) fn offline(complaint: &str) -> bool {
    ["error connecting", "dial tcp", "no such host", "timeout", "connection", "unexpected EOF", "HTTP 50"].iter().any(|part| complaint.contains(part))
}

/// Co poszło nie tak, na podstawie treści błędu i tego, na co narzekało `gh`.
fn trouble(answer: &Value, complaint: &str) -> Trouble {
    // Najpierw to: w treści jest nazwa repozytorium, a w niej może stać np. „authentication”.
    if answer["errors"][0]["type"] == "NOT_FOUND" {
        return Trouble::gone();
    }
    let has = |parts: &[&str]| parts.iter().any(|part| complaint.contains(part));
    if has(&["gh auth login", "HTTP 401", "Bad credentials", "authentication"]) {
        return Trouble::SignedOut;
    }
    if offline(complaint) {
        return Trouble::Offline;
    }
    let told = answer["errors"][0]["message"].as_str().or(answer["message"].as_str());
    let told = told.or(complaint.lines().find(|line| !line.trim().is_empty())).unwrap_or(pick("brak odpowiedzi", "no answer"));
    Trouble::Other(say!("GitHub odpowiedział: {}", "GitHub answered: {}", told.trim().chars().take(160).collect::<String>()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn troubles_are_told_apart() {
        assert_eq!(understand("", "To get started with GitHub CLI, please run:  gh auth login"), Err(Trouble::SignedOut));
        assert_eq!(understand(r#"{"message":"Bad credentials"}"#, "gh: Bad credentials (HTTP 401)"), Err(Trouble::SignedOut));
        assert_eq!(understand("", "error connecting to api.github.com"), Err(Trouble::Offline));
        let limit = understand(r#"{"errors":[{"message":"API rate limit exceeded"}]}"#, "gh: API rate limit exceeded");
        assert_eq!(limit, Err(Trouble::Other("GitHub odpowiedział: API rate limit exceeded".into())));
        let hidden = r#"{"data":{"r":null},"errors":[{"type":"NOT_FOUND","message":"Could not resolve to a Repository"}]}"#;
        assert_eq!(understand(hidden, "gh: Could not resolve to a Repository with the name 'firma/authentication'"), Err(Trouble::gone()));
        assert!(understand("", "").is_err());
    }

    #[test]
    fn part_of_an_answer_is_enough() {
        let answer = r#"{"data":{"r0":null,"r1":{"name":"a"}},"errors":[{"message":"SAML"}]}"#;
        assert_eq!(understand(answer, "gh: SAML").unwrap()["r1"]["name"], "a");
        assert!(understand(r#"{"data":{"r0":null},"errors":[{"message":"SAML"}]}"#, "").is_err());
        assert_eq!(understand(r#"{"data":{"o":null}}"#, ""), Ok(json!({ "o": null })));
        let gone = r#"{"data":{"r":null},"errors":[{"type":"NOT_FOUND","message":"Could not resolve"}]}"#;
        assert_eq!(understand(gone, "gh: Could not resolve"), Err(Trouble::gone()));
    }

    #[test]
    fn missing_is_not_a_trouble() {
        assert_eq!(received(true, b"log".to_vec(), ""), Ok(Some(b"log".to_vec())));
        assert_eq!(received(false, b"{}".to_vec(), "gh: Not Found (HTTP 404)"), Ok(None));
        assert_eq!(received(false, vec![], "gh: Bad credentials (HTTP 401)"), Err(Trouble::SignedOut));
        let limit = received(false, br#"{"message":"API rate limit exceeded"}"#.to_vec(), "gh: API rate limit exceeded (HTTP 403)");
        assert_eq!(limit, Err(Trouble::Other("GitHub odpowiedział: API rate limit exceeded".into())));
    }

    #[test]
    fn older_gh_gives_the_log_too() {
        let asked = std::cell::RefCell::new(Vec::new());
        let ask = |old: bool| {
            asked.borrow_mut().clear();
            colorful("repos/firma/panel/actions/jobs/8/logs", |args| {
                asked.borrow_mut().push(args.join(" "));
                let unknown = old && args.contains(&"--allow-escape-sequences");
                let complaint = if unknown { "unknown flag: --allow-escape-sequences" } else { "" };
                Ok((!unknown, if unknown { vec![] } else { b"log".to_vec() }, complaint.into()))
            })
        };
        let plain = "--method GET repos/firma/panel/actions/jobs/8/logs";
        let allowed = format!("--allow-escape-sequences {plain}");
        assert_eq!(ask(false), Ok(Some(b"log".to_vec())));
        assert_eq!(*asked.borrow(), [allowed.as_str()]);
        assert_eq!(ask(true), Ok(Some(b"log".to_vec())));
        assert_eq!(*asked.borrow(), [allowed.as_str(), plain]);
        // Inne błędy nie są powodem, żeby pytać drugi raz.
        asked.borrow_mut().clear();
        let missing = colorful("a", |args| {
            asked.borrow_mut().push(args.join(" "));
            Ok((false, vec![], "gh: Not Found (HTTP 404)".into()))
        });
        assert_eq!((missing, asked.borrow().len()), (Ok(None), 1));
    }

    #[test]
    fn file_longer_than_promised_is_cut_off() {
        let (mut to, done) = (Vec::new(), AtomicU64::new(0));
        assert_eq!(pour(&[7; 200_000][..], &mut to, 200_000, &done), Ok(()));
        assert_eq!((to.len(), done.into_inner()), (200_000, 200_000));
        let (mut to, done) = (Vec::new(), AtomicU64::new(0));
        assert!(pour(io::repeat(7), &mut to, 100_000, &done).is_err());
        assert!(to.len() <= 100_000);
    }

    #[test]
    fn huge_answers_do_not_fill_memory() {
        let endless = drain(Some(std::io::repeat(b'x')));
        assert_eq!(endless.join().unwrap().len() as u64, LIMIT + 1);
    }
}
