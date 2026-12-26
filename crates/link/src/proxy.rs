//! Pośrednik `Dockyard.exe --mcp`: stdin/stdout klienta ↔ potok działającego Dockyard.
//!
//! Na `initialize` odpowiada sam, a serwerowi powtarza je przy każdym połączeniu. Dzięki temu
//! klient nie zauważa, że Dockyard wystartował później albo został uruchomiony ponownie.

use crate::{
    protocol::{self, Message, INTERNAL_ERROR, INVALID_PARAMS, INVALID_REQUEST, PARSE_ERROR},
    server, KEY_VAR, PIPE,
};
use agent_api::Output;
use pipe::Pipe;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    env,
    io::{self, BufRead, BufReader, Write},
    sync::{Arc, Mutex, MutexGuard},
    thread,
    time::Duration,
};

/// Numer naszego własnego `initialize`. Odpowiedź na nie nie trafia do klienta.
const HELLO: &str = "dockyard:hello";
fn not_running() -> &'static str {
    words::pick("Dockyard nie jest uruchomiony. Poproś użytkownika, żeby go uruchomił, i spróbuj ponownie.", "Dockyard is not running. Ask the user to start it, and try again.")
}

fn died() -> &'static str {
    words::pick("Dockyard zamknął się w trakcie tego kroku, więc mógł się wykonać tylko częściowo. \
    Sprawdź stan ekranu, zanim go powtórzysz.", "Dockyard closed during this step, so it may have run only partly. \
    Check the state of the screen before you repeat it.")
}

/// Tryb `--mcp`. Wraca, gdy klient zamknie stdin. Program ma się wtedy od razu zakończyć
/// (`std::process::exit`), bo wątki czytające potok jeszcze działają.
pub fn run_proxy() -> i32 {
    run_proxy_to(PIPE)
}

/// Jak `run_proxy`, ale z inną nazwą potoku.
pub fn run_proxy_to(name: &str) -> i32 {
    let proxy = Arc::new(Proxy {
        name: name.into(),
        key: env::var(KEY_VAR).unwrap_or_default(),
        state: Mutex::default(),
    });
    // Klient, który dostał pustą listę narzędzi, sam nic nie wywoła. Trzeba mu dać znać.
    thread::spawn({
        let proxy = proxy.clone();
        move || loop {
            thread::sleep(Duration::from_secs(1));
            proxy.link(&mut proxy.state());
        }
    });

    let mut input = io::stdin().lock();
    let mut line = Vec::new();
    loop {
        line.clear();
        match input.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return 0,
            Ok(_) => proxy.receive(&line),
        }
    }
}

struct Proxy {
    name: String,
    key: String,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// `initialize` klienta z naszym numerem, do powtórzenia serwerowi.
    hello: Option<String>,
    link: Option<Arc<Pipe>>,
    /// Numer połączenia. Po ponownym połączeniu stary wątek sprząta tylko po sobie.
    turn: u64,
    pending: HashMap<String, Pending>,
    /// Ostatnia lista narzędzi. Po zamknięciu Dockyard klient dalej ją widzi.
    tools: Option<Value>,
    /// Klient może mieć nieaktualną listę narzędzi.
    stale: bool,
}

struct Pending {
    id: Value,
    method: String,
    turn: u64,
}

/// Z odpowiedzi serwera wystarcza numer. Reszta to nieraz megabajty obrazu.
#[derive(Deserialize)]
struct Head {
    id: Option<Value>,
}

impl Proxy {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    fn receive(self: &Arc<Self>, line: &[u8]) {
        let Ok(line) = std::str::from_utf8(line) else {
            return emit(&protocol::error(&Value::Null, PARSE_ERROR, "Parse error"));
        };
        let line = line.trim_start_matches('\u{feff}').trim();
        if line.is_empty() {
            return;
        }
        // Paczki komunikatów istnieją tylko w wersji 2025-03-26. Serwer widzi pojedyncze.
        if line.starts_with('[') {
            if let Ok(Value::Array(all)) = serde_json::from_str(line) {
                if !all.is_empty() {
                    return all.iter().for_each(|one| self.handle(&one.to_string()));
                }
            }
        }
        self.handle(line);
    }

    fn handle(self: &Arc<Self>, line: &str) {
        match protocol::parse(line) {
            Ok(Message::Request { id, method, params }) if method == "initialize" => {
                self.initialize(&id, params);
            }
            Ok(Message::Request { id, method, .. }) => self.request(id, method, line),
            Ok(Message::Notification { method, params }) => {
                let mut state = self.state();
                if method == "notifications/cancelled" {
                    state.pending.remove(&params["requestId"].to_string());
                }
                if let Some(link) = &state.link {
                    let _ = send(link, line);
                }
            }
            Ok(Message::Response) => {}
            Err(answer) => emit(&answer),
        }
    }

    fn initialize(self: &Arc<Self>, id: &Value, params: Value) {
        let answer = match protocol::initialize(&params) {
            Ok((_, result)) => {
                let hello =
                    json!({ "jsonrpc": "2.0", "id": HELLO, "method": "initialize", "params": params })
                        .to_string();
                let mut state = self.state();
                if let Some(link) = &state.link {
                    let _ = send(link, &hello); // klient wita się drugi raz
                }
                state.hello = Some(hello);
                self.link(&mut state);
                protocol::reply(id, result)
            }
            Err(why) => protocol::error(id, INVALID_PARAMS, why),
        };
        emit(&answer);
    }

    fn request(self: &Arc<Self>, id: Value, method: String, line: &str) {
        let mut state = self.state();
        // Drugie podejście, gdy Dockyard zniknął, a my dowiadujemy się o tym dopiero przy zapisie.
        for _ in 0..2 {
            self.link(&mut state);
            let Some(link) = state.link.clone() else { break };
            let (key, turn) = (id.to_string(), state.turn);
            let pending = Pending { id: id.clone(), method: method.clone(), turn };
            state.pending.insert(key.clone(), pending);
            if send(&link, line).is_ok() {
                return;
            }
            state.pending.remove(&key);
            state.link = None;
            state.stale = true;
        }
        let answer = match method.as_str() {
            "ping" => protocol::reply(&id, json!({})),
            "tools/list" => {
                state.stale = true;
                protocol::reply(&id, state.known_tools())
            }
            "tools/call" if state.hello.is_none() => {
                protocol::error(&id, INVALID_REQUEST, "Not initialized")
            }
            "tools/call" => protocol::reply(&id, protocol::output(Output::error(not_running()))),
            _ => protocol::unknown_method(&id, &method),
        };
        drop(state);
        emit(&answer);
    }

    /// Łączy się z Dockyard, jeśli to możliwe i potrzebne.
    fn link(self: &Arc<Self>, state: &mut State) {
        let (None, Some(hello)) = (&state.link, &state.hello) else { return };
        let Ok(link) = pipe::connect(&self.name) else { return };
        let start = format!("{}\n{hello}", server::greeting(&self.key));
        if send(&link, &start).is_err() {
            return;
        }
        let link = Arc::new(link);
        state.link = Some(link.clone());
        state.turn += 1;
        let (proxy, turn) = (self.clone(), state.turn);
        thread::spawn(move || proxy.listen(&link, turn));
        if std::mem::take(&mut state.stale) {
            emit(protocol::LIST_CHANGED);
        }
    }

    /// Przekazuje klientowi wszystko, co mówi Dockyard, aż do końca połączenia.
    fn listen(&self, link: &Pipe, turn: u64) {
        let lines = BufReader::with_capacity(64 * 1024, link).lines();
        for line in lines.map_while(Result::ok) {
            if self.wanted(&line) {
                emit(&line);
            }
        }

        let mut state = self.state();
        if state.turn == turn {
            state.link = None;
            state.stale = true;
        }
        let lost: Vec<_> =
            state.pending.extract_if(|_, p| p.turn == turn).map(|(_, p)| p).collect();
        let tools = state.known_tools();
        drop(state);
        for Pending { id, method, .. } in lost {
            emit(&match method.as_str() {
                "ping" => protocol::reply(&id, json!({})),
                "tools/list" => protocol::reply(&id, tools.clone()),
                "tools/call" => protocol::reply(&id, protocol::output(Output::error(died()))),
                _ => protocol::error(&id, INTERNAL_ERROR, "Connection to Dockyard lost"),
            });
        }
    }

    /// Odpowiedzi na anulowane pytania i na nasze powitanie nie idą dalej.
    fn wanted(&self, line: &str) -> bool {
        let Ok(Head { id }) = serde_json::from_str(line) else { return false };
        let Some(id) = id else { return true };
        let mut state = self.state();
        let Some(pending) = state.pending.remove(&id.to_string()) else { return false };
        if pending.method == "tools/list" {
            state.tools =
                serde_json::from_str::<Value>(line).ok().map(|mut all| all["result"].take());
        }
        true
    }
}

impl State {
    fn known_tools(&self) -> Value {
        self.tools.clone().unwrap_or_else(|| protocol::tools(&[]))
    }
}

fn send(link: &Pipe, line: &str) -> io::Result<()> {
    link.write_all(format!("{line}\n").as_bytes())
}

/// Błąd zapisu pomijamy: gdy klient zniknął, zaraz skończy się też stdin.
fn emit(line: &str) {
    let mut out = io::stdout().lock();
    let _ = out.write_all(format!("{line}\n").as_bytes()).and_then(|()| out.flush());
}
