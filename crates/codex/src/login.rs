//! Osobne konta ChatGPT. Każde ma własny katalog (`CODEX_HOME`, opisany w dokumentacji Codexa), więc kilka działa obok siebie,
//! a zalogowanie jednego nie rusza pozostałych ani zwykłego `~/.codex`. Co jest w takim katalogu, wie tylko Codex: my podajemy
//! mu ścieżkę i nic stamtąd nie czytamy. Hasło i zgodę człowiek podaje sam, na stronie OpenAI.
//!
//! Pytania `account/login/start`, `account/login/cancel` i `account/logout` są opisane w dokumentacji `codex app-server`.

use crate::{
    process::{briefly, Process},
    protocol::{self, text, Message},
    trouble,
};
use serde_json::{json, Value};
use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{Receiver, RecvTimeoutError},
    },
    time::{Duration, Instant},
};
use words::{pick, say};

/// Strona, na której człowiek się loguje. `code` trzeba na niej przepisać.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub link: String,
    pub code: Option<String>,
}

/// Tyle czekamy na stronę logowania i na wylogowanie. Samo logowanie trwa tyle, ile człowiekowi trzeba; Codex czeka 10 minut.
const LIMIT: Duration = Duration::from_secs(30);
/// Co tyle sprawdzamy, czy ktoś nie zrezygnował.
const STEP: Duration = Duration::from_millis(150);

const HELLO: u64 = 1;
const BROWSER: u64 = 2;
const CODE: u64 = 3;
const ACCOUNT: u64 = 4;
const LEAVE: u64 = 5;

/// Loguje nowe konto w katalogu `home`, który musi już być. `show` dostaje stronę, a otwiera ją ten, kto woła: Codex sam tego
/// nie robi. Wraca po zakończeniu: `false`, gdy ktoś ustawił `stop`. `dir` to pusty katalog roboczy.
pub fn sign_in(codex: Option<&Path>, home: &Path, dir: &Path, stop: &AtomicBool, show: &mut dyn FnMut(Page)) -> Result<bool, String> {
    briefly(codex, Some(home), dir, |process, lines| enter(process, lines, stop, show))?
}

fn enter(process: &Process, lines: &Receiver<String>, stop: &AtomicBool, show: &mut dyn FnMut(Page)) -> Result<bool, String> {
    process.write(protocol::hello(HELLO));
    let since = Instant::now();
    let mut login: Option<String> = None;
    let mut no_browser = String::new();
    loop {
        if stop.load(Relaxed) {
            login.into_iter().for_each(|id| process.write(protocol::request(LEAVE, "account/login/cancel", json!({ "loginId": id }))));
            return Ok(false);
        }
        let line = match lines.recv_timeout(STEP) {
            Ok(line) => line,
            Err(RecvTimeoutError::Timeout) if login.is_none() && since.elapsed() > LIMIT => return Err(silent()),
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return Err(pick("Codex zakończył się przed końcem logowania. Spróbuj jeszcze raz.", "Codex ended before the sign-in was finished. Try again.").into()),
        };
        match protocol::parse(&line) {
            Some(Message::Request { id, method }) => process.write(protocol::refuse(&id, &method)),
            Some(Message::Notice { method, params }) if method == "account/login/completed" => {
                // Wieści o innym logowaniu niż nasze nie mają tu znaczenia.
                if params["loginId"].as_str().is_some_and(|id| login.as_deref() != Some(id)) {
                    continue;
                }
                if params["success"] != true {
                    return Err(explain(text(&params["error"])));
                }
                process.write(protocol::request(ACCOUNT, "account/read", json!({ "refreshToken": false })));
            }
            Some(Message::Notice { .. }) | None => {}
            Some(Message::Reply { id: HELLO, result }) => {
                result.map_err(|reason| explain(&reason))?;
                process.write(protocol::hello_done());
                process.write(protocol::request(BROWSER, "account/login/start", json!({ "type": "chatgpt" })));
            }
            // Powrót z przeglądarki przyjmuje port na tym komputerze, a ten bywa zajęty. Kodu przepisanego na stronie nic nie blokuje.
            Some(Message::Reply { id: BROWSER, result: Err(reason) }) => {
                no_browser = reason;
                process.write(protocol::request(CODE, "account/login/start", json!({ "type": "chatgptDeviceCode" })));
            }
            Some(Message::Reply { id: CODE, result: Err(_) }) => return Err(explain(&no_browser)),
            Some(Message::Reply { id: BROWSER | CODE, result: Ok(answer) }) => {
                let page = page(&answer).ok_or_else(silent)?;
                login = Some(text(&answer["loginId"]).to_owned());
                show(page);
            }
            Some(Message::Reply { id: ACCOUNT, result }) => {
                return match result.map_err(|reason| explain(&reason))?["account"]["type"] == "chatgpt" {
                    true => Ok(true),
                    false => Err(explain("")),
                };
            }
            Some(Message::Reply { .. }) => {}
        }
    }
}

/// Wylogowuje konto z katalogu `home`. Katalog zostaje; usunąć go może dopiero ten, kto go założył.
pub fn sign_out(codex: Option<&Path>, home: &Path, dir: &Path) -> Result<(), String> {
    briefly(codex, Some(home), dir, |process, lines| {
        process.write(protocol::hello(HELLO));
        let since = Instant::now();
        loop {
            let line = lines.recv_timeout(LIMIT.saturating_sub(since.elapsed())).map_err(|_| silent())?;
            let Some(Message::Reply { id, result }) = protocol::parse(&line) else { continue };
            result.map_err(|reason| say!("Codex nie wylogował tego konta: {}", "Codex did not sign this account out: {}", short(&reason)))?;
            match id {
                HELLO => {
                    process.write(protocol::hello_done());
                    process.write(protocol::request(LEAVE, "account/logout", Value::Null));
                }
                LEAVE => return Ok(()),
                _ => {}
            }
        }
    })?
}

/// Strona trafia do przeglądarki, więc przechodzi tylko zwykły, bezpieczny adres.
fn page(answer: &Value) -> Option<Page> {
    let code = answer["userCode"].as_str().map(|code| code.trim().to_owned()).filter(|code| !code.is_empty());
    let link = text(if code.is_some() { &answer["verificationUrl"] } else { &answer["authUrl"] });
    let plain = link.starts_with("https://") && !link.contains(|c: char| c.is_whitespace() || c.is_control());
    plain.then(|| Page { link: link.to_owned(), code })
}

fn silent() -> String {
    pick("Codex nie podał strony logowania. Zaktualizuj go i spróbuj jeszcze raz.", "Codex gave no sign-in page. Update it and try again.").into()
}

fn short(reason: &str) -> String {
    reason.trim().chars().take(200).collect()
}

fn explain(reason: &str) -> String {
    let low = reason.to_lowercase();
    let says = |signs: &[&str]| signs.iter().any(|sign| low.contains(sign));
    if says(&["login timed out"]) {
        pick("Czas na logowanie minął. Spróbuj jeszcze raz.", "The time for signing in has run out. Try again.").into()
    } else if says(&["access_denied", "not completed", "cancelled", "canceled"]) {
        pick("Na stronie logowania ktoś odmówił albo ją zamknął. Spróbuj jeszcze raz.", "The sign-in page was refused or closed. Try again.").into()
    } else if says(&["error sending request", "connection", "timed out", "dns"]) {
        trouble::offline().into()
    } else if short(reason).is_empty() {
        pick("Logowanie się nie udało. Spróbuj jeszcze raz.", "Sign-in failed. Try again.").into()
    } else {
        say!("Logowanie się nie udało. Codex podał powód: {}", "Sign-in failed. The reason Codex gave: {}", short(reason))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_safe_page_is_opened() {
        let browser = |link: &str| page(&json!({ "type": "chatgpt", "loginId": "a", "authUrl": link }));
        assert_eq!(browser("https://auth.openai.com/oauth/authorize?a=1").unwrap(), Page { link: "https://auth.openai.com/oauth/authorize?a=1".into(), code: None });
        for strange in ["", "http://auth.openai.com", "calc.exe", "file:///c:/windows", "https://auth.openai.com/ a", "https://auth.openai.com/\n"] {
            assert_eq!(browser(strange), None, "{strange}");
        }
        let code = page(&json!({ "type": "chatgptDeviceCode", "loginId": "a", "verificationUrl": "https://auth.openai.com/codex/device", "userCode": " ABCD-1234 " }));
        assert_eq!(code.unwrap().code.as_deref(), Some("ABCD-1234"));
        assert_eq!(page(&Value::Null), None);
    }

    #[test]
    fn a_reason_becomes_a_sentence() {
        assert_eq!(explain("error sending request for url (https://auth.openai.com)"), trouble::offline());
        assert_ne!(explain("Login timed out"), trouble::offline());
        assert!(explain("workspace is not allowed").contains("workspace is not allowed"));
        assert!(!explain("").contains(':'));
    }
}
