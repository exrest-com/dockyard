//! Płyta główna i procesor: odczyt i gniazda wentylatorów. Sterownik PawnIO jest otwarty tylko wtedy, gdy ktoś
//! o to prosi, bo części gier z ochroną przed oszustami przeszkadza. Zanim się zamknie, gniazda wracają do BIOS-u.
//!
//! `Lookout` to strona pętli usługi, `Keeper` pracuje w osobnym wątku i ma własny `Engine`, a `Sockets` rozmawia z płytą.

use crate::{
    engine::Engine,
    journal::{fetch, store, Journal},
    server::awake,
    Driven, Fan, Hands, Rule, Sensor, Source,
};
use board::{Board, Modules, Origin, Trouble};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    mem,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        mpsc::{channel, Receiver, RecvTimeoutError, Sender},
        Arc, Condvar, Mutex,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::Win32::System::SystemInformation::GetTickCount64;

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
/// Tyle na koniec czekamy, aż gniazda wrócą do BIOS-u. Krócej, niż trwa `HUNG` usługi.
const FAREWELL: Duration = Duration::from_secs(12);
/// Po tylu sekundach ciszy wątku, który trzyma gniazda, usługa ma zacząć od nowa.
const STUCK: u64 = 20;
/// Gdy nikt już płyty nie potrzebuje, tyle razy próbujemy oddać gniazda co `AGAIN`, a potem rzadziej, ale do skutku.
const RETURNS: u32 = 3;
const RARELY: Duration = Duration::from_secs(60);
/// Dopiero po takim czasie mówimy, że gniazda nie chcą wrócić.
const LATE: Duration = Duration::from_secs(5);

/// Lista trzymanych gniazd.
pub(crate) const SOCKETS: &str = "gniazda.txt";
pub const CPU: &str = "cpu/package";
/// Procesory zwalniają same od ok. 95°C, a reszta płyty znosi więcej.
const HOT_CPU: u8 = 95;
const HOT_BOARD: u8 = 105;
/// Tyle nowego odczytu wchodzi od razu do wygładzonej temperatury procesora, resztę dochodzi w kilka sekund.
const CALM: f32 = 0.35;
/// Najniższe wypełnienie: pompka musi tłoczyć, a gniazda bez sygnału obrotów nie da się przypilnować.
/// Gniazdo bez nazwy traktujemy tak samo ostrożnie, bo i ono może należeć do pompki.
pub const PUMP: u8 = 60;
const UNSEEN: u8 = 40;
const SEEN: u8 = 30;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Machine {
    pub sensors: Vec<board::Sensor>,
    pub fans: Vec<Socket>,
    pub trouble: Option<String>,
}

/// Gniazdo wentylatora na płycie.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Socket {
    #[serde(flatten)]
    pub fan: board::Fan,
    pub min: u8,
    pub max: u8,
    pub driven: Option<Driven>,
    /// Ile obrotów daje krzywa.
    pub wish: Option<u8>,
}

/// Czego pętla usługi chce od wątku.
#[derive(Clone, Debug, Default, PartialEq)]
struct Order {
    wanted: bool,
    rules: Vec<Rule>,
}

type Make = Box<dyn FnOnce() -> Keeper + Send>;

/// Płyta ma osobny wątek: jej zawieszony sterownik nie może zatrzymać pętli, która pilnuje wentylatorów karty.
pub struct Lookout {
    make: Option<Make>,
    orders: Option<Sender<Order>>,
    /// Zamyka się razem z wątkiem.
    ended: Option<Receiver<()>>,
    seen: Arc<Seen>,
    order: Order,
    /// Od kiedy ktoś chce odczytu albo już go nie chce.
    since: Option<Instant>,
    stale: Duration,
}

#[derive(Default)]
struct Seen {
    last: Mutex<Option<(Machine, Instant)>>,
    fresh: Condvar,
    /// Czujniki karty graficznej, bo wentylatory obudowy mogą słuchać także jej.
    guests: Mutex<Vec<Sensor>>,
    /// Czy trzymamy jakieś gniazdo i kiedy wątek ostatnio dał znak życia.
    holds: Arc<AtomicBool>,
    beat: Arc<AtomicU64>,
}

impl Lookout {
    /// Gniazda po poprzedniej usłudze, która nie zdążyła ich oddać, wracają do BIOS-u od razu.
    pub fn new(folder: PathBuf) -> Self {
        let holds = !journal(&folder).is_empty();
        let mut lookout = Self::over(move || Keeper::new(&folder), STALE);
        if holds {
            lookout.seen.holds.store(true, Relaxed);
            lookout.since = Some(Instant::now()); // gdy się to nie uda, ma być widać
            lookout.begin();
        }
        lookout
    }

    pub(crate) fn over(make: impl FnOnce() -> Keeper + Send + 'static, stale: Duration) -> Self {
        Self { make: Some(Box::new(make)), orders: None, ended: None, seen: Arc::default(), order: Order::default(), since: None, stale }
    }

    fn begin(&mut self) {
        let Some(make) = self.make.take() else { return };
        let (orders, ordered) = channel();
        let (end, ended) = channel();
        let seen = self.seen.clone();
        seen.beat.store(awake(), Relaxed);
        thread::spawn(move || {
            let _end = end;
            run(make(), &ordered, &seen);
        });
        (self.orders, self.ended) = (Some(orders), Some(ended));
    }

    /// Ostatni odczyt. Bez `wanted` każe oddać gniazda i zamknąć sterownik.
    pub fn look(&mut self, wanted: bool, rules: &[Rule], guests: Vec<Sensor>) -> Option<Machine> {
        *self.seen.guests.lock().unwrap() = guests;
        let turned = wanted != self.order.wanted;
        if turned {
            self.since = Some(Instant::now());
            *self.seen.last.lock().unwrap() = None;
            self.begin();
        }
        if turned || self.order.rules != rules {
            self.order = Order { wanted, rules: rules.to_vec() };
            let _ = self.orders.as_ref()?.send(self.order.clone());
        }
        let since = self.since?;
        if !wanted {
            let late = !self.is_clear() && since.elapsed() > LATE;
            return late.then(|| Machine { trouble: Some("Gniazda płyty nie chcą wrócić do BIOS-u. Dockyard próbuje dalej.".into()), ..Machine::default() });
        }
        let wait = if turned { FIRST } else { Duration::ZERO };
        let last = self.seen.last.lock().unwrap();
        let (last, _) = self.seen.fresh.wait_timeout_while(last, wait, |last| last.is_none()).unwrap();
        Some(match &*last {
            Some((machine, when)) if when.elapsed() < self.stale => machine.clone(),
            None if since.elapsed() < self.stale => Machine::default(), // dopiero otwiera
            _ => Machine { trouble: Some("Sterownik płyty głównej nie odpowiada.".into()), ..Machine::default() },
        })
    }

    /// Czy żadne gniazdo nie jest już nasze.
    pub fn is_clear(&self) -> bool {
        !self.seen.holds.load(Relaxed)
    }

    /// Trzyma gniazda i nie daje znaku życia, więc nikt ich nie pilnuje.
    pub fn is_stuck(&self) -> bool {
        !self.is_clear() && awake().saturating_sub(self.seen.beat.load(Relaxed)) > STUCK
    }

    /// Kończy wątek. Ubity w połowie pracy zostawiłby układ na płycie zajęty, a korzysta z niego też sama płyta.
    /// Zwraca, czy gniazda wróciły do BIOS-u.
    pub fn close(&mut self) -> bool {
        self.orders = None;
        if let Some(ended) = self.ended.take().filter(|_| !self.is_stuck()) {
            let _ = ended.recv_timeout(FAREWELL);
        }
        self.is_clear()
    }
}

impl Drop for Lookout {
    fn drop(&mut self) {
        self.close();
    }
}

fn run(mut keeper: Keeper, orders: &Receiver<Order>, seen: &Seen) {
    (keeper.sockets.beat, keeper.sockets.holds) = (seen.beat.clone(), seen.holds.clone());
    let mut order = Order::default();
    let mut returns = 0;
    loop {
        if order.wanted {
            returns = 0;
        } else {
            returns += 1;
        }
        let guests = seen.guests.lock().unwrap().clone();
        let machine = keeper.look(&order, guests, Instant::now());
        seen.holds.store(!keeper.is_clear(), Relaxed);
        seen.beat.store(awake(), Relaxed);
        if let Some(machine) = machine {
            *seen.last.lock().unwrap() = Some((machine, Instant::now()));
            seen.fresh.notify_all();
        }
        let next = if order.wanted {
            orders.recv_timeout(EVERY)
        } else if !keeper.is_clear() {
            let pause = if returns < RETURNS { AGAIN } else { RARELY };
            seen.beat.store(awake() + pause.as_secs(), Relaxed); // to nie zawieszenie, tylko przerwa
            orders.recv_timeout(pause)
        } else {
            orders.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        seen.beat.store(awake(), Relaxed);
        match next {
            Ok(fresh) => order = orders.try_iter().last().unwrap_or(fresh),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                keeper.look(&Order::default(), Vec::new(), Instant::now());
                seen.holds.store(!keeper.is_clear(), Relaxed);
                return;
            }
        }
    }
}

/// Otwarta płyta. W testach udawana.
pub trait Hardware {
    fn read(&mut self) -> board::Reading;
    fn origin(&self, fan: &str) -> Result<Origin, String>;
    fn set(&self, fan: &str, speed: u8) -> Result<(), String>;
    fn release(&self, fan: &str, origin: Origin) -> Result<(), String>;
}

impl Hardware for Board {
    fn read(&mut self) -> board::Reading {
        Board::read(self)
    }

    fn origin(&self, fan: &str) -> Result<Origin, String> {
        Board::origin(self, fan)
    }

    fn set(&self, fan: &str, speed: u8) -> Result<(), String> {
        Board::set(self, fan, speed)
    }

    fn release(&self, fan: &str, origin: Origin) -> Result<(), String> {
        Board::release(self, fan, origin)
    }
}

type Open = Box<dyn FnMut() -> Result<Box<dyn Hardware>, Trouble>>;

/// Otwiera płytę, pilnuje gniazd i oddaje je przed zamknięciem.
pub struct Keeper {
    open: Open,
    sockets: Sockets,
    engine: Engine,
    trouble: Option<Trouble>,
    /// Kiedy wolno znowu otwierać.
    next: Option<Instant>,
    blank: u32,
    /// Układ na płycie już się kiedyś odezwał.
    met: bool,
}

fn journal(folder: &std::path::Path) -> Journal {
    Journal::open(folder.join(SOCKETS))
}

impl Keeper {
    pub fn new(folder: &std::path::Path) -> Self {
        let open: Open = Box::new(|| Ok(Box::new(Board::open(Modules::OURS)?)));
        Self::over(open, journal(folder), Origins::open(folder.join("gniazda-przedtem.json")))
    }

    pub(crate) fn over(open: Open, journal: Journal, origins: Origins) -> Self {
        // Bez wpisu w dzienniku niczego nie trzymamy, więc to resztki.
        let origins = if journal.is_empty() { Origins { known: BTreeMap::new(), ..origins } } else { origins };
        let sockets = Sockets { board: None, last: board::Reading::default(), guests: Vec::new(), origins, spun: HashSet::new(), calm: HashMap::new(), beat: Arc::default(), holds: Arc::default(), leaving: false };
        Self { open, sockets, engine: Engine::new(journal), trouble: None, next: None, blank: 0, met: false }
    }

    pub fn is_clear(&self) -> bool {
        self.engine.is_clear()
    }

    /// Oddaje wszystkie gniazda i zamyka sterownik.
    pub fn retire(&mut self) {
        if !self.is_clear() {
            if self.sockets.board.is_none() {
                (self.sockets.board, self.trouble) = split((self.open)());
            }
            self.sockets.leaving = true;
            self.engine.give_back_all(&mut self.sockets);
            self.sockets.leaving = false;
        }
        (self.sockets.board, self.trouble, self.next, self.blank) = (None, None, None, 0);
    }

    fn look(&mut self, order: &Order, guests: Vec<Sensor>, now: Instant) -> Option<Machine> {
        if !order.wanted {
            self.retire();
            return None;
        }
        if self.sockets.board.is_none() && self.next.is_none_or(|next| now >= next) {
            (self.sockets.board, self.trouble) = split((self.open)());
            (self.next, self.blank) = (Some(now + AGAIN), 0);
        }
        self.sockets.guests = guests;
        let held = self.engine.held();
        let state = self.engine.tick(&mut self.sockets, &order.rules, now);
        let reading = mem::take(&mut self.sockets.last);
        // Po uśpieniu może się odezwać sam procesor. Bez układu nie da się pilnować gniazd.
        self.met |= !reading.fans.is_empty();
        let lost = self.met && reading.fans.is_empty() || held.iter().any(|id| !reading.fans.iter().any(|fan| fan.id == *id));
        self.blank = if lost || is_blank(&reading) { self.blank + 1 } else { 0 };
        if self.blank >= PATIENCE {
            self.sockets.board = None;
        }
        let fans = reading.fans.into_iter().map(|mut fan| {
            if held.contains(&fan.id) {
                fan.manual = None; // to nasz ślad, a nie innego programu
            }
            let shown = state.fans.iter().find(|shown| shown.fan.id == fan.id);
            Socket {
                min: shown.map_or(0, |shown| shown.fan.min),
                max: 100,
                driven: shown.and_then(|shown| shown.driven),
                wish: shown.and_then(|shown| Some(shown.wish?.max(shown.fan.min))),
                fan,
            }
        });
        let fans = fans.collect();
        Some(Machine { sensors: reading.sensors, fans, trouble: self.trouble.as_ref().map(Trouble::to_string).or(state.trouble) })
    }
}

fn split<T>(opened: Result<T, Trouble>) -> (Option<T>, Option<Trouble>) {
    match opened {
        Ok(board) => (Some(board), None),
        Err(trouble) => (None, Some(trouble)),
    }
}

/// Procesor odpowiada osobno, więc nie świadczy o płycie.
fn is_blank(board::Reading { sensors, fans }: &board::Reading) -> bool {
    let (cpu, board): (Vec<_>, Vec<_>) = sensors.iter().partition(|sensor| sensor.id.starts_with("cpu/"));
    let dead = |sensors: &[&board::Sensor]| sensors.iter().all(|sensor| sensor.heat.is_none());
    match board.is_empty() && fans.is_empty() {
        true => dead(&cpu),
        false => dead(&board) && fans.iter().all(|fan| fan.speed.is_none() && fan.rpm.is_none()),
    }
}

/// Gniazda płyty w języku `Engine`.
struct Sockets {
    board: Option<Box<dyn Hardware>>,
    last: board::Reading,
    guests: Vec<Sensor>,
    origins: Origins,
    /// Gniazda, z których przyszedł już sygnał obrotów.
    spun: HashSet<String>,
    /// Wygładzone temperatury procesora.
    calm: HashMap<String, f32>,
    /// Oddanie wielu gniazd trwa. Każde kolejne polecenie znaczy, że wątek jednak pracuje.
    beat: Arc<AtomicU64>,
    /// Podnosimy już przed pierwszą zmianą, bo wątek mógłby się na niej zawiesić.
    holds: Arc<AtomicBool>,
    /// Oddajemy wszystko, a nie sterujemy.
    leaving: bool,
}

impl Sockets {
    /// Procesor potrafi w sekundę skoczyć o kilkanaście stopni i wrócić. Wentylatory nie mają za tym gonić,
    /// chyba że robi się naprawdę gorąco.
    fn calm(&mut self, sensor: &board::Sensor) -> Option<u8> {
        if !sensor.id.starts_with("cpu/") {
            return sensor.heat;
        }
        let Some(heat) = sensor.heat.map(f32::from) else {
            self.calm.remove(&sensor.id);
            return None;
        };
        let calm = self.calm.entry(sensor.id.clone()).or_insert(heat);
        *calm = if heat >= f32::from(HOT_CPU - 10) { heat } else { *calm + (heat - *calm) * CALM };
        Some(calm.round() as u8)
    }

    fn manual(&self, fan: &str) -> Option<bool> {
        self.last.fans.iter().find(|now| now.id == fan)?.manual
    }

    fn opened(&self) -> Result<&dyn Hardware, String> {
        self.beat.store(awake(), Relaxed);
        self.board.as_deref().ok_or_else(|| "Płyta główna nie odpowiada.".into())
    }
}

impl Source for Sockets {
    fn read(&mut self) -> crate::Reading {
        self.last = self.board.as_mut().map(|board| board.read()).unwrap_or_default();
        self.beat.store(awake(), Relaxed);
        let ours: Vec<Sensor> = self.last.sensors.clone().iter().map(|sensor| Sensor {
            id: sensor.id.clone(),
            name: sensor.name.clone(),
            heat: self.calm(sensor),
            hot: if sensor.id.starts_with("cpu/") { HOT_CPU } else { HOT_BOARD },
        }).collect();
        let now = &self.last;
        self.spun.extend(now.fans.iter().filter(|fan| fan.rpm.is_some_and(|rpm| rpm > 0)).map(|fan| fan.id.clone()));
        let cpu = now.sensors.iter().any(|sensor| sensor.id == CPU).then(|| CPU.to_owned());
        let fans: Vec<Fan> = now.fans.iter().filter(|fan| fan.can).map(|fan| Fan {
            id: fan.id.clone(),
            name: fan.name.clone(),
            device: "Płyta główna".into(),
            pump: fan.pump,
            min: if fan.pump { PUMP } else if fan.known && self.spun.contains(&fan.id) { SEEN } else { UNSEEN },
            max: 100,
            rest: false,
            own: cpu.clone(),
            speed: fan.speed,
            rpm: fan.rpm,
            hands: fan.manual.map(|manual| if manual { Hands::Manual } else { Hands::Auto }),
            target: fan.target,
        }).collect();
        // Sam procesor albo jeden z dwóch układów nie świadczy o tym, że gniazd już nie ma: reszta mogła się nie odezwać.
        // Dopiero po ponownym uruchomieniu komputera nie ma już czego oddawać, bo płyta mogła zostać wymieniona.
        let absent = fans.is_empty() || self.leaving && self.origins.known.keys().any(|id| !fans.iter().any(|fan| fan.id == *id));
        if absent && !(self.leaving && self.origins.rebooted) {
            return crate::Reading::default();
        }
        crate::Reading { sensors: ours.into_iter().chain(self.guests.iter().cloned()).collect(), fans }
    }

    /// Układ potwierdza każdą zmianę, zanim uznamy ją za udaną.
    fn echoes(&self) -> bool {
        true
    }

    fn restore(&mut self, fan: &str, speed: u8) -> Result<(), String> {
        self.opened()?.set(fan, speed)?;
        self.origins.forget(fan);
        Ok(())
    }

    fn set(&mut self, fan: &str, speed: u8) -> Result<(), String> {
        self.holds.store(true, Relaxed);
        if !self.origins.known.contains_key(fan) {
            match self.opened()?.origin(fan) {
                Ok(origin) => self.origins.keep(fan, origin)?,
                // Trzyma je ktoś inny i nie ma do czego wracać. Wolno wtedy najwyżej chłodzić na całość.
                Err(_) if speed == 100 && self.manual(fan) == Some(true) => {}
                Err(why) => return Err(why),
            }
        }
        self.opened()?.set(fan, speed)
    }

    fn release(&mut self, fan: &str) -> Result<(), String> {
        let board = self.opened()?;
        match self.origins.known.get(fan) {
            // Komputer uruchomił się od nowa i rządzi już BIOS, być może z nowymi ustawieniami.
            Some(_) if self.origins.rebooted && self.manual(fan) == Some(false) => {}
            Some(origin) => board.release(fan, *origin)?,
            // Nic nie zmieniliśmy.
            None if self.manual(fan) == Some(false) => {}
            None => board.release(fan, board.origin(fan)?)?,
        }
        self.origins.forget(fan);
        Ok(())
    }
}

/// Ustawienia gniazd sprzed zmiany. Bez zapisu na dysku nie dałoby się ich oddać po awarii.
#[derive(Default)]
pub(crate) struct Origins {
    /// W testach pliku nie ma.
    file: Option<PathBuf>,
    known: BTreeMap<String, Origin>,
    /// Od czasu tego zapisu komputer uruchomił się od nowa.
    rebooted: bool,
}

#[derive(Serialize, Deserialize)]
struct Page {
    boot: u64,
    /// Od ilu sekund komputer wtedy działał.
    uptime: u64,
    fans: BTreeMap<String, Origin>,
}

fn uptime() -> u64 {
    unsafe { GetTickCount64() / 1000 }
}

/// Kiedy uruchomił się komputer, w sekundach od 1970 roku. Zmienia się razem z zegarem, więc liczą się tylko duże różnice.
fn boot() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs().saturating_sub(uptime())
}

impl Origins {
    fn open(file: PathBuf) -> Self {
        let page: Option<Page> = serde_json::from_slice(&fetch(&file)).ok();
        let (known, rebooted) = page.map_or_else(Default::default, |page| {
            // Krótszy czas działania niż przy zapisie to pewny znak, a po dłuższym rozstrzyga zegar.
            (page.fans, page.uptime > uptime() || page.boot.abs_diff(boot()) > 3600)
        });
        Self { file: Some(file), known, rebooted }
    }

    fn keep(&mut self, fan: &str, origin: Origin) -> Result<(), String> {
        self.known.insert(fan.to_owned(), origin);
        self.rebooted = false;
        self.save().map_err(|e| {
            self.known.remove(fan);
            format!("Nie udało się zapisać, co zmieniamy: {e}")
        })
    }

    /// Nieudany zapis nie szkodzi: bez wpisu w dzienniku nikt tu nie zagląda.
    fn forget(&mut self, fan: &str) {
        if self.known.remove(fan).is_some() {
            let _ = self.save();
        }
    }

    fn save(&self) -> std::io::Result<()> {
        let Some(file) = &self.file else { return Ok(()) };
        store(file, if self.known.is_empty() { None } else { Some(serde_json::to_vec(&Page { boot: boot(), uptime: uptime(), fans: self.known.clone() })?) })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::Curve;

    pub fn reading(cpu: Option<u8>, chipset: Option<u8>) -> board::Reading {
        let sensor = |id: &str, heat| board::Sensor { id: id.into(), name: id.into(), heat };
        board::Reading { sensors: vec![sensor(CPU, cpu), sensor("board/x/heat0", chipset)], fans: Vec::new() }
    }

    /// Udawana płyta. `None` w obrotach ręcznych znaczy, że rządzi BIOS.
    #[derive(Default)]
    pub struct State {
        refuses: Option<Trouble>,
        pub reading: board::Reading,
        pub manual: HashMap<String, u8>,
        opened: u32,
        open: u32,
        /// Kolejny odczyt czeka tutaj.
        gate: Option<Receiver<()>>,
        slow: Duration,
        reads: u32,
        deny_release: bool,
        deny_set: bool,
        log: Vec<String>,
    }

    #[derive(Clone, Default)]
    pub struct Fake(pub Arc<Mutex<State>>);

    pub fn fan(id: &str, pump: bool, rpm: u32) -> board::Fan {
        board::Fan { id: id.into(), name: id.into(), pump, known: true, speed: Some(35), rpm: Some(rpm), can: true, manual: Some(false), target: Some(35) }
    }

    impl Fake {
        pub fn new(cpu: Option<u8>, chipset: Option<u8>) -> Self {
            let fake = Self::default();
            fake.now().reading = reading(cpu, chipset);
            fake
        }

        pub fn with_fans(cpu: u8) -> Self {
            let fake = Self::new(Some(cpu), Some(50));
            fake.now().reading.fans = vec![fan("board/x/fan0", false, 800), fan("board/x/fan1", true, 0), fan("board/x/fan2", false, 0)];
            fake
        }

        pub fn now(&self) -> std::sync::MutexGuard<'_, State> {
            self.0.lock().unwrap()
        }

        pub fn keeper(&self) -> Keeper {
            self.after(Journal::default(), Origins::default())
        }

        fn after(&self, journal: Journal, origins: Origins) -> Keeper {
            let fake = self.clone();
            let open: Open = Box::new(move || {
                let mut now = fake.now();
                now.opened += 1;
                if let Some(trouble) = &now.refuses {
                    return Err(trouble.clone());
                }
                now.open += 1;
                Ok(Box::new(Opened(fake.clone())))
            });
            Keeper::over(open, journal, origins)
        }

        fn heat(&self, heat: u8) {
            self.now().reading.sensors[0].heat = Some(heat);
        }

        pub fn manual(&self, fan: &str) -> Option<u8> {
            self.now().manual.get(&format!("board/x/{fan}")).copied()
        }
    }

    struct Opened(Fake);

    impl Opened {
        /// Układ, który się nie odzywa, niczego też nie przyjmie.
        fn answering(&self, fan: &str) -> Result<std::sync::MutexGuard<'_, State>, String> {
            let now = self.0.now();
            if now.reading.fans.iter().any(|one| one.id == fan) { Ok(now) } else { Err("nie odpowiada".into()) }
        }
    }

    impl Drop for Opened {
        fn drop(&mut self) {
            self.0.now().open -= 1;
        }
    }

    impl Hardware for Opened {
        fn read(&mut self) -> board::Reading {
            let (slow, gate) = {
                let mut now = self.0.now();
                now.reads += 1;
                (now.slow, if now.reads > 1 { now.gate.take() } else { None })
            };
            thread::sleep(slow);
            if let Some(gate) = gate {
                let _ = gate.recv(); // zawieszony sterownik
            }
            let now = self.0.now();
            let mut reading = now.reading.clone();
            for fan in &mut reading.fans {
                if let Some(speed) = now.manual.get(&fan.id) {
                    (fan.manual, fan.target, fan.speed) = (Some(true), Some(*speed), Some(*speed));
                }
            }
            reading
        }

        /// Jak układy z bankami: z ręcznego gniazda nie da się odczytać, jak wyglądało przedtem.
        fn origin(&self, fan: &str) -> Result<Origin, String> {
            match self.answering(fan)?.manual.contains_key(fan) {
                true => Err("trzyma je inny program".into()),
                false => Ok(Origin { mode: 7, command: 90 }),
            }
        }

        fn set(&self, fan: &str, speed: u8) -> Result<(), String> {
            let mut now = self.answering(fan)?;
            now.log.push(format!("{fan}={speed}"));
            if now.deny_set {
                return Err("odmowa".into());
            }
            now.manual.insert(fan.into(), speed);
            Ok(())
        }

        fn release(&self, fan: &str, origin: Origin) -> Result<(), String> {
            let mut now = self.answering(fan)?;
            now.log.push(format!("{fan} wolny {}", origin.command));
            if now.deny_release {
                return Err("nie wraca".into());
            }
            now.manual.remove(fan);
            Ok(())
        }
    }

    pub fn follow(fan: &str, sensor: &str) -> Rule {
        Rule { fan: format!("board/x/{fan}"), curve: Curve(vec![(40, 30), (80, 90)]), sensors: vec![sensor.into()] }
    }

    fn wanted(rules: &[Rule]) -> Order {
        Order { wanted: true, rules: rules.to_vec() }
    }

    #[test]
    fn the_driver_is_open_only_while_someone_wants_it() {
        let fake = Fake::new(Some(55), Some(58));
        let (mut keeper, now, off, on) = (fake.keeper(), Instant::now(), Order::default(), wanted(&[]));
        assert_eq!((keeper.look(&off, vec![], now), fake.now().opened), (None, 0));
        assert_eq!(keeper.look(&on, vec![], now).unwrap().sensors, reading(Some(55), Some(58)).sensors);
        keeper.look(&on, vec![], now);
        let count = |now: &State| (now.opened, now.open);
        assert_eq!(count(&fake.now()), (1, 1), "otwiera raz");
        assert_eq!((keeper.look(&off, vec![], now), fake.now().open), (None, 0), "na czas gry nic nie zostaje otwarte");
        assert!(keeper.look(&on, vec![], now).unwrap().sensors[0].heat.is_some(), "po grze wraca od razu");
    }

    #[test]
    fn steers_only_the_chosen_sockets_and_returns_them_before_closing() {
        let fake = Fake::with_fans(60);
        let (mut keeper, now) = (fake.keeper(), Instant::now());
        let state = keeper.look(&wanted(&[follow("fan0", CPU)]), vec![], now).unwrap();
        assert_eq!((state.fans[0].driven, state.fans[0].wish, state.fans[1].driven), (Some(Driven::Curve), Some(60), None));
        assert_eq!(state.fans.iter().map(|fan| fan.min).collect::<Vec<_>>(), [SEEN, PUMP, UNSEEN], "pompka i gniazdo bez sygnału nie zwolnią za bardzo");
        assert_eq!(fake.now().log, ["board/x/fan0=60"], "innych gniazd nikt nie rusza");

        fake.heat(41);
        let all = wanted(&[follow("fan0", CPU), follow("fan1", CPU), follow("fan2", CPU)]);
        keeper.look(&all, vec![], now).unwrap();
        assert_eq!(fake.manual("fan0"), Some(50), "nagły skok temperatury procesora wygładzamy");
        for _ in 0..15 {
            keeper.look(&all, vec![], now).unwrap();
        }
        assert_eq!(["fan0", "fan1", "fan2"].map(|fan| fake.manual(fan)), [Some(35), Some(PUMP), Some(UNSEEN)], "ostatnich paru procent silnik już nie goni");
        fake.heat(96);
        keeper.look(&wanted(&[follow("fan0", CPU), follow("fan1", "board/x/heat0")]), vec![], now).unwrap();
        assert_eq!(["fan0", "fan1", "fan2"].map(|fan| fake.manual(fan)), [Some(100), Some(100), None], "gorący procesor rozkręca także to, co słucha płyty");

        fake.now().reading.fans[0].known = false;
        assert_eq!(keeper.look(&wanted(&[follow("fan0", CPU), follow("fan1", CPU)]), vec![], now).unwrap().fans[0].min, UNSEEN);

        fake.now().log.clear();
        assert_eq!(keeper.look(&Order::default(), vec![], now), None);
        assert!(keeper.is_clear() && fake.now().manual.is_empty() && fake.now().open == 0);
        assert_eq!(fake.now().log, ["board/x/fan0 wolny 90", "board/x/fan1 wolny 90"], "z ustawieniami sprzed zmiany");
    }

    #[test]
    fn a_case_fan_can_follow_the_graphics_card() {
        let fake = Fake::with_fans(45);
        let (mut keeper, now) = (fake.keeper(), Instant::now());
        let card = |heat| vec![Sensor { id: "nvidia/0/core".into(), name: "Karta".into(), heat, hot: 88 }];
        let rules = wanted(&[follow("fan2", "nvidia/0/core")]);
        keeper.look(&rules, card(Some(70)), now);
        assert_eq!(fake.manual("fan2"), Some(75));
        for _ in 0..3 {
            keeper.look(&rules, vec![], now);
        }
        assert_eq!(fake.manual("fan2"), Some(100), "karta zniknęła, więc na wszelki wypadek na całość");
    }

    #[test]
    fn a_new_helper_returns_the_sockets_of_a_dead_one() {
        let folder = std::env::temp_dir().join(format!("dockyard-gniazda-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let origins = || Origins::open(folder.join("gniazda-przedtem.json"));
        let fake = Fake::with_fans(60);
        let mut dead = fake.after(journal(&folder), origins());
        dead.look(&wanted(&[follow("fan0", CPU)]), vec![], Instant::now());
        mem::forget(dead);
        assert_eq!((fake.manual("fan0"), journal(&folder).taken()), (Some(60), vec!["board/x/fan0".to_owned()]));

        // Układ się nie odezwał, choć procesor odpowiada. To nie znaczy, że gniazda już nie ma.
        let fans = mem::take(&mut fake.now().reading.fans);
        let mut fresh = fake.after(journal(&folder), origins());
        fresh.retire();
        assert!(!fresh.is_clear());
        // Odezwał się inny układ na tej samej płycie. To też nie wystarcza.
        fake.now().reading.fans = vec![fan("board/y/fan0", false, 900)];
        fresh.retire();
        assert!(!fresh.is_clear());
        let mut moved = fake.after(journal(&folder), Origins { rebooted: true, file: None, known: fresh.sockets.origins.known.clone() });
        moved.engine = Engine::new({
            let mut journal = Journal::default();
            journal.take("board/x/fan0").unwrap();
            journal
        });
        moved.retire();
        assert!(moved.is_clear(), "po uruchomieniu z inną płytą nie ma czego oddawać");
        fake.now().reading.fans = fans;
        fresh.retire();
        assert_eq!((fresh.is_clear(), fake.manual("fan0")), (true, None));
        assert_eq!(fake.now().log.last().unwrap(), "board/x/fan0 wolny 90");
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0, "nie zostaje żaden plik");
        std::fs::remove_dir(&folder).unwrap();
    }

    #[test]
    fn someone_elses_low_speed_is_never_taken_for_the_bios() {
        let fake = Fake::with_fans(60);
        fake.now().manual.insert("board/x/fan0".into(), 30);
        // Usługa padła, a zapis ustawień zginął.
        let mut journal = Journal::default();
        journal.take("board/x/fan0").unwrap();
        let mut keeper = fake.after(journal, Origins::default());
        keeper.retire();
        assert_eq!((fake.manual("fan0"), keeper.is_clear()), (Some(100), false), "nie wiadomo, do czego wrócić, więc chłodzi");
        keeper.retire();
        assert_eq!((fake.manual("fan0"), keeper.is_clear()), (Some(100), false), "i nie wraca do 30%");
        fake.now().manual.clear(); // komputer uruchomił się od nowa
        keeper.retire();
        assert!(keeper.is_clear());
    }

    #[test]
    fn a_borrowed_socket_goes_back_to_the_program_it_was_taken_from() {
        for leave in [false, true] {
            let fake = Fake::with_fans(60);
            fake.now().manual.insert("board/x/fan0".into(), 35);
            let (mut keeper, now, on) = (fake.keeper(), Instant::now(), wanted(&[follow("fan0", CPU)]));
            assert_eq!(keeper.look(&on, vec![], now).unwrap().fans[0].driven, Some(Driven::Other));
            fake.heat(96);
            keeper.look(&on, vec![], now);
            assert_eq!(fake.manual("fan0"), Some(100));
            if leave {
                keeper.retire();
            } else {
                fake.heat(50);
                for _ in 0..12 {
                    keeper.look(&on, vec![], now);
                }
            }
            assert_eq!((fake.manual("fan0"), keeper.is_clear()), (Some(35), true), "{leave}");
        }
    }

    #[test]
    fn recognizes_a_restart() {
        let file = std::env::temp_dir().join(format!("dockyard-gniazda-{}-start.json", std::process::id()));
        for (page, rebooted) in [((boot(), uptime()), false), ((boot(), uptime() + 60), true), ((boot() - 9000, 0), true)] {
            let page = Page { boot: page.0, uptime: page.1, fans: [("a".to_owned(), Origin { mode: 1, command: 2 })].into() };
            std::fs::write(&file, serde_json::to_vec(&page).unwrap()).unwrap();
            let origins = Origins::open(file.clone());
            assert_eq!((origins.rebooted, origins.known.len()), (rebooted, 1));
        }
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn a_restarted_computer_keeps_its_new_bios_settings() {
        for (rebooted, returned) in [(true, false), (false, true)] {
            let fake = Fake::with_fans(60);
            let mut journal = Journal::default();
            journal.take("board/x/fan0").unwrap();
            let known = [("board/x/fan0".to_owned(), Origin { mode: 3, command: 20 })].into();
            let mut keeper = fake.after(journal, Origins { file: None, known, rebooted });
            keeper.retire();
            assert!(keeper.is_clear());
            assert_eq!(!fake.now().log.is_empty(), returned);
        }
    }

    #[test]
    fn a_thread_that_hangs_on_the_first_change_is_noticed() {
        let fake = Fake::with_fans(60);
        let mut keeper = fake.keeper();
        let holds = keeper.sockets.holds.clone();
        fake.now().deny_set = true;
        keeper.look(&wanted(&[follow("fan0", CPU)]), vec![], Instant::now());
        assert!(holds.load(Relaxed), "podniesione, zanim układ odpowiedział");
    }

    #[test]
    fn a_socket_that_does_not_come_back_cools_fully() {
        let fake = Fake::with_fans(45);
        let (mut keeper, now) = (fake.keeper(), Instant::now());
        keeper.look(&wanted(&[follow("fan0", CPU)]), vec![], now);
        fake.now().deny_release = true;
        keeper.look(&Order::default(), vec![], now);
        assert_eq!((fake.manual("fan0"), keeper.is_clear(), fake.now().open), (Some(100), false, 0));
        fake.now().deny_release = false;
        keeper.retire();
        assert_eq!((fake.manual("fan0"), keeper.is_clear()), (None, true));
    }

    #[test]
    fn the_end_returns_the_sockets_and_finishes_the_reading() {
        let fake = Fake::with_fans(60);
        fake.now().slow = FIRST + Duration::from_millis(200);
        let maker = fake.clone();
        let mut lookout = Lookout::over(move || maker.keeper(), STALE);
        let rules = [follow("fan0", CPU)];
        assert!(lookout.look(true, &rules, vec![]).unwrap().sensors.is_empty(), "jeszcze czyta");
        let start = Instant::now();
        while fake.manual("fan0").is_none() {
            assert!(start.elapsed() < Duration::from_secs(5));
            thread::sleep(Duration::from_millis(5));
        }
        assert!(lookout.close());
        assert_eq!((fake.manual("fan0"), fake.now().open), (None, 0));
        assert!(Lookout::over(|| unreachable!(), STALE).close(), "nic nie ruszyło, więc nie ma na co czekać");
    }

    #[test]
    fn a_hung_driver_does_not_hold_anyone_up() {
        let (free, stuck) = channel::<()>();
        let fake = Fake::new(Some(55), Some(58));
        fake.now().gate = Some(stuck);
        let maker = fake.clone();
        let mut lookout = Lookout::over(move || maker.keeper(), EVERY + Duration::from_millis(500));
        assert_eq!(lookout.look(false, &[], vec![]), None);
        assert_eq!(lookout.look(true, &[], vec![]).unwrap().sensors[1].heat, Some(58), "od razu w pierwszej odpowiedzi");
        thread::sleep(EVERY + Duration::from_millis(700));
        let start = Instant::now();
        let machine = lookout.look(true, &[], vec![]).unwrap();
        assert!(machine.sensors.is_empty() && machine.trouble.unwrap().contains("nie odpowiada"));
        assert_eq!(lookout.look(false, &[], vec![]), None);
        assert!(lookout.look(true, &[], vec![]).unwrap().sensors.is_empty());
        assert!(start.elapsed() < FIRST * 2, "nikt na niego nie czeka");
        drop(free);
    }

    #[test]
    fn a_silent_thread_with_a_socket_is_noticed() {
        let lookout = Lookout::over(|| unreachable!(), STALE);
        let quiet = |holds, since: u64| {
            lookout.seen.holds.store(holds, Relaxed);
            lookout.seen.beat.store(awake().saturating_sub(since), Relaxed);
            lookout.is_stuck()
        };
        assert_eq!([quiet(true, 0), quiet(true, STUCK + 2), quiet(false, STUCK + 2)], [false, true, false]);
        lookout.seen.holds.store(false, Relaxed);
    }

    #[test]
    fn tells_what_is_missing_and_tries_again_later() {
        let fake = Fake::new(Some(40), Some(40));
        fake.now().refuses = Some(Trouble::NoDriver);
        let (mut keeper, now, on) = (fake.keeper(), Instant::now(), wanted(&[]));
        let missing = keeper.look(&on, vec![], now).unwrap();
        assert_eq!((missing.trouble.as_deref(), missing.sensors.len()), (Some("Nie ma sterownika PawnIO."), 0));
        fake.now().refuses = None;
        assert!(keeper.look(&on, vec![], now + AGAIN / 2).unwrap().trouble.is_some());
        assert_eq!(fake.now().opened, 1, "nie częściej niż co kilka sekund");
        assert_eq!(keeper.look(&on, vec![], now + AGAIN).unwrap().trouble, None);
    }

    #[test]
    fn opens_again_when_only_the_processor_woke_up() {
        for (on, driven) in [(wanted(&[follow("fan0", CPU)]), Some(Driven::Curve)), (wanted(&[]), None)] {
            let fake = Fake::with_fans(60);
            let (mut keeper, now) = (fake.keeper(), Instant::now());
            keeper.look(&on, vec![], now);
            let fans = mem::take(&mut fake.now().reading.fans);
            fake.now().reading.sensors.truncate(1);
            for _ in 0..PATIENCE {
                keeper.look(&on, vec![], now);
            }
            fake.now().reading.fans = fans;
            fake.heat(70);
            assert_eq!(keeper.look(&on, vec![], now + AGAIN).unwrap().fans[0].driven, driven);
            assert_eq!(fake.now().opened, 2);
        }
    }

    #[test]
    fn opens_again_when_the_board_goes_silent() {
        let fake = Fake::new(Some(55), None);
        let (mut keeper, now, on) = (fake.keeper(), Instant::now(), wanted(&[]));
        for _ in 0..PATIENCE {
            assert_eq!(keeper.look(&on, vec![], now).unwrap().sensors[0].heat, Some(55), "sam procesor dalej widać");
        }
        assert_eq!(fake.now().opened, 1);
        fake.now().reading = reading(Some(55), Some(58));
        assert_eq!(keeper.look(&on, vec![], now + AGAIN).unwrap().sensors[1].heat, Some(58));
        assert_eq!(fake.now().opened, 2);
    }
}
