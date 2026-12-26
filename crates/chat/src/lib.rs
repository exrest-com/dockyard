//! Rozmowa z Claude przez lokalny program Claude Code, na koncie użytkownika i bez klucza API.
//! Jeden proces czeka rozgrzany w tle, bo jego start trwa dłużej niż reszta naszej pracy.

pub mod account;
pub mod gemini;
mod process;
mod progress;
mod protocol;
pub mod usage;

pub use process::find_claude;
use process::Process;
use progress::Progress;
use serde::Serialize;
use serde_json::Value;
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
    thread,
    time::Duration,
};

/// Tyle czekamy, aż Claude sam przerwie turę; potem zastępuje go nowy proces.
const STOP_LIMIT: Duration = Duration::from_secs(3);

fn lost() -> &'static str {
    words::pick(
        "Claude niespodziewanie zakończył pracę. Wyślij polecenie jeszcze raz.",
        "Claude stopped unexpectedly. Send your message again.",
    )
}

pub struct Setup {
    /// `None` = poszukaj samodzielnie, patrz [`find_claude`].
    pub claude: Option<PathBuf>,
    /// Katalog osobnego konta, patrz [`account`]. `None` = to samo konto, co w Claude Code.
    pub account: Option<PathBuf>,
    /// Program z serwerem MCP i jego argumenty, zwykle `Dockyard.exe --mcp`.
    pub exe: PathBuf,
    pub mcp_args: Vec<String>,
    /// Trafia do serwera MCP jako `DOCKYARD_AGENT_KEY`; nie widać go w wierszu poleceń.
    pub key: String,
    /// Pusty katalog roboczy.
    pub dir: PathBuf,
    pub model: String,
    pub effort: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Event {
    /// Claude i narzędzia czekają na polecenia.
    Ready,
    Text { delta: String },
    /// Nazwa bez przedrostka `mcp__dockyard__`.
    Tool { name: String, input: Value },
    /// Koniec pracy, także przerwanej przez [`Chat::stop`].
    Done { ms: u64 },
    /// Też kończy pracę: `Done` już po nim nie przyjdzie.
    Error { message: String, login: bool },
    /// Procesu już nie ma. Następne [`Chat::send`] uruchomi nowy, z pustą rozmową.
    Exit,
}

type Listener = Box<dyn Fn(Event) + Send + Sync>;

pub struct Chat(Arc<Inner>);

struct Inner {
    state: Mutex<State>,
    on_event: Listener,
}

struct State {
    setup: Setup,
    live: Option<Live>,
    counter: u64,
}

struct Live {
    id: u64,
    process: Process,
    progress: Progress,
}

impl Chat {
    /// Uruchamia Claude w tle. Gotowość zgłasza `Ready`, ale pisać można od razu.
    pub fn start(setup: Setup, on_event: Listener) -> Result<Self, String> {
        let state = State { setup, live: None, counter: 0 };
        let inner = Arc::new(Inner { state: Mutex::new(state), on_event });
        launch(&inner, &mut inner.state())?;
        Ok(Chat(inner))
    }

    /// Nowe polecenie albo, gdy Claude pracuje, uwaga do trwającego zadania.
    pub fn send(&self, text: &str) -> Result<(), String> {
        let mut state = self.0.state();
        if state.live.as_ref().is_none_or(|live| live.progress.outdated()) {
            launch(&self.0, &mut state)?;
        }
        let id = protocol::message_id(state.next());
        let live = state.live.as_mut().ok_or_else(lost)?;
        live.process.write(protocol::message(&id, text));
        live.progress.sent(id);
        Ok(())
    }

    /// Przerywa pracę, zostawiając rozmowę. Koniec potwierdza `Done`.
    pub fn stop(&self) {
        let mut state = self.0.state();
        let request = protocol::interrupt(state.next());
        let Some(live) = state.live.as_mut().filter(|live| live.progress.busy.is_some()) else { return };
        live.process.write(request);
        let (id, since) = (live.id, live.progress.busy);
        drop(state);

        let inner = Arc::downgrade(&self.0);
        thread::spawn(move || {
            thread::sleep(STOP_LIMIT);
            let Some(inner) = inner.upgrade() else { return };
            let mut state = inner.state();
            let stuck = state.live.as_ref().is_some_and(|live| live.id == id && live.progress.busy == since);
            if !stuck {
                return;
            }
            let restarted = launch(&inner, &mut state);
            drop(state);
            inner.emit(Event::Done { ms: progress::elapsed(since) });
            if let Err(message) = restarted {
                inner.emit(Event::Error { message, login: false });
            }
        });
    }

    /// Nowa rozmowa: świeży proces rozgrzewa się od razu, a stary znika razem ze swoją pracą, bez `Done`.
    pub fn reset(&self) {
        let mut state = self.0.state();
        let started = launch(&self.0, &mut state);
        drop(state);
        if let Err(message) = started {
            self.0.emit(Event::Error { message, login: false });
        }
    }

    /// Zmienia model od następnej odpowiedzi, bez utraty rozmowy.
    pub fn configure(&self, model: impl Into<String>, effort: impl Into<String>) {
        let mut state = self.0.state();
        state.setup.model = model.into();
        state.setup.effort = effort.into();
        let requests = [
            protocol::set_model(state.next(), &state.setup.model),
            protocol::set_effort(state.next(), &state.setup.effort),
        ];
        if let Some(live) = &state.live {
            requests.into_iter().for_each(|request| live.process.write(request));
        }
    }
}

impl Drop for Chat {
    fn drop(&mut self) {
        self.0.state().live = None;
    }
}

impl State {
    fn next(&mut self) -> u64 {
        self.counter += 1;
        self.counter
    }
}

impl Inner {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    /// Wołane bez blokady stanu, bo odbiorca może od razu wywołać np. `stop`.
    fn emit(&self, event: Event) {
        (self.on_event)(event);
    }
}

/// Zastępuje bieżący proces nowym.
fn launch(inner: &Arc<Inner>, state: &mut State) -> Result<(), String> {
    state.live = None;
    let id = state.next();
    let (process, mut output) = Process::start(&state.setup)?;
    process.write(protocol::hello(id));
    state.live = Some(Live { id, process, progress: Progress::default() });

    // Wątek nie trzyma rozmowy przy życiu: porzucona zamyka proces, a z nim ten odczyt.
    let inner = Arc::downgrade(inner);
    thread::spawn(move || {
        for line in output.lines() {
            let Some(inner) = inner.upgrade() else { return };
            for signal in protocol::parse(&line) {
                let event = {
                    let mut state = inner.state();
                    let Some(live) = state.live.as_mut().filter(|live| live.id == id) else { return };
                    live.progress.take(signal)
                };
                if let Some(event) = event {
                    inner.emit(event);
                }
            }
        }
        let Some(inner) = inner.upgrade() else { return };
        let Some(live) = inner.state().live.take_if(|live| live.id == id) else { return };
        let interrupted = live.progress.unfinished();
        drop(live); // razem z procesem potomnym, który mógłby jeszcze trzymać wyjście błędów
        if interrupted {
            let message = match output.complaint() {
                Some(reason) => words::say!("Claude nie działa: {reason}", "Claude is not working: {reason}"),
                None => lost().into(),
            };
            inner.emit(Event::Error { message, login: false });
        }
        inner.emit(Event::Exit);
    });
    Ok(())
}
