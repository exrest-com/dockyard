//! Konta Claude. Każde ma osobny katalog ustawień Claude Code, więc kilka może działać obok siebie,
//! a zalogowanie jednego nie rusza pozostałych. Hasło i zgodę człowiek podaje sam, w przeglądarce.

use crate::process::{command, Children, Job};
use serde::Deserialize;
use std::{
    fs,
    io::{BufRead, BufReader, Read},
    path::Path,
    process::{Child, Command, Output, Stdio},
    sync::mpsc::channel,
    thread,
    time::Duration,
};

/// Tyle Claude Code ma na odpowiedź. Zawieszony trzymałby okno Centrum bez końca.
const LIMIT: Duration = Duration::from_secs(30);

/// To, co Claude Code mówi o koncie. `None` w miejscu katalogu to konto, którego używa samo Claude Code.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Account {
    pub logged_in: bool,
    pub email: Option<String>,
    pub org_name: Option<String>,
    /// Np. `pro`, `max`, `team`; nie ma go konto rozliczane za użycie.
    pub subscription_type: Option<String>,
}

/// Uruchamia program i czeka na jego koniec, ale nie dłużej niż `limit`; potem go zamyka.
fn ask(command: &mut Command, limit: Duration) -> Result<Output, String> {
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(failed)?;
    let _job = Job::holding(&child, Children::Inside).map_err(|e| {
        let _ = child.kill();
        failed(e.message())
    })?;
    let (done, ended) = channel();
    thread::spawn(move || done.send(child.wait_with_output()));
    ended.recv_timeout(limit).map_err(|_| failed(words::pick("Claude Code nie odpowiedział.", "Claude Code did not answer.")))?.map_err(failed)
}

pub fn status(dir: Option<&Path>) -> Result<Account, String> {
    let output = ask(command(None, dir)?.args(["auth", "status"]), LIMIT)?;
    // Brak logowania program zgłasza też kodem wyjścia, więc liczy się tylko treść.
    serde_json::from_slice(&output.stdout).map_err(failed)
}

/// Trwające logowanie; porzucone przerywa je.
pub struct Login {
    _job: Job,
}

/// Otwiera stronę logowania w przeglądarce. `on_link` dostaje jej adres, bo właściwe konto bywa
/// w innej przeglądarce albo innym profilu. Zwrócona funkcja czeka na koniec, także przerwany,
/// więc o tym, czy konto jest zalogowane, mówi dopiero [`status`].
pub fn login(
    dir: &Path,
    console: bool,
    on_link: impl Fn(&str) + Send + 'static,
) -> Result<(Login, impl FnOnce() -> Result<(), String> + Send), String> {
    fs::create_dir_all(dir).map_err(failed)?;
    let mut child: Child = command(None, Some(dir))?
        .args(["auth", "login", if console { "--console" } else { "--claudeai" }])
        .stdin(Stdio::piped()) // zamknięte wejście program uznałby za rezygnację
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(failed)?;
    let job = Job::holding(&child, Children::Free).map_err(|e| {
        let _ = child.kill();
        failed(e.message())
    })?;
    let wait = move || {
        let _open = child.stdin.take();
        let mut last = String::new();
        for line in child.stdout.take().into_iter().flat_map(|out| BufReader::new(out).lines()).map_while(Result::ok) {
            match link(&line) {
                Some(link) => on_link(link),
                None if !line.trim().is_empty() => last = line.trim().to_owned(),
                None => {}
            }
        }
        let mut errors = String::new();
        let _ = child.stderr.take().map(|mut err| err.read_to_string(&mut errors));
        match child.wait().map_err(failed)?.success() {
            true => Ok(()),
            false => Err(failed(errors.lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or(&last))),
        }
    };
    Ok((Login { _job: job }, wait))
}

/// Wylogowuje konto. Katalog zostaje; usunąć go może dopiero ten, kto go założył.
pub fn sign_out(dir: &Path) -> Result<(), String> {
    let output = ask(command(None, Some(dir))?.args(["auth", "logout"]), LIMIT)?;
    // Liczy się to, czy konto naprawdę zniknęło. Sam kod wyjścia wystarcza tylko wtedy, gdy stanu nie da się odczytać.
    match status(Some(dir)) {
        Ok(account) if !account.logged_in => Ok(()),
        Err(_) if output.status.success() => Ok(()),
        _ => Err(failed(words::pick("nie udało się wylogować. Spróbuj jeszcze raz.", "could not sign out. Try again."))),
    }
}

fn link(line: &str) -> Option<&str> {
    let line = line.trim();
    (line.starts_with("https://") && !line.contains(char::is_whitespace)).then_some(line)
}

fn failed(reason: impl ToString) -> String {
    words::say!("Konto Claude: {}", "Claude account: {}", reason.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_that_hangs_is_closed() {
        let since = std::time::Instant::now();
        assert!(ask(Command::new("ping").args(["-n", "30", "127.0.0.1"]), Duration::from_millis(300)).unwrap_err().contains("Claude"));
        assert!(since.elapsed() < Duration::from_secs(5));
        let said = ask(Command::new("cmd").args(["/c", "echo gotowe"]), LIMIT).unwrap();
        assert_eq!(String::from_utf8_lossy(&said.stdout).trim(), "gotowe");
    }

    #[test]
    fn reads_status_with_and_without_an_account() {
        let out: Account = serde_json::from_str(r#"{"loggedIn":false,"authMethod":"none","loginExpiresAt":null}"#).unwrap();
        assert_eq!(out, Account::default());
        let team = r#"{"loggedIn":true,"email":"a@b.pl","orgName":"Firma","subscriptionType":"team","orgId":"x"}"#;
        let team: Account = serde_json::from_str(team).unwrap();
        assert!(team.logged_in);
        assert_eq!((team.org_name.as_deref(), team.subscription_type.as_deref()), (Some("Firma"), Some("team")));
    }

    /// Prawdziwy program, ale bez otwierania przeglądarki i bez logowania.
    #[test]
    #[ignore = "wymaga Claude Code"]
    fn login_gives_a_link_and_can_be_cancelled() {
        std::env::set_var("BROWSER", r"C:\Windows\System32\where.exe");
        let dir = std::env::temp_dir().join(format!("dockyard-konto-{}", std::process::id()));
        let (sender, links) = std::sync::mpsc::channel();
        let (login, wait) = super::login(&dir, false, move |link| sender.send(link.to_owned()).unwrap()).unwrap();
        let waiting = std::thread::spawn(wait);
        let link = links.recv_timeout(std::time::Duration::from_secs(20)).unwrap();
        assert!(link.starts_with("https://claude"), "{}", &link[..30]);
        assert!(!waiting.is_finished());
        drop(login);
        let _ = waiting.join().unwrap(); // wraca od razu; przerwany program kończy się kodem 0
        assert!(!status(Some(&dir)).unwrap().logged_in);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_a_whole_line_is_a_link() {
        assert_eq!(link("  https://claude.ai/oauth/authorize?a=1 "), Some("https://claude.ai/oauth/authorize?a=1"));
        assert_eq!(link("If the browser didn't open, visit:"), None);
        assert_eq!(link("https://claude.ai or https://claude.com"), None);
    }
}
