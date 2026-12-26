//! Przebieg pracy z jednym procesem Codexa: rozgrzanie wątku, sprawdzenie zabezpieczeń i rozmowy.
//! Sama logika, bez procesu i zegara: [`Session`] mówi, co zrobić ([`Do`]), a robi to [`crate::live`].

use crate::{
    prompts::{FROM_PROGRAM, HELPER_SAYS, PLAY},
    protocol::{self, text, Message},
    settings::{self, Tools},
    trouble::{self, Trouble},
    Event, Setup,
};
use serde_json::{json, Value};
use std::{collections::HashMap, mem, sync::Arc};
use words::{pick, say};

#[derive(Debug, PartialEq)]
pub enum Do {
    Write(String),
    Emit(Event),
    /// Proces do niczego się już nie nadaje.
    Quit,
}

/// Na co jest odpowiedź.
enum Ask {
    Hello,
    Features,
    Config,
    Account,
    Thread,
    Tools,
    /// Początek rozmowy o tym numerze.
    Talk(u64),
    /// Zlecenie napisanego zadania w rozmowie o tym numerze.
    Turn(u64),
    /// Nieistotna, np. potwierdzenie przerwania.
    Other,
}

/// Wątek Codexa. Każda rozmowa dostaje świeży.
enum Thread {
    /// Nie ma go jeszcze albo dopiero powstaje.
    None,
    /// Czeka na listę narzędzi.
    Checked(String),
    Ready(String),
}

#[derive(PartialEq)]
enum Stage {
    /// Oferta czeka na rozgrzany wątek.
    Waiting(String),
    Dialing,
    Talking,
}

struct Call {
    number: u64,
    stage: Stage,
    answered: bool,
    memory: String,
    /// Rola i tekst tego, co napisano, zanim rozmowa się zaczęła.
    early: Vec<(&'static str, String)>,
    heard: String,
    said: String,
    /// Napisane polecenie, po którym nic nie usłyszano i którego Codex jeszcze nie dostał,
    /// patrz [`Session::hand_over`].
    written: Option<String>,
    /// Ostatnie słowa człowieka i te, które były ostatnie, gdy coś napisał.
    last: String,
    before: String,
    /// Zadanie, które Codex zaraz sam zacznie, a które trzeba przerwać, i to, co pójdzie w jego miejsce.
    replace: Option<Option<String>>,
    turn: Option<String>,
    /// Zleciliśmy zadanie, które jeszcze nie ruszyło.
    starting: bool,
    /// Czy ostatnio powiedzieliśmy, że trwa praca.
    working: bool,
    /// O co chodzi w trwającym zadaniu, czy pomocnik czegoś już próbował i co odpowiedział.
    task: String,
    tried: bool,
    answer: String,
    /// Dockyard wziął już coś z tej prośby na siebie, więc nie bierze tego drugi raz.
    claimed: bool,
    /// Człowiek zatrzymał pracę i jeszcze nic nowego nie powiedział: zadanie, które dopiero rusza,
    /// też ma zostać przerwane.
    stopped: bool,
}

pub struct Session {
    setup: Arc<Setup>,
    counter: u64,
    asked: HashMap<u64, Ask>,
    /// Funkcje do wyłączenia i serwery użytkownika, gdy już je znamy.
    features: Option<Vec<String>>,
    servers: Option<Vec<String>>,
    signed_out: bool,
    /// Kiedy odnowi się wyczerpany limit.
    resets: Option<u64>,
    /// Nazwa naszego serwera MCP w tym procesie.
    ours: String,
    tools: Vec<Value>,
    thread: Thread,
    call: Option<Call>,
    todo: Vec<Do>,
}

impl Session {
    pub fn new(setup: Arc<Setup>) -> Self {
        let mut session = Session {
            setup,
            counter: 0,
            asked: HashMap::new(),
            features: None,
            servers: None,
            signed_out: false,
            resets: None,
            ours: String::new(),
            tools: Vec::new(),
            thread: Thread::None,
            call: None,
            todo: Vec::new(),
        };
        let id = session.expect(Ask::Hello);
        session.write(protocol::hello(id));
        session
    }

    /// Rzeczy do zrobienia, po kolei.
    pub fn todo(&mut self) -> Vec<Do> {
        mem::take(&mut self.todo)
    }

    /* ---- polecenia ---- */

    /// Zwraca numer rozmowy, patrz [`Session::overdue`]. Trwającą rozmowę zastępuje nową, bez `Closed`.
    pub fn connect(&mut self, offer: &str, memory: &str) -> u64 {
        if let Some(old) = self.call.take() {
            self.leave(old);
        }
        self.counter += 1;
        let number = self.counter;
        self.call = Some(Call {
            number,
            stage: Stage::Waiting(offer.to_owned()),
            answered: false,
            memory: memory.to_owned(),
            early: Vec::new(),
            heard: String::new(),
            said: String::new(),
            written: None,
            last: String::new(),
            before: String::new(),
            replace: None,
            turn: None,
            starting: false,
            working: false,
            task: String::new(),
            tried: false,
            answer: String::new(),
            claimed: false,
            stopped: false,
        });
        self.dial();
        number
    }

    pub fn signed_out(&self) -> bool {
        self.signed_out
    }

    pub fn write_as_owner(&mut self, text: &str) -> Result<(), String> {
        self.append("user", text.to_owned())?;
        self.call.iter_mut().for_each(|call| {
            (call.written, call.stopped) = (Some(text.to_owned()), false);
            call.before.clone_from(&call.last);
        });
        Ok(())
    }

    pub fn hint(&mut self, text: &str) -> Result<(), String> {
        self.append("developer", format!("{FROM_PROGRAM} {text}"))
    }

    pub fn interrupt(&mut self) {
        let Some(call) = &mut self.call else { return };
        call.stopped = true;
        // Zadanie do przerwania zostaje do przerwania, ale nic go już nie zastąpi.
        call.replace = call.replace.take().map(|_| None);
        let turn = call.turn.clone();
        if let (Some(turn), Some(thread)) = (turn, self.current().map(str::to_owned)) {
            self.cancel(&thread, &turn);
        }
    }

    /// Człowiek znowu coś powiedział, więc następne zadanie może się wykonać.
    pub fn resume(&mut self) {
        self.call.iter_mut().for_each(|call| call.stopped = false);
    }

    fn cancel(&mut self, thread: &str, turn: &str) {
        self.ask(Ask::Other, "turn/interrupt", json!({ "threadId": thread, "turnId": turn }));
    }

    pub fn hang_up(&mut self) {
        if let Some(call) = self.call.take() {
            self.leave(call);
            self.emit(Event::Closed);
        }
    }

    /// Rozmowa o tym numerze miała się już zacząć. Milczący proces wymieniamy.
    pub fn overdue(&mut self, number: u64) {
        if self.call.as_ref().is_some_and(|call| call.number == number && !call.answered) {
            self.give_up(Trouble::new(trouble::offline()));
        }
    }

    /// Proces się skończył; `complaint` to ostatni błąd z jego dziennika.
    pub fn exited(&mut self, complaint: &str) {
        // Tylko zanim się przedstawił, dziennik mówi, czego nie zrozumiał.
        let refused = self.features.is_none() && !complaint.is_empty();
        self.give_up(match refused {
            true => trouble::explain(&Value::Null, complaint, None),
            false => Trouble::new(trouble::lost()),
        });
    }

    /* ---- wiadomości od Codexa ---- */

    pub fn take(&mut self, line: &str) {
        match protocol::parse(line) {
            Some(Message::Reply { id, result }) => {
                if let Some(ask) = self.asked.remove(&id) {
                    self.reply(ask, result);
                }
            }
            Some(Message::Request { id, method }) => self.write(protocol::refuse(&id, &method)),
            Some(Message::Notice { method, params }) => self.notice(&method, &params),
            None => {}
        }
    }

    fn reply(&mut self, ask: Ask, result: Result<Value, String>) {
        let value = match (result, &ask) {
            (Ok(value), _) => value,
            // Brak sieci w chwili pytania o konto niczego nie przesądza, powie to sama rozmowa.
            (Err(_), Ask::Account | Ask::Other) => return,
            (Err(reason), Ask::Turn(number)) => return self.turn_refused(*number, &reason),
            (Err(reason), Ask::Talk(number)) => {
                if self.call.as_ref().is_some_and(|call| call.number == *number) {
                    self.fail(trouble::explain(&Value::Null, &reason, self.resets));
                }
                return;
            }
            (Err(reason), _) => return self.give_up(trouble::explain(&Value::Null, &reason, None)),
        };
        match ask {
            Ask::Hello => {
                self.write(protocol::hello_done());
                self.ask(Ask::Features, "experimentalFeature/list", json!({ "limit": 1000 }));
                self.ask(Ask::Config, "config/read", json!({ "cwd": self.setup.dir }));
                self.ask(Ask::Account, "account/read", json!({ "refreshToken": false }));
            }
            // Niepełna lista funkcji oznaczałaby niepełną blokadę.
            Ask::Features if value["data"].as_array().is_none_or(Vec::is_empty) || value["nextCursor"].is_string() => {
                self.give_up(Trouble::new(trouble::outdated()));
            }
            Ask::Features => {
                self.features = Some(settings::unwanted(&value));
                self.warm_up();
            }
            Ask::Config => {
                let servers = settings::servers(&value);
                self.ours = settings::our_name(&servers);
                self.servers = Some(servers);
                self.warm_up();
            }
            Ask::Account => {
                // Konto, którego nie ma, albo klucz API: rozmowa działa tylko z ChatGPT.
                self.signed_out = value["account"]["type"] != "chatgpt";
                if self.signed_out && self.call.is_some() {
                    self.fail(Trouble::sign_in());
                }
            }
            Ask::Thread => match value["thread"]["id"].as_str() {
                Some(id) => {
                    self.thread = Thread::Checked(id.to_owned());
                    self.tools.clear();
                    self.list_tools(id, Value::Null);
                }
                None => self.give_up(Trouble::new(trouble::outdated())),
            },
            Ask::Tools => self.check_tools(value),
            Ask::Talk(_) | Ask::Turn(_) | Ask::Other => {}
        }
    }

    fn notice(&mut self, method: &str, params: &Value) {
        if method == "account/rateLimits/updated" {
            let limits = &params["rateLimits"];
            self.resets = trouble::resets(limits).or(self.resets);
            if let (Some(resets), true) = (trouble::exhausted(limits), self.call.is_some()) {
                self.fail(Trouble::new(trouble::limit(resets)));
            }
            return;
        }
        // Zadanie, które rusza poza rozmową (np. zlecone tuż przed rozłączeniem), od razu przerywamy.
        let talking = self.call.as_ref().is_some_and(|call| !matches!(call.stage, Stage::Waiting(_)));
        let ours = self.current().is_some_and(|thread| params["threadId"] == thread);
        if method == "turn/started" && !(talking && ours) {
            let (thread, turn) = (text(&params["threadId"]).to_owned(), text(&params["turn"]["id"]).to_owned());
            return self.cancel(&thread, &turn);
        }
        // Spóźnione wieści z poprzedniej rozmowy.
        if self.current().is_none_or(|thread| params["threadId"] != thread) {
            return;
        }
        let Some(call) = self.call.as_mut().filter(|call| !matches!(call.stage, Stage::Waiting(_))) else { return };
        match method {
            "thread/realtime/sdp" => {
                call.answered = true;
                self.emit(Event::Answer { sdp: text(&params["sdp"]).to_owned() });
            }
            "thread/realtime/started" => {
                call.stage = Stage::Talking;
                for (role, text) in mem::take(&mut call.early) {
                    self.send(role, text);
                }
            }
            "thread/realtime/transcript/delta" => {
                let words = call.words(&params["role"]);
                words.push_str(text(&params["delta"]));
                let text = tidy(words);
                call.remember(&params["role"], &text);
                call.forget_written(&params["role"], &text);
                self.transcript(&params["role"], text, false);
            }
            "thread/realtime/transcript/done" => {
                let pieces = mem::take(call.words(&params["role"]));
                let text = tidy(better(&pieces, text(&params["text"])));
                call.remember(&params["role"], &text);
                call.forget_written(&params["role"], &text);
                self.transcript(&params["role"], text, true);
            }
            "thread/realtime/error" => {
                let trouble = trouble::explain(&Value::Null, text(&params["message"]), self.resets);
                self.fail(trouble);
            }
            "thread/realtime/closed" => match text(&params["reason"]) {
                "" | "requested" => self.hang_up(),
                _ => self.fail(Trouble::new(trouble::broken())),
            },
            "thread/realtime/itemAdded" if params["item"]["type"] == "handoff_request" => {
                self.hand_over(text(&params["item"]["input_transcript"]));
            }
            "turn/started" => {
                let turn = text(&params["turn"]["id"]).to_owned();
                // Przerwane bez następcy w ogóle nie liczy się jako praca.
                let silent = matches!(call.replace, Some(None));
                let stopped = call.stopped || call.replace.is_some();
                (call.starting, call.tried, call.answer) = (false, false, String::new());
                call.turn = Some(turn.clone());
                if !silent {
                    self.working(true);
                }
                if let (true, Some(thread)) = (stopped, self.current().map(str::to_owned)) {
                    self.cancel(&thread, &turn);
                }
            }
            "turn/completed" => {
                let running = call.turn.take().is_some();
                match running.then(|| call.replace.take()).flatten() {
                    Some(Some(next)) => return self.start_turn(&next), // praca trwa dalej, już z właściwą prośbą
                    Some(None) => return self.working(false),
                    None => {}
                }
                let (task, answer) = (mem::take(&mut call.task), mem::take(&mut call.answer));
                let status = text(&params["turn"]["status"]);
                let (tried, claimed, stopped) = (call.tried, call.claimed, call.stopped);
                let mut next = None;
                if status == "completed" && !stopped {
                    // Prośbę oddaną słowem PLAY bierzemy zawsze, a zgadujemy z odmowy tylko, gdy nie było prób.
                    let ours = !claimed && (!tried || answer.lines().any(is_play));
                    let own = ours.then(|| (self.setup.own)(&task, Some(&answer))).flatten();
                    if let Some(claim) = own {
                        self.call.iter_mut().for_each(|call| call.claimed = true);
                        self.emit(Event::Own(claim.task));
                        next = claim.rest.filter(|_| !tried);
                    } else {
                        self.report(&answer, claimed);
                    }
                }
                match next {
                    Some(next) => self.start_turn(&next),
                    None => self.working(false),
                }
                if status == "failed" && !stopped {
                    self.failed_task(&params["turn"]["error"]);
                }
            }
            "item/started" => {
                call.tried |= params["item"]["type"] == "mcpToolCall";
                self.item(&params["item"]);
            }
            "item/completed" if params["item"]["type"] == "agentMessage" => {
                text(&params["item"]["text"]).clone_into(&mut call.answer);
            }
            _ => {}
        }
    }

    /// Model głosowy zleca zadanie. Codex sam dostaje tylko słowa usłyszane: po napisanym poleceniu
    /// prośba jest pusta albo, co gorsza, powtarza to, co ktoś powiedział wcześniej.
    fn hand_over(&mut self, heard: &str) {
        let Some(call) = self.call.as_mut() else { return };
        // Tu też bywają odstępy w środku słów, a kawałki tej wypowiedzi już przyszły.
        let pieces = if call.heard.is_empty() { &call.last } else { &call.heard };
        let heard = if plain(pieces) == plain(heard) { &tidy(pieces) } else { heard };
        // Inne słowa niż te sprzed napisania to nowa prośba, powiedziana: napisana jej nie zastępuje.
        let written = call.written.take().filter(|_| plain(heard).is_empty() || same(heard, &call.before));
        let task = written.clone().unwrap_or_else(|| tidy(heard));
        // Z usłyszaną prośbą Codex sam zaczyna zadanie, chyba że jakieś już trwa: wtedy ona do niego dochodzi.
        let running = call.turn.is_some() || call.starting;
        let starts = !plain(heard).is_empty() && !running;
        let own = (!call.stopped).then(|| (self.setup.own)(&task, None)).flatten();
        let next = match &own {
            Some(claim) => claim.rest.clone(),
            None => written,
        };
        call.claimed = own.is_some() || (running && call.claimed);
        // Trwające zadanie dalej dotyczy tego, co wcześniej, gdy nową prośbę bierzemy w całości.
        if own.is_none() || next.is_some() {
            call.task = next.clone().unwrap_or(task);
        }
        if starts && (own.is_some() || next.is_some()) {
            call.replace = Some(next);
        } else if let Some(next) = next {
            self.start_turn(&next);
        }
        if let Some(claim) = own {
            self.emit(Event::Own(claim.task));
        }
    }

    /// Wynik zadania dla głosu. Sam Codex wysyłałby go po kawałku, więc i odmowę, którą da się naprawić.
    fn report(&mut self, answer: &str, claimed: bool) {
        // Pomocnik cytuje czasem to, co widział, a nic z tego nie może udawać osobnej wiadomości od programu.
        let lines = answer.lines().filter(|line| !is_play(line)).collect::<Vec<_>>().join(" ").replace(['[', ']'], " ");
        let answer: String = tidy(&lines).chars().take(LONGEST).collect();
        let _ = match answer.is_empty() {
            false => self.append("developer", format!("{HELPER_SAYS} {answer}")),
            true if claimed => Ok(()), // o muzyce powie Dockyard
            true => self.hint(pick("Zadanie się zakończyło, ale pomocnik nie powiedział, co zrobił.", "The task has ended, but the helper did not say what it did.")),
        };
    }

    fn start_turn(&mut self, task: &str) {
        let Some(call) = self.call.as_mut() else { return };
        task.clone_into(&mut call.task);
        call.starting = true;
        let number = call.number;
        if let Some(thread) = self.current() {
            let text = settings::delegation(task);
            let params = json!({ "threadId": thread, "input": [{ "type": "text", "text": text }] });
            self.ask(Ask::Turn(number), "turn/start", params);
        }
    }

    /// Codex nie przyjął zadania. Po przerwaniu nieaktualnego „pracuje” zostałoby na zawsze.
    fn turn_refused(&mut self, number: u64, reason: &str) {
        let Some(call) = self.call.as_mut().filter(|call| call.number == number) else { return };
        call.starting = false;
        if call.turn.is_none() {
            self.working(false);
        }
        self.failed_task(&json!({ "message": reason }));
    }

    fn item(&mut self, item: &Value) {
        if settings::forbidden(item, &self.ours) {
            let what = [&item["tool"], &item["type"]].map(text).into_iter().find(|name| !name.is_empty());
            return self.give_up(Trouble::new(trouble::foreign(what.unwrap_or("?"))));
        }
        if item["type"] == "mcpToolCall" {
            self.emit(Event::Tool { name: text(&item["tool"]).to_owned(), input: item["arguments"].clone() });
        }
    }

    /// Model głosowy sam się o tym nie dowie i czekałby w ciszy.
    fn failed_task(&mut self, error: &Value) {
        let trouble = trouble::explain(&error["codexErrorInfo"], text(&error["message"]), self.resets);
        if trouble.fatal {
            return self.fail(trouble);
        }
        let _ = self.hint(&say!("Zadanie się nie udało. {}", "The task failed. {}", trouble.message));
    }

    fn transcript(&mut self, role: &Value, text: String, done: bool) {
        if text.is_empty() {
            return;
        }
        match protocol::text(role) {
            "user" => self.emit(Event::Heard { text, done }),
            "assistant" => self.emit(Event::Said { text, done }),
            _ => {}
        }
    }

    /* ---- rozgrzewanie ---- */

    fn warm_up(&mut self) {
        if let (Some(features), Some(servers)) = (&self.features, &self.servers) {
            let params = settings::thread(&self.setup, &self.ours, features, servers);
            self.ask(Ask::Thread, "thread/start", params);
        }
    }

    fn list_tools(&mut self, thread: &str, cursor: Value) {
        let params = json!({ "threadId": thread, "detail": "toolsAndAuthOnly", "cursor": cursor });
        self.ask(Ask::Tools, "mcpServerStatus/list", params);
    }

    /// Dopiero wątek z samymi narzędziami Dockyard nadaje się do rozmowy.
    fn check_tools(&mut self, mut page: Value) {
        let Thread::Checked(thread) = &self.thread else { return };
        let thread = thread.clone();
        // Przez `get_mut`, bo `page["data"]` wywraca program, gdy odpowiedź nie jest obiektem.
        if let Some(Value::Array(servers)) = page.get_mut("data").map(Value::take) {
            self.tools.extend(servers);
        }
        if page["nextCursor"].is_string() {
            return self.list_tools(&thread, page["nextCursor"].take());
        }
        match settings::check(&self.tools, &self.ours) {
            Tools::Ours => {
                self.thread = Thread::Ready(thread);
                self.dial();
            }
            Tools::Missing => self.give_up(Trouble::new(trouble::no_tools())),
            Tools::Foreign(name) => self.give_up(Trouble::new(trouble::foreign(&name))),
        }
    }

    /// Zaczyna czekającą rozmowę, jeśli wątek jest gotowy.
    fn dial(&mut self) {
        let (Thread::Ready(thread), Some(call)) = (&self.thread, &mut self.call) else { return };
        let Stage::Waiting(offer) = &call.stage else { return };
        let params = settings::talk(thread, &self.setup.voice, offer, &call.memory);
        call.stage = Stage::Dialing;
        let number = call.number;
        self.ask(Ask::Talk(number), "thread/realtime/start", params);
    }

    /* ---- koniec ---- */

    fn fail(&mut self, trouble: Trouble) {
        let Some(call) = self.call.take() else { return };
        // Po zalogowaniu potrzebny jest proces, który przeczyta konto od nowa.
        match trouble.login {
            true => self.todo.push(Do::Quit),
            false => self.leave(call),
        }
        self.emit(Event::Error { message: trouble.message, login: trouble.login });
    }

    /// Kłopot z samym procesem. Bez rozmowy nikt o niego nie pytał: następna spróbuje od nowa.
    fn give_up(&mut self, trouble: Trouble) {
        self.todo.push(Do::Quit);
        if self.call.take().is_some() {
            self.emit(Event::Error { message: trouble.message, login: trouble.login });
        }
    }

    /// Porzuca wątek zakończonej rozmowy, razem z zadaniem, i od razu rozgrzewa następny.
    fn leave(&mut self, call: Call) {
        if matches!(call.stage, Stage::Waiting(_)) {
            return;
        }
        let Some(thread) = self.current().map(str::to_owned) else { return };
        if let Some(turn) = call.turn {
            self.ask(Ask::Other, "turn/interrupt", json!({ "threadId": thread, "turnId": turn }));
        }
        if call.working {
            self.emit(Event::Working(false));
        }
        self.ask(Ask::Other, "thread/realtime/stop", json!({ "threadId": thread }));
        self.ask(Ask::Other, "thread/unsubscribe", json!({ "threadId": thread }));
        self.thread = Thread::None;
        self.warm_up();
    }

    /* ---- drobiazgi ---- */

    fn working(&mut self, on: bool) {
        let changed = self.call.as_mut().is_some_and(|call| std::mem::replace(&mut call.working, on) != on);
        if changed {
            self.emit(Event::Working(on));
        }
    }

    fn append(&mut self, role: &'static str, text: String) -> Result<(), String> {
        let call = self.call.as_mut().ok_or_else(trouble::no_talk)?;
        match call.stage {
            Stage::Talking => self.send(role, text),
            _ => call.early.push((role, text)),
        }
        Ok(())
    }

    fn send(&mut self, role: &str, text: String) {
        if let Some(thread) = self.current() {
            let params = json!({ "threadId": thread, "role": role, "text": text });
            self.ask(Ask::Other, "thread/realtime/appendText", params);
        }
    }

    fn current(&self) -> Option<&str> {
        match &self.thread {
            Thread::Ready(id) => Some(id),
            _ => None,
        }
    }

    fn ask(&mut self, ask: Ask, method: &str, params: Value) {
        let id = self.expect(ask);
        self.write(protocol::request(id, method, params));
    }

    fn expect(&mut self, ask: Ask) -> u64 {
        self.counter += 1;
        self.asked.insert(self.counter, ask);
        self.counter
    }

    fn write(&mut self, line: String) {
        self.todo.push(Do::Write(line));
    }

    fn emit(&mut self, event: Event) {
        self.todo.push(Do::Emit(event));
    }
}

/// Skończoną wypowiedź Codex składa z kawałków, dostawiając odstępy w środku słów („g łupia”). Jeśli to te same
/// słowa, lepsze są kawałki, które przyszły wcześniej.
fn better<'a>(pieces: &'a str, whole: &'a str) -> &'a str {
    if plain(whole).is_empty() || plain(pieces) == plain(whole) { pieces } else { whole }
}

/// Najdłuższy wynik zadania, jaki dostaje głos; ma go opowiedzieć jednym zdaniem.
const LONGEST: usize = 1500;

fn is_play(line: &str) -> bool {
    line.trim_start().starts_with(PLAY)
}

/// Zapis bez zbędnych odstępów, także tych przed przecinkiem i kropką.
fn tidy(text: &str) -> String {
    let mut tidy = String::with_capacity(text.len());
    for word in text.split_whitespace() {
        if !tidy.is_empty() && !word.starts_with([',', '.', '?', '!', ':', ';', '…']) {
            tidy.push(' ');
        }
        tidy.push_str(word);
    }
    tidy
}

/// Same litery i cyfry małymi: zapis tej samej wypowiedzi różni się kropką i wielkością liter.
fn plain(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Czy to ta sama wypowiedź; jeden zapis bywa dłuższym końcem drugiego. Samo „dalej” po „przewiń dalej”
/// to już nowe polecenie.
fn same(one: &str, other: &str) -> bool {
    let (one, other) = (plain(one), plain(other));
    let (short, long) = if one.len() < other.len() { (one, other) } else { (other, one) };
    !short.is_empty() && long.ends_with(&short) && short.len() * 2 >= long.len()
}

impl Call {
    fn remember(&mut self, role: &Value, heard: &str) {
        if role == "user" && !heard.is_empty() {
            self.last = heard.to_owned();
        }
    }

    /// Po nowych słowach człowieka zlecenie dotyczy już ich, a nie tego, co napisał.
    fn forget_written(&mut self, role: &Value, heard: &str) {
        let new = |written: &String| !heard.is_empty() && written.trim() != heard;
        if role == "user" && self.written.as_ref().is_some_and(new) {
            self.written = None;
        }
    }

    fn words(&mut self, role: &Value) -> &mut String {
        match role == "user" {
            true => &mut self.heard,
            false => &mut self.said,
        }
    }
}
