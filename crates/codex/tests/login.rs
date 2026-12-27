//! Osobne konta: logowanie, rezygnacja i wylogowanie. Ten sam plik uruchomiony jako `app-server` udaje Codexa, a sposób zachowania
//! wybiera nazwa katalogu konta. Prawdziwego logowania nie próbujemy nigdy, bo zostawiłoby ślad na czyimś koncie.

use codex::{limits::limits, sign_in, sign_out, Page};
use serde_json::{json, Value};
use std::{
    env, fs,
    io::{stdin, stdout, Write},
    path::PathBuf,
    process::exit,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    thread::{scope, sleep},
    time::{Duration, Instant},
};

fn main() {
    if env::args().nth(1).as_deref() == Some("app-server") {
        return fake();
    }
    // Tak mogło zostać ustawione dla zwykłego konta. Osobne ma mieć wszystko u siebie.
    env::set_var("CODEX_HOME", root().join("zwykle"));
    env::set_var("CODEX_SQLITE_HOME", root().join("zwykle"));
    let tests: [(&str, fn()); 10] = [
        ("signs_in_only_in_its_own_folder", signs_in_only_in_its_own_folder),
        ("a_blocked_port_gives_a_code", a_blocked_port_gives_a_code),
        ("a_refusal_is_explained", a_refusal_is_explained),
        ("giving_up_ends_it_at_once", giving_up_ends_it_at_once),
        ("giving_up_before_the_page_works_too", giving_up_before_the_page_works_too),
        ("a_program_that_ends_does_not_hang", a_program_that_ends_does_not_hang),
        ("someone_elses_sign_in_changes_nothing", someone_elses_sign_in_changes_nothing),
        ("an_api_key_is_not_an_account_with_limits", an_api_key_is_not_an_account_with_limits),
        ("signs_out", signs_out),
        ("a_missing_program_is_named", a_missing_program_is_named),
    ];
    for (name, test) in tests {
        test();
        println!("test {name} ... ok");
    }
    let _ = fs::remove_dir_all(root());
}

fn root() -> PathBuf {
    env::temp_dir().join(format!("dockyard-codex-konta-{}", std::process::id()))
}

/* ---- udawany Codex ---- */

fn say(message: Value) {
    println!("{message}");
    stdout().flush().unwrap();
}

fn fake() {
    let home = PathBuf::from(env::var_os("CODEX_HOME").unwrap());
    assert!(home.is_dir() && env::var_os("CODEX_SQLITE_HOME").is_none());
    let mode = home.file_name().unwrap().to_string_lossy().into_owned();
    let signed = home.join("zalogowany");
    let note = |what: &str| {
        let mut file = fs::OpenOptions::new().create(true).append(true).open(home.join("dziennik")).unwrap();
        writeln!(file, "{what}").unwrap();
    };
    let completed = |id: &str, success: bool, error: Value| say(json!({ "method": "account/login/completed", "params": { "loginId": id, "success": success, "error": error } }));
    for line in stdin().lines().map_while(Result::ok) {
        let message: Value = serde_json::from_str(&line).unwrap();
        let (id, method, params) = (&message["id"], message["method"].as_str().unwrap(), &message["params"]);
        let reply = |result: Value| say(json!({ "id": id, "result": result }));
        note(method);
        match (method, params["type"].as_str()) {
            ("initialize", _) => reply(json!({})),
            ("account/login/start", _) if mode == "cisza" => {}
            ("account/login/start", Some("chatgpt")) if mode == "port" || mode == "nic" => {
                say(json!({ "id": id, "error": { "code": -32603, "message": "failed to start login server: os error 10013" } }));
            }
            ("account/login/start", Some("chatgptDeviceCode")) if mode == "nic" => say(json!({ "id": id, "error": { "code": -32600, "message": "device code login is not enabled" } })),
            ("account/login/start", Some(kind)) => {
                match kind {
                    "chatgpt" => reply(json!({ "type": kind, "loginId": "moje", "authUrl": "https://auth.openai.com/oauth/authorize?state=1" })),
                    _ => reply(json!({ "type": kind, "loginId": "moje", "verificationUrl": "https://auth.openai.com/codex/device", "userCode": "ABCD-1234" })),
                }
                match mode.as_str() {
                    "czeka" => {}
                    "pada" => exit(3),
                    "odmowa" => completed("moje", false, json!("Login was not completed")),
                    _ => {
                        if mode == "obce" {
                            completed("cudze", false, json!("nie to"));
                        }
                        fs::write(&signed, "").unwrap();
                        completed("moje", true, Value::Null);
                    }
                }
            }
            ("account/login/cancel", _) => {
                assert_eq!(params["loginId"], "moje");
                reply(json!({ "status": "canceled" }));
            }
            ("account/read", _) if !signed.exists() => reply(json!({ "account": null })),
            ("account/read", _) if mode == "klucz" => reply(json!({ "account": { "type": "apiKey" } })),
            ("account/read", _) => reply(json!({ "account": { "type": "chatgpt", "email": "praca@example.com", "planType": "plus" } })),
            ("account/rateLimits/read", _) => reply(json!({ "rateLimits": { "planType": "plus", "primary": { "usedPercent": 12, "windowDurationMins": 300, "resetsAt": 1_798_280_400 } } })),
            ("account/logout", _) if mode == "uparte" => say(json!({ "id": id, "error": { "code": -32603, "message": "logout failed: zajęte" } })),
            ("account/logout", _) => {
                let _ = fs::remove_file(&signed);
                reply(json!({}));
            }
            _ => {}
        }
    }
}

/* ---- testy ---- */

struct Tried {
    home: PathBuf,
    done: Result<bool, String>,
    pages: Vec<Page>,
}

impl Tried {
    fn asked(&self) -> String {
        fs::read_to_string(self.home.join("dziennik")).unwrap_or_default().lines().collect::<Vec<_>>().join(" ")
    }
}

fn exe() -> PathBuf {
    env::current_exe().unwrap()
}

fn home(mode: &str) -> PathBuf {
    let home = root().join(mode);
    fs::create_dir_all(&home).unwrap();
    home
}

fn attempt(mode: &str, stop: &AtomicBool) -> Tried {
    let (home, mut pages) = (home(mode), Vec::new());
    let done = sign_in(Some(&exe()), &home, &root().join("praca"), stop, &mut |page| pages.push(page));
    Tried { home, done, pages }
}

fn signs_in_only_in_its_own_folder() {
    let tried = attempt("dobre", &AtomicBool::new(false));
    assert_eq!(tried.done, Ok(true));
    assert_eq!(tried.pages, [Page { link: "https://auth.openai.com/oauth/authorize?state=1".into(), code: None }]);
    assert!(!root().join("zwykle").exists());
    let (found, who) = limits(Some(&exe()), Some(&tried.home), &root().join("praca"), Duration::from_secs(10));
    assert_eq!((found.unwrap().windows[0].used, who.as_deref()), (12.0, Some("praca@example.com")));
}

fn a_blocked_port_gives_a_code() {
    let tried = attempt("port", &AtomicBool::new(false));
    assert_eq!(tried.done, Ok(true));
    assert_eq!(tried.pages, [Page { link: "https://auth.openai.com/codex/device".into(), code: Some("ABCD-1234".into()) }]);
    // Bez kodu powodem jest to, co przeszkodziło na początku.
    let tried = attempt("nic", &AtomicBool::new(false));
    assert!(tried.pages.is_empty() && tried.done.as_ref().unwrap_err().contains("10013"), "{:?}", tried.done);
}

fn a_refusal_is_explained() {
    let tried = attempt("odmowa", &AtomicBool::new(false));
    let reason = tried.done.unwrap_err();
    assert!(tried.pages.len() == 1 && !reason.contains("not completed"), "{reason}");
}

fn giving_up_ends_it_at_once() {
    let stop = AtomicBool::new(false);
    let since = Instant::now();
    let tried = scope(|all| {
        all.spawn(|| {
            sleep(Duration::from_millis(500));
            stop.store(true, Relaxed);
        });
        attempt("czeka", &stop)
    });
    assert_eq!((&tried.done, tried.pages.len()), (&Ok(false), 1));
    assert!(tried.asked().ends_with("account/login/cancel"), "{}", tried.asked());
    assert!(since.elapsed() < Duration::from_secs(3), "{:?}", since.elapsed());
}

fn giving_up_before_the_page_works_too() {
    let tried = attempt("cisza", &AtomicBool::new(true));
    assert_eq!((tried.done, tried.pages), (Ok(false), vec![]));
}

fn a_program_that_ends_does_not_hang() {
    let since = Instant::now();
    let tried = attempt("pada", &AtomicBool::new(false));
    assert!(tried.done.is_err() && since.elapsed() < Duration::from_secs(5));
}

fn someone_elses_sign_in_changes_nothing() {
    assert_eq!(attempt("obce", &AtomicBool::new(false)).done, Ok(true));
}

fn an_api_key_is_not_an_account_with_limits() {
    assert!(attempt("klucz", &AtomicBool::new(false)).done.is_err());
}

fn signs_out() {
    let tried = attempt("wyloguj", &AtomicBool::new(false));
    assert!(tried.home.join("zalogowany").exists());
    sign_out(Some(&exe()), &tried.home, &root().join("praca")).unwrap();
    assert!(!tried.home.join("zalogowany").exists());
    sign_out(Some(&exe()), &tried.home, &root().join("praca")).unwrap(); // drugi raz nie szkodzi
    assert!(sign_out(Some(&exe()), &home("uparte"), &root().join("praca")).unwrap_err().contains("zajęte"));
}

fn a_missing_program_is_named() {
    let (home, nowhere) = (home("brak"), PathBuf::from("nie-ma-takiego-codex.exe"));
    let done = sign_in(Some(&nowhere), &home, &root().join("praca"), &AtomicBool::new(false), &mut |_| unreachable!());
    assert!(done.unwrap_err().contains("Codex") && sign_out(Some(&nowhere), &home, &root().join("praca")).is_err());
}
