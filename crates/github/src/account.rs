//! Konta w `gh`: które są, które jest wybrane i logowanie do następnego. Klucze zostają w `gh`, a my znamy tylko nazwy.

use crate::{
    data::login,
    gh::{offline, Gh, Trouble},
};
use serde::Serialize;
use serde_json::Value;
use std::{
    io::{BufRead, BufReader},
    os::windows::process::CommandExt,
    process::Stdio,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{channel, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use words::{pick, say};

/// Kod z GitHuba działa 15 minut, a potem `gh` samo rezygnuje.
const CODE: Duration = Duration::from_secs(16 * 60);
/// Co tyle zaglądamy, czy człowiek się nie rozmyślił i czy `gh` nie skończyło.
const STEP: Duration = Duration::from_millis(50);

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Login {
    pub login: String,
    pub active: bool,
    /// `false`, gdy GitHub nie przyjmuje już jego klucza i trzeba zalogować się jeszcze raz.
    pub fine: bool,
}

impl Gh {
    /// Konta zalogowane w `gh`. Starsze `gh` nie umie ich wypisać i wtedy lista jest pusta.
    pub fn logins(&self) -> Result<Vec<Login>, Trouble> {
        let (fine, answer, complaint) = self.run(&["auth", "status", "--json", "hosts"], "")?;
        if !fine && complaint.contains("unknown flag") {
            return Ok(Vec::new());
        }
        Ok(logins(&serde_json::from_slice(&answer).unwrap_or_default()))
    }

    /// Wybiera konto. Zmienia się dla całego komputera: także dla poleceń `gh` i dla gita, który z nich korzysta.
    pub fn switch(&self, name: &str) -> Result<(), Trouble> {
        if !login(name) {
            return Err(Trouble::Other(pick("To nie jest nazwa konta.", "This is not an account name.").into()));
        }
        let (fine, _, complaint) = self.run(&["auth", "switch", "--hostname", "github.com", "--user", name], "")?;
        if fine { Ok(()) } else { Err(refused(pick("Nie udało się zmienić konta", "Could not change the account"), &complaint)) }
    }

    /// Dodaje konto do `gh`. `shown` dostaje kod, który człowiek przepisuje na stronie GitHuba, a potem czekamy, aż to zrobi.
    /// `false`, gdy rozmyślił się po drodze (`stop`).
    pub fn sign_in(&self, stop: &AtomicBool, shown: &mut dyn FnMut(String)) -> Result<bool, Trouble> {
        let other = |e: std::io::Error| Trouble::Other(say!("Nie udało się uruchomić gh: {e}", "Could not start gh: {e}"));
        let mut child = self
            .command()
            .args(["auth", "login", "--hostname", "github.com", "--git-protocol", "https", "--web"])
            .env("GH_PROMPT_DISABLED", "1")
            .creation_flags(CREATE_NO_WINDOW.0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(other)?;
        let (tell, told) = channel();
        if let Some(pipe) = child.stderr.take() {
            let lines = BufReader::new(pipe).split(b'\n').map_while(Result::ok);
            thread::spawn(move || lines.map(|line| String::from_utf8_lossy(&line).into_owned()).try_for_each(|line| tell.send(line)));
        }
        let (since, mut said) = (Instant::now(), String::new());
        let status = loop {
            let line = told.recv_timeout(STEP);
            match &line {
                Ok(line) => match code(line) {
                    Some(code) => shown(code),
                    None => said = said + line + "\n",
                },
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => thread::sleep(STEP),
            }
            if stop.load(Relaxed) || since.elapsed() > CODE {
                let _ = child.kill();
                let _ = child.wait();
                return if stop.load(Relaxed) { Ok(false) } else { Err(expired()) };
            }
            // Najpierw wszystko, co `gh` zdążyło napisać: na końcu bywa powód.
            if let (Err(_), Some(status)) = (line, child.try_wait().map_err(other)?) {
                break status;
            }
        };
        if status.success() { Ok(true) } else { Err(refused(pick("Nie udało się zalogować", "Could not sign in"), &said)) }
    }
}

fn logins(answer: &Value) -> Vec<Login> {
    let all = answer["hosts"]["github.com"].as_array().into_iter().flatten();
    // Bez sieci `gh` też zgłasza błąd przy każdym koncie, ale to nie znaczy, że trzeba się na nim logować.
    let fine = |found: &Value| found["state"] != "error" || found["error"].as_str().is_some_and(offline);
    let one = |found: &Value| Some(Login { login: found["login"].as_str()?.to_owned(), active: found["active"] == true, fine: fine(found) });
    all.filter_map(one).filter(|found| login(&found.login)).collect()
}

/// Kod ma postać `ABCD-1234`, a zdanie wokół niego zależy od wersji `gh`.
fn code(line: &str) -> Option<String> {
    let half = |part: &str| part.len() == 4 && part.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit());
    let mut words = line.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'));
    words.find(|word| word.split_once('-').is_some_and(|(a, b)| half(a) && half(b))).map(str::to_owned)
}

fn expired() -> Trouble {
    Trouble::Other(pick("Kod wygasł. Zaloguj się jeszcze raz.", "The code has expired. Sign in again.").into())
}

fn refused(what: &str, complaint: &str) -> Trouble {
    let has = |part: &str| complaint.contains(part);
    if has("_TOKEN") {
        return Trouble::Other(pick("Konto narzuca zmienna środowiskowa GH_TOKEN albo GITHUB_TOKEN. Dopóki jest ustawiona w Windows, nie da się go zmienić.", "The account is set by the environment variable GH_TOKEN or GITHUB_TOKEN. It cannot be changed while that variable is set in Windows.").into());
    }
    if has("expired") || has("timed out") {
        return expired();
    }
    if has("denied") {
        return Trouble::Other(pick("Logowanie zostało odrzucone na stronie GitHuba.", "The sign-in was declined on the GitHub page.").into());
    }
    if offline(complaint) {
        return Trouble::Offline;
    }
    let why = complaint.lines().rfind(|line| !line.trim().is_empty()).unwrap_or(pick("gh nie podało powodu", "gh gave no reason"));
    Trouble::Other(format!("{what}: {}", why.trim().chars().take(160).collect::<String>()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn code_is_found_in_every_version_of_the_sentence() {
        for line in ["! One-time code (AB12-CD34) copied to clipboard", "! First copy your one-time code: AB12-CD34"] {
            assert_eq!(code(line).as_deref(), Some("AB12-CD34"), "{line}");
        }
        for line in ["", "Open this URL to continue in your web browser: https://github.com/login/device", "one-time code", "ab12-cd34", "AB12-CD345"] {
            assert_eq!(code(line), None, "{line}");
        }
    }

    #[test]
    fn accounts_come_without_keys() {
        let one = |login: &str, active: bool, state: &str| json!({ "login": login, "active": active, "state": state, "tokenSource": "keyring" });
        let found = logins(&json!({ "hosts": { "github.com": [one("ada", true, "success"), one("--ola", false, "success"), one("firma_ada", false, "error")], "inny.pl": [one("x", true, "success")] } }));
        let want = |login: &str, active, fine| Login { login: login.into(), active, fine };
        assert_eq!(found, [want("ada", true, true), want("firma_ada", false, false)]);
        assert_eq!(logins(&json!({ "hosts": {} })), []);
        let broken = |state: &str, error: &str| logins(&json!({ "hosts": { "github.com": [{ "login": "ada", "active": true, "state": state, "error": error }] } }))[0].fine;
        assert!(broken("timeout", "") && broken("error", "Get \"https://api.github.com/\": dial tcp: lookup api.github.com: no such host"));
        assert!(!broken("error", "HTTP 401: Bad credentials (https://api.github.com/)"));
    }

    #[test]
    fn refusals_are_told_in_our_words() {
        let told = |complaint: &str| match refused("Nie udało się zalogować", complaint) {
            Trouble::Other(words) => words,
            trouble => format!("{trouble:?}"),
        };
        assert!(told("The value of the GH_TOKEN environment variable is being used for authentication.").contains("GH_TOKEN"));
        assert_eq!(told("failed to authenticate via web browser: access_denied"), "Logowanie zostało odrzucone na stronie GitHuba.");
        assert_eq!(told("authentication timed out"), "Kod wygasł. Zaloguj się jeszcze raz.");
        assert_eq!(told("error connecting to github.com"), "Offline");
        assert_eq!(told("coś\nnowego\n\n"), "Nie udało się zalogować: nowego");
    }
}
