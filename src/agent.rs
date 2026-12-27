//! Asystent: spina sterowanie oknami, serwer MCP i rozmowę z Claude z oknem rozmowy.

use crate::{
    accounts::{self, Homes, Maker},
    center::{self, Part},
    control::Tools,
    bar_line, place_popup,
    voice::{tagged, Status, Voice, Work},
    island, limits, spare, win, Popup, PopupTurn, Reply, Side, Store,
};
use agent_api::{Host, Output};
use chat::{account::{self, Account}, Chat, Event, Setup};
use desktop::Desktop;
use link::{
    connect::{self, App},
    Client, Server,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering::Relaxed},
        Arc, Condvar, Mutex, MutexGuard, OnceLock,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{
    async_runtime::spawn_blocking, AppHandle, Emitter, Manager, WebviewWindow,
};
use win::Screen;
use windows::Win32::Foundation::HWND;

pub const LABEL: &str = "assistant";
const SIZE: (f64, f64) = (400.0, 720.0);
/// Klikanie to proste, krótkie decyzje; dłuższe namysły tylko by je opóźniały.
const EFFORT: &str = "low";
/// Tyle czekamy na odpowiedź człowieka. Potem krok uznajemy za odrzucony.
const PATIENCE: Duration = Duration::from_secs(120);
/// Stop dotyczy też innych aplikacji. Między krokami ich model się namyśla, więc odmawiamy
/// dość długo, żeby następny krok na pewno dowiedział się o przerwaniu.
const HALT: Duration = Duration::from_secs(10);
/// Po tym model poznaje, że mówiono do niego i że odpowiedź zostanie przeczytana; patrz instrukcja w crate `chat`.
const SPOKEN: &str = "[voice] ";
/// Zdanie dla modelu, po angielsku; nazwa działu idzie z języka programu.
fn not_allowed() -> String {
    format!("The user has not allowed other apps to control this computer. They can turn it on in Dockyard Center, section “{}”.", words::pick("Asystent", "Assistant"))
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub model: String,
    /// Pytaj przed wysłaniem, usunięciem i zakupem. O wyłączenie sieci, komputera i programu pytamy mimo to.
    pub ask_first: bool,
    /// Nie pytaj o zwykłe rzeczy, które łatwo cofnąć. O poważne pytamy dalej.
    pub trust_basic: bool,
    /// Pozwól sterować innym aplikacjom podłączonym przez MCP.
    pub allow_others: bool,
    /// Nazwa konta dodanego w Dockyard; pusta oznacza konto, którego używa Claude Code.
    pub account: String,
}

impl Default for Options {
    fn default() -> Self {
        Self { model: "sonnet".into(), ask_first: true, trust_basic: false, allow_others: false, account: String::new() }
    }
}

#[derive(Clone, Serialize)]
struct Line {
    who: &'static str,
    text: String,
}

#[derive(Clone, Serialize)]
struct Ask {
    id: u64,
    question: String,
}

#[derive(Default)]
struct Talk {
    lines: Vec<Line>,
    busy: bool,
    ready: bool,
    problem: Option<String>,
    ask: Option<Ask>,
    answer: Option<bool>,
    asked: u64,
    /// Po zatrzymaniu własna rozmowa niczego nie robi aż do następnego polecenia.
    halted: bool,
    stopped_at: Option<Instant>,
    /// Model podał już odpowiedź razem z krokami, więc to, co dopisze, zbieramy tutaj do końca pracy.
    tail: Option<String>,
}

/// Tak model kończy pracę, gdy podana wcześniej odpowiedź okazała się prawdziwa.
const AGREED: &str = "ok";

pub struct Agent {
    app: AppHandle,
    talk: Mutex<Talk>,
    answered: Condvar,
    chat: Mutex<Option<Chat>>,
    /// Czy w tej rozmowie asystent ma teraz odpowiadać po angielsku.
    english: AtomicBool,
    server: Mutex<Result<Server, String>>,
    /// Te same narzędzia, których używa model, dla zadań, które wykonujemy bez niego.
    tools: OnceLock<Arc<Tools>>,
    /// Numer ostatniego takiego zadania: „nie, puść Queen” zastępuje poprzednie.
    newest: AtomicU64,
    shown: AtomicBool,
    /// Uchwyt okna rozmowy; 0, dopóki go nie pokazano.
    hwnd: AtomicIsize,
    /// Trwające logowanie nowego konta; wyjęte stąd przerywa się.
    login: Mutex<Option<SignIn>>,
}

struct SignIn {
    _login: account::Login,
    /// Adres strony logowania, gdy Claude Code już go podał.
    link: Option<String>,
}

pub fn start(app: &AppHandle) {
    let agent = Arc::new(Agent {
        app: app.clone(),
        talk: Default::default(),
        answered: Condvar::new(),
        chat: Default::default(),
        english: Default::default(),
        server: Mutex::new(Err(words::pick("Sterowanie komputerem jeszcze się uruchamia. Spróbuj za chwilę.", "Computer control is still starting. Try again in a moment.").into())),
        tools: OnceLock::new(),
        newest: AtomicU64::new(0),
        shown: AtomicBool::new(false),
        hwnd: AtomicIsize::new(0),
        login: Default::default(),
    });
    app.manage(agent.clone());
    thread::spawn(move || {
        let server = agent.serve();
        *agent.server.lock().unwrap() = server;
    });
}

impl Agent {
    fn serve(self: &Arc<Self>) -> Result<Server, String> {
        let desktop = Desktop::new().map_err(|e| words::say!("Sterowanie komputerem nie działa: {}", "Computer control does not work: {}", e.message()))?;
        let tools = Arc::new(Tools::new(self.app.clone(), desktop));
        let _ = self.tools.set(tools.clone());
        let (host, gate) = (self.clone(), self.clone());
        link::serve(
            link::PIPE,
            tools,
            Box::new(move |client| Arc::new(Person { agent: host.clone(), client, task: None })),
            Box::new(move |client| match client.own || gate.options().allow_others {
                true => Ok(()),
                false => Err(not_allowed()),
            }),
        )
        .map_err(|e| words::say!("Sterowanie komputerem nie działa: {e}", "Computer control does not work: {e}"))
    }

    fn options(&self) -> Options {
        self.app.state::<Store>().get().agent
    }

    fn talk(&self) -> MutexGuard<'_, Talk> {
        self.talk.lock().unwrap()
    }

    fn emit(&self, event: Value) {
        let _ = self.app.emit("agent", &event);
        island::hear(&self.app, &event);
    }

    /// Wołane pod blokadą rozmowy, żeby głos dowiadywał się o wszystkim po kolei; samo nie czeka.
    fn tell(&self, work: Work) {
        self.app.state::<Voice>().work(work);
    }

    /* ---- rozmowa ---- */

    /// Działająca rozmowa; pierwsze wywołanie ją uruchamia.
    fn chat(self: &Arc<Self>) -> Result<MutexGuard<'_, Option<Chat>>, String> {
        let mut chat = self.chat.lock().unwrap();
        if chat.is_none() {
            let key = self.server.lock().unwrap().as_ref().map(|s| s.key().to_owned()).map_err(Clone::clone)?;
            let options = self.options();
            let setup = Setup {
                claude: None,
                account: self.account_dir(&options.account)?,
                exe: exe()?,
                mcp_args: vec!["--mcp".into()],
                key,
                dir: self.folder()?,
                model: options.model,
                effort: EFFORT.into(),
            };
            let agent = Arc::downgrade(self);
            let listen = move |event| agent.upgrade().into_iter().for_each(|agent| agent.heard(&event));
            self.english.store(words::english(), Relaxed);
            *chat = Some(Chat::start(setup, Box::new(listen))?);
        }
        Ok(chat)
    }

    fn data(&self) -> Result<PathBuf, String> {
        self.app.path().app_local_data_dir().map_err(|e| e.to_string())
    }

    /// Pusty folder roboczy, żeby Claude nie wczytał cudzych plików i ustawień.
    fn folder(&self) -> Result<PathBuf, String> {
        let dir = self.data()?.join("asystent"); // nazwa folderu na dysku, bez tłumaczenia
        std::fs::create_dir_all(&dir).map_err(|e| words::say!("Nie udało się przygotować asystenta: {e}", "Could not prepare the assistant: {e}"))?;
        Ok(dir)
    }

    /* ---- konta ---- */

    fn homes(&self) -> Result<Homes, String> {
        accounts::homes(&self.app, Maker::Claude)
    }

    /// Katalog konta dodanego w Dockyard; `None` dla konta z Claude Code.
    fn account_dir(&self, name: &str) -> Result<Option<PathBuf>, String> {
        match name {
            "" => Ok(None),
            // Nazwy nadajemy sami i są liczbami, więc nic innego nie może wskazać katalogu.
            _ => name.parse().map_err(|_| accounts::unknown()).and_then(|number| Ok(Some(self.homes()?.dir(number)))),
        }
    }

    /// Nowe konto dostaje nowy proces i pustą rozmowę: poprzednia należała do innego konta.
    fn use_account(self: &Arc<Self>, name: &str) -> Result<(), String> {
        if !name.is_empty() && !name.parse().is_ok_and(|number| self.homes().is_ok_and(|homes| homes.numbers().contains(&number))) {
            return Err(accounts::unknown()); // także to, które właśnie znika
        }
        self.app.state::<Store>().update(|c| c.agent.account = name.into())?;
        *self.chat.lock().unwrap() = None;
        self.reset();
        Ok(())
    }

    /// Loguje nowe konto w przeglądarce i wraca dopiero po zakończeniu: z jego numerem albo z niczym, gdy ktoś zrezygnował.
    /// `stop` działa też wtedy, gdy logowanie jeszcze nie ruszyło.
    fn add_account(self: &Arc<Self>, console: bool, stop: &AtomicBool) -> Result<Option<u32>, String> {
        let homes = self.homes()?;
        let (wait, number) = {
            let mut current = self.login.lock().unwrap();
            if current.is_some() {
                return Err(accounts::under_way());
            }
            let number = homes.begin().map_err(accounts::unready)?;
            let agent = self.clone();
            let on_link = move |link: &str| {
                if let Some(current) = agent.login.lock().unwrap().as_mut() {
                    current.link = Some(link.into());
                }
                agent.tell_login();
            };
            let (login, wait) = account::login(&homes.dir(number), console, on_link).inspect_err(|_| drop(homes.erase(number)))?;
            *current = Some(SignIn { _login: login, link: None });
            if stop.load(Relaxed) {
                *current = None;
            }
            (wait, number)
        };
        self.tell_login();
        let done = self.signed_in(&homes, number, wait());
        limits::recheck(&self.app);
        self.tell_login();
        done
    }

    fn signed_in(&self, homes: &Homes, number: u32, result: Result<(), String>) -> Result<Option<u32>, String> {
        let cancelled = self.login.lock().unwrap().take().is_none();
        if cancelled {
            self.tell_login(); // sprzątanie chwilę trwa, a człowiek ma od razu widzieć, że przerwał
        }
        let dir = homes.dir(number);
        // Zajęty komputer potrafi nie odpowiedzieć na czas. To jeszcze nie znaczy, że konta nie ma.
        let logged_in = account::status(Some(&dir)).map(|account| account.logged_in);
        if !cancelled && result.is_ok() && *logged_in.as_ref().unwrap_or(&true) {
            return homes.keep(number).map(|()| Some(number)).map_err(accounts::unready);
        }
        // Rezygnacja mogła przyjść tuż po zalogowaniu. Gdy nie da się wylogować, spróbuje następne uruchomienie.
        if logged_in == Ok(false) || account::sign_out(&dir).is_ok() {
            let _ = homes.erase(number);
        }
        match result {
            _ if cancelled => Ok(None),
            Err(reason) => Err(reason),
            Ok(()) => Err(words::pick("Logowanie się nie udało. Spróbuj jeszcze raz.", "Sign-in failed. Try again.").into()),
        }
    }

    /// Co się dzieje z logowaniem: `on`, dopóki trwa, i `link`, gdy jest już adres strony.
    fn login(&self) -> Value {
        let login = self.login.lock().unwrap();
        json!({ "on": login.is_some(), "link": login.as_ref().and_then(|login| login.link.as_ref()) })
    }

    fn tell_login(&self) {
        center::tell(&self.app, tagged("login", &self.login()));
        accounts::tell(&self.app); // logowanie widać też w limitach
    }

    fn forget_account(self: &Arc<Self>, name: &str) -> Result<(), String> {
        let dir = self.account_dir(name)?.ok_or(words::pick("Konto z Claude Code można wylogować tylko tam.", "A Claude Code account can only be signed out there."))?;
        let (homes, number) = (self.homes()?, name.parse().map_err(|_| accounts::unknown())?);
        if !homes.numbers().contains(&number) {
            return Err(accounts::unknown());
        }
        homes.mark(number).map_err(accounts::unready)?; // od teraz nikt go już nie wybierze
        if self.options().account == name {
            if let Err(reason) = self.use_account("") {
                let _ = homes.keep(number);
                return Err(reason);
            }
        }
        limits::let_go(&self.app);
        let done = account::sign_out(&dir);
        if done.is_ok() {
            accounts::gone(&self.app, Maker::Claude, number);
            let _ = homes.erase(number); // czego nie da się teraz, posprząta następne uruchomienie
        } else {
            let _ = homes.keep(number);
        }
        limits::look(&self.app);
        done
    }

    /// Start Claude trwa około sekundy, więc zaczynamy, zanim człowiek skończy pisać.
    fn warm_up(self: &Arc<Self>) {
        let agent = self.clone();
        thread::spawn(move || {
            if let Err(message) = agent.chat().map(drop) {
                agent.heard(&Event::Error { message, login: true });
            }
        });
    }

    fn heard(&self, event: &Event) {
        {
            let mut talk = self.talk();
            let talk = &mut *talk;
            match event {
                Event::Ready => {
                    talk.ready = true;
                    talk.problem = None;
                }
                Event::Text { delta } => match (&mut talk.tail, talk.lines.last_mut()) {
                    (Some(tail), _) => {
                        tail.push_str(delta);
                        return;
                    }
                    (None, Some(line)) if line.who == "assistant" => line.text.push_str(delta),
                    _ => talk.add("assistant", delta),
                },
                Event::Done { .. } => {
                    let (changed, unsaid) = talk.finish();
                    self.tell(Work::Finished(unsaid));
                    if let Some(text) = changed {
                        self.emit(json!({ "kind": "say", "text": text }));
                    }
                }
                Event::Error { message, login } => {
                    let working = std::mem::take(&mut talk.busy);
                    talk.tail = None;
                    match *login || talk.lines.is_empty() {
                        true => talk.problem = Some(message.clone()),
                        false => talk.add("error", message),
                    }
                    // Na głos tylko wtedy, gdy ktoś czeka na wynik; ten sam kłopot bywa zgłaszany dwa razy.
                    if working {
                        self.tell(Work::Failed(message.clone()));
                    }
                }
                // Kroki opisuje samo narzędzie; tu tylko oddzielamy od siebie wypowiedzi modelu.
                Event::Tool { .. } => return talk.tail.iter_mut().for_each(|tail| tail.push('\n')),
                Event::Exit => return, // nowy proces wstanie przy następnym poleceniu
            }
        }
        self.emit(serde_json::to_value(event).unwrap_or_default());
    }

    /* ---- rozmowa na żywo (patrz `live.rs`) ---- */

    /// Klucz, po którym serwer MCP poznaje własnego klienta.
    pub fn key(&self) -> Reply<String> {
        self.server.lock().unwrap().as_ref().map(|s| s.key().to_owned()).map_err(Clone::clone)
    }

    /// Unieważnia poprzednie takie zadania i zwraca numer dla nowego.
    pub fn renew(&self) -> u64 {
        self.newest.fetch_add(1, Relaxed) + 1
    }

    /// Czy na ekranie czeka pytanie o zgodę.
    pub fn asking(&self) -> bool {
        self.talk().ask.is_some()
    }

    /// Wykonuje zadanie z rozmowy na żywo bez pytania modelu. Zwraca wynik dla głosu; `None`, gdy ktoś je
    /// zatrzymał.
    pub fn own(self: &Arc<Self>, number: u64, task: &str) -> Option<String> {
        let args: Value = serde_json::from_str(task).ok()?;
        // Jak u Codexa: rozłączenie zatrzymuje także to.
        let client = Client { name: "codex".into(), version: String::new(), own: true };
        let person = Person { agent: self.clone(), client, task: Some(number) };
        let done = self.tools.get()?.alone(&args, &person);
        person.working(false);
        (!person.stopped()).then(|| told(&done))
    }

    /// Człowiek znowu mówi, więc po zatrzymaniu narzędzia mogą działać. Robi to tylko to wywołanie:
    /// sam zapis wypowiedzi może być sprzed „Stop”.
    pub fn live_listen(&self) {
        self.talk().halted = false;
    }

    pub fn live_user(&self, text: &str) {
        {
            let mut talk = self.talk();
            talk.add("user", text);
            talk.problem = None;
        }
        self.emit(json!({ "kind": "user", "text": text }));
    }

    /// Zapis, który przyszedł już po rozpoczęciu odpowiedzi: trafia przed nią.
    pub fn live_late(&self, text: &str) {
        self.talk().before_reply(text);
        self.emit(json!({ "kind": "user", "text": text, "late": true }));
    }

    pub fn live_caption(&self, who: &str, text: &str) {
        self.emit(json!({ "kind": "caption", "who": who, "text": text }));
    }

    pub fn live_said(&self, delta: &str, first: bool, fresh: bool) {
        let delta = self.talk().stream(delta, first, fresh);
        self.emit(json!({ "kind": "text", "delta": delta, "fresh": fresh }));
    }

    pub fn live_fix(&self, old: &str, new: &str) {
        let line = self.talk().fix(old, new);
        line.into_iter().for_each(|text| self.emit(json!({ "kind": "say", "text": text })));
    }

    pub fn live_done(&self, ms: u64) {
        self.emit(json!({ "kind": "done", "ms": ms }));
    }

    pub fn send(self: &Arc<Self>, text: &str) -> Reply<()> {
        // W trakcie rozmowy na żywo pisze się do niej, a nie do drugiego asystenta.
        if crate::live::talking() {
            self.app.state::<Voice>().typed(text.into());
            return Ok(());
        }
        self.order(text, false)
    }

    pub fn send_spoken(self: &Arc<Self>, text: &str) -> Reply<()> {
        self.order(text, true)
    }

    fn order(self: &Arc<Self>, text: &str, spoken: bool) -> Reply<()> {
        awake(&self.app).inspect_err(|message| self.emit(json!({ "kind": "error", "message": message, "login": false })))?;
        {
            let mut talk = self.talk();
            talk.add("user", text);
            // Uwaga dopisana w trakcie pracy nie zmienia tego, że odpowiedź już padła.
            if !talk.busy {
                talk.tail = None;
            }
            talk.busy = true;
            talk.halted = false;
            talk.problem = None;
            self.tell(Work::Sent { spoken });
        }
        self.emit(json!({ "kind": "user", "text": text }));
        let sent = self.chat().and_then(|chat| {
            // Język odpowiedzi jest w instrukcji z początku rozmowy. Po jego zmianie rozmowa trwa dalej, więc trzeba o tym powiedzieć.
            let now = words::english();
            let turned = self.english.load(Relaxed) != now;
            let hint = if turned { words::pick("(From now on reply in Polish.) ", "(From now on reply in English.) ") } else { "" };
            let message = format!("{}{hint}{text}", if spoken { SPOKEN } else { "" });
            chat.as_ref().map_or(Ok(()), |chat| chat.send(&message))?;
            self.english.store(now, Relaxed);
            Ok(())
        });
        sent.inspect_err(|message| {
            {
                let mut talk = self.talk();
                if std::mem::take(&mut talk.busy) {
                    self.tell(Work::Failed(message.clone()));
                }
                talk.add("error", message);
            }
            self.emit(json!({ "kind": "error", "message": message, "login": false }));
        })
    }

    /// Przerywa także kroki zlecone przez inne aplikacje.
    fn halt(&self) {
        self.renew(); // następne słowa zdejmują zatrzymanie, a to zadanie ma już nie ruszyć
        let mut talk = self.talk();
        talk.halted = true;
        talk.stopped_at = Some(Instant::now());
        self.answered.notify_all();
    }

    fn stop(&self) {
        self.interrupt();
        self.tell(Work::Stopped);
    }

    /// Zatrzymuje pracę, ale nie rozmowę głosem.
    pub fn interrupt(&self) {
        self.halt();
        self.emit(json!({ "kind": "stopped" }));
        if let Some(chat) = self.chat.lock().unwrap().as_ref() {
            chat.stop();
        }
    }

    fn reset(self: &Arc<Self>) {
        self.halt();
        {
            let mut talk = self.talk();
            talk.lines.clear();
            (talk.busy, talk.ready, talk.problem) = (false, false, None);
            self.tell(Work::Reset);
        }
        self.emit(json!({ "kind": "reset" }));
        match self.chat.lock().unwrap().as_ref() {
            Some(chat) => chat.reset(),
            None => self.warm_up(),
        }
    }

    /* ---- człowiek w trakcie pracy narzędzi ---- */

    /// `by` to nazwa innej aplikacji, jeśli to ona zleciła krok.
    fn step(&self, text: &str, by: Option<&str>) {
        self.emit(json!({ "kind": "step", "text": text, "by": by }));
        let line = by.map_or(text.into(), |by| format!("{by}: {text}"));
        self.talk().add("step", &line);
    }

    /// Odpowiedź podana z góry razem z krokami, które właśnie się udały.
    fn say(&self, text: &str) {
        let mut talk = self.talk();
        talk.reply(text);
        talk.tail = Some(String::new());
        if !talk.halted {
            self.tell(Work::Reply(text.into()));
        }
        drop(talk);
        self.emit(json!({ "kind": "say", "text": text }));
    }

    fn stopped(&self, own: bool) -> bool {
        let talk = self.talk();
        match own {
            true => talk.halted, // następne polecenie od razu to zdejmuje
            false => talk.stopped_at.is_some_and(|at| at.elapsed() < HALT),
        }
    }

    /// `always`: także wtedy, gdy człowiek wyłączył pytania.
    fn confirm(self: &Arc<Self>, question: &str, own: bool, always: bool, wanted: &dyn Fn() -> bool) -> bool {
        if !always && !self.options().ask_first {
            return true;
        }
        let since = Instant::now();
        let given_up = |talk: &Talk| {
            let stopped = talk.stopped_at.is_some_and(|at| at > since) || (own && talk.halted);
            stopped || since.elapsed() > PATIENCE || !wanted()
        };
        let pause = |talk| self.answered.wait_timeout(talk, Duration::from_millis(200)).unwrap().0;

        let mut talk = self.talk();
        while talk.ask.is_some() {
            if given_up(&talk) {
                return false;
            }
            talk = pause(talk);
        }
        talk.asked += 1;
        let ask = Ask { id: talk.asked, question: question.into() };
        (talk.ask, talk.answer) = (Some(ask.clone()), None);
        self.tell(Work::Ask(ask.question.clone()));
        drop(talk);
        self.emit(json!({ "kind": "ask", "id": ask.id, "question": ask.question }));
        let _ = self.show(None, false);

        let mut talk = self.talk();
        while talk.answer.is_none() && !given_up(&talk) {
            talk = pause(talk);
        }
        let agreed = talk.answer.take() == Some(true);
        talk.ask = None;
        self.answered.notify_all();
        drop(talk);
        self.emit(json!({ "kind": "answered", "id": ask.id }));
        agreed
    }

    /* ---- okno ---- */

    pub fn window(&self) -> tauri::Result<WebviewWindow> {
        if let Some(window) = self.app.get_webview_window(LABEL) {
            return Ok(window);
        }
        let window = crate::page::window(&self.app, LABEL, "assistant.html")
            .title(words::pick("Asystent", "Assistant"))
            .inner_size(SIZE.0 + 2.0 * Popup::ROOM.0, SIZE.1 + 2.0 * Popup::ROOM.1)
            .decorations(false)
            .resizable(false)
            .skip_taskbar(true)
            .always_on_top(true)
            .transparent(true)
            .shadow(false)
            .visible(false)
            .focused(false) // powstaje po najechaniu na przycisk, a człowiek może właśnie pisać w innym naszym oknie
            .build()?;
        win::make_bare(&window)?;
        Ok(window)
    }

    /// Okno zostaje otwarte, gdy asystent pracuje w innych programach. Pytanie o zgodę pokazujemy
    /// bez `focus`, żeby nie przejąć tego, co człowiek właśnie pisze gdzie indziej.
    pub fn show(self: &Arc<Self>, screen: Option<Screen>, focus: bool) -> tauri::Result<()> {
        let turn = self.app.state::<PopupTurn>();
        let _turn = turn.0.lock().unwrap();
        let window = self.window()?;
        self.hwnd.store(window.hwnd()?.0 as isize, Relaxed);
        if !self.shown.swap(true, Relaxed) {
            let screen = screen.or_else(win::primary_screen).ok_or(tauri::Error::WindowNotFound)?;
            place_popup(&window, &screen, SIZE, Side::Right, bar_line(&self.app, &screen))?;
            crate::page::sleep(&window, false);
            self.app.emit_to(LABEL, "open", LABEL)?;
            self.emit(json!({ "kind": "window", "shown": true }));
            island::rouse(&self.app, &[crate::live::WINDOW]); // stąd zaczyna się rozmowa głosem
            win::raise(HWND(window.hwnd()?.0));
            // Wyłączony otwiera okno tylko po to, żeby zapytać o zgodę dla innej aplikacji.
            if awake(&self.app).is_ok() {
                self.warm_up();
            }
        }
        if focus {
            window.show()?;
            win::activate(HWND(window.hwnd()?.0));
            window.set_focus()?;
        }
        Ok(())
    }

    /// Pasek zmienił miejsce, a okno ma stać przy nim.
    pub fn settle(self: &Arc<Self>) {
        let Some(window) = self.app.get_webview_window(LABEL).filter(|_| self.is_shown()) else { return };
        let Some(screen) = win::screen_of(HWND(self.hwnd.load(Relaxed) as _)) else { return };
        if let Err(e) = place_popup(&window, &screen, SIZE, Side::Right, bar_line(&self.app, &screen)) {
            eprintln!("asystent: {e}");
        }
    }

    pub fn hide(self: &Arc<Self>) {
        if !self.shown.swap(false, Relaxed) {
            return;
        }
        self.tell(Work::Closed);
        let _ = self.app.emit_to(LABEL, "close", ());
        self.emit(json!({ "kind": "window", "shown": false }));
        let agent = self.clone();
        thread::spawn(move || {
            thread::sleep(crate::FADE);
            let turn = agent.app.state::<PopupTurn>();
            let _turn = turn.0.lock().unwrap();
            if let Some(window) = agent.app.get_webview_window(LABEL).filter(|_| !agent.is_shown()) {
                let _ = window.hide();
                crate::page::sleep(&window, true);
                spare::unused(&agent.app, LABEL);
            }
        });
    }

    pub fn is_busy(&self) -> bool {
        self.talk().busy
    }

    pub fn is_shown(&self) -> bool {
        self.shown.load(Relaxed)
    }
}

/// Wynik narzędzia dla głosu. Widok strony zostaje tutaj: głos ma opowiedzieć o wyniku, a nie czytać stronę.
fn told(done: &Output) -> String {
    let text = done.text.split(" On the screen:").next().unwrap_or_default();
    // Tytuły są cudze, więc nie mogą udawać następnej wiadomości od programu.
    let text: String = text.chars().map(|c| if "[]\n\r".contains(c) { ' ' } else { c }).take(TOLD).collect();
    let text = text.trim();
    match done.failed {
        true => format!("This did not work: {text}"),
        false => text.into(),
    }
}

/// Tyle znaków wyniku narzędzia dostaje głos.
const TOLD: usize = 500;

/// To, co model dopisał po podanej wcześniej odpowiedzi, o ile nie jest samym potwierdzeniem.
fn correction(tail: &str) -> Option<&str> {
    let tail = tail.trim();
    let last = tail.rsplit('\n').next().unwrap_or_default();
    let agreed = last.trim_matches(|c: char| !c.is_alphanumeric()).eq_ignore_ascii_case(AGREED);
    let text = if agreed { tail[..tail.len() - last.len()].trim() } else { tail };
    (!text.is_empty()).then_some(text)
}

impl Talk {
    /// Jedna odpowiedź na polecenie: nowsza zastępuje poprzednią i trafia pod wykonane kroki.
    fn reply(&mut self, text: &str) {
        let since = self.lines.iter().rposition(|line| line.who == "user").map_or(0, |at| at + 1);
        if let Some(old) = self.lines[since..].iter().rposition(|line| line.who == "assistant") {
            self.lines.remove(since + old);
        }
        self.add("assistant", text);
    }

    /// Kończy pracę. Zwraca odpowiedź, jeśli ma być inna niż ta, którą już widać, oraz to,
    /// co zostało do powiedzenia na głos: wczesna odpowiedź już padła, a po zatrzymaniu milczymy.
    fn finish(&mut self) -> (Option<String>, Option<String>) {
        self.busy = false;
        let early = self.tail.is_some();
        let changed = self.settle();
        let last = || self.lines.last().filter(|line| line.who == "assistant").map(|line| line.text.clone());
        let unsaid = match (self.halted, early) {
            (true, _) => None,
            (false, true) => changed.clone(),
            (false, false) => changed.clone().or_else(last),
        };
        (changed, unsaid)
    }

    /// Zwraca odpowiedź, jeśli ma być inna niż ta, którą już widać.
    fn settle(&mut self) -> Option<String> {
        let text = match self.tail.take() {
            Some(tail) => correction(&tail)?.to_owned(),
            None => {
                let line = self.lines.last().filter(|line| line.who == "assistant")?;
                match correction(&line.text) {
                    Some(text) if text == line.text.trim() => return None,
                    Some(text) => text.to_owned(),
                    None => words::pick("Gotowe.", "Done.").into(), // samo „ok” to umówiony znak, a nie odpowiedź
                }
            }
        };
        self.reply(&text);
        Some(text)
    }

    /// Ciąg dalszy wypowiedzi na żywo. Zwraca to, co dopisać w oknie: następne zdanie od nowego
    /// akapitu, a nową odpowiedź (`fresh`) w nowym dymku.
    fn stream(&mut self, delta: &str, first: bool, fresh: bool) -> String {
        match self.lines.last_mut() {
            Some(line) if line.who == "assistant" && !fresh => {
                let delta = if first { format!("\n\n{delta}") } else { delta.into() };
                line.text.push_str(&delta);
                delta
            }
            _ => {
                self.add("assistant", delta);
                delta.into()
            }
        }
    }

    /// Poprawia ostatni akapit odpowiedzi; wcześniejsze zostają. Zwraca cały dymek.
    fn fix(&mut self, old: &str, new: &str) -> Option<String> {
        let line = self.lines.iter_mut().rev().find(|line| line.who == "assistant")?;
        let keep = match line.text.strip_suffix(old) {
            Some(before) => before.len(),
            None => line.text.rfind("\n\n").map_or(0, |at| at + 2),
        };
        line.text.truncate(keep);
        line.text.push_str(new);
        Some(line.text.clone())
    }

    /// Wstawia słowa człowieka przed odpowiedź na nie.
    fn before_reply(&mut self, text: &str) {
        let at = self.lines.iter().rposition(|line| line.who == "assistant").unwrap_or(self.lines.len());
        self.lines.insert(at, Line { who: "user", text: text.into() });
    }

    fn add(&mut self, who: &'static str, text: &str) {
        self.lines.push(Line { who, text: text.into() });
        // Długa praca to setki kroków; w oknie i tak nikt do nich nie wraca.
        if self.lines.len() > 400 {
            self.lines.drain(..100);
        }
    }
}

/// Kontakt z człowiekiem dla jednego klienta MCP.
struct Person {
    agent: Arc<Agent>,
    client: Client,
    /// Numer zadania, które wykonujemy bez modelu.
    task: Option<u64>,
}

impl Person {
    /// Nazwa aplikacji dla człowieka; przez MCP przedstawiają się technicznie.
    fn name(&self) -> &str {
        match self.client.name.as_str() {
            "claude-code" => "Claude Code",
            "claude-ai" => words::pick("Aplikacja Claude", "Claude app"),
            "" => words::pick("Inna aplikacja", "Another app"),
            name => name,
        }
    }

    /// Nasz Codex bez trwającej rozmowy to zadanie porzucone: po rozłączeniu, blokadzie albo błędzie.
    fn orphaned(&self) -> bool {
        orphan(self.client.own, &self.client.name, crate::live::talking())
    }

    fn ask(&self, question: &str, always: bool, wanted: &dyn Fn() -> bool) -> bool {
        let wanted = || !self.orphaned() && wanted();
        !self.orphaned() && self.agent.confirm(&self.sign(question), self.client.own, always, &wanted)
    }

    fn sign(&self, text: &str) -> String {
        match self.client.own {
            true => text.into(),
            false => format!("{}: {text}", self.name()),
        }
    }
}

impl Host for Person {
    fn step(&self, text: &str) {
        // Krok spóźniony po zatrzymaniu i tak się nie wykona.
        if !self.stopped() {
            self.agent.step(text, (!self.client.own).then(|| self.name()));
        }
    }

    fn stopped(&self) -> bool {
        let replaced = self.task.is_some_and(|task| task != self.agent.newest.load(Relaxed));
        replaced || self.orphaned() || self.agent.stopped(self.client.own)
    }

    fn say(&self, text: &str) {
        // Codex to rozmowa na żywo: sam mówi odpowiedź, a jej zapis trafia do okna osobno.
        // Inne aplikacje mają swoją rozmowę u siebie.
        if self.client.own && !self.client.name.starts_with("codex") {
            self.agent.say(text);
        }
    }

    fn touch(&self, place: [i32; 4]) {
        crate::island::touch(&self.agent.app, place);
    }

    fn confirm(&self, question: &str) -> bool {
        self.confirm_while(question, &|| true)
    }

    fn confirm_while(&self, question: &str, wanted: &dyn Fn() -> bool) -> bool {
        self.ask(question, false, wanted)
    }

    fn insist_while(&self, question: &str, wanted: &dyn Fn() -> bool) -> bool {
        self.ask(question, true, wanted)
    }

    fn ours(&self) -> bool {
        self.client.own
    }

    /// Ustawienie dotyczy naszego asystenta. Inne podłączone aplikacje pytają o wszystko.
    fn trusts(&self) -> bool {
        self.client.own && self.agent.options().trust_basic
    }

    /// Początek pracy własnej rozmowy widać po jej krokach, a po ich końcu model się namyśla.
    fn working(&self, on: bool) {
        match (self.client.own, on) {
            (true, true) => {}
            (true, false) => self.agent.emit(json!({ "kind": "think" })),
            (false, true) if self.stopped() => {}
            (false, _) => self.agent.emit(json!({ "kind": "outside", "on": on, "name": self.name() })),
        }
    }
}

fn orphan(own: bool, name: &str, talking: bool) -> bool {
    own && name.starts_with("codex") && !talking
}

fn exe() -> Reply<PathBuf> {
    std::env::current_exe().map_err(|e| e.to_string())
}

/* ---- konta Claude z limitów (`accounts.rs`); wybór konta dla asystenta zostaje, jaki był ---- */

pub fn add(app: &AppHandle, stop: &AtomicBool) -> Reply<Option<u32>> {
    agent(app).add_account(false, stop)
}

pub fn forget(app: &AppHandle, number: u32) -> Reply<()> {
    agent(app).forget_account(&number.to_string())
}

/// Adres strony, gdy trwa logowanie konta Claude, nieważne, gdzie ktoś je zaczął.
pub fn signing(app: &AppHandle) -> Option<Option<String>> {
    app.try_state::<Arc<Agent>>()?.login.lock().unwrap().as_ref().map(|login| login.link.clone())
}

pub fn stop_signing(app: &AppHandle) {
    agent(app).login.lock().unwrap().take();
}

fn agent(app: &AppHandle) -> Arc<Agent> {
    app.state::<Arc<Agent>>().inner().clone()
}

/* ---- komendy okna ---- */

#[derive(Serialize)]
pub struct View {
    messages: Vec<Line>,
    busy: bool,
    /// Czy okno rozmowy jest otwarte.
    shown: bool,
    ask: Option<Ask>,
    options: Options,
    ready: bool,
    problem: Option<String>,
    voice: Status,
}

#[tauri::command]
pub fn agent_state(app: AppHandle) -> View {
    let agent = agent(&app);
    let options = agent.options();
    let voice = app.state::<Voice>().status();
    let talk = agent.talk();
    View {
        messages: talk.lines.clone(),
        busy: talk.busy,
        shown: agent.is_shown(),
        ask: talk.ask.clone(),
        options,
        ready: talk.ready,
        problem: talk.problem.clone(),
        voice,
    }
}

#[tauri::command]
pub async fn agent_send(app: AppHandle, text: String) -> Reply<()> {
    spawn_blocking(move || agent(&app).send(&text)).await.map_err(|e| e.to_string())?
}

/// Polecenie z wyszukiwarki: otwiera rozmowę i od razu je zleca.
#[tauri::command]
pub async fn ask_assistant(app: AppHandle, text: String) -> Reply<()> {
    awake(&app)?;
    crate::hide_popup(&app);
    agent(&app).show(None, true).map_err(|e| e.to_string())?;
    agent_send(app, text).await
}

#[tauri::command]
pub async fn toggle_assistant(window: WebviewWindow) -> Reply<()> {
    let agent = agent(window.app_handle());
    if agent.is_shown() {
        agent.hide();
        return Ok(());
    }
    awake(window.app_handle())?;
    crate::hide_popup(window.app_handle());
    let screen = window.hwnd().ok().and_then(|h| win::screen_of(HWND(h.0)));
    agent.show(screen, true).map_err(|e| e.to_string())
}

/// Wyłączonego w centrum nie da się obudzić ani tekstem, ani głosem, ani z innej aplikacji.
pub fn awake(app: &AppHandle) -> Reply<()> {
    let on = center::is_on(app, Part::Assistant);
    on.then_some(()).ok_or_else(|| words::pick("Asystent jest wyłączony. Włączysz go w centrum Dockyard.", "The assistant is off. Turn it on in Dockyard Center.").into())
}

/// Wyłączony asystent nie słucha, nie mówi, nie ma okna i zwalnia pamięć. Sterowanie z innych aplikacji
/// ma własną zgodę.
pub fn switched(app: &AppHandle, on: bool) -> Reply<()> {
    if !on {
        let agent = agent(app);
        agent.stop();
        agent.hide();
        // Nowy proces nie znałby poprzedniej rozmowy, więc znika i ona.
        *agent.chat.lock().unwrap() = None;
        agent.reset();
    }
    app.state::<Voice>().switched(app, on)
}

/// Ustawienia asystenta są w Centrum. `voice`: od razu przy rozmowie głosowej. Okno rozmowy zostaje otwarte obok.
#[tauri::command]
pub async fn assistant_settings(window: WebviewWindow, voice: Option<bool>) -> Reply<()> {
    let app = window.app_handle().clone();
    let screen = window.hwnd().ok().and_then(|h| win::screen_of(HWND(h.0)));
    let at = voice.unwrap_or(false).then_some("voice");
    spawn_blocking(move || center::open_at(&app, center::ASSISTANT, at, screen)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn agent_stop(app: AppHandle) {
    agent(&app).stop();
}

#[tauri::command]
pub async fn agent_reset(app: AppHandle) {
    agent(&app).reset();
}

#[tauri::command]
pub fn agent_answer(app: AppHandle, id: u64, yes: bool) {
    let agent = agent(&app);
    let mut talk = agent.talk();
    if talk.ask.as_ref().is_some_and(|ask| ask.id == id) {
        talk.answer = Some(yes);
        agent.answered.notify_all();
    }
}

#[tauri::command]
pub async fn agent_set(app: AppHandle, window: WebviewWindow, options: Options) -> Reply<()> {
    let model = options.model.clone();
    // Konto zmienia tylko `agent_use_account`, bo wymaga ono nowego procesu.
    app.state::<Store>().update(|c| c.agent = Options { account: c.agent.account.clone(), ..options })?;
    if let Some(chat) = agent(&app).chat.lock().unwrap().as_ref() {
        chat.configure(model, EFFORT);
    }
    center::tell_other(&window, "options");
    Ok(())
}

#[derive(Serialize)]
pub struct AccountView {
    name: String,
    email: Option<String>,
    organization: Option<String>,
    plan: Option<String>,
    logged_in: bool,
    current: bool,
}

/// Konto z Claude Code i konta dodane w Dockyard.
#[tauri::command]
pub async fn agent_accounts(app: AppHandle) -> Reply<Vec<AccountView>> {
    let agent = agent(&app);
    let list = move || {
        let current = agent.options().account;
        let names = agent.homes()?.numbers().iter().map(u32::to_string).collect::<Vec<_>>();
        // Każde pytanie to osobny program, więc wszystkie naraz.
        let asked: Vec<_> = std::iter::once(String::new())
            .chain(names)
            .map(|name| {
                let dir = agent.account_dir(&name)?;
                Ok((name, thread::spawn(move || account::status(dir.as_deref()))))
            })
            .collect::<Reply<_>>()?;
        let view = |(name, answer): (String, thread::JoinHandle<Result<Account, String>>)| {
            let account = answer.join().map_err(|_| words::pick("Nie udało się sprawdzić kont.", "Could not check the accounts."))??;
            Ok(AccountView {
                current: name == current,
                name,
                email: account.email,
                organization: account.org_name,
                plan: account.subscription_type,
                logged_in: account.logged_in,
            })
        };
        asked.into_iter().map(view).collect()
    };
    spawn_blocking(list).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn agent_use_account(app: AppHandle, window: WebviewWindow, name: String) -> Reply<()> {
    spawn_blocking(move || agent(&app).use_account(&name)).await.map_err(|e| e.to_string())??;
    center::tell_other(&window, "accounts");
    Ok(())
}

#[tauri::command]
pub async fn agent_add_account(app: AppHandle, window: WebviewWindow, console: bool) -> Reply<()> {
    let work = move || {
        let agent = agent(&app);
        // Kto dodaje konto asystentowi, chce od razu na nim rozmawiać.
        agent.add_account(console, &AtomicBool::new(false))?.map_or(Ok(()), |number| agent.use_account(&number.to_string()))
    };
    let done = spawn_blocking(work).await.map_err(|e| e.to_string())?;
    done.inspect_err(|reason| center::failed(&window, json!({ "trouble": reason })))
}

/// O trwające logowanie pyta każda strona, która się otwiera: zaczęło się może w tamtym oknie.
#[tauri::command]
pub async fn agent_login(app: AppHandle) -> Reply<Value> {
    // Blokada czeka, aż ruszy Claude Code, a wątek okien nie może stać.
    spawn_blocking(move || agent(&app).login()).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub fn agent_cancel_login(app: AppHandle) {
    stop_signing(&app);
}

#[tauri::command]
pub async fn agent_forget_account(app: AppHandle, window: WebviewWindow, name: String) -> Reply<()> {
    let done = spawn_blocking(move || agent(&app).forget_account(&name)).await.map_err(|e| e.to_string())?;
    center::tell_other(&window, "accounts"); // także po odmowie: wybrane mogło być już inne
    done
}

#[derive(Serialize)]
pub struct Link {
    app: &'static str,
    name: &'static str,
    installed: bool,
    connected: bool,
    detail: String,
}

#[tauri::command]
pub async fn agent_connections() -> Reply<Vec<Link>> {
    let exe = exe()?;
    let describe = |c: connect::Connection| {
        let (app, name) = match c.app {
            App::ClaudeCode => ("code", "Claude Code"),
            App::ClaudeDesktop => ("desktop", words::pick("Aplikacja Claude", "Claude app")),
        };
        Link { app, name, installed: c.installed, connected: c.connected, detail: c.detail }
    };
    let all = spawn_blocking(move || connect::connections(&exe)).await.map_err(|e| e.to_string())?;
    Ok(all.into_iter().map(describe).collect())
}

/// Podłączenie jest wyraźną zgodą, więc od razu pozwala tej aplikacji sterować.
#[tauri::command]
pub async fn agent_connect(app_handle: AppHandle, window: WebviewWindow, app: String, on: bool) -> Reply<()> {
    let target = match app.as_str() {
        "code" => App::ClaudeCode,
        "desktop" => App::ClaudeDesktop,
        _ => return Err(words::pick("Nieznana aplikacja.", "Unknown app.").into()),
    };
    let exe = exe()?;
    let change = move || -> Reply<bool> {
        if on {
            connect::connect(target, &exe)?;
            return Ok(true);
        }
        connect::disconnect(target)?;
        Ok(connect::connections(&exe).iter().any(|c| c.connected))
    };
    let any = spawn_blocking(change).await.map_err(|e| e.to_string())??;
    // Rozłączenie ostatniej aplikacji cofa też zgodę.
    if on || !any {
        app_handle.state::<Store>().update(|c| c.agent.allow_others = on)?;
    }
    center::tell_other(&window, "links");
    Ok(())
}

/// Czy to okno rozmowy, a nie okienko nad paskiem.
pub fn is_window(app: &AppHandle, hwnd: HWND) -> bool {
    agent(app).hwnd.load(Relaxed) == hwnd.0 as isize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_agreement_is_not_an_answer() {
        assert_eq!(correction("ok"), None);
        assert_eq!(correction(" OK. "), None);
        assert_eq!(correction("Film już gra.\n\nok"), Some("Film już gra."));
        assert_eq!(correction("Nie ma takiego filmu."), Some("Nie ma takiego filmu."));
        assert_eq!(correction("Zamknąłem blok"), Some("Zamknąłem blok"));
        assert_eq!(correction(""), None);
    }

    #[test]
    fn agreed_sign_never_reaches_the_user() {
        let ended = |said: &str, tail: Option<&str>| {
            let mut talk = Talk { tail: tail.map(Into::into), ..Default::default() };
            talk.add("user", "a");
            talk.add("assistant", said);
            let changed = talk.settle();
            (changed.is_some(), talk.lines.last().unwrap().text.clone())
        };
        assert_eq!(ended("Włączam.", Some("Sprawdzam.\nok")), (true, "Sprawdzam.".into()));
        assert_eq!(ended("Włączam.", Some("ok")), (false, "Włączam.".into()));
        assert_eq!(ended("ok", None), (true, "Gotowe.".into()));
        assert_eq!(ended("Zrobione.\n\nok", None), (true, "Zrobione.".into()));
        assert_eq!(ended("Zrobione.", None), (false, "Zrobione.".into()));
    }

    #[test]
    fn says_only_what_was_not_said_yet() {
        let ended = |said: &str, tail: Option<&str>, halted: bool| {
            let mut talk = Talk { tail: tail.map(Into::into), halted, busy: true, ..Default::default() };
            talk.add("user", "a");
            talk.add("assistant", said);
            let (_, unsaid) = talk.finish();
            assert!(!talk.busy);
            unsaid
        };
        assert_eq!(ended("Włączam.", Some("ok"), false), None);
        assert_eq!(ended("Włączam.", Some("Nie ma tego filmu."), false).as_deref(), Some("Nie ma tego filmu."));
        assert_eq!(ended("Zrobione.", None, false).as_deref(), Some("Zrobione."));
        assert_eq!(ended("ok", None, false).as_deref(), Some("Gotowe."));
        for tail in [None, Some("Nie ma tego filmu.")] {
            assert_eq!(ended("Szukam", tail, true), None);
        }
        let mut talk = Talk::default();
        talk.add("step", "Klikam");
        assert_eq!(talk.finish(), (None, None), "bez odpowiedzi nie ma czego czytać");
    }

    #[test]
    fn live_words_grow_in_one_line() {
        let mut talk = Talk::default();
        talk.add("user", "a");
        assert_eq!(talk.stream("Ós", true, false), "Ós");
        assert_eq!(talk.stream("ma.", false, false), "ma.");
        assert_eq!(talk.stream("Coś jeszczo?", true, false), "\n\nCoś jeszczo?");
        assert_eq!(talk.lines.last().unwrap().text, "Ósma.\n\nCoś jeszczo?");
        // Poprawka dotyczy ostatniego akapitu.
        assert_eq!(talk.fix("Coś jeszczo?", "Coś jeszcze?").unwrap(), "Ósma.\n\nCoś jeszcze?");
        assert_eq!(talk.fix("nie ma", "Tyle.").unwrap(), "Ósma.\n\nTyle.");
    }

    #[test]
    fn late_words_stand_above_their_answer() {
        let mut talk = Talk::default();
        talk.add("user", "a");
        talk.stream("Jasne.", true, false);
        talk.stream("Ósma.", true, true);
        talk.before_reply("Która godzina?");
        let seen: Vec<_> = talk.lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(seen, ["a", "Jasne.", "Która godzina?", "Ósma."]);
    }

    #[test]
    fn codex_without_a_talk_does_nothing() {
        assert!(orphan(true, "codex-mcp-client", false));
        assert!(!orphan(true, "codex-mcp-client", true));
        assert!(!orphan(true, "claude-code", false), "asystent w Dockyard pracuje bez rozmowy głosem");
        assert!(!orphan(false, "codex-mcp-client", false), "Codex człowieka ma swoją rozmowę");
    }

    #[test]
    fn newer_reply_replaces_the_previous_one() {
        let mut talk = Talk::default();
        for (who, text) in [("user", "a"), ("assistant", "dawna"), ("user", "b"), ("step", "Otwieram")] {
            talk.add(who, text);
        }
        talk.reply("Otwieram wyniki.");
        talk.add("step", "Klikam");
        talk.reply("Włączam.");
        let seen: Vec<_> = talk.lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(seen, ["a", "dawna", "b", "Otwieram", "Klikam", "Włączam."]);
    }
}
