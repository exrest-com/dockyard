//! Serwer MCP w działającym Dockyard: wielu klientów naraz, ale jedna mysz.

use crate::protocol::{self, Client, Message, INVALID_PARAMS, INVALID_REQUEST};
use agent_api::{Host, Output, Toolbox};
use pipe::{Event, Listener, Pipe};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    io::{self, BufRead, BufReader},
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        mpsc::{channel, Receiver, RecvTimeoutError, Sender},
        Arc, Mutex, Weak,
    },
    thread::{self, JoinHandle},
    time::Duration,
};
use windows::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};

type Open = Box<dyn Fn(Client) -> Arc<dyn Host> + Send + Sync>;
type Gate = Box<dyn Fn(&Client) -> Result<(), String> + Send + Sync>;

/// Pierwsza linia od pośrednika. Bez niej serwer nie rozmawia.
pub fn greeting(key: &str) -> String {
    json!({ "dockyard": 1, "key": key }).to_string()
}

/// Działający serwer. Porzucenie go rozłącza klientów i przerywa ich wywołania.
pub struct Server {
    shared: Arc<Shared>,
    clients: Clients,
    stop: Arc<Event>,
    accepting: Option<JoinHandle<()>>,
}

type Clients = Arc<Mutex<Vec<(Weak<Session>, Weak<Pipe>)>>>;

/// Uruchamia serwer. `name` to `link::PIPE`, a w testach dowolna inna nazwa.
/// `open` dostaje każdego nowego klienta i zwraca jego kontakt z człowiekiem.
///
/// `gate` decyduje tuż przed każdym wywołaniem, także tylko czytającym, czy klient może z niego
/// skorzystać. Tekst odmowy dostaje model. Ma odpowiadać od razu, bo wstrzymuje kolejkę.
pub fn serve(name: &str, toolbox: Arc<dyn Toolbox>, open: Open, gate: Gate) -> io::Result<Server> {
    let mut listener = Listener::new(name).map_err(|e| match e.kind() {
        io::ErrorKind::AddrInUse => io::Error::new(e.kind(), words::pick("Agent działa już w innym oknie Dockyard.", "The agent is already running in another Dockyard window.")),
        _ => e,
    })?;
    let stop = Arc::new(Event::new()?);
    let shared = Shared::new(toolbox, open, gate)?;
    let clients = Clients::default();
    let accepting = thread::spawn({
        let (shared, clients, stop) = (shared.clone(), clients.clone(), stop.clone());
        move || {
            while !shared.stopping.load(SeqCst) {
                match listener.accept(&stop) {
                    Ok(pipe) => welcome(&shared, &clients, pipe),
                    // Chwilowy brak zasobów nie może zapętlić wątku na 100% procesora.
                    Err(_) if !shared.stopping.load(SeqCst) => {
                        thread::sleep(Duration::from_millis(50))
                    }
                    Err(_) => {}
                }
            }
        }
    });
    Ok(Server { shared, clients, stop, accepting: Some(accepting) })
}

impl Server {
    /// Sekret dla własnego okna rozmowy, do przekazania w zmiennej `link::KEY_VAR`.
    pub fn key(&self) -> &str {
        &self.shared.key
    }

    /// Zawiadamia klientów, że lista narzędzi się zmieniła.
    pub fn tools_changed(&self) {
        for (session, _) in self.clients.lock().unwrap().iter() {
            if let Some(session) = session.upgrade() {
                if session.guest.lock().unwrap().is_some() {
                    session.send(protocol::LIST_CHANGED.into());
                }
            }
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shared.stopping.store(true, SeqCst);
        self.stop.set();
        if let Some(thread) = self.accepting.take() {
            let _ = thread.join();
        }
        for (_, pipe) in self.clients.lock().unwrap().iter() {
            if let Some(pipe) = pipe.upgrade() {
                pipe.disconnect();
            }
        }
    }
}

fn welcome(shared: &Arc<Shared>, clients: &Clients, pipe: Pipe) {
    let pipe = Arc::new(pipe);
    let (out, lines) = channel();
    let session = Session::new(shared.clone(), out);
    let mut clients = clients.lock().unwrap();
    clients.retain(|(session, _)| session.strong_count() > 0);
    clients.push((Arc::downgrade(&session), Arc::downgrade(&pipe)));

    // Osobny wątek pisze, żeby klient, który nie odbiera, nie zatrzymał pracy pozostałych.
    thread::spawn({
        let pipe = pipe.clone();
        move || write_lines(&pipe, lines)
    });
    thread::spawn(move || {
        read_lines(&pipe, &session);
        session.close();
    });
}

fn write_lines(pipe: &Pipe, lines: Receiver<String>) {
    for mut line in lines {
        line.push('\n');
        if pipe.write_all(line.as_bytes()).is_err() {
            return pipe.disconnect();
        }
    }
}

fn read_lines(pipe: &Pipe, session: &Arc<Session>) {
    let mut lines = BufReader::with_capacity(64 * 1024, pipe).lines();
    let Some(Ok(first)) = lines.next() else { return };
    let Ok(hello) = serde_json::from_str::<Value>(&first) else { return };
    if hello["dockyard"] != 1 {
        return;
    }
    session.own.store(hello["key"] == session.shared.key.as_str(), SeqCst);
    for line in lines.map_while(Result::ok) {
        session.receive(&line);
    }
}

struct Shared {
    toolbox: Arc<dyn Toolbox>,
    open: Open,
    gate: Gate,
    key: String,
    /// Kolejka wywołań, które czymś sterują. Wykonuje je jeden wątek.
    queue: Sender<Call>,
    stopping: AtomicBool,
}

impl Shared {
    fn new(toolbox: Arc<dyn Toolbox>, open: Open, gate: Gate) -> io::Result<Arc<Self>> {
        let mut secret = [0; 32];
        unsafe { BCryptGenRandom(None, &mut secret, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }
            .ok()
            .map_err(io::Error::other)?;
        let key = secret.iter().map(|b| format!("{b:02x}")).collect();
        let (queue, calls) = channel::<Call>();
        thread::spawn(move || calls.into_iter().for_each(Call::run));
        Ok(Arc::new(Self { toolbox, open, gate, key, queue, stopping: AtomicBool::new(false) }))
    }
}

/// Rozmowa z jednym klientem.
struct Session {
    shared: Arc<Shared>,
    own: AtomicBool,
    /// Kto rozmawia i jego kontakt z człowiekiem. Pusty przed `initialize`.
    guest: Mutex<Option<(Client, Arc<dyn Host>)>>,
    /// Trwające wywołania. Po anulowaniu znikają stąd, więc nie dostają już odpowiedzi.
    calls: Mutex<HashMap<String, Arc<AtomicBool>>>,
    out: Sender<String>,
}

impl Session {
    fn new(shared: Arc<Shared>, out: Sender<String>) -> Arc<Self> {
        let (own, guest, calls) = Default::default();
        Arc::new(Self { shared, own, guest, calls, out })
    }

    fn send(&self, line: String) {
        let _ = self.out.send(line);
    }

    /// Nigdy nie czeka na narzędzie, więc `ping` i anulowanie działają w trakcie wywołania.
    fn receive(self: &Arc<Self>, line: &str) {
        match protocol::parse(line) {
            Ok(Message::Request { id, method, params }) => {
                if let Some(answer) = self.answer(&id, &method, params) {
                    self.send(answer);
                }
            }
            Ok(Message::Notification { method, params }) => {
                if method == "notifications/cancelled" {
                    if let Some(call) =
                        self.calls.lock().unwrap().remove(&params["requestId"].to_string())
                    {
                        call.store(true, SeqCst);
                    }
                }
            }
            Ok(Message::Response) => {}
            Err(answer) => self.send(answer),
        }
    }

    /// `None`, gdy odpowiedź przyjdzie później.
    fn answer(self: &Arc<Self>, id: &Value, method: &str, params: Value) -> Option<String> {
        Some(match method {
            "initialize" => match protocol::initialize(&params) {
                Ok((client, result)) => {
                    let client = Client { own: self.own.load(SeqCst), ..client };
                    let host = (self.shared.open)(client.clone());
                    *self.guest.lock().unwrap() = Some((client, host));
                    protocol::reply(id, result)
                }
                Err(why) => protocol::error(id, INVALID_PARAMS, why),
            },
            "ping" => protocol::reply(id, json!({})),
            "tools/list" => protocol::reply(id, protocol::tools(&self.shared.toolbox.tools())),
            "tools/call" => match self.call(id, params) {
                Ok(()) => return None,
                Err((code, why)) => protocol::error(id, code, &why),
            },
            _ => protocol::unknown_method(id, method),
        })
    }

    fn call(self: &Arc<Self>, id: &Value, params: Value) -> Result<(), (i64, String)> {
        let (name, args) = protocol::call(params).map_err(|e| (INVALID_PARAMS, e.into()))?;
        let guest = self.guest.lock().unwrap().clone();
        let (client, host) = guest.ok_or((INVALID_REQUEST, "Not initialized".into()))?;
        let tools = self.shared.toolbox.tools();
        let tool = tools.iter().find(|t| t.name == name);
        let tool = tool.ok_or_else(|| (INVALID_PARAMS, format!("Unknown tool: {name}")))?;

        let cancelled = Arc::new(AtomicBool::new(false));
        let key = id.to_string();
        let mut calls = self.calls.lock().unwrap();
        if calls.contains_key(&key) {
            return Err((INVALID_REQUEST, "Request id already in use".into()));
        }
        calls.insert(key, cancelled.clone());
        drop(calls);

        let host = Guarded { host, cancelled };
        let call = Call { session: self.clone(), client, id: id.clone(), name, args, host, read_only: tool.read_only };
        if tool.read_only {
            thread::spawn(move || call.run());
        } else {
            let _ = self.shared.queue.send(call);
        }
        Ok(())
    }

    /// Klient się rozłączył: nikt już nie czeka na wyniki.
    fn close(&self) {
        for (_, call) in self.calls.lock().unwrap().drain() {
            call.store(true, SeqCst);
        }
    }
}

struct Call {
    session: Arc<Session>,
    client: Client,
    id: Value,
    name: String,
    args: Value,
    host: Guarded,
    read_only: bool,
}

impl Call {
    fn report(&self, on: bool) {
        if !self.read_only || self.client.own {
            self.host.host.working(on);
        }
    }

    fn run(self) {
        // Anulowane jeszcze w kolejce nie może niczego kliknąć.
        if self.host.cancelled.load(SeqCst) {
            return;
        }
        let shared = &self.session.shared;
        // Dopiero teraz, bo w czasie czekania w kolejce użytkownik mógł zmienić zdanie.
        let output = match (shared.gate)(&self.client) {
            Ok(()) => {
                self.report(true);
                let output = shared.toolbox.call(&self.name, &self.args, &self.host);
                self.report(false);
                output
            }
            Err(why) => Output::error(why),
        };
        let wanted = self.session.calls.lock().unwrap().remove(&self.id.to_string()).is_some();
        if wanted {
            self.session.send(protocol::reply(&self.id, protocol::output(output)));
        }
    }
}

/// Dokłada do przycisku Stop przerwanie od klienta.
struct Guarded {
    host: Arc<dyn Host>,
    cancelled: Arc<AtomicBool>,
}

impl Host for Guarded {
    fn step(&self, text: &str) {
        self.host.step(text);
    }

    fn stopped(&self) -> bool {
        self.cancelled.load(SeqCst) || self.host.stopped()
    }

    fn say(&self, text: &str) {
        if !self.stopped() {
            self.host.say(text);
        }
    }

    fn touch(&self, place: [i32; 4]) {
        self.host.touch(place);
    }

    fn confirm(&self, question: &str) -> bool {
        self.ask(question, |host, question, wanted| host.confirm_while(question, wanted))
    }

    fn insist_while(&self, question: &str, wanted: &dyn Fn() -> bool) -> bool {
        wanted() && self.ask(question, |host, question, wanted| host.insist_while(question, wanted))
    }

    fn ours(&self) -> bool {
        self.host.ours()
    }

    fn trusts(&self) -> bool {
        self.host.trusts()
    }
}

impl Guarded {
    /// Pyta z osobnego wątku: pytanie od klienta, którego już nie ma, nie może blokować kolejki.
    fn ask(&self, question: &str, ask: impl FnOnce(&dyn Host, &str, &dyn Fn() -> bool) -> bool + Send + 'static) -> bool {
        if self.stopped() {
            return false;
        }
        let (tell, answer) = channel();
        let (host, question, cancelled) = (self.host.clone(), question.to_owned(), self.cancelled.clone());
        thread::spawn(move || tell.send(ask(&*host, &question, &|| !cancelled.load(SeqCst))));
        loop {
            match answer.recv_timeout(Duration::from_millis(50)) {
                Ok(agreed) => return agreed && !self.stopped(),
                Err(RecvTimeoutError::Timeout) if !self.stopped() => {}
                Err(_) => return false,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent_api::Tool;
    use std::time::Instant;

    const LONG: Duration = Duration::from_secs(5);

    /// `wait` steruje i trwa do przerwania, `look` tylko czyta, `ask` prosi o zgodę.
    #[derive(Default)]
    struct Fake {
        log: Mutex<Vec<String>>,
    }

    impl Toolbox for Fake {
        fn tools(&self) -> Vec<Tool> {
            let tool = |name, read_only| Tool {
                name,
                description: "test",
                schema: json!({ "type": "object" }),
                read_only,
            };
            vec![tool("wait", false), tool("act", false), tool("look", true), tool("ask", false), tool("insist", false)]
        }

        fn call(&self, name: &str, args: &Value, host: &dyn Host) -> Output {
            self.log.lock().unwrap().push(format!("{name}{args}"));
            match name {
                "wait" => {
                    let start = Instant::now();
                    while !host.stopped() && start.elapsed() < LONG {
                        thread::sleep(Duration::from_millis(1));
                    }
                    self.log.lock().unwrap().push(format!("koniec {}", host.stopped()));
                    Output::text("koniec")
                }
                "ask" => Output::text(format!("zgoda: {}", host.confirm("Usunąć?"))),
                "insist" => Output::text(format!("nasz: {}, ufa: {}, zgoda: {}", host.ours(), host.trusts(), host.insist("Wyłączyć?"))),
                _ => Output::text(format!("{name} {args}")),
            }
        }
    }

    impl Fake {
        fn until(&self, entry: &str) {
            let start = Instant::now();
            while !self.log.lock().unwrap().iter().any(|e| e == entry) {
                assert!(start.elapsed() < LONG, "brak „{entry}” w {:?}", self.log.lock().unwrap());
                thread::sleep(Duration::from_millis(1));
            }
        }
    }

    /// `None` oznacza człowieka, który nie odpowiada na pytanie.
    struct Person(Option<bool>);

    impl Host for Person {
        fn step(&self, _: &str) {}
        fn stopped(&self) -> bool {
            false
        }
        fn confirm(&self, _: &str) -> bool {
            self.0.unwrap_or_else(|| {
                thread::sleep(LONG * 2);
                true
            })
        }
    }

    struct Talk {
        session: Arc<Session>,
        lines: Receiver<String>,
    }

    impl Talk {
        fn say(&self, line: Value) {
            self.session.receive(&line.to_string());
        }

        fn ask(&self, id: i64, method: &str, params: Value) {
            self.say(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        }

        fn call(&self, id: i64, tool: &str) {
            self.ask(id, "tools/call", json!({ "name": tool, "arguments": { "n": id } }));
        }

        fn cancel(&self, id: i64) {
            let params = json!({ "requestId": id });
            self.say(
                json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": params }),
            );
        }

        fn hear(&self) -> Value {
            serde_json::from_str(&self.lines.recv_timeout(LONG).unwrap()).unwrap()
        }

        fn silent(&self) -> bool {
            self.lines.recv_timeout(Duration::from_millis(100)).is_err()
        }
    }

    fn shared(answer: Option<bool>) -> (Arc<Fake>, Arc<Shared>) {
        let fake = Arc::new(Fake::default());
        let open: Open = Box::new(move |_| Arc::new(Person(answer)));
        (fake.clone(), Shared::new(fake, open, Box::new(|_| Ok(()))).unwrap())
    }

    fn talk(shared: &Arc<Shared>) -> Talk {
        let (out, lines) = channel();
        let talk = Talk { session: Session::new(shared.clone(), out), lines };
        talk.ask(0, "initialize", json!({ "protocolVersion": "2025-11-25" }));
        assert_eq!(talk.hear()["result"]["serverInfo"]["name"], "dockyard");
        talk
    }

    #[test]
    fn tools_are_listed_and_called() {
        let (_, shared) = shared(None);
        let talk = talk(&shared);
        talk.ask(1, "tools/list", json!({}));
        let tools = talk.hear()["result"]["tools"].clone();
        assert_eq!(tools[0]["name"], "wait");
        assert_eq!(tools[0]["annotations"]["readOnlyHint"], false);
        assert_eq!(tools[2]["annotations"]["readOnlyHint"], true);
        assert_eq!(tools[0]["inputSchema"]["type"], "object");

        talk.call(2, "act");
        let answer = talk.hear();
        assert_eq!(answer["id"], 2);
        assert_eq!(answer["result"]["content"][0]["text"], r#"act {"n":2}"#);
    }

    #[test]
    fn wrong_requests_get_errors() {
        let (fake, shared) = shared(None);
        let (out, lines) = channel();
        let fresh = Talk { session: Session::new(shared.clone(), out), lines };
        fresh.call(1, "act");
        assert_eq!(fresh.hear()["error"]["code"], INVALID_REQUEST);
        fresh.ask(2, "server/discover", json!({}));
        assert_eq!(fresh.hear()["error"]["code"], protocol::METHOD_NOT_FOUND);

        let talk = talk(&shared);
        talk.call(3, "nie ma");
        assert_eq!(talk.hear()["error"]["code"], INVALID_PARAMS);
        talk.ask(4, "tools/call", json!({ "arguments": {} }));
        assert_eq!(talk.hear()["error"]["code"], INVALID_PARAMS);
        talk.say(json!({ "jsonrpc": "2.0", "method": "tools/call", "params": { "name": "act" } }));
        assert!(talk.silent()); // powiadomienie niczego nie wykonuje
        assert!(fake.log.lock().unwrap().is_empty());
    }

    #[test]
    fn ping_and_reading_do_not_wait_for_running_call() {
        let (fake, shared) = shared(None);
        let (first, second) = (talk(&shared), talk(&shared));
        first.call(1, "wait");
        fake.until(r#"wait{"n":1}"#);
        first.ask(2, "ping", json!({}));
        assert_eq!(first.hear()["id"], 2);
        first.ask(3, "tools/list", json!({}));
        assert_eq!(first.hear()["id"], 3);
        second.call(4, "look");
        assert_eq!(second.hear()["id"], 4);
        first.cancel(1);
    }

    #[test]
    fn cancelled_call_stops_and_stays_silent() {
        let (fake, shared) = shared(None);
        let talk = talk(&shared);
        talk.call(1, "wait");
        fake.until(r#"wait{"n":1}"#);
        talk.cancel(1);
        fake.until("koniec true");
        assert!(talk.silent());
        talk.cancel(1); // spóźnione anulowanie niczego nie psuje
        talk.call(1, "act");
        assert_eq!(talk.hear()["id"], 1);
    }

    #[test]
    fn steering_calls_go_one_by_one_even_from_two_clients() {
        let (fake, shared) = shared(None);
        let (first, second) = (talk(&shared), talk(&shared));
        first.call(1, "wait");
        fake.until(r#"wait{"n":1}"#);
        second.call(2, "act");
        second.call(3, "act");
        second.cancel(2);
        assert!(second.silent());
        first.cancel(1);
        assert_eq!(second.hear()["id"], 3);
        let log = fake.log.lock().unwrap().clone();
        assert_eq!(log, [r#"wait{"n":1}"#, "koniec true", r#"act{"n":3}"#]);
    }

    #[test]
    fn lost_client_stops_its_calls() {
        let (fake, shared) = shared(None);
        let talk = talk(&shared);
        talk.call(1, "wait");
        fake.until(r#"wait{"n":1}"#);
        talk.session.close();
        fake.until("koniec true");
    }

    #[test]
    fn unanswered_question_does_not_block_queue_after_cancel() {
        let (fake, shared) = shared(None);
        let talk = talk(&shared);
        talk.call(1, "ask");
        fake.until(r#"ask{"n":1}"#);
        talk.cancel(1);
        talk.call(2, "act");
        assert_eq!(talk.hear()["id"], 2);
    }

    #[test]
    fn answer_to_question_reaches_tool() {
        for agreed in [true, false] {
            let (_, shared) = shared(Some(agreed));
            let talk = talk(&shared);
            talk.call(1, "ask");
            assert_eq!(talk.hear()["result"]["content"][0]["text"], format!("zgoda: {agreed}"));
        }
    }

    /// Bez tego narzędzia w środku nie wiedziałyby, że woła je obcy program, albo nie mogłyby zapytać na pewno.
    #[test]
    fn insisting_and_whose_call_it_is_pass_through() {
        struct Boss(bool);
        impl Host for Boss {
            fn step(&self, _: &str) {}
            fn stopped(&self) -> bool {
                false
            }
            fn confirm(&self, _: &str) -> bool {
                panic!("zwykłe pytanie zamiast pewnego")
            }
            fn insist_while(&self, _: &str, wanted: &dyn Fn() -> bool) -> bool {
                wanted() && self.0
            }
            fn ours(&self) -> bool {
                self.0
            }
            fn trusts(&self) -> bool {
                self.0
            }
        }
        for (open, seen) in [
            (Box::new(|_| Arc::new(Boss(true)) as Arc<dyn Host>) as Open, "nasz: true, ufa: true, zgoda: true"),
            (Box::new(|_| Arc::new(Boss(false)) as Arc<dyn Host>) as Open, "nasz: false, ufa: false, zgoda: false"),
            // Kto nic o tym nie wie, jest obcy i niczego nie dostaje.
            (Box::new(|_| Arc::new(Person(Some(true))) as Arc<dyn Host>) as Open, "nasz: false, ufa: false, zgoda: false"),
        ] {
            let shared = Shared::new(Arc::new(Fake::default()), open, Box::new(|_| Ok(()))).unwrap();
            let talk = talk(&shared);
            talk.call(1, "insist");
            assert_eq!(talk.hear()["result"]["content"][0]["text"], seen);
        }
    }

    #[test]
    fn gate_is_asked_right_before_every_call() {
        let fake = Arc::new(Fake::default());
        let allowed = Arc::new(AtomicBool::new(false));
        let asked = Arc::new(Mutex::new(Vec::new()));
        let gate: Gate = Box::new({
            let (allowed, asked) = (allowed.clone(), asked.clone());
            move |client| {
                asked.lock().unwrap().push(client.clone());
                allowed.load(SeqCst).then_some(()).ok_or("Bez zgody".into())
            }
        });
        let open: Open = Box::new(|_| Arc::new(Person(None)));
        let shared = Shared::new(fake.clone(), open, gate).unwrap();
        let (out, lines) = channel();
        let talk = Talk { session: Session::new(shared, out), lines };
        talk.session.own.store(true, SeqCst);
        let info = json!({ "name": "okno", "version": "3" });
        talk.ask(0, "initialize", json!({ "protocolVersion": "2025-11-25", "clientInfo": info }));
        talk.hear();

        let refused = |answer: Value| {
            assert_eq!(answer["result"]["isError"], true, "{answer}");
            assert_eq!(answer["result"]["content"][0]["text"], "Bez zgody");
        };
        for (id, tool) in [(1, "look"), (2, "act")] {
            talk.call(id, tool);
            refused(talk.hear());
        }
        assert!(fake.log.lock().unwrap().is_empty());
        // Własne okno też przechodzi przez bramkę.
        let own = Client { name: "okno".into(), version: "3".into(), own: true };
        assert_eq!(*asked.lock().unwrap(), [own.clone(), own]);

        allowed.store(true, SeqCst);
        talk.call(3, "wait");
        fake.until(r#"wait{"n":3}"#);
        talk.call(4, "act"); // czeka w kolejce, a zgoda w tym czasie znika
        allowed.store(false, SeqCst);
        talk.cancel(3);
        refused(talk.hear());
        assert!(!fake.log.lock().unwrap().iter().any(|e| e.starts_with("act")));
    }

    #[test]
    fn dropped_server_stops_calls_and_disconnects() {
        let name = format!("dockyard-test-koniec-{}", std::process::id());
        let fake = Arc::new(Fake::default());
        let start = || {
            let open: Open = Box::new(|_| Arc::new(Person(None)));
            serve(&name, fake.clone(), open, Box::new(|_| Ok(()))).unwrap()
        };
        let server = start();
        let pipe = pipe::connect(&name).unwrap();
        let mut lines = BufReader::new(&pipe).lines();
        let say = |line: Value| pipe.write_all(format!("{line}\n").as_bytes()).unwrap();
        say(serde_json::from_str(&greeting("zły klucz")).unwrap());
        let params = json!({ "protocolVersion": "2025-11-25" });
        say(json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": params }));
        lines.next().unwrap().unwrap();
        server.tools_changed();
        assert_eq!(lines.next().unwrap().unwrap(), protocol::LIST_CHANGED);

        let params = json!({ "name": "wait" });
        say(json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": params }));
        fake.until("wait{}");
        drop(server);
        assert!(lines.next().is_none());
        fake.until("koniec true");
        start(); // wyłączenie i włączenie agenta działa, choć klient jeszcze trzyma stary potok
    }
}
