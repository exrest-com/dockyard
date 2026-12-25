//! Płyta główna i procesor: sam odczyt. Sterownik PawnIO jest otwarty tylko wtedy, gdy ktoś o to prosi,
//! bo części gier z ochroną przed oszustami przeszkadza.

use board::{Board, Fan, Modules, Reading, Sensor, Trouble};
use serde::{Deserialize, Serialize};
use std::{
    sync::{
        mpsc::{channel, Receiver, RecvTimeoutError, Sender},
        Arc, Condvar, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

/// Tyle po nieudanym otwarciu próbujemy znowu. Człowiek mógł właśnie zainstalować sterownik.
const AGAIN: Duration = Duration::from_secs(10);
/// Po tylu pustych odczytach z rzędu zaczynamy od nowa. Tak wygląda płyta po uśpieniu komputera.
const PATIENCE: u32 = 4;
/// Odstęp między odczytami.
const EVERY: Duration = Duration::from_millis(1500);
/// Tyle najwyżej czekamy na pierwszy odczyt, żeby był już w pierwszej odpowiedzi.
const FIRST: Duration = Duration::from_millis(400);
/// Starszego odczytu nie pokazujemy.
const STALE: Duration = Duration::from_secs(8);
/// Tyle na koniec czekamy na odczyt, który właśnie trwa. Zawieszony i tak by się nie skończył.
const FAREWELL: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Machine {
    pub sensors: Vec<Sensor>,
    pub fans: Vec<Fan>,
    pub trouble: Option<String>,
}

/// Czyta w osobnym wątku. Zawieszony sterownik płyty nie może zatrzymać pętli, która pilnuje wentylatorów karty.
pub struct Lookout {
    make: Option<Box<dyn FnOnce() -> Watch + Send>>,
    wishes: Option<Sender<bool>>,
    /// Zamyka się razem z wątkiem.
    ended: Option<Receiver<()>>,
    seen: Arc<Seen>,
    /// Od kiedy ktoś chce odczytu.
    since: Option<Instant>,
    stale: Duration,
}

#[derive(Default)]
struct Seen {
    last: Mutex<Option<(Machine, Instant)>>,
    fresh: Condvar,
}

impl Lookout {
    pub fn new() -> Self {
        Self::over(Watch::new, STALE)
    }

    pub(crate) fn over(make: impl FnOnce() -> Watch + Send + 'static, stale: Duration) -> Self {
        Self { make: Some(Box::new(make)), wishes: None, ended: None, seen: Arc::default(), since: None, stale }
    }

    /// Ostatni odczyt. Bez `wanted` każe zamknąć sterownik.
    pub fn look(&mut self, wanted: bool) -> Option<Machine> {
        let mut wait = Duration::ZERO;
        if wanted != self.since.is_some() {
            self.since = wanted.then(Instant::now);
            wait = FIRST;
            *self.seen.last.lock().unwrap() = None;
            if let Some(make) = self.make.take() {
                let (wishes, wished) = channel();
                let (end, ended) = channel();
                let seen = self.seen.clone();
                thread::spawn(move || {
                    let _end = end;
                    run(make(), &wished, &seen);
                });
                (self.wishes, self.ended) = (Some(wishes), Some(ended));
            }
            let _ = self.wishes.as_ref()?.send(wanted);
        }
        let since = self.since?;
        let last = self.seen.last.lock().unwrap();
        let (last, _) = self.seen.fresh.wait_timeout_while(last, wait, |last| last.is_none()).unwrap();
        Some(match &*last {
            Some((machine, when)) if when.elapsed() < self.stale => machine.clone(),
            None if since.elapsed() < self.stale => Machine::default(), // dopiero otwiera
            _ => Machine { trouble: Some("Sterownik płyty głównej nie odpowiada.".into()), ..Machine::default() },
        })
    }
}

/// Ubity w połowie odczytu wątek zostawiłby układ na płycie zajęty, a z niego korzysta też sama płyta.
impl Drop for Lookout {
    fn drop(&mut self) {
        self.wishes = None;
        if let Some(ended) = &self.ended {
            let _ = ended.recv_timeout(FAREWELL);
        }
    }
}

fn run(mut watch: Watch, wishes: &Receiver<bool>, seen: &Seen) {
    let mut wanted = false;
    loop {
        match if wanted { wishes.recv_timeout(EVERY) } else { wishes.recv().map_err(|_| RecvTimeoutError::Disconnected) } {
            Ok(wish) => wanted = wishes.try_iter().last().unwrap_or(wish),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if let Some(machine) = watch.look(wanted, Instant::now()) {
            *seen.last.lock().unwrap() = Some((machine, Instant::now()));
            seen.fresh.notify_all();
        }
    }
}

type Read = Box<dyn FnMut() -> Reading>;
type Open = Box<dyn FnMut() -> Result<Read, Trouble>>;

pub struct Watch {
    open: Open,
    read: Option<Read>,
    trouble: Option<Trouble>,
    /// Kiedy wolno znowu otwierać.
    next: Option<Instant>,
    blank: u32,
}

impl Watch {
    pub fn new() -> Self {
        Self::over(Box::new(|| {
            let mut board = Board::open(Modules::OURS)?;
            Ok(Box::new(move || board.read()))
        }))
    }

    pub(crate) fn over(open: Open) -> Self {
        Self { open, read: None, trouble: None, next: None, blank: 0 }
    }

    /// Bez `wanted` zamyka sterownik.
    pub fn look(&mut self, wanted: bool, now: Instant) -> Option<Machine> {
        if !wanted {
            (self.read, self.trouble, self.next, self.blank) = (None, None, None, 0);
            return None;
        }
        if self.read.is_none() && self.next.is_none_or(|next| now >= next) {
            (self.read, self.trouble) = match (self.open)() {
                Ok(read) => (Some(read), None),
                Err(trouble) => (None, Some(trouble)),
            };
            (self.next, self.blank) = (Some(now + AGAIN), 0);
        }
        let Reading { sensors, fans } = self.read.as_mut().map(|read| read()).unwrap_or_default();
        self.blank = if is_blank(&sensors, &fans) { self.blank + 1 } else { 0 };
        if self.blank >= PATIENCE {
            self.read = None;
        }
        Some(Machine { sensors, fans, trouble: self.trouble.as_ref().map(Trouble::to_string) })
    }
}

/// Procesor odpowiada osobno, więc nie świadczy o płycie.
fn is_blank(sensors: &[Sensor], fans: &[Fan]) -> bool {
    let (cpu, board): (Vec<_>, Vec<_>) = sensors.iter().partition(|sensor| sensor.id.starts_with("cpu/"));
    let dead = |sensors: &[&Sensor]| sensors.iter().all(|sensor| sensor.heat.is_none());
    match board.is_empty() && fans.is_empty() {
        true => dead(&cpu),
        false => dead(&board) && fans.iter().all(|fan| fan.speed.is_none() && fan.rpm.is_none()),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};

    pub fn reading(cpu: Option<u8>, chipset: Option<u8>) -> Reading {
        let sensor = |id: &str, heat| Sensor { id: id.into(), name: id.into(), heat };
        Reading { sensors: vec![sensor("cpu/package", cpu), sensor("board/x/heat0", chipset)], fans: Vec::new() }
    }

    /// Co ma się stać przy otwarciu, co ma być odczytane i ile sterowników jest teraz otwartych.
    #[derive(Default)]
    struct Driver {
        refuses: Option<Trouble>,
        reading: Reading,
        opened: u32,
        held: Rc<()>,
    }

    fn watch(driver: &Rc<RefCell<Driver>>) -> Watch {
        let driver = driver.clone();
        Watch::over(Box::new(move || {
            let mut now = driver.borrow_mut();
            now.opened += 1;
            if let Some(trouble) = &now.refuses {
                return Err(trouble.clone());
            }
            let (driver, held) = (driver.clone(), now.held.clone());
            Ok(Box::new(move || {
                let _ = &held;
                driver.borrow().reading.clone()
            }))
        }))
    }

    #[test]
    fn the_driver_is_open_only_while_someone_wants_it() {
        let driver = Rc::new(RefCell::new(Driver { reading: reading(Some(55), Some(58)), ..Driver::default() }));
        let mut watch = watch(&driver);
        let held = || Rc::strong_count(&driver.borrow().held) - 1;
        let now = Instant::now();
        assert_eq!((watch.look(false, now), driver.borrow().opened), (None, 0));
        assert_eq!(watch.look(true, now).unwrap().sensors, driver.borrow().reading.sensors);
        watch.look(true, now);
        assert_eq!((driver.borrow().opened, held()), (1, 1), "otwiera raz");
        assert_eq!((watch.look(false, now), held()), (None, 0), "na czas gry nic nie zostaje otwarte");
        assert!(watch.look(true, now).unwrap().sensors[0].heat.is_some(), "po grze wraca od razu");
    }

    #[test]
    fn a_reading_in_progress_is_finished_before_the_end() {
        let done = Arc::new(Mutex::new(false));
        let (told, (begun, begins)) = (done.clone(), channel());
        let make = move || {
            Watch::over(Box::new(move || {
                let (told, begun) = (told.clone(), begun.clone());
                Ok(Box::new(move || {
                    let _ = begun.send(());
                    thread::sleep(FIRST + Duration::from_millis(300));
                    *told.lock().unwrap() = true;
                    reading(Some(55), Some(58))
                }))
            }))
        };
        let mut lookout = Lookout::over(make, STALE);
        assert!(lookout.look(true).unwrap().sensors.is_empty(), "jeszcze czyta");
        begins.recv().unwrap();
        drop(lookout);
        assert!(*done.lock().unwrap());
        drop(Lookout::new()); // nic nie ruszyło, więc nie ma na co czekać
    }

    #[test]
    fn a_hung_driver_does_not_hold_anyone_up() {
        let (free, stuck) = channel::<()>();
        let mut lookout = Lookout::over(
            move || {
                let mut turns = 0;
                let mut read = Some(Box::new(move || {
                    turns += 1;
                    if turns > 1 {
                        let _ = stuck.recv(); // drugi odczyt już nie wraca
                    }
                    reading(Some(55), Some(58))
                }) as Read);
                Watch::over(Box::new(move || read.take().ok_or(Trouble::Busy)))
            },
            EVERY + Duration::from_millis(500),
        );
        assert_eq!(lookout.look(false), None);
        assert_eq!(lookout.look(true).unwrap().sensors[1].heat, Some(58), "od razu w pierwszej odpowiedzi");
        thread::sleep(EVERY + Duration::from_millis(700));
        let start = Instant::now();
        let machine = lookout.look(true).unwrap();
        assert!(machine.sensors.is_empty() && machine.trouble.unwrap().contains("nie odpowiada"));
        assert_eq!(lookout.look(false), None);
        assert!(lookout.look(true).unwrap().sensors.is_empty());
        assert!(start.elapsed() < FIRST * 2, "nikt na niego nie czeka");
        drop(free);
    }

    #[test]
    fn tells_what_is_missing_and_tries_again_later() {
        let driver = Rc::new(RefCell::new(Driver { refuses: Some(Trouble::NoDriver), ..Driver::default() }));
        let mut watch = watch(&driver);
        let now = Instant::now();
        let missing = watch.look(true, now).unwrap();
        assert_eq!((missing.trouble.as_deref(), missing.sensors.len()), (Some("Nie ma sterownika PawnIO."), 0));
        *driver.borrow_mut() = Driver { reading: reading(Some(40), Some(40)), ..Driver::default() };
        assert!(watch.look(true, now + AGAIN / 2).unwrap().trouble.is_some());
        assert_eq!(driver.borrow().opened, 0, "nie częściej niż co kilka sekund");
        assert_eq!(watch.look(true, now + AGAIN).unwrap().trouble, None);
    }

    #[test]
    fn opens_again_when_the_board_goes_silent() {
        let driver = Rc::new(RefCell::new(Driver { reading: reading(Some(55), None), ..Driver::default() }));
        let mut watch = watch(&driver);
        let now = Instant::now();
        for _ in 0..PATIENCE {
            assert_eq!(watch.look(true, now).unwrap().sensors[0].heat, Some(55), "sam procesor dalej widać");
        }
        assert_eq!(driver.borrow().opened, 1);
        driver.borrow_mut().reading = reading(Some(55), Some(58));
        watch.look(true, now + AGAIN);
        assert_eq!(watch.look(true, now + AGAIN).unwrap().sensors[1].heat, Some(58));
        assert_eq!(driver.borrow().opened, 2);
    }
}
