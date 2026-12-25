//! Strona usługi: jeden klient, jeden wątek. Bez klienta wentylatory należą do automatu.

use crate::{engine::Engine, journal::Journal, Ask, Rule, Source};
use pipe::{Event, Listener, Pipe};
use std::{
    io::{self, ErrorKind},
    sync::atomic::{AtomicU64, Ordering::Relaxed},
    time::{Duration, Instant},
};
use windows::Win32::System::WindowsProgramming::QueryUnbiasedInterruptTime;

/// Nazwa potoku usługi.
pub const PIPE: &str = "Dockyard-fans";
const LONGEST: usize = 64 * 1024;

pub struct Pace {
    /// Odstęp między odczytami.
    pub every: Duration,
    /// Tyle usługa czeka na pierwszego klienta.
    pub first: Duration,
    /// Po takiej ciszy uznaje, że klient się zawiesił.
    pub silence: Duration,
}

pub const PACE: Pace = Pace { every: Duration::from_millis(1500), first: Duration::from_secs(12), silence: Duration::from_secs(15) };
/// Tyle odczytów z rzędu bez żadnej temperatury znaczy, że sterownik karty zniknął, np. przy aktualizacji.
const DEAD: u32 = 8;

/// Obsługuje jednego klienta od początku do końca. Zawsze kończy oddaniem wentylatorów.
pub fn serve(mut listener: Listener, stop: &Event, source: &mut dyn Source, journal: Journal, pace: &Pace) {
    let mut engine = Engine::new(journal);
    engine.give_back_all(source);
    alive();
    if let Ok(pipe) = listener.accept_within(stop, pace.first) {
        let _ = talk(&pipe, stop, source, &mut engine, pace);
    }
    engine.give_back_all(source);
}

fn talk(pipe: &Pipe, stop: &Event, source: &mut dyn Source, engine: &mut Engine, pace: &Pace) -> io::Result<()> {
    let mut rules: Vec<Rule> = Vec::new();
    let mut waiting = Vec::new();
    let mut buffer = [0; 4096];
    let (mut heard, mut next, mut dead) = (Instant::now(), Instant::now(), 0);
    let mut state = Vec::new();
    while !stop.is_set() && heard.elapsed() < pace.silence && dead < DEAD {
        let now = Instant::now();
        if now >= next {
            let fresh = engine.tick(source, &rules, now);
            dead = if fresh.sensors.iter().any(|sensor| sensor.heat.is_some()) { 0 } else { dead + 1 };
            state = serde_json::to_vec(&fresh)?;
            state.push(b'\n');
            next = now + pace.every;
            alive();
        }
        let count = match pipe.read_within(&mut buffer, Some(stop), next.saturating_duration_since(Instant::now())) {
            Ok(0) => return Ok(()),
            Ok(count) => count,
            Err(e) if e.kind() == ErrorKind::TimedOut => continue,
            Err(e) => return Err(e),
        };
        waiting.extend_from_slice(&buffer[..count]);
        while let Some(end) = waiting.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = waiting.drain(..=end).collect();
            let ask: Ask = serde_json::from_slice(&line)?;
            if !ask.is_sound() {
                return Err(ErrorKind::InvalidData.into());
            }
            if ask.rules != rules {
                (rules, next) = (ask.rules, Instant::now()); // nowa krzywa działa od razu
            }
            heard = Instant::now();
            pipe.write_within(&state, Duration::from_secs(2))?;
        }
        if waiting.len() > LONGEST {
            return Err(ErrorKind::InvalidData.into());
        }
    }
    Ok(())
}

/// Kiedy ostatnio pętla dała znak życia.
static ALIVE: AtomicU64 = AtomicU64::new(0);

pub fn alive() {
    ALIVE.store(awake(), Relaxed);
}

/// Od ilu sekund pętla milczy.
pub fn silent_for() -> u64 {
    awake().saturating_sub(ALIVE.load(Relaxed))
}

/// Sekundy pracy komputera bez czasu uśpienia, żeby sen nie wyglądał jak zawieszenie.
fn awake() -> u64 {
    let mut time = 0;
    unsafe {
        let _ = QueryUnbiasedInterruptTime(&mut time);
    }
    time / 10_000_000
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{client::Client, Curve, Driven, Fan, Hands, Reading, Sensor, State};
    use std::{sync::Arc, sync::Mutex, thread};

    #[derive(Default)]
    struct Card {
        manual: Arc<Mutex<Option<u8>>>,
        broken: bool,
    }

    impl Source for Card {
        fn read(&mut self) -> Reading {
            let manual = *self.manual.lock().unwrap();
            let fan = Fan {
                id: "fan0".into(), name: "Wentylator".into(), device: "Karta".into(), pump: false, min: 30, max: 100, rest: true,
                own: Some("core".into()), speed: manual, rpm: None,
                hands: Some(if manual.is_some() { Hands::Manual } else { Hands::Auto }), target: manual,
            };
            let heat = (!self.broken).then_some(60);
            Reading { sensors: vec![Sensor { id: "core".into(), name: "Karta".into(), heat, hot: 88 }], fans: vec![fan] }
        }

        fn set(&mut self, _: &str, speed: u8) -> Result<(), String> {
            *self.manual.lock().unwrap() = Some(speed);
            Ok(())
        }

        fn release(&mut self, _: &str) -> Result<(), String> {
            *self.manual.lock().unwrap() = None;
            Ok(())
        }
    }

    const QUICK: Pace = Pace { every: Duration::from_millis(20), first: Duration::from_millis(1500), silence: Duration::from_millis(400) };

    struct Scene {
        name: String,
        manual: Arc<Mutex<Option<u8>>>,
        stop: Arc<Event>,
        helper: thread::JoinHandle<()>,
    }

    fn scene(name: &str, broken: bool) -> Scene {
        let name = format!("dockyard-fans-{name}-{}", std::process::id());
        let mut card = Card { broken, ..Default::default() };
        let (manual, stop) = (card.manual.clone(), Arc::new(Event::new().unwrap()));
        let listener = Listener::new(&name).unwrap();
        let ending = stop.clone();
        let helper = thread::spawn(move || serve(listener, &ending, &mut card, Journal::default(), &QUICK));
        Scene { name, manual, stop, helper }
    }

    fn rules() -> Vec<Rule> {
        vec![Rule { fan: "fan0".into(), curve: Curve(vec![(40, 30), (80, 90)]), sensors: vec!["core".into()] }]
    }

    fn until(mut what: impl FnMut() -> bool) {
        let start = Instant::now();
        while !what() {
            assert!(start.elapsed() < Duration::from_secs(5), "za długo");
            thread::sleep(Duration::from_millis(5));
        }
    }

    impl Scene {
        fn client(&self) -> Client {
            Client::over(pipe::connect(&self.name).unwrap())
        }

        fn drives(&self, client: &mut Client) -> State {
            let mut state = client.ask(&rules()).unwrap();
            until(|| {
                state = client.ask(&rules()).unwrap();
                state.fans[0].driven.is_some()
            });
            state
        }

        /// Usługa się skończyła, a wentylator należy do automatu.
        fn ends_clean(self) {
            self.helper.join().unwrap();
            assert_eq!(*self.manual.lock().unwrap(), None);
        }
    }

    #[test]
    fn drives_while_someone_asks_and_returns_the_fan_when_they_leave() {
        let scene = scene("zwykle", false);
        let mut client = scene.client();
        let state = scene.drives(&mut client);
        assert_eq!((state.fans[0].driven, state.fans[0].wish, *scene.manual.lock().unwrap()), (Some(Driven::Curve), Some(60), Some(60)));
        thread::sleep(QUICK.silence / 2);
        client.ask(&rules()).unwrap();
        thread::sleep(QUICK.silence / 2);
        assert_eq!(client.ask(&rules()).unwrap().version, crate::VERSION, "pytania podtrzymują pracę");
        drop(client);
        scene.ends_clean();
    }

    #[test]
    fn a_hung_program_loses_the_fan() {
        let scene = scene("cisza", false);
        let mut client = scene.client();
        scene.drives(&mut client);
        until(|| scene.helper.is_finished());
        assert!(client.ask(&rules()).is_err());
        scene.ends_clean();
    }

    #[test]
    fn stops_when_told_and_when_nobody_comes() {
        let told = scene("stop", false);
        let mut client = told.client();
        told.drives(&mut client);
        told.stop.set();
        told.ends_clean();
        scene("nikt", false).ends_clean();
    }

    #[test]
    fn nonsense_ends_the_talk() {
        let long = "x".repeat(LONGEST + 5000);
        let wild = r#"{"rules":[{"fan":"fan0","curve":[[50,90],[60,10]],"sensors":["core"]}]}"#;
        for (name, text) in [("smieci", "co?\n"), ("dlugie", long.as_str()), ("krzywa", &format!("{wild}\n"))] {
            let scene = scene(name, false);
            let mut client = scene.client();
            scene.drives(&mut client);
            let _ = client.pipe().write_all(text.as_bytes());
            until(|| scene.helper.is_finished());
            scene.ends_clean();
        }
    }

    #[test]
    fn gives_up_when_the_card_driver_disappears() {
        let scene = scene("sterownik", true);
        let mut client = scene.client();
        until(|| client.ask(&rules()).is_err());
        scene.ends_clean();
    }

    /// Prawdziwa karta i pusta lista krzywych: niczego nie zmienia.
    #[test]
    #[ignore = "wymaga karty NVIDIA"]
    fn shows_this_card() {
        let name = format!("dockyard-fans-karta-{}", std::process::id());
        let listener = Listener::new(&name).unwrap();
        let helper = thread::spawn(move || {
            let mut card = crate::Nvidia::open().unwrap();
            serve(listener, &Event::new().unwrap(), &mut card, Journal::default(), &PACE);
        });
        let mut client = Client::over(pipe::connect(&name).unwrap());
        let state = client.ask(&[]).unwrap();
        println!("{state:#?}");
        assert!(state.fans.iter().all(|fan| fan.driven.is_none()));
        drop(client);
        helper.join().unwrap();
    }
}
