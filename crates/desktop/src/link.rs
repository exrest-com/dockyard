//! Rozmowa wątku silnika z wątkiem, który wywołał narzędzie. Obiekty COM zostają na jednym wątku,
//! `Host` na drugim, a człowiek może przerwać nawet wtedy, gdy cudzy program nie odpowiada.

use crate::input;
use agent_api::{Host, Output};
use serde_json::Value;
use std::{
    cell::Cell,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{channel, Receiver, RecvTimeoutError, Sender},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED};

/// Jak często sprawdzamy, czy człowiek kazał przerwać.
const TICK: Duration = Duration::from_millis(25);
/// Tyle dajemy silnikowi na dokończenie kroku i opis przerwanej pracy.
const GRACE: Duration = Duration::from_millis(400);

/// Dlaczego praca nie doszła do końca.
#[derive(Debug, PartialEq)]
pub enum Halt {
    Stopped,
    Failed(String),
}

impl std::fmt::Display for Halt {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Halt::Stopped => f.write_str("stopped by the user"),
            Halt::Failed(text) => f.write_str(text),
        }
    }
}

pub type Done<T> = Result<T, Halt>;

/// Jak poważny jest krok, o który pytamy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Weight {
    /// Zwykły i łatwy do cofnięcia; człowiek może nas z takich pytań zwolnić.
    Basic,
    /// Wszystko inne, także to, czego nie umiemy ocenić. O to pytamy zawsze.
    Serious,
}

impl From<String> for Halt {
    fn from(text: String) -> Self {
        Halt::Failed(text)
    }
}

impl From<&str> for Halt {
    fn from(text: &str) -> Self {
        Halt::Failed(text.to_owned())
    }
}

impl From<windows::core::Error> for Halt {
    fn from(error: windows::core::Error) -> Self {
        Halt::Failed(format!("Windows error: {error}"))
    }
}

pub struct Job {
    pub name: String,
    pub args: Value,
    pub link: Link,
}

enum Event {
    Step(String, Sender<bool>),
    Confirm(String, Weight, Sender<bool>),
    Say(String),
    Touch([i32; 4]),
    Done(Output),
}

/// Koniec kanału po stronie silnika.
pub struct Link {
    events: Sender<Event>,
    stopped: Arc<AtomicBool>,
    /// Chwila, po której przerywamy pracę sami.
    deadline: Cell<Option<Instant>>,
}

impl Link {
    /// Kanał dla testów, w których człowiek zawsze odpowiada tak samo. Zapisuje zadane pytania.
    #[cfg(test)]
    pub fn answering(agrees: bool) -> (Link, Arc<std::sync::Mutex<Vec<String>>>) {
        let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = asked.clone();
        let link = Link::reacting(move |question| {
            log.lock().unwrap().push(question.to_owned());
            agrees
        });
        (link, asked)
    }

    /// Jak `answering`, ale człowiek zwolnił nas z pytań o zwykłe rzeczy, a na resztę się nie zgadza.
    #[cfg(test)]
    pub fn trusting() -> (Link, Arc<std::sync::Mutex<Vec<String>>>) {
        let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = asked.clone();
        let link = Link::weighing(move |question, weight| {
            if weight == Weight::Serious {
                log.lock().unwrap().push(question.to_owned());
            }
            weight == Weight::Basic
        });
        (link, asked)
    }

    /// Kanał dla testów, w których w czasie pytania coś się dzieje.
    #[cfg(test)]
    pub fn reacting(mut answer: impl FnMut(&str) -> bool + Send + 'static) -> Link {
        Link::weighing(move |question, _| answer(question))
    }

    #[cfg(test)]
    fn weighing(mut answer: impl FnMut(&str, Weight) -> bool + Send + 'static) -> Link {
        let (events, rx) = channel();
        thread::spawn(move || {
            for event in rx {
                match event {
                    Event::Confirm(question, weight, reply) => drop(reply.send(answer(&question, weight))),
                    Event::Step(_, reply) => drop(reply.send(false)),
                    _ => {}
                }
            }
        });
        Link { events, stopped: Arc::default(), deadline: Cell::new(None) }
    }

    pub fn check(&self) -> Done<()> {
        if self.stopped.load(Ordering::Relaxed) {
            return Err(Halt::Stopped);
        }
        match self.deadline.get() {
            Some(end) if Instant::now() > end => Err("the time limit for repeated steps has passed".into()),
            _ => Ok(()),
        }
    }

    pub fn limit(&self, end: Option<Instant>) {
        self.deadline.set(end);
    }

    /// Mówi człowiekowi, co zaraz zrobimy, i upewnia się, że nie kazał przerwać.
    pub fn step(&self, text: String) -> Done<()> {
        self.check()?;
        match self.ask(|reply| Event::Step(text, reply)) {
            Some(false) => Ok(()),
            _ => Err(Halt::Stopped),
        }
    }

    /// Prosi o zgodę. Bez pytania dostaje ją tylko krok `Basic`, gdy człowiek nas z takich zwolnił; kto woła,
    /// i tak musi potem sprawdzić, czy cel się nie zmienił.
    pub fn confirm(&self, question: String, weight: Weight) -> Done<()> {
        self.check()?;
        // Człowiek zaraz kliknie w okno Dockyard, więc musi ono znowu łapać mysz. Potem celujemy od nowa.
        input::lower_veils();
        let (asked, presses) = (Instant::now(), input::human_presses());
        let agreed = self.ask(|reply| Event::Confirm(question.clone(), weight, reply)).ok_or(Halt::Stopped)?;
        input::forget_presses_since(presses);
        // Namysł człowieka nie zjada czasu na kroki.
        self.deadline.set(self.deadline.get().map(|end| end + asked.elapsed()));
        self.check()?;
        if agreed {
            return Ok(());
        }
        Err(Halt::Failed(format!(
            "the user was asked \"{question}\" and declined. Do not try to do it another way; ask the user what they want instead"
        )))
    }

    /// Odpowiedź dla człowieka. Nie czekamy, aż ją zobaczy.
    pub fn say(&self, text: String) {
        let _ = self.events.send(Event::Say(text));
    }

    /// Miejsce na ekranie, którego zaraz dotknie krok. Też bez czekania.
    pub fn touch(&self, place: [i32; 4]) {
        let _ = self.events.send(Event::Touch(place));
    }

    fn ask(&self, event: impl FnOnce(Sender<bool>) -> Event) -> Option<bool> {
        let (reply, answer) = channel();
        self.events.send(event(reply)).ok()?;
        answer.recv().ok()
    }

    pub fn sleep(&self, time: Duration) -> Done<()> {
        let start = Instant::now();
        loop {
            self.check()?;
            let left = time.saturating_sub(start.elapsed());
            if left.is_zero() {
                return Ok(());
            }
            thread::sleep(left.min(TICK));
        }
    }

    pub fn finish(&self, output: Output) {
        let _ = self.events.send(Event::Done(output));
    }

    /// Wykonuje pracę na osobnym wątku i czeka najwyżej `limit`. `None` = wciąż trwa: tak kończy
    /// się np. kliknięcie, które otworzyło okno modalne i wróci dopiero po jego zamknięciu.
    pub fn detached<T: Send + 'static>(
        &self,
        mode: Apartment,
        limit: Duration,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Done<Option<T>> {
        let (tx, rx) = channel();
        let started = thread::Builder::new().spawn(move || {
            let com = Com::new(mode);
            let result = work();
            drop(com);
            let _ = tx.send(result);
        });
        started.map_err(|e| format!("Windows could not start a thread: {e}"))?;
        let start = Instant::now();
        loop {
            match rx.recv_timeout(TICK) {
                Ok(result) => return Ok(Some(result)),
                Err(RecvTimeoutError::Disconnected) => return Err("the operation crashed".into()),
                Err(RecvTimeoutError::Timeout) if start.elapsed() >= limit => return Ok(None),
                Err(RecvTimeoutError::Timeout) => self.check()?,
            }
        }
    }
}

/// Przekazuje na inny wątek obiekty UI Automation. Wolno to robić tylko między wątkami MTA.
pub struct Shared<T>(pub T);

unsafe impl<T> Send for Shared<T> {}

impl<T> Shared<T> {
    /// Metoda zamiast pola, bo domknięcie przejęłoby samo pole, już bez `Send`.
    pub fn take(self) -> T {
        self.0
    }
}

#[derive(Clone, Copy)]
pub enum Apartment {
    /// UI Automation.
    Multi,
    /// Powłoka Windows.
    Single,
}

/// Inicjuje COM na bieżącym wątku i sprząta po wyjściu z zakresu.
pub struct Com(bool);

impl Com {
    pub fn new(mode: Apartment) -> Self {
        let flags: COINIT = match mode {
            Apartment::Multi => COINIT_MULTITHREADED,
            Apartment::Single => COINIT_APARTMENTTHREADED,
        };
        Com(unsafe { CoInitializeEx(None, flags) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() }
        }
    }
}

/// Zleca narzędzie silnikowi i obsługuje jego pytania, aż przyjdzie wynik.
pub fn call(jobs: &Sender<Job>, name: &str, args: &Value, host: &dyn Host) -> Output {
    let (tx, rx) = channel();
    let stopped = Arc::new(AtomicBool::new(host.stopped()));
    let link = Link { events: tx, stopped: stopped.clone(), deadline: Cell::new(None) };
    let job = Job { name: name.to_owned(), args: args.clone(), link };
    if jobs.send(job).is_err() {
        return Output::error("The desktop engine is not running.");
    }
    listen(&rx, &stopped, host)
}

fn listen(events: &Receiver<Event>, stopped: &AtomicBool, host: &dyn Host) -> Output {
    let mut deadline = None;
    loop {
        if deadline.is_none() && host.stopped() {
            stopped.store(true, Ordering::Relaxed);
            deadline = Some(Instant::now() + GRACE);
        }
        if deadline.is_some_and(|end| Instant::now() > end) {
            return Output::error("Stopped by the user.");
        }
        match events.recv_timeout(TICK) {
            Ok(Event::Step(text, reply)) => {
                host.step(&text);
                let _ = reply.send(host.stopped());
            }
            Ok(Event::Confirm(question, weight, reply)) => {
                let _ = reply.send((weight == Weight::Basic && host.trusts()) || host.confirm(&question));
            }
            Ok(Event::Say(text)) => host.say(&text),
            Ok(Event::Touch(place)) => host.touch(place),
            Ok(Event::Done(output)) => return output,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Output::error("The desktop engine crashed."),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trust_covers_only_basic_steps() {
        struct Person(bool, bool, std::sync::Mutex<usize>);
        impl Host for Person {
            fn step(&self, _: &str) {}
            fn stopped(&self) -> bool {
                false
            }
            fn confirm(&self, _: &str) -> bool {
                *self.2.lock().unwrap() += 1;
                self.1
            }
            fn trusts(&self) -> bool {
                self.0
            }
        }
        // (ufa, zgadza się, waga) -> (ile pytań, czy krok wolno zrobić)
        for (trusts, agrees, weight, asked, goes) in [
            (true, false, Weight::Basic, 0, true),
            (true, false, Weight::Serious, 1, false),
            (true, true, Weight::Serious, 1, true),
            (false, false, Weight::Basic, 1, false),
            (false, true, Weight::Basic, 1, true),
            (false, false, Weight::Serious, 1, false),
        ] {
            let person = Person(trusts, agrees, Default::default());
            let (events, rx) = channel();
            let link = Link { events, stopped: Arc::default(), deadline: Cell::new(None) };
            let work = thread::spawn(move || {
                let done = link.confirm("Na pewno?".into(), weight).is_ok();
                link.finish(Output::text(done.to_string()));
            });
            let output = listen(&rx, &AtomicBool::new(false), &person);
            work.join().unwrap();
            assert_eq!((*person.2.lock().unwrap(), output.text), (asked, goes.to_string()), "{trusts} {agrees} {weight:?}");
        }
    }

    #[test]
    fn time_limit_ends_work_but_stop_goes_first() {
        let (events, _rx) = channel();
        let link = Link { events, stopped: Arc::default(), deadline: Cell::new(None) };
        assert_eq!(link.sleep(Duration::from_millis(1)), Ok(()));
        link.limit(Some(Instant::now() + Duration::from_millis(30)));
        let start = Instant::now();
        assert!(matches!(link.sleep(Duration::from_secs(5)), Err(Halt::Failed(why)) if why.contains("time limit")));
        assert!(start.elapsed() < Duration::from_millis(200));
        link.stopped.store(true, Ordering::Relaxed);
        assert_eq!(link.check(), Err(Halt::Stopped));
    }
}
