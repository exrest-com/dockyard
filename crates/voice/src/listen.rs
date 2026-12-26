//! Uchwyt do słuchania: dwa wątki (mikrofon i rozpoznawanie) oraz zmiany w locie.

use crate::{
    engine::Engine,
    events::Events,
    hearing::{lock, Control, Ears, Event, Mode, Shared, Understanding},
    mic::{self, Signal},
    wake::Wake,
};
use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::channel,
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
};

pub type Sink = Box<dyn Fn(Event) + Send + Sync>;

pub struct Options {
    /// Dowolne hasło użytkownika, co najmniej 4 litery.
    pub wake: String,
    pub mode: Mode,
}

/// Słucha, dopóki istnieje. Zwolnienie od razu oddaje mikrofon.
pub struct Listener {
    control: Shared,
    events: Events<Event>,
    stop: Arc<AtomicBool>,
    signal: Arc<Signal>,
    thread: Option<JoinHandle<()>>,
}

impl Listener {
    /// `dir` to folder wypełniony przez [`crate::models::download`]. Problemy z mikrofonem
    /// przychodzą jako `Event::Mic`, a słuchanie wraca samo, gdy przeszkoda zniknie.
    pub fn start(dir: &Path, options: Options, sink: Sink) -> Result<Self, String> {
        Self::with_engine(crate::sherpa::load(dir)?, options, sink)
    }

    pub fn with_engine(engine: Engine, options: Options, sink: Sink) -> Result<Self, String> {
        let wake = Wake::new(&options.wake)?;
        let control = Arc::new(Mutex::new(Control { mode: options.mode, wake, version: 0, flush: Vec::new() }));
        let signal = Arc::new(Signal::new()?);
        let stop = Arc::new(AtomicBool::new(false));
        let events = Events::new(sink);
        let busy = Arc::new(AtomicBool::new(false));
        let (jobs, queue) = channel();
        let Engine { detector, recognizer } = engine;
        let mut ears = Ears::new(detector, control.clone(), jobs, events.clone(), busy.clone());

        // Rozpoznawania nie czekamy przy zamykaniu: potrafi liczyć sekundę, a mikrofonu nie trzyma.
        let (shared, out, stopped, wakeup) = (control.clone(), events.clone(), stop.clone(), signal.clone());
        thread::spawn(move || {
            let mut recognizer = match recognizer() {
                Ok(recognizer) => recognizer,
                Err(message) => {
                    out.send(Event::Error { message });
                    stopped.store(true, Ordering::SeqCst);
                    wakeup.set();
                    return;
                }
            };
            out.send(Event::Ready);
            let mut understanding = Understanding::default();
            for task in queue {
                if stopped.load(Ordering::SeqCst) {
                    break;
                }
                let partial = task.is_partial();
                if let Some(event) = understanding.take(recognizer.as_mut(), task, &shared) {
                    out.send(event);
                }
                if partial {
                    busy.store(false, Ordering::SeqCst);
                }
            }
        });

        let (out, stopped, wakeup) = (events.clone(), stop.clone(), signal.clone());
        let thread = thread::Builder::new()
            .name("mikrofon".into()) // bez tłumaczenia
            .spawn(move || mic::run(&mut ears, &out, &stopped, &wakeup))
            .map_err(|error| words::say!("Nie udało się uruchomić słuchania: {error}", "Could not start listening: {error}"))?;
        Ok(Listener { control, events, stop, signal, thread: Some(thread) })
    }

    /// Trwająca wypowiedź zostaje przy trybie, w którym się zaczęła, chyba że nowy to `Dictate`
    /// albo `Off`: wtedy przepada. Skończone przyjdą zawsze.
    pub fn set_mode(&self, mode: Mode) {
        self.change(|control| control.mode = mode);
    }

    pub fn mode(&self) -> Mode {
        lock(&self.control).mode
    }

    pub fn set_wake(&self, phrase: &str) -> Result<(), String> {
        let wake = Wake::new(phrase)?;
        self.change(|control| control.wake = wake);
        Ok(())
    }

    /// Przepisz to, co już powiedziano, bez czekania na ciszę. Wołaj przed `set_mode`,
    /// np. gdy użytkownik wyłącza dyktowanie przyciskiem. Koniec potwierdza `Event::Flushed`.
    pub fn flush(&self) {
        self.change(|control| control.flush.push(control.mode));
    }

    fn change(&self, change: impl FnOnce(&mut Control)) {
        let mut control = lock(&self.control);
        change(&mut control);
        control.version += 1;
        drop(control);
        self.signal.set();
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.events.close();
        self.stop.store(true, Ordering::SeqCst);
        self.signal.set();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
