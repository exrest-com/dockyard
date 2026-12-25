//! Strona usługi: jeden klient, jeden wątek. Bez klienta wentylatory należą do automatu.

use crate::{engine::Engine, machine::Lookout, Ask, Source, State, VERSION};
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
/// Co tyle próbujemy oddać wentylator po poprzedniej usłudze, gdy nikt się nie odzywa.
const AGAIN: Duration = Duration::from_secs(1);

/// Obsługuje jednego klienta od początku do końca. Zawsze kończy oddaniem wentylatorów.
pub fn serve(mut listener: Listener, stop: &Event, desk: &mut Desk, pace: &Pace) {
    let start = Instant::now();
    loop {
        let left = pace.first.saturating_sub(start.elapsed());
        let patience = if desk.engine.is_clear() { left } else { left.min(AGAIN) };
        match listener.accept_within(stop, patience) {
            Ok(pipe) => {
                let _ = talk(&pipe, stop, desk, pace);
                break;
            }
            Err(e) if e.kind() == ErrorKind::TimedOut && patience < left => desk.engine.give_back_all(desk.card),
            Err(_) => break,
        }
    }
    desk.engine.give_back_all(desk.card);
}

/// Wszystko, czym usługa się zajmuje.
pub struct Desk<'a> {
    pub card: &'a mut dyn Source,
    pub engine: &'a mut Engine,
    pub lookout: &'a mut Lookout,
    /// Tyle odczytów z rzędu karta milczy.
    dead: u32,
    /// To samo, gdy kartą nikt nie steruje, a słucha jej tylko wentylator obudowy.
    deaf: u32,
}

impl<'a> Desk<'a> {
    pub fn new(card: &'a mut dyn Source, engine: &'a mut Engine, lookout: &'a mut Lookout) -> Self {
        Self { card, engine, lookout, dead: 0, deaf: 0 }
    }

    /// Jeden odczyt i wszystko, co z niego wynika, gotowe do wysłania.
    fn turn(&mut self, ask: &Ask) -> io::Result<Vec<u8>> {
        let now = Instant::now();
        // Karty, której wentylator jeszcze trzymamy, pilnujemy także wtedy, gdy nikt już o nią nie prosi.
        let steers = ask.card || !self.engine.is_clear();
        let mut state = if steers {
            self.engine.tick(self.card, &ask.rules, now)
        } else {
            State { version: VERSION, ..State::default() }
        };
        // Wentylator obudowy może słuchać karty, którą nikt nie steruje.
        let ours = |sensor: &String| sensor.starts_with("cpu/") || sensor.starts_with("board/");
        let guests = if steers {
            state.sensors.clone()
        } else if ask.sockets.iter().flat_map(|rule| &rule.sensors).any(|sensor| !ours(sensor)) {
            let sensors = self.card.read().sensors;
            self.deaf = if sensors.iter().any(|sensor| sensor.heat.is_some()) { 0 } else { self.deaf + 1 };
            if self.deaf >= DEAD {
                self.deaf = 0;
                self.card.rest(); // sterownik karty mógł się przeładować, więc otwieramy ją od nowa
            }
            sensors
        } else {
            self.card.rest();
            Vec::new()
        };
        let silent = !state.sensors.is_empty() && state.sensors.iter().all(|sensor| sensor.heat.is_none());
        self.dead = if silent { self.dead + 1 } else { 0 };
        state.trouble = state.trouble.or_else(|| self.card.trouble());
        self.lookout.beware(ask.rival);
        state.machine = self.lookout.look(ask.machine, &ask.sockets, guests);
        alive();
        let mut line = serde_json::to_vec(&state)?;
        line.push(b'\n');
        Ok(line)
    }
}

fn talk(pipe: &Pipe, stop: &Event, desk: &mut Desk, pace: &Pace) -> io::Result<()> {
    let mut ask = Ask::default();
    let mut waiting = Vec::new();
    let mut buffer = [0; 4096];
    let mut heard = Instant::now();
    let mut state = desk.turn(&ask)?;
    let mut next = heard + pace.every;
    while !stop.is_set() && heard.elapsed() < pace.silence && desk.dead < DEAD && !desk.lookout.is_stuck() {
        if Instant::now() >= next {
            state = desk.turn(&ask)?;
            next = Instant::now() + pace.every;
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
            let fresh: Ask = serde_json::from_slice(&line)?;
            if !fresh.is_sound() {
                return Err(ErrorKind::InvalidData.into());
            }
            if fresh != ask {
                // Zmiana działa od razu, a odpowiedź już o niej wie.
                ask = fresh;
                state = desk.turn(&ask)?;
                next = Instant::now() + pace.every;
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
pub fn awake() -> u64 {
    let mut time = 0;
    unsafe {
        let _ = QueryUnbiasedInterruptTime(&mut time);
    }
    time / 10_000_000
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{client::Client, journal::Journal, machine, Curve, Driven, Fan, Hands, Reading, Rule, Sensor, State};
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
        board: machine::tests::Fake,
    }

    fn scene(name: &str, broken: bool) -> Scene {
        let name = format!("dockyard-fans-{name}-{}", std::process::id());
        let mut card = Card { broken, ..Default::default() };
        let (manual, stop) = (card.manual.clone(), Arc::new(Event::new().unwrap()));
        let listener = Listener::new(&name).unwrap();
        let ending = stop.clone();
        let board = machine::tests::Fake::with_fans(55);
        let fake = board.clone();
        let helper = thread::spawn(move || {
            let mut watch = Lookout::over(move || fake.keeper(), Duration::from_secs(8));
            serve(listener, &ending, &mut Desk::new(&mut card, &mut Engine::new(Journal::default()), &mut watch), &QUICK)
        });
        Scene { name, manual, stop, helper, board }
    }

    fn rules() -> Ask {
        let rule = Rule { fan: "fan0".into(), curve: Curve(vec![(40, 30), (80, 90)]), sensors: vec!["core".into()] };
        Ask { card: true, rules: vec![rule], ..Ask::default() }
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

    /// Po awarii sterownik karty wstaje chwilę później niż usługa, a programu nikt nie włączył.
    #[test]
    fn keeps_trying_to_return_a_fan_while_nobody_calls() {
        struct Late(Instant, Card);
        impl Source for Late {
            fn read(&mut self) -> Reading {
                if self.0.elapsed() < Duration::from_millis(1200) { Reading::default() } else { self.1.read() }
            }
            fn set(&mut self, fan: &str, speed: u8) -> Result<(), String> {
                self.1.set(fan, speed)
            }
            fn release(&mut self, fan: &str) -> Result<(), String> {
                if self.0.elapsed() < Duration::from_millis(1200) { Err("wstaje".into()) } else { self.1.release(fan) }
            }
        }
        let start = Instant::now();
        let mut card = Late(start, Card { manual: Arc::new(Mutex::new(Some(30))), broken: false });
        let manual = card.1.manual.clone();
        let freed = thread::spawn(move || {
            until(|| manual.lock().unwrap().is_none());
            start.elapsed()
        });
        let mut journal = Journal::default();
        journal.take("fan0").unwrap();
        let listener = Listener::new(&format!("dockyard-fans-spozniona-{}", std::process::id())).unwrap();
        let (stop, mut engine, mut lookout) = (Event::new().unwrap(), Engine::new(journal), Lookout::over(|| unreachable!(), QUICK.silence));
        let pace = Pace { first: Duration::from_millis(2500), ..QUICK };
        serve(listener, &stop, &mut Desk::new(&mut card, &mut engine, &mut lookout), &pace);
        let took = start.elapsed();
        assert!(engine.is_clear());
        // Windows czeka w pełnych milisekundach, więc może skończyć odrobinę wcześniej.
        assert!(took + Duration::from_millis(20) >= pace.first, "{took:?}");
        assert!(freed.join().unwrap() < Duration::from_secs(3), "nie dopiero na końcu");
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
    fn a_socket_follows_the_card_and_returns_when_the_program_leaves() {
        let scene = scene("gniazdo", false);
        let board = scene.board.clone();
        let mut client = scene.client();
        let ask = Ask { machine: true, sockets: vec![machine::tests::follow("fan2", "core")], ..Ask::default() };
        client.ask(&ask).unwrap();
        until(|| board.manual("fan2") == Some(60));
        until(|| client.ask(&ask).unwrap().machine.unwrap().fans[2].driven == Some(Driven::Curve));
        assert_eq!((*scene.manual.lock().unwrap(), board.manual("fan0")), (None, None), "karty i innych gniazd nikt nie rusza");
        drop(client);
        scene.ends_clean();
        assert!(board.now().manual.is_empty());
    }

    #[test]
    fn the_board_and_the_card_do_not_depend_on_each_other() {
        let scene = scene("plyta", false);
        let mut client = scene.client();
        let only = Ask { machine: true, ..Ask::default() };
        let state = client.ask(&only).unwrap();
        assert_eq!((state.fans.len(), state.machine.unwrap().sensors[1].heat), (0, Some(50)), "od razu w pierwszej odpowiedzi");

        let both = Ask { machine: true, ..rules() };
        let state = client.ask(&both).unwrap();
        assert_eq!((state.fans[0].driven, state.machine.is_some(), *scene.manual.lock().unwrap()), (Some(Driven::Curve), true, Some(60)));

        let state = client.ask(&rules()).unwrap();
        assert_eq!((state.fans[0].driven, state.machine), (Some(Driven::Curve), None), "gra zabiera tylko płytę");

        let state = client.ask(&only).unwrap();
        assert_eq!((*scene.manual.lock().unwrap(), state.machine.is_some()), (None, true), "wyłączona karta wraca do automatu od razu");
        until(|| client.ask(&only).unwrap().fans.is_empty());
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
        let wild = r#"{"card":true,"machine":false,"rules":[{"fan":"fan0","curve":[[50,90],[60,10]],"sensors":["core"]}]}"#;
        let stray = wild.replace("true", "false").replace("90", "5");
        for (name, text) in [("smieci", "co?\n"), ("dlugie", long.as_str()), ("krzywa", &format!("{wild}\n")), ("bez-karty", &format!("{stray}\n"))] {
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
            let (mut engine, mut watch) = (Engine::new(Journal::default()), Lookout::over(|| unreachable!(), QUICK.silence));
            serve(listener, &Event::new().unwrap(), &mut Desk::new(&mut card, &mut engine, &mut watch), &PACE);
        });
        let mut client = Client::over(pipe::connect(&name).unwrap());
        let state = client.ask(&Ask { card: true, ..Ask::default() }).unwrap();
        println!("{state:#?}");
        assert!(state.fans.iter().all(|fan| fan.driven.is_none()));
        drop(client);
        helper.join().unwrap();
    }
}
