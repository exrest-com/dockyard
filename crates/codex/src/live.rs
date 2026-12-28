//! Rozgrzany Codex i jego wątki: jeden czyta proces, drugi oddaje zdarzenia.

use crate::{
    process::Process,
    session::{Do, Session},
    trouble, Event, Listener, Setup,
};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        mpsc::{channel, Sender},
        Arc, Mutex, MutexGuard, PoisonError,
    },
    thread,
    time::Duration,
};

/// Tyle czekamy na odpowiedź na ofertę. Sam Codex bez sieci poddaje się po około 13 sekundach.
const ANSWER_LIMIT: Duration = Duration::from_secs(20);

/// Rozgrzany Codex z naszymi narzędziami. Porzucony kończy proces razem z rozmową.
pub struct Live(Arc<Inner>);

struct Inner {
    state: Mutex<State>,
    /// Zdarzenia oddaje osobny wątek, po kolei i bez naszej blokady, bo odbiorca może od razu
    /// wywołać np. `hang_up`.
    events: Sender<Event>,
    dropped: Arc<AtomicBool>,
}

struct State {
    setup: Arc<Setup>,
    running: Option<Running>,
    /// Numer ostatnio uruchomionego procesu.
    number: u64,
}

struct Running {
    number: u64,
    process: Process,
    session: Session,
}

impl Live {
    /// Uruchamia Codexa w tle i wraca od razu; rozmowę zaczyna dopiero [`Live::connect`].
    pub fn start(setup: Setup, on_event: Listener) -> Result<Self, String> {
        let (events, received) = channel();
        let dropped = Arc::new(AtomicBool::new(false));
        let state = State { setup: Arc::new(setup), running: None, number: 0 };
        let inner = Arc::new(Inner { state: Mutex::new(state), events, dropped: dropped.clone() });
        launch(&inner, &mut inner.state())?;
        thread::spawn(move || {
            for event in received {
                if dropped.load(SeqCst) {
                    return;
                }
                on_event(event);
            }
        });
        Ok(Live(inner))
    }

    /// Zaczyna rozmowę ofertą SDP ze strony. Nie czeka: odpowiedź przychodzi jako `Answer` albo `Error`.
    /// Trwającą rozmowę zastępuje nową, bez `Closed`. `memory` to ostatnie wypowiedzi z poprzedniej,
    /// po jednej w wierszu; może być pusta.
    pub fn connect(&self, offer: &str, memory: &str) -> Result<(), String> {
        let mut state = self.0.state();
        // Człowiek mógł się od tamtej pory zalogować, a proces konta drugi raz nie przeczyta.
        if state.running.as_ref().is_none_or(|running| running.session.signed_out()) {
            launch(&self.0, &mut state)?;
        }
        let Some(running) = state.running.as_mut() else { return Err(trouble::lost().into()) };
        let (process, call) = (running.number, running.session.connect(offer, memory));
        self.0.perform(&mut state);
        drop(state);

        let inner = Arc::downgrade(&self.0);
        thread::spawn(move || {
            thread::sleep(ANSWER_LIMIT);
            let Some(inner) = inner.upgrade() else { return };
            inner.with(process, |session| session.overdue(call));
        });
        Ok(())
    }

    /// Wypowiedź człowieka podana tekstem, np. to, co padło razem z hasłem.
    pub fn write(&self, text: &str) -> Result<(), String> {
        self.talk(|session| session.write_as_owner(text))
    }

    /// Uwaga od programu, a nie od człowieka, np. że trzeba kliknąć zgodę.
    pub fn hint(&self, text: &str) -> Result<(), String> {
        self.talk(|session| session.hint(text))
    }

    /// Przerywa zlecone zadanie, zostawiając rozmowę.
    pub fn interrupt(&self) {
        let _ = self.talk(|session| {
            session.interrupt();
            Ok(())
        });
    }

    /// Cofa [`Live::interrupt`] dla zadań, które dopiero ruszą: człowiek znowu coś powiedział.
    pub fn resume(&self) {
        let _ = self.talk(|session| {
            session.resume();
            Ok(())
        });
    }

    /// Kończy rozmowę, także zlecone w niej zadanie; proces zostaje rozgrzany do następnej.
    /// Potwierdza `Closed`, chyba że żadna rozmowa nie trwała.
    pub fn hang_up(&self) {
        let _ = self.talk(|session| {
            session.hang_up();
            Ok(())
        });
    }

    fn talk(&self, act: impl FnOnce(&mut Session) -> Result<(), String>) -> Result<(), String> {
        let mut state = self.0.state();
        let running = state.running.as_mut().ok_or_else(trouble::no_talk)?;
        let result = act(&mut running.session);
        self.0.perform(&mut state);
        result
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.0.dropped.store(true, SeqCst);
        self.0.state().running = None;
    }
}

impl Inner {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Działa na sesji tego procesu, o ile nie zastąpił go nowszy.
    fn with(&self, process: u64, act: impl FnOnce(&mut Session)) -> bool {
        let mut state = self.state();
        let Some(running) = state.running.as_mut().filter(|running| running.number == process) else { return false };
        act(&mut running.session);
        self.perform(&mut state);
        true
    }

    fn perform(&self, state: &mut State) {
        let Some(running) = &mut state.running else { return };
        let mut quit = false;
        for act in running.session.todo() {
            match act {
                Do::Write(line) => running.process.write(line),
                Do::Emit(event) => drop(self.events.send(event)),
                Do::Quit => quit = true,
            }
        }
        if quit {
            state.running = None;
        }
    }
}

fn launch(inner: &Arc<Inner>, state: &mut State) -> Result<(), String> {
    let setup = state.setup.clone();
    let (process, mut output) = Process::start(setup.codex.as_deref(), None, &setup.dir, &setup.key)?;
    state.number += 1;
    let number = state.number;
    state.running = Some(Running { number, process, session: Session::new(setup) });
    inner.perform(state);

    // Wątek nie trzyma rozmowy przy życiu: porzucona zamyka proces, a z nim ten odczyt.
    let inner = Arc::downgrade(inner);
    thread::spawn(move || {
        for line in output.lines() {
            let Some(inner) = inner.upgrade() else { return };
            if !inner.with(number, |session| session.take(&line)) {
                return;
            }
        }
        let complaint = output.complaint();
        let Some(inner) = inner.upgrade() else { return };
        inner.with(number, |session| session.exited(&complaint));
    });
    Ok(())
}
