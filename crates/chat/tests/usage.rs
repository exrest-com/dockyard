//! Pytanie o limity: czy program kończy się po odpowiedzi, po ciszy i razem ze swoimi programami. Ten sam plik uruchomiony
//! z argumentami Claude Code udaje Claude, a sposób zachowania podaje zmienna.

use chat::usage::{read, Answer, Trouble, Usage};
use serde_json::{json, Value};
use std::{
    env, fs,
    io::{stdin, stdout, Write},
    path::PathBuf,
    process::{exit, Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

const ROLE: &str = "DOCKYARD_FAKE_USAGE";
const PIDS: &str = "DOCKYARD_FAKE_PIDS";

fn main() {
    if env::args().any(|arg| arg == "--input-format") {
        return fake(&env::var(ROLE).unwrap());
    }
    let tests: [(&str, fn()); 7] = [
        ("answers_and_ends", answers_and_ends),
        ("ends_a_program_that_stays", ends_a_program_that_stays),
        ("ends_a_silent_program_with_its_children", ends_a_silent_program_with_its_children),
        ("tells_a_missing_login_from_a_key", tells_a_missing_login_from_a_key),
        ("an_older_program_is_not_understood", an_older_program_is_not_understood),
        ("a_refusal_is_not_understood", a_refusal_is_not_understood),
        ("a_missing_program_is_named", a_missing_program_is_named),
    ];
    for (name, test) in tests {
        test();
        println!("test {name} ... ok");
    }
}

/* ---- udawany Claude ---- */

fn fake(role: &str) {
    let mut pids = vec![std::process::id()];
    if role == "silent" {
        let child = Command::new("ping").args(["-n", "60", "127.0.0.1"]).stdout(Stdio::null()).spawn().unwrap();
        pids.push(child.id());
    }
    fs::write(env::var(PIDS).unwrap(), pids.iter().map(u32::to_string).collect::<Vec<_>>().join(" ")).unwrap();
    if role == "older" {
        eprintln!("error: unknown option '--strict-mcp-config'");
        exit(1);
    }
    let reply = |id: &Value, answer: Value| {
        println!("{}", json!({ "type": "control_response", "response": { "subtype": "success", "request_id": id, "response": answer } }));
        stdout().flush().unwrap();
    };
    println!("To nie jest JSON\n{}", json!({ "type": "system", "subtype": "status" }));
    for line in stdin().lines().map_while(Result::ok) {
        let message: Value = serde_json::from_str(&line).unwrap();
        let (id, asked) = (&message["request_id"], message["request"]["subtype"].as_str().unwrap());
        match (role, asked) {
            ("silent", _) => {}
            ("refusing", _) => println!("{}", json!({ "type": "control_response", "response": { "subtype": "error", "request_id": id, "error": "Unsupported control request" } })),
            ("signed out" | "key", "get_usage") => reply(id, json!({ "subscription_type": null, "rate_limits_available": false, "rate_limits": null })),
            ("signed out", _) => reply(id, json!({ "account": { "tokenSource": "none", "apiKeySource": "none" } })),
            ("key", _) => reply(id, json!({ "account": { "tokenSource": "none", "apiKeySource": "ANTHROPIC_API_KEY" } })),
            (_, "initialize") => reply(id, json!({ "account": { "email": "ania@example.com", "subscriptionType": "Claude Max" } })),
            _ => {
                assert_eq!(asked, "get_usage");
                let window = json!({ "utilization": 41, "resets_at": "2026-12-26T10:20:00+00:00" });
                reply(id, json!({ "subscription_type": "max", "rate_limits_available": true, "rate_limits": { "five_hour": window, "seven_day": null } }));
            }
        }
    }
    if role == "staying" {
        sleep(Duration::from_secs(60)); // zamknięte wejście mu nie wystarcza
    }
}

/* ---- testy ---- */

struct Tried {
    found: Result<Usage, Trouble>,
    who: Option<String>,
    took: Duration,
    /// Programy, które przeżyły.
    left: Vec<String>,
}

fn attempt(role: &str, limit: Duration) -> Tried {
    let dir = env::temp_dir().join(format!("dockyard-usage-test-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let pids: PathBuf = dir.join("numery");
    env::set_var(ROLE, role);
    env::set_var(PIDS, &pids);
    let since = Instant::now();
    let Answer { usage: found, who } = read(Some(&env::current_exe().unwrap()), None, &dir.join("pusty"), limit);
    let took = since.elapsed();
    sleep(Duration::from_millis(200));
    let started = fs::read_to_string(&pids).unwrap();
    let left = started.split(' ').filter(|pid| works(pid)).map(str::to_owned).collect();
    let _ = fs::remove_dir_all(&dir);
    Tried { found, who, took, left }
}

fn works(pid: &str) -> bool {
    let list = Command::new("tasklist").args(["/NH", "/FO", "CSV", "/FI", &format!("PID eq {pid}")]).output().unwrap();
    String::from_utf8_lossy(&list.stdout).contains(&format!("\"{pid}\""))
}

const LONG: Duration = Duration::from_secs(20);

fn answers_and_ends() {
    assert!(works(&std::process::id().to_string())); // samo sprawdzanie też działa
    let Tried { found, who, left, .. } = attempt("whole", LONG);
    assert_eq!(who.as_deref(), Some("ania@example.com"));
    let usage = found.unwrap();
    assert_eq!((usage.plan.as_deref(), usage.session.unwrap().used, usage.week), (Some("Max"), Some(41.0), None));
    assert!(left.is_empty(), "{left:?}");
}

fn ends_a_program_that_stays() {
    let Tried { found, took, left, .. } = attempt("staying", LONG);
    assert!(found.is_ok() && left.is_empty() && took < Duration::from_secs(10), "{took:?} {left:?}");
}

fn ends_a_silent_program_with_its_children() {
    let Tried { found, took, left, .. } = attempt("silent", Duration::from_secs(3));
    assert_eq!(found, Err(Trouble::Silent));
    assert!(left.is_empty() && took < Duration::from_secs(8), "{took:?} {left:?}");
}

fn tells_a_missing_login_from_a_key() {
    assert_eq!(attempt("signed out", LONG).found, Err(Trouble::SignedOut));
    assert_eq!(attempt("key", LONG).found, Err(Trouble::NoLimits));
}

fn an_older_program_is_not_understood() {
    assert_eq!(attempt("older", LONG).found, Err(Trouble::Unclear));
}

fn a_refusal_is_not_understood() {
    assert_eq!(attempt("refusing", LONG).found, Err(Trouble::Unclear));
}

fn a_missing_program_is_named() {
    let found = read(Some(&env::temp_dir().join("nie-ma-takiego-claude.exe")), None, &env::temp_dir().join("dockyard-usage-brak"), LONG);
    assert_eq!(found, Trouble::Missing.into());
}
