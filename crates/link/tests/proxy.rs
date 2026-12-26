//! Prawdziwy potok i pośrednik jako osobny proces, rozmowa przez stdin/stdout.

use serde_json::{json, Value};
use std::{
    env,
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{channel, Receiver},
    thread,
    time::{Duration, Instant},
};

const LONG: Duration = Duration::from_secs(10);

fn example(name: &str) -> PathBuf {
    // Różne wersje Cargo trzymają testy w różnych folderach, ale przykłady zawsze leżą gdzieś wyżej.
    let tests = env::current_exe().unwrap();
    let found = tests.ancestors().map(|up| up.join("examples").join(format!("{name}.exe"))).find(|file| file.exists());
    found.expect("najpierw `cargo build -p link --examples`")
}

/// Uruchomiony przykład. Ginie razem z testem.
struct Program {
    child: Child,
    input: Option<ChildStdin>,
    lines: Receiver<String>,
}

impl Program {
    fn start(example_name: &str, pipe: &str, key: &str) -> Self {
        let mut child = Command::new(example(example_name))
            .arg(pipe)
            .env("DOCKYARD_AGENT_KEY", key)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (tell, lines) = channel();
        let output = BufReader::new(child.stdout.take().unwrap());
        thread::spawn(move || output.lines().map_while(Result::ok).try_for_each(|l| tell.send(l)));
        Self { input: child.stdin.take(), child, lines }
    }

    fn line(&self) -> String {
        self.lines.recv_timeout(LONG).expect("brak odpowiedzi")
    }

    fn hear(&self) -> Value {
        serde_json::from_str(&self.line()).unwrap()
    }

    fn raw(&mut self, line: &[u8]) {
        let input = self.input.as_mut().unwrap();
        input.write_all(line).unwrap();
        input.write_all(b"\n").unwrap();
    }

    fn send(&mut self, id: i64, method: &str, params: Value) {
        let line = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        self.raw(line.to_string().as_bytes());
    }

    fn ask(&mut self, id: i64, method: &str, params: Value) -> Value {
        self.send(id, method, params);
        let answer = self.hear();
        assert_eq!(answer["id"], id, "{answer}");
        answer
    }

    fn echo(&mut self, id: i64, text: &str) -> Value {
        self.ask(id, "tools/call", json!({ "name": "echo", "arguments": { "text": text } }))
            ["result"]
            .take()
    }

    fn hello(&mut self) {
        let params = json!({
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": { "name": "test", "version": "1.2" },
        });
        let answer = self.ask(0, "initialize", params);
        assert_eq!(answer["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(answer["result"]["capabilities"]["tools"]["listChanged"], true);
        assert!(answer["result"]["instructions"].as_str().unwrap().contains("act"));
        self.raw(br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    }

    fn close(mut self) {
        self.input = None;
        let start = Instant::now();
        while self.child.try_wait().unwrap().is_none() {
            assert!(start.elapsed() < LONG, "program nie skończył po zamknięciu stdin");
            thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn pipe(name: &str) -> String {
    format!("dockyard-test-{name}-{}", std::process::id())
}

#[test]
fn talks_through_proxy() {
    let pipe = pipe("rozmowa");
    let server = Program::start("server", &pipe, "");
    let key = server.line();
    let mut client = Program::start("proxy", &pipe, "");
    client.hello();
    assert_eq!(server.line(), "klient test 1.2 false");

    let list = client.ask(1, "tools/list", json!({}));
    assert_eq!(list["result"]["tools"][0]["name"], "echo");
    assert_eq!(client.echo(2, "zażółć\n„gęślą” 🦆")["content"][0]["text"], "zażółć\n„gęślą” 🦆");
    let long = "ż".repeat(3_000_000); // wiele razy więcej niż bufor potoku
    assert_eq!(client.echo(3, &long)["content"][0]["text"], long.as_str());
    assert_eq!(client.ask(4, "ping", json!({}))["result"], json!({}));
    assert_eq!(client.ask(5, "nie/ma", json!({}))["error"]["code"], -32601);

    client.raw(b"{nie json");
    assert_eq!(client.hear()["error"]["code"], -32700);
    client.raw(b"{\"jsonrpc\":\"2.0\",\"id\":6,\"method\":\"\xff\"}");
    assert_eq!(client.hear()["error"]["code"], -32700);
    client.raw(
        br#"[{"jsonrpc":"2.0","id":7,"method":"ping"},{"jsonrpc":"2.0","id":8,"method":"ping"}]"#,
    );
    assert_eq!((client.hear()["id"].clone(), client.hear()["id"].clone()), (json!(7), json!(8)));

    let mut own = Program::start("proxy", &pipe, &key);
    own.hello();
    assert_eq!(server.line(), "klient test 1.2 true");
    own.close();
    client.close();
}

#[test]
fn two_clients_and_cancelling() {
    let pipe = pipe("dwoch");
    let server = Program::start("server", &pipe, "");
    server.line();
    let (mut first, mut second) =
        (Program::start("proxy", &pipe, ""), Program::start("proxy", &pipe, ""));
    first.hello();
    second.hello();
    server.line();
    server.line();

    first.send(1, "tools/call", json!({ "name": "wait" }));
    assert_eq!(first.ask(2, "ping", json!({}))["id"], 2);
    assert_eq!(second.ask(3, "ping", json!({}))["id"], 3);
    first.raw(br#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":1}}"#);
    assert_eq!(server.line(), "przerwano");
    assert_eq!(second.echo(4, "teraz ja")["content"][0]["text"], "teraz ja");

    // Zamknięcie klienta w trakcie wywołania też je przerywa.
    first.send(5, "tools/call", json!({ "name": "wait" }));
    first.ask(6, "ping", json!({}));
    first.close();
    assert_eq!(server.line(), "przerwano");
    assert_eq!(second.echo(7, "dalej")["content"][0]["text"], "dalej");
}

#[test]
fn dockyard_starts_later_and_restarts() {
    let pipe = pipe("pozniej");
    let mut client = Program::start("proxy", &pipe, "");
    assert_eq!(client.ask(1, "server/discover", json!({}))["error"]["code"], -32601);
    client.hello();
    assert_eq!(client.ask(2, "tools/list", json!({}))["result"]["tools"], json!([]));
    assert_eq!(client.ask(3, "ping", json!({}))["result"], json!({}));
    let answer = client.echo(4, "halo");
    assert_eq!(answer["isError"], true);
    assert!(answer["content"][0]["text"].as_str().unwrap().contains("uruchom"));

    // Sam zauważa start Dockyard, bo z pustą listą klient niczego by nie wywołał.
    let server = Program::start("server", &pipe, "");
    server.line();
    assert_eq!(client.hear()["method"], "notifications/tools/list_changed");
    assert_eq!(client.ask(5, "tools/list", json!({}))["result"]["tools"][0]["name"], "echo");

    // Dockyard ginie w trakcie wywołania: klient dostaje odpowiedź, a listę narzędzi dalej widzi.
    client.send(6, "tools/call", json!({ "name": "wait" }));
    client.ask(7, "ping", json!({}));
    drop(server);
    let answer = client.hear();
    assert_eq!((&answer["id"], &answer["result"]["isError"]), (&json!(6), &json!(true)));
    assert_eq!(client.ask(8, "tools/list", json!({}))["result"]["tools"][0]["name"], "echo");

    let server = Program::start("server", &pipe, "");
    server.line();
    assert_eq!(client.hear()["method"], "notifications/tools/list_changed");
    assert_eq!(client.echo(9, "znowu")["content"][0]["text"], "znowu");
}

#[test]
fn second_dockyard_cannot_take_the_name() {
    let pipe = pipe("nazwa");
    let first = Program::start("server", &pipe, "");
    first.line();
    let mut second = Program::start("server", &pipe, "");
    assert!(!second.child.wait().unwrap().success());
}

/// Pomiar, nie sprawdzian: `cargo test -p link --release -- --ignored --nocapture`.
#[test]
#[ignore]
fn overhead_of_one_call() {
    let pipe = pipe("pomiar");
    let server = Program::start("server", &pipe, "");
    server.line();
    let mut client = Program::start("proxy", &pipe, "");
    client.hello();
    for size in [10, 1_500_000] {
        let text = "x".repeat(size);
        let mut times: Vec<_> = (1..=200)
            .map(|id| {
                let start = Instant::now();
                client.echo(id, &text);
                start.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        times.sort_by(f64::total_cmp);
        println!("{size} B: mediana {:.3} ms, p95 {:.3} ms", times[100], times[190]);
    }
}
