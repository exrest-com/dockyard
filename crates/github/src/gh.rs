//! Uruchamianie `gh`: jedno pytanie, jedna odpowiedź.

use serde::Serialize;
use serde_json::{json, Value};
use std::{
    env,
    io::{Read, Write},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use windows::Win32::System::Threading::{CREATE_NEW_CONSOLE, CREATE_NO_WINDOW};

/// Tyle czekamy na odpowiedź. Zwykle przychodzi po 1-4 sekundach.
const PATIENCE: Duration = Duration::from_secs(30);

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

/// Kogoś, kto odpowiada na pytania GraphQL; w testach udaje go lista gotowych odpowiedzi.
pub trait Ask: Send + Sync {
    fn ask(&self, query: &str, variables: Value) -> Result<Value, Trouble>;
}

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

    fn command(&self) -> Command {
        let mut command = Command::new(&self.exe);
        command.env("GH_NO_UPDATE_NOTIFIER", "1").env("NO_COLOR", "1");
        command
    }

    /// Logowanie prowadzi samo `gh`, w swoim oknie i w przeglądarce człowieka.
    pub fn sign_in(&self) -> Result<Child, Trouble> {
        let args = ["auth", "login", "--hostname", "github.com", "--git-protocol", "https", "--web"];
        let started = self.command().args(args).creation_flags(CREATE_NEW_CONSOLE.0).spawn();
        started.map_err(|e| Trouble::Other(format!("Nie udało się otworzyć logowania: {e}")))
    }
}

impl Ask for Gh {
    fn ask(&self, query: &str, variables: Value) -> Result<Value, Trouble> {
        let other = |e: std::io::Error| Trouble::Other(format!("Nie udało się uruchomić gh: {e}"));
        let mut child = self
            .command()
            .args(["api", "graphql", "--hostname", "github.com", "--input", "-"])
            .env("GH_PROMPT_DISABLED", "1")
            .creation_flags(CREATE_NO_WINDOW.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(other)?;
        let (answer, complaint) = (drain(child.stdout.take()), drain(child.stderr.take()));
        let body = json!({ "query": query, "variables": variables }).to_string();
        // Gdy `gh` od razu kończy z błędem, zapis się nie uda, ale powód poznamy z jego odpowiedzi.
        let _ = child.stdin.take().map(|mut input| input.write_all(body.as_bytes()));

        let since = Instant::now();
        while child.try_wait().map_err(other)?.is_none() {
            if since.elapsed() > PATIENCE {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Trouble::Offline);
            }
            thread::sleep(Duration::from_millis(25));
        }
        understand(&answer.join().unwrap_or_default(), &complaint.join().unwrap_or_default())
    }
}

fn drain(pipe: Option<impl Read + Send + 'static>) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = pipe.map(|mut pipe| pipe.read_to_end(&mut bytes));
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

/// Część danych bywa niedostępna (np. organizacja wymaga osobnej zgody), a reszta odpowiedzi jest dobra.
fn understand(answer: &str, complaint: &str) -> Result<Value, Trouble> {
    let mut answer: Value = serde_json::from_str(answer).unwrap_or_default();
    if answer["data"].as_object().is_some_and(|data| data.values().any(|part| !part.is_null())) {
        return Ok(answer["data"].take());
    }
    let has = |parts: &[&str]| parts.iter().any(|part| complaint.contains(part));
    if has(&["gh auth login", "HTTP 401", "Bad credentials", "authentication"]) {
        return Err(Trouble::SignedOut);
    }
    if has(&["error connecting", "dial tcp", "no such host", "timeout", "connection", "HTTP 50"]) {
        return Err(Trouble::Offline);
    }
    let told = answer["errors"][0]["message"].as_str().or(answer["message"].as_str());
    let told = told.or(complaint.lines().find(|line| !line.trim().is_empty())).unwrap_or("brak odpowiedzi");
    Err(Trouble::Other(format!("GitHub odpowiedział: {}", told.trim().chars().take(160).collect::<String>())))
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
        assert!(understand("", "").is_err());
    }

    #[test]
    fn part_of_an_answer_is_enough() {
        let answer = r#"{"data":{"r0":null,"r1":{"name":"a"}},"errors":[{"message":"SAML"}]}"#;
        assert_eq!(understand(answer, "gh: SAML").unwrap()["r1"]["name"], "a");
        assert!(understand(r#"{"data":{"r0":null},"errors":[{"message":"SAML"}]}"#, "").is_err());
    }
}
