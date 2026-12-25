//! Życie procesu. Ten sam program uruchomiony z argumentami Claude Code udaje Claude,
//! a sposób zachowania wybiera nazwa modelu.

use chat::{Chat, Event, Setup};
use serde_json::{json, Value};
use std::{
    env,
    io::{stdin, stdout, Write},
    process::exit,
    sync::mpsc::{channel, Receiver},
    thread::sleep,
    time::{Duration, Instant},
};

fn main() {
    let args: Vec<String> = env::args().collect();
    if let Some(at) = args.iter().position(|arg| arg == "--model") {
        return fake(&args[at + 1]);
    }
    let tests: [(&str, fn()); 9] = [
        ("answers", answers),
        ("writes_before_ready", writes_before_ready),
        ("restarts_after_crash", restarts_after_crash),
        ("tells_why_it_did_not_start", tells_why_it_did_not_start),
        ("does_not_restart_by_itself", does_not_restart_by_itself),
        ("stops_a_turn", stops_a_turn),
        ("replaces_a_stuck_process", replaces_a_stuck_process),
        ("reset_starts_a_new_process", reset_starts_a_new_process),
        ("configures_without_restart", configures_without_restart),
    ];
    for (name, test) in tests {
        test();
        println!("test {name} ... ok");
    }
}

/* ---- udawany Claude ---- */

fn fake(model: &str) {
    if model == "broken" {
        eprintln!("error: unknown option '--effort'\n");
        exit(1);
    }
    let say = |message: Value| {
        println!("{message}");
        stdout().flush().unwrap();
    };
    let text = |delta: String| {
        json!({ "type": "stream_event", "event": { "delta": { "type": "text_delta", "text": delta } } })
    };
    let pid = std::process::id();
    let mut model = model.to_owned();
    for line in stdin().lines().map_while(Result::ok) {
        let message: Value = serde_json::from_str(&line).unwrap();
        let request = &message["request"];
        match request["subtype"].as_str() {
            Some("initialize") if model == "slow" => sleep(Duration::from_millis(400)),
            Some("interrupt") if model == "stuck" => continue,
            Some("interrupt") => {
                say(json!({ "type": "result", "is_error": true, "terminal_reason": "aborted_streaming" }));
            }
            Some("set_model") => model = request["model"].as_str().unwrap().into(),
            _ => {}
        }
        if message["type"] == "control_request" {
            say(json!({ "type": "control_response", "response": { "subtype": "success", "response": { "account": {} } } }));
            continue;
        }
        let command = message["message"]["content"].as_str().unwrap();
        for state in ["queued", "started"] {
            say(json!({ "type": "command_lifecycle", "command_uuid": message["uuid"], "state": state }));
        }
        match command {
            "padnij" => exit(3),
            "pracuj" => say(text("Pracuję".into())),
            _ => {
                let key = env::var("DOCKYARD_AGENT_KEY").unwrap_or_default();
                say(text(format!("{command}|{model}|{key}|{pid}")));
                say(json!({ "type": "result", "is_error": false, "terminal_reason": "completed" }));
            }
        }
    }
}

/* ---- testy ---- */

fn open(model: &str) -> (Chat, Receiver<Event>) {
    let (sender, events) = channel();
    let setup = Setup {
        claude: Some(env::current_exe().unwrap()),
        account: None,
        exe: "Dockyard.exe".into(),
        mcp_args: vec!["--mcp".into()],
        key: "klucz".into(),
        dir: env::temp_dir().join("dockyard-chat-test"),
        model: model.into(),
        effort: "low".into(),
    };
    (Chat::start(setup, Box::new(move |event| drop(sender.send(event)))).unwrap(), events)
}

fn next(events: &Receiver<Event>) -> Event {
    events.recv_timeout(Duration::from_secs(10)).expect("brak zdarzenia")
}

/// Wysyła polecenie i zwraca części odpowiedzi: polecenie, model, klucz i numer procesu.
fn ask(chat: &Chat, events: &Receiver<Event>, command: &str) -> Vec<String> {
    chat.send(command).unwrap();
    let mut answer = String::new();
    loop {
        match next(events) {
            Event::Text { delta } => answer += &delta,
            Event::Done { .. } => return answer.split('|').map(str::to_owned).collect(),
            Event::Ready => {}
            other => panic!("{other:?}"),
        }
    }
}

fn answers() {
    let (chat, events) = open("haiku");
    assert_eq!(next(&events), Event::Ready);
    let first = ask(&chat, &events, "zażółć „gęślą”\njaźń");
    assert_eq!(first[..3], ["zażółć „gęślą”\njaźń", "haiku", "klucz"]);
    assert_eq!(ask(&chat, &events, "dalej")[3], first[3]);
}

fn writes_before_ready() {
    let (chat, events) = open("slow");
    assert_eq!(ask(&chat, &events, "szybko")[0], "szybko");
}

fn restarts_after_crash() {
    let (chat, events) = open("haiku");
    let before = ask(&chat, &events, "raz");
    chat.send("padnij").unwrap();
    assert!(matches!(next(&events), Event::Error { login: false, .. }));
    assert_eq!(next(&events), Event::Exit);
    let after = ask(&chat, &events, "dwa");
    assert_eq!(after[0], "dwa");
    assert_ne!(after[3], before[3]);
}

fn tells_why_it_did_not_start() {
    let (_chat, events) = open("broken");
    match next(&events) {
        Event::Error { message, login: false } => assert!(message.contains("unknown option '--effort'"), "{message}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(next(&events), Event::Exit);
}

fn does_not_restart_by_itself() {
    let (_chat, events) = open("broken");
    while next(&events) != Event::Exit {}
    assert!(events.recv_timeout(Duration::from_millis(500)).is_err());
}

fn stops_a_turn() {
    let (chat, events) = open("haiku");
    let before = ask(&chat, &events, "raz");
    chat.send("pracuj").unwrap();
    assert_eq!(next(&events), Event::Text { delta: "Pracuję".into() });
    chat.stop();
    while !matches!(next(&events), Event::Done { .. }) {}
    assert_eq!(ask(&chat, &events, "dwa")[3], before[3]);
}

fn replaces_a_stuck_process() {
    let (chat, events) = open("stuck");
    let before = ask(&chat, &events, "raz");
    chat.send("pracuj").unwrap();
    assert_eq!(next(&events), Event::Text { delta: "Pracuję".into() });
    let since = Instant::now();
    chat.stop();
    while !matches!(next(&events), Event::Done { .. }) {}
    assert!(since.elapsed() < Duration::from_secs(5));
    assert_ne!(ask(&chat, &events, "dwa")[3], before[3]);
}

fn reset_starts_a_new_process() {
    let (chat, events) = open("haiku");
    let before = ask(&chat, &events, "raz");
    chat.reset();
    assert_eq!(next(&events), Event::Ready);
    assert_ne!(ask(&chat, &events, "dwa")[3], before[3]);
}

fn configures_without_restart() {
    let (chat, events) = open("haiku");
    let before = ask(&chat, &events, "raz");
    chat.configure("sonnet", "medium");
    let after = ask(&chat, &events, "dwa");
    assert_eq!((after[1].as_str(), &after[3]), ("sonnet", &before[3]));
}
