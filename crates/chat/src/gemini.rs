//! Limity Gemini. Podaje je Antigravity CLI (`agy`), następca Gemini CLI, na koncie, na którym jest zalogowany.
//!
//! Polecenie `agy usage --json` jest opisane na antigravity.google/docs/cli/commands/usage, ale kształt odpowiedzi już nie,
//! więc nic w niej nie jest pewne. Bez logowania od razu kończy się błędem i niczego nie otwiera.

use crate::{
    process::Children,
    usage::{label, seconds, Answer, Running, Scoped, Trouble, Usage, Window},
};
use agent_api::winget;
use serde_json::Value;
use std::{
    env, fs,
    io::Read,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc::channel,
    thread,
    time::Duration,
};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

/// Więcej osobnych limitów nie zmieści się w okienku.
const MOST: usize = 6;

/// `agy.exe` tam, gdzie kładzie go instalator, z winget albo z PATH.
pub fn find_agy() -> Option<PathBuf> {
    let installed = env::var_os("LOCALAPPDATA").map(|local| PathBuf::from(local).join(r"agy\bin"));
    let path = env::var_os("PATH").unwrap_or_default();
    installed.into_iter().chain(env::split_paths(&path)).map(|dir| dir.join("agy.exe")).find(|exe| exe.is_file()).or_else(|| winget::find("Google.AntigravityCLI", "agy"))
}

/// Uruchamia `agy`, czeka na odpowiedź i kończy go. `dir` to pusty katalog roboczy.
pub fn read(agy: Option<&Path>, dir: &Path, limit: Duration) -> Answer {
    Answer { usage: ask(agy, dir, limit), who: None }
}

fn ask(agy: Option<&Path>, dir: &Path, limit: Duration) -> Result<Usage, Trouble> {
    let agy = agy.map(Path::to_owned).or_else(find_agy).filter(|exe| exe.is_file()).ok_or(Trouble::Missing)?;
    fs::create_dir_all(dir).map_err(|_| Trouble::Silent)?;
    let mut command = Command::new(agy);
    command.args(["usage", "--json"]).current_dir(dir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(CREATE_NO_WINDOW.0);
    // Program sam się w tle aktualizuje, a przerwana aktualizacja mogłaby go zepsuć. Zabijamy więc najwyżej jego samego.
    let mut child = Running::hold(command.spawn().map_err(|_| Trouble::Silent)?, Children::Free)?;
    let (Some(output), Some(errors)) = (child.child.stdout.take(), child.child.stderr.take()) else { return Err(Trouble::Silent) };
    let (sender, answer) = channel();
    thread::spawn(move || {
        let errors = thread::spawn(move || whole(errors));
        let _ = sender.send((whole(output), errors.join().unwrap_or_default()));
    });
    let (output, errors) = answer.recv_timeout(limit).map_err(|_| {
        let _ = child.child.kill();
        Trouble::Silent
    })?;
    serde_json::from_str(output.trim()).ok().and_then(|answer| parse(&answer)).ok_or_else(|| reason(&format!("{output}\n{errors}")))
}

/// Odpowiedź ma parę kilobajtów. Reszty nie trzymamy, ale czytamy ją do końca, żeby program nie utknął na pełnym potoku.
fn whole(from: impl Read) -> String {
    let mut from = from;
    let mut kept = Vec::new();
    let _ = from.by_ref().take(1 << 20).read_to_end(&mut kept);
    let _ = std::io::copy(&mut from, &mut std::io::sink());
    String::from_utf8_lossy(&kept).into_owned()
}

fn reason(said: &str) -> Trouble {
    let said = said.to_lowercase();
    let has = |signs: &[&str]| signs.iter().any(|sign| said.contains(sign));
    if has(&["api key", "api-key"]) {
        Trouble::NoLimits
    } else if has(&["sign in", "signed in", "log in", "logged in", "unauthenticated"]) {
        Trouble::SignedOut
    } else if has(&["no such host", "network", "connect", "timeout", "timed out", "deadline exceeded"]) {
        Trouble::Offline
    } else {
        Trouble::Unclear
    }
}

/// Każda grupa modeli ma swoje okna. Główne liczby to modele Gemini, a pozostałe grupy są niżej, jak osobne limity.
fn parse(answer: &Value) -> Option<Usage> {
    let groups = answer["command"]["data"]["groups"].as_array()?;
    let buckets = |group: &Value| group["buckets"].as_array().cloned().unwrap_or_default();
    let is_gemini = |group: &&Value| buckets(group).iter().any(|bucket| bucket["id"].as_str().is_some_and(|id| id.starts_with("gemini")));
    let main = groups.iter().find(is_gemini).or(groups.first())?;
    let find = |group: &Value, week: bool| buckets(group).iter().filter(|bucket| is_week(bucket) == Some(week)).find_map(window);
    let others = groups.iter().filter(|group| !std::ptr::eq(*group, main));
    let models = others.filter_map(|group| Some(Scoped { name: label(&group["name"])?, window: find(group, true).or_else(|| find(group, false))? })).take(MOST).collect();
    let usage = Usage { plan: None, session: find(main, false), week: find(main, true), models, hours: 5, days: 7, warning: 75.0, critical: 90.0 };
    (usage.session.is_some() || usage.week.is_some()).then_some(usage)
}

fn is_week(bucket: &Value) -> Option<bool> {
    match bucket["window"].as_str()? {
        "weekly" => Some(true),
        "5h" => Some(false),
        _ => None,
    }
}

/// Program podaje, ile zostało, a przy zerze pomija liczbę. Okno, którego nikt nie zaczął, ma datę z 1970 roku.
fn window(bucket: &Value) -> Option<Window> {
    if bucket["disabled"] == true {
        return None;
    }
    let resets = bucket["reset_time"].as_str().and_then(seconds).filter(|at| *at > 0);
    let left = match &bucket["remaining_fraction"] {
        Value::Null => resets.map(|_| 0.0),
        left => left.as_f64().filter(|left| (0.0..=1.0).contains(left)),
    };
    left.map(|left| Window { used: Some((1.0 - left) * 100.0), resets })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn whole_answer() -> Value {
        json!({ "status": "SUCCESS", "command": { "name": "usage", "data": { "groups": [
            { "name": "Claude and GPT models", "buckets": [
                { "id": "3p-5h", "window": "5h", "remaining_fraction": 1, "reset_time": "1970-01-01T00:00:00Z" },
                { "id": "3p-weekly", "window": "weekly", "remaining_fraction": 0.5, "reset_time": "2027-01-02T03:00:00Z" },
            ] },
            { "name": "Gemini Models", "buckets": [
                { "id": "gemini-weekly", "window": "weekly", "reset_time": "2027-01-02T03:00:00Z" },
                { "id": "gemini-5h", "window": "5h", "remaining_fraction": 0.75, "reset_time": "2026-12-26T10:20:00Z" },
            ] },
        ] } } })
    }

    #[test]
    fn reads_what_is_left_as_what_is_used() {
        let usage = parse(&whole_answer()).unwrap();
        assert_eq!(usage.session, Some(Window { used: Some(25.0), resets: Some(1_798_280_400) }));
        assert_eq!(usage.week, Some(Window { used: Some(100.0), resets: Some(1_798_858_800) })); // pominięte zero
        assert_eq!(usage.models, [Scoped { name: "Claude and GPT models".into(), window: Window { used: Some(50.0), resets: Some(1_798_858_800) } }]);
    }

    #[test]
    fn an_unused_window_has_no_date_and_a_strange_one_is_unknown() {
        assert_eq!(window(&json!({ "remaining_fraction": 1, "reset_time": "1970-01-01T00:00:00Z" })), Some(Window { used: Some(0.0), resets: None }));
        for strange in [json!({}), json!({ "remaining_fraction": 7 }), json!({ "remaining_fraction": "1" }), json!({ "remaining_fraction": 1, "disabled": true }), Value::Null] {
            assert_eq!(window(&strange), None, "{strange}");
        }
        for strange in [Value::Null, json!({}), json!({ "command": { "data": { "groups": [] } } }), json!({ "command": { "data": { "groups": [{ "buckets": [{ "window": "lunar" }] }] } } })] {
            assert_eq!(parse(&strange), None, "{strange}");
        }
    }

    #[test]
    fn says_why_there_are_no_numbers() {
        assert_eq!(reason("Error: Please sign in to continue"), Trouble::SignedOut);
        assert_eq!(reason("usage isn't available when you sign in with a Gemini API key"), Trouble::NoLimits);
        assert_eq!(reason("dial tcp: lookup x: no such host"), Trouble::Offline);
        assert_eq!(reason("unknown command \"usage\""), Trouble::Unclear);
        assert_eq!(read(Some(Path::new("nie-ma-takiego-agy.exe")), &env::temp_dir(), Duration::from_secs(1)).usage, Err(Trouble::Missing));
    }
}
