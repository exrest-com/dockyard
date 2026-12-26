//! Limity konta ChatGPT, których pilnuje Codex. Pytanie `account/rateLimits/read` jest opisane w jego dokumentacji.

use crate::{
    process::{find_codex, Process},
    protocol::{self, text, Message},
};
use serde_json::{json, Value};
use std::{
    path::Path,
    sync::mpsc::{channel, Receiver, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};

/// Jedno okno: ile procent poszło, ile trwa w minutach i kiedy się odnowi (w sekundach od 1970 roku).
#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub used: f64,
    pub minutes: Option<u64>,
    pub resets: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Limits {
    pub plan: Option<String>,
    pub windows: Vec<Window>,
    /// Osobne limity niektórych modeli.
    pub others: Vec<(String, Window)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lack {
    Missing,
    SignedOut,
    /// Klucz API: bez limitów, płaci się za użycie.
    Key,
    Offline,
    Silent,
    Unclear,
}

/// Odpowiedź i adres konta, którego dotyczy. Uruchamia na chwilę Codexa; `dir` to pusty katalog roboczy.
pub fn limits(dir: &Path, limit: Duration) -> (Result<Limits, Lack>, Option<String>) {
    let mut who = None;
    let found = ask(dir, limit, &mut who);
    (found, who)
}

const HELLO: u64 = 1;
const ACCOUNT: u64 = 2;
const LIMITS: u64 = 3;
/// Tyle ma program na spokojne zakończenie.
const FAREWELL: Duration = Duration::from_secs(2);

fn ask(dir: &Path, limit: Duration, who: &mut Option<String>) -> Result<Limits, Lack> {
    let codex = find_codex().ok_or(Lack::Missing)?;
    let (process, mut output) = Process::start(Some(&codex), dir, "").map_err(|_| Lack::Silent)?;
    let (sender, lines) = channel();
    thread::spawn(move || {
        for line in output.lines() {
            if sender.send(line).is_err() {
                return;
            }
        }
    });
    let found = talk(&process, &lines, limit, who);
    // Codex mógłby właśnie zapisywać odnowione logowanie, więc najpierw prosimy i chwilę czekamy na koniec jego wyjścia.
    let held = process.dismiss();
    let since = Instant::now();
    while lines.recv_timeout(FAREWELL.saturating_sub(since.elapsed())).is_ok() {}
    drop(held);
    found
}

fn talk(process: &Process, lines: &Receiver<String>, limit: Duration, who: &mut Option<String>) -> Result<Limits, Lack> {
    process.write(protocol::hello(HELLO));
    let since = Instant::now();
    loop {
        let line = lines.recv_timeout(limit.saturating_sub(since.elapsed())).map_err(|e| match e {
            RecvTimeoutError::Timeout => Lack::Silent,
            RecvTimeoutError::Disconnected => Lack::Unclear,
        })?;
        let Some(Message::Reply { id, result }) = protocol::parse(&line) else { continue };
        let result = result.map_err(|reason| lack(&reason))?;
        match id {
            HELLO => {
                process.write(protocol::hello_done());
                process.write(protocol::request(ACCOUNT, "account/read", json!({ "refreshToken": false })));
            }
            ACCOUNT => {
                let account = &result["account"];
                match text(&account["type"]) {
                    "chatgpt" => *who = name(&account["email"]),
                    "" => return Err(Lack::SignedOut),
                    _ => return Err(Lack::Key),
                }
                process.write(protocol::request(LIMITS, "account/rateLimits/read", Value::Null));
            }
            LIMITS => return parse(&result).ok_or(Lack::Unclear),
            _ => {}
        }
    }
}

fn lack(reason: &str) -> Lack {
    let reason = reason.to_lowercase();
    let has = |signs: &[&str]| signs.iter().any(|sign| reason.contains(sign));
    if has(&["401", "unauthorized", "authentication required"]) {
        Lack::SignedOut
    } else if has(&["error sending request", "connect", "timed out", "timeout", "dns"]) {
        Lack::Offline
    } else {
        Lack::Unclear
    }
}

fn parse(answer: &Value) -> Option<Limits> {
    let main = &answer["rateLimits"];
    let windows = windows(main);
    let every = answer["rateLimitsByLimitId"].as_object();
    let others = every.into_iter().flatten().filter(|(id, _)| *id != "codex" && main["limitId"] != id.as_str()).filter_map(|(id, one)| {
        let name = name(&one["limitName"]).or_else(|| name(&json!(id)))?;
        Some((name, self::windows(one).into_iter().max_by_key(|window| window.minutes)?))
    });
    let others: Vec<_> = others.take(6).collect();
    (!windows.is_empty()).then(|| Limits { plan: plan(text(&main["planType"])).map(str::to_owned), windows, others })
}

fn windows(limits: &Value) -> Vec<Window> {
    let window = |from: &Value| {
        let used = from["usedPercent"].as_f64().filter(|used| (0.0..1000.0).contains(used))?;
        Some(Window { used: used.min(100.0), minutes: from["windowDurationMins"].as_u64(), resets: from["resetsAt"].as_u64().filter(|at| *at > 0) })
    };
    [&limits["primary"], &limits["secondary"]].into_iter().filter_map(window).collect()
}

fn plan(name: &str) -> Option<&'static str> {
    Some(match name {
        "free" => "Free",
        "go" => "Go",
        "plus" => "Plus",
        "pro" => "Pro",
        "team" => "Team",
        "business" => "Business",
        "enterprise" => "Enterprise",
        "edu" => "Edu",
        _ => return None,
    })
}

fn name(value: &Value) -> Option<String> {
    let name: String = text(value).trim().chars().filter(|c| !c.is_control()).take(80).collect();
    (!name.is_empty()).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_both_windows_and_separate_models() {
        let window = |used: u32, minutes: u32| json!({ "usedPercent": used, "windowDurationMins": minutes, "resetsAt": 1_798_280_400 });
        let main = json!({ "limitId": "codex", "primary": window(12, 300), "secondary": window(104, 10_080), "planType": "plus" });
        let answer = json!({ "rateLimits": main, "rateLimitsByLimitId": { "codex": main, "small": { "limitName": "Mini", "primary": window(1, 300), "secondary": window(7, 10_080) }, "empty": {} } });
        let limits = parse(&answer).unwrap();
        let expect = |used, minutes| Window { used, minutes: Some(minutes), resets: Some(1_798_280_400) };
        assert_eq!((limits.plan.as_deref(), limits.windows), (Some("Plus"), vec![expect(12.0, 300), expect(100.0, 10_080)]));
        assert_eq!(limits.others, [("Mini".into(), expect(7.0, 10_080))]);
    }

    #[test]
    fn what_is_strange_is_unknown() {
        for strange in [Value::Null, json!({}), json!({ "rateLimits": { "primary": { "usedPercent": "5" }, "secondary": null } })] {
            assert_eq!(parse(&strange), None, "{strange}");
        }
        assert_eq!((plan("galaxy"), lack("HTTP 401 Unauthorized"), lack("error sending request for url"), lack("unknown variant")), (None, Lack::SignedOut, Lack::Offline, Lack::Unclear));
    }

    /// Prawdziwy program na koncie, na którym jest zalogowany. Nie wypisuje adresu.
    #[test]
    #[ignore = "wymaga Codexa"]
    fn asks_the_real_one() {
        let since = Instant::now();
        let (found, who) = limits(&std::env::temp_dir().join("dockyard-codex"), Duration::from_secs(20));
        println!("{found:?}, podpis: {}, {:?}", who.is_some(), since.elapsed());
        assert!(!matches!(found, Err(Lack::Unclear | Lack::Silent)));
    }
}
