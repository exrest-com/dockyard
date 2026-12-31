//! Wentylatory w Centrum: krzywe i przełącznik. Samo sterowanie robi usługa z uprawnieniami administratora
//! (`crates/fans`), a stąd idą do niej krzywe i sygnał, że program żyje. Domyślnie wyłączone i wtedy usługi nie ma.
//!
//! Ta sama usługa czyta płytę główną i procesor. To osobny przełącznik, bo korzysta ze sterownika PawnIO,
//! którego nie lubią niektóre gry (`games`). Gniazdami płyty rządzi BIOS, dopóki człowiek nie odda ich nam po jednym.

mod games;
mod rivals;

use crate::{config::{lenient, Store}, Reply};
use fans::{board, Ask, Client, Curve, Driven, Fan, Lost, Nvidia, Reading, Rule, Sensor, Shown, Socket, Source, State, CPU, PUMP};
use games::Truce;
use serde::{Deserialize, Deserializer, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    io,
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        mpsc::{channel, Receiver, RecvTimeoutError, Sender},
        Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use controls::program::running;
use tauri::{async_runtime::spawn_blocking, AppHandle, Manager};

/// Co tyle odzywamy się do usługi. Po 15 sekundach ciszy oddałaby wentylatory.
const EVERY: Duration = Duration::from_secs(3);
/// Tyle wierzymy ostatniej odpowiedzi usługi. Zawieszona potrafi milczeć dłużej, a stare obroty wyglądałyby jak obecne.
const STALE: Duration = Duration::from_secs(8);
/// Tyle czekamy, aż uruchomiona usługa zacznie słuchać.
const WARM_UP: Duration = Duration::from_secs(6);
const LONGEST_PAUSE: Duration = Duration::from_secs(60);
/// Tyle po ostatnim pytaniu trzymamy otwartą bibliotekę karty, gdy sterowanie jest wyłączone.
const PEEK: Duration = Duration::from_secs(10);
/// Tyle kręci się na całość gniazdo, które człowiek chce rozpoznać po dźwięku.
const SPIN: Duration = Duration::from_secs(6);
/// Kopia do prób nie odbiera wentylatorów prawdziwemu programowi.
const LIVE: bool = !cfg!(debug_assertions);

/* ---- ustawienia ---- */

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    /// Sterowanie kartą graficzną.
    pub on: bool,
    /// Odczyt płyty głównej i procesora.
    pub machine: bool,
    /// Czujniki dla wspólnej krzywej; puste znaczy czujnik urządzenia, które wentylator chłodzi.
    pub sensors: Vec<String>,
    /// Wentylatory z własną krzywą, także gniazda płyty.
    pub own: BTreeMap<String, Own>,
    /// Gniazda płyty, którymi sterujemy my, a nie BIOS. Każde z nich ma swój wpis w `own`.
    pub sockets: BTreeSet<String>,
    /// Gniazda, w których człowiek ma pompkę, choć z opisu płyty to nie wynika.
    pub pumps: BTreeSet<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Own {
    pub curve: Curve,
    #[serde(default)]
    pub sensors: Vec<String>,
}

pub fn options_from_file<'de, D: Deserializer<'de>>(file: D) -> Result<Options, D::Error> {
    let mut options: Options = lenient(file)?.unwrap_or_default();
    // Usługa odrzuca całą prośbę z jednym złym wpisem, więc nie może on wyłączyć pozostałych wentylatorów.
    options.own.retain(|fan, own| own.curve.is_sound() && is_name(fan));
    for own in options.own.values_mut() {
        own.sensors.retain(is_name);
        own.sensors.truncate(MOST_SENSORS);
    }
    let own = &options.own;
    options.sockets.retain(|id| is_socket(id) && own.contains_key(id)); // bez swojej krzywej wraca do BIOS-u
    Ok(options)
}

pub fn curve_from_file<'de, D: Deserializer<'de>>(file: D) -> Result<Curve, D::Error> {
    // Zwykła krzywa z czasów, gdy nic jeszcze nie sterowała. Nikt jej nie wybrał, więc ustępuje nowej.
    let former = Curve(vec![(30, 22), (45, 30), (58, 46), (70, 68), (80, 92), (90, 100)]);
    Ok(lenient(file)?.filter(|curve: &Curve| curve.is_sound() && *curve != former).unwrap_or_default())
}

/// Krzywa i czujniki dla jednego wentylatora. Czujnika, którego już nie ma, nie słuchamy.
fn rule(curve: &Curve, options: &Options, fan: &Fan, sensors: &[Sensor]) -> Option<Rule> {
    let (curve, chosen) = match options.own.get(&fan.id) {
        Some(own) => (&own.curve, &own.sensors),
        None => (curve, &options.sensors),
    };
    let known = |id: &&String| sensors.iter().any(|sensor| sensor.id == **id);
    let mut chosen: Vec<String> = chosen.iter().filter(known).cloned().collect();
    if chosen.is_empty() {
        chosen.extend(fan.own.iter().find(known).cloned());
    }
    (!chosen.is_empty()).then(|| Rule { fan: fan.id.clone(), curve: curve.clone(), sensors: chosen })
}

const MOST_SENSORS: usize = 8;

/// Tyle o nazwie wentylatora i czujnika sprawdza też usługa.
fn is_name(id: &String) -> bool {
    !id.is_empty() && id.len() <= 128
}

/// Gniazda płyty mają własne krzywe, a wspólna dotyczy tylko karty.
fn is_socket(fan: &str) -> bool {
    fan.starts_with("board/")
}

/// Zwykła krzywa gniazda. Procesor bywa chwilami gorący, więc jest spokojniejsza niż dla karty.
fn usual(pump: bool) -> Curve {
    Curve(match pump {
        true => vec![(40, 60), (60, 70), (75, 85), (85, 100)],
        false => vec![(40, 30), (55, 40), (65, 55), (75, 75), (85, 100)],
    })
}

/// Krzywa, przy której pompka na pewno tłoczy.
fn steady(curve: &Curve) -> Curve {
    Curve(curve.0.iter().map(|(heat, speed)| (*heat, PUMP.max(*speed))).collect())
}

/// Krzywe gniazd, które są teraz nasze. `spun` to te, które właśnie rozkręcamy na próbę.
fn sockets(options: &Options, spun: &[String]) -> Vec<Rule> {
    let rule = |id: &String| {
        let own = options.own.get(id);
        let chosen = own.map(|own| own.sensors.clone()).filter(|sensors| !sensors.is_empty());
        let curve = match own {
            _ if spun.contains(id) => Curve(vec![(30, 100), (60, 100)]),
            own if options.pumps.contains(id) => steady(&own?.curve),
            own => own?.curve.clone(),
        };
        Some(Rule { fan: id.clone(), curve, sensors: chosen.unwrap_or_else(|| vec![CPU.into()]) })
    };
    let more = spun.iter().filter(|id| !options.sockets.contains(*id));
    options.sockets.iter().chain(more).filter_map(rule).collect()
}

/* ---- stan ---- */

#[derive(Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Status {
    #[default]
    Off,
    Starting,
    Works,
    Trouble,
}

#[derive(Default)]
struct Board {
    status: Status,
    trouble: Option<String>,
    outdated: bool,
    /// Ostatnia odpowiedź usługi.
    state: Option<State>,
    /// Kiedy przyszła.
    heard: Option<Instant>,
    /// Gra, na czas której nie czytamy płyty.
    game: Option<&'static str>,
    /// Inny program od wentylatorów, który teraz działa.
    rival: Option<&'static str>,
}

impl Board {
    /// Ostatnia odpowiedź, o ile mówi jeszcze o tym, co jest teraz.
    fn fresh(&self) -> Option<&State> {
        self.state.as_ref().filter(|_| self.heard.is_some_and(|heard| heard.elapsed() < STALE))
    }
}

/// Co budzi wątek.
enum Wake {
    /// Człowiek coś zmienił.
    Change,
    /// Ktoś ogląda kartę i trzeba ją będzie zamknąć.
    Peek,
}

pub struct Fans {
    board: Mutex<Board>,
    wake: Sender<Wake>,
    /// Czekamy na zgodę administratora.
    asking: AtomicBool,
    /// Człowiek wyłączył sterowanie. Działa także wtedy, gdy ustawień nie udało się zapisać.
    halted: AtomicBool,
    /// To samo dla odczytu płyty.
    blind: AtomicBool,
    /// Karta otwarta tylko do czytania, gdy usługa nie działa, i kiedy ktoś ostatnio na nią patrzył.
    peek: Mutex<Option<(Nvidia, Instant)>>,
    /// Gniazda rozkręcone na próbę i do kiedy.
    spun: Mutex<HashMap<String, Instant>>,
}

/// Wszystko dla działu „Wentylatory”.
#[derive(Serialize)]
pub struct View {
    on: bool,
    status: Status,
    trouble: Option<String>,
    installed: bool,
    outdated: bool,
    /// Czemu nie da się sterować.
    support: Option<String>,
    sensors: Vec<Sensor>,
    fans: Vec<Seen>,
    machine: Mainboard,
}

/// Płyta główna i procesor.
#[derive(Serialize)]
struct Mainboard {
    on: bool,
    status: Status,
    trouble: Option<String>,
    game: Option<&'static str>,
    /// Inny program od wentylatorów, który teraz działa.
    rival: Option<&'static str>,
    /// Czego brakuje, żeby dało się włączyć.
    missing: Option<String>,
    sensors: Vec<board::Sensor>,
    fans: Vec<Plug>,
}

/// Gniazdo na płycie.
#[derive(Serialize)]
struct Plug {
    #[serde(flatten)]
    socket: Socket,
    /// Czy sterujemy nim my, a nie BIOS.
    on: bool,
    curve: Curve,
    sensors: Vec<String>,
    spinning: bool,
    /// Człowiek powiedział, że to pompka.
    marked: bool,
}

#[derive(Serialize)]
struct Seen {
    #[serde(flatten)]
    fan: Fan,
    driven: Option<Driven>,
    wish: Option<u8>,
    curve: Curve,
    sensors: Vec<String>,
}

fn view(app: &AppHandle) -> View {
    let fans = app.state::<Fans>();
    let (curve, options) = app.state::<Store>().peek(|config| (config.curve.clone(), config.fans.clone()));
    let (status, lost, outdated, state, game, rival) = {
        let board = fans.board.lock().unwrap();
        (board.status, board.trouble.clone(), board.outdated, board.fresh().cloned(), board.game, board.rival)
    };
    let status = if fans.asking.load(SeqCst) { Status::Starting } else { status };
    let on = options.on && !fans.halted.load(SeqCst);
    // Kłopot z samą kartą widać także po wyłączeniu: mogła nie wziąć z powrotem swojego wentylatora.
    let trouble = lost.clone().filter(|_| on).or_else(|| state.as_ref()?.trouble.clone());
    // „Działa” dopiero wtedy, gdy usługa coś o tej części powiedziała.
    let proven = |on: bool, known: bool| match status {
        _ if !on => Status::Off,
        Status::Works if !known => Status::Starting,
        status => status,
    };
    let served = state.as_ref().is_some_and(|state| !state.fans.is_empty());
    let card = state.as_ref().filter(|state| !state.sensors.is_empty()).map(|state| state.sensors.clone());
    let spun = fans.spinning();
    let plug = |mut socket: Socket, known: &[board::Sensor]| {
        let own = options.own.get(&socket.fan.id);
        let marked = options.pumps.contains(&socket.fan.id);
        if marked {
            (socket.fan.pump, socket.min) = (true, socket.min.max(PUMP));
        }
        let curve = own.map_or_else(|| usual(socket.fan.pump), |own| own.curve.clone());
        let mut sensors = own.map(|own| own.sensors.clone()).unwrap_or_default();
        if sensors.is_empty() {
            sensors.extend(known.iter().map(|sensor| sensor.id.clone()).find(|id| id == CPU));
        }
        let ours = known.iter().map(|sensor| (&sensor.id, sensor.heat));
        let guests = card.iter().flatten().map(|sensor| (&sensor.id, sensor.heat));
        let hottest = ours.chain(guests).filter(|(id, _)| sensors.contains(id)).filter_map(|(_, heat)| heat).max();
        socket.wish = socket.wish.or(hottest.map(|heat| curve.at(heat))).map(|wish| wish.max(socket.min));
        let (on, spinning) = (options.sockets.contains(&socket.fan.id), spun.contains(&socket.fan.id));
        Plug { socket, on, curve, sensors, spinning, marked }
    };
    let machine = {
        let on = options.machine && !fans.blind.load(SeqCst);
        let mut seen = state.as_ref().and_then(|state| state.machine.clone()).unwrap_or_default();
        // Kłopot widać także po wyłączeniu i w trakcie gry: gniazda mogły nie wrócić do BIOS-u.
        let waits = || ((!on || game.is_some()) && fans::holds_sockets()).then(|| words::pick("Oddaję gniazda płyty BIOS-owi…", "Giving the motherboard headers back to the BIOS…").into());
        let stuck = seen.trouble.take().or_else(waits);
        let seen = if on { seen } else { Default::default() };
        let known = !seen.sensors.is_empty() || !seen.fans.is_empty();
        Mainboard {
            on,
            status: proven(on, known),
            trouble: lost.filter(|_| on).or(stuck),
            game: game.filter(|_| on),
            rival,
            missing: if known { None } else { board::ready().err().map(|missing| missing.to_string()) },
            fans: seen.fans.into_iter().map(|socket| plug(socket, &seen.sensors)).collect(),
            sensors: seen.sensors,
        }
    };
    // Usługa mogła ruszyć dla samej płyty. Wtedy o karcie nic nie wie.
    let (state, support) = match state.filter(|state| !state.fans.is_empty()) {
        Some(state) => (state, None),
        None => match fans.look() {
            Ok(reading) => (unattended(reading), None),
            Err(why) => (State::default(), Some(why)),
        },
    };
    let seen = |shown: Shown| {
        let rule = rule(&curve, &options, &shown.fan, &state.sensors);
        let (curve, sensors) = rule.map_or_else(|| (curve.clone(), Vec::new()), |rule| (rule.curve, rule.sensors));
        let hottest = state.sensors.iter().filter(|sensor| sensors.contains(&sensor.id)).filter_map(|sensor| sensor.heat).max();
        let wish = shown.wish.or(hottest.map(|heat| curve.at(heat)));
        Seen { fan: shown.fan, driven: shown.driven, wish, curve, sensors }
    };
    let mut view = View {
        on,
        status: proven(on, served),
        trouble,
        installed: fans::is_installed(),
        outdated,
        support,
        fans: state.fans.clone().into_iter().map(seen).collect(),
        sensors: state.sensors,
        machine,
    };
    localize(&mut view);
    view
}

// bez tłumaczenia od tego miejsca
/// Teksty pomocnika (osobnego programu wentylatorów) są po polsku i nie zmienią się bez nowej wersji.
/// Zamieniamy je więc tutaj, przy wysyłaniu stanu do widoku. Wzorzec z `{}` pasuje do dowolnego fragmentu.
/// Nieznany tekst przechodzi bez zmian.
const WORDS: &[(&str, &str)] = &[
    ("Obrotów w tym gnieździe nie umiemy zmieniać.", "We cannot change the speed in this header."),
    ("Płyta główna nie odpowiada.", "The motherboard does not respond."),
    ("Płyta główna nie przyjęła zmiany obrotów.", "The motherboard did not accept the speed change."),
    ("Płyta główna nie wróciła do poprzednich ustawień tego wentylatora.", "The motherboard did not go back to the earlier settings of this fan."),
    ("Nie ma sterownika PawnIO.", "There is no PawnIO driver."),
    ("Sterownik PawnIO wymaga uprawnień administratora.", "The PawnIO driver needs administrator rights."),
    ("PawnIO {} jest za stary, potrzebna jest wersja 2.2.0 lub nowsza.", "PawnIO {} is too old. Version 2.2.0 or newer is needed."),
    ("Nie wiadomo, jaka to wersja PawnIO, a potrzebna jest 2.2.0 lub nowsza.", "It is not known which version of PawnIO this is. Version 2.2.0 or newer is needed."),
    ("PawnIO nie przyjął modułu {}.", "PawnIO did not accept the module {}."),
    ("Inny program właśnie czyta z płyty głównej.", "Another program is reading from the motherboard right now."),
    ("Tej płyty głównej i tego procesora jeszcze nie obsługujemy.", "We do not support this motherboard and processor yet."),
    ("Nie ma takiego gniazda na płycie głównej.", "There is no such header on the motherboard."),
    ("Z płyty głównej korzysta teraz inny program.", "Another program is using the motherboard now."),
    ("Gniazda płyty nie chcą wrócić do BIOS-u. Dockyard próbuje dalej.", "The motherboard headers will not go back to the BIOS. Dockyard keeps trying."),
    ("Sterownik płyty głównej nie odpowiada.", "The motherboard driver does not respond."),
    ("Nie udało się zapisać, co zmieniamy: {}", "Could not save what we are changing: {}"),
    ("Karta nie odpowiada.", "The graphics card does not respond."),
    ("Na razie Dockyard steruje tylko kartami NVIDIA z zainstalowanym sterownikiem.", "For now Dockyard controls only NVIDIA cards with their driver installed."),
    ("Ta karta nie pozwala programom sterować wentylatorem. Tak jest w większości laptopów.", "This card does not let programs control its fan. Most laptops are the same."),
    ("Ta karta nie pozwala programom sterować wentylatorem.", "This card does not let programs control its fan."),
    ("Nie ma takiego wentylatora.", "There is no such fan."),
    ("Tej karty nie ma już w komputerze.", "This card is no longer in the computer."),
    ("Sterownik karty jest za stary.", "The card's driver is too old."),
    ("Karta nie chce wrócić do własnego sterowania.", "The card will not go back to its own control."),
    ("Karta wymaga uprawnień administratora.", "The card needs administrator rights."),
    ("Karta odmówiła zmiany obrotów (błąd {}).", "The card refused the speed change (error {})."),
    ("Tym gniazdem steruje inny program.", "Another program controls this header."),
    ("Karta graficzna", "Graphics card"),
    ("Karta NVIDIA", "NVIDIA card"),
    ("Czujnik", "Sensor"),
    ("Czujnik {}", "Sensor {}"),
    ("Wentylator procesora", "Processor fan"),
    ("Wentylator sekcji zasilania", "Power section fan"),
    ("Wentylator chipsetu", "Chipset fan"),
    ("Wentylator", "Fan"),
    ("Wentylator {}", "Fan {}"),
    ("Procesor według płyty", "Processor, from the motherboard"),
    ("Gniazdo procesora", "Processor header"),
    ("Procesor", "Processor"),
    ("Płyta główna", "Motherboard"),
    ("Sekcja zasilania", "Power section"),
    ("Gniazdo PCIe", "PCIe slot"),
    ("Dysk M.2", "M.2 drive"),
    ("Złącze EZ-Connect", "EZ-Connect connector"),
    ("Pompka", "Pump"),
    ("Obudowa {}", "Case {}"),
    ("zajęta", "busy"),
    ("nie odpowiada", "does not respond"),
    ("nie wraca", "does not come back"),
];
// bez tłumaczenia do tego miejsca

/// Tekst pomocnika po angielsku, jeśli go znamy.
fn english_text(text: &str) -> Option<String> {
    WORDS.iter().find_map(|(polish, english)| match polish.split_once("{}") {
        None => (text == *polish).then(|| english.to_string()),
        Some((before, after)) => Some(english.replacen("{}", text.strip_prefix(before)?.strip_suffix(after)?, 1)),
    })
}

/// Tekst dla widoku: po angielsku zamieniony, po polsku bez zmian.
fn shown(text: String) -> String {
    match words::english() {
        true => english_text(&text).unwrap_or(text),
        false => text,
    }
}

/// Zamienia teksty pomocnika w widoku, po polsku nic nie robi. Tylko wyświetlanie: id i nazwy w krzywych zostają.
fn localize(view: &mut View) {
    if !words::english() {
        return;
    }
    view.trouble = view.trouble.take().map(shown);
    view.support = view.support.take().map(shown);
    let machine = &mut view.machine;
    machine.trouble = machine.trouble.take().map(shown);
    machine.missing = machine.missing.take().map(shown);
    for sensor in &mut machine.sensors {
        sensor.name = shown(std::mem::take(&mut sensor.name));
    }
    for plug in &mut machine.fans {
        plug.socket.fan.name = shown(std::mem::take(&mut plug.socket.fan.name));
    }
    for sensor in &mut view.sensors {
        sensor.name = shown(std::mem::take(&mut sensor.name));
    }
    for seen in &mut view.fans {
        seen.fan.name = shown(std::mem::take(&mut seen.fan.name));
        seen.fan.device = shown(std::mem::take(&mut seen.fan.device));
    }
}

/// Temperatura procesora dla liczników na pasku.
pub fn cpu_heat(app: &AppHandle) -> Option<u8> {
    let fans = app.try_state::<Fans>()?;
    let board = fans.board.lock().unwrap();
    let machine = board.fresh()?.machine.as_ref()?;
    machine.sensors.iter().find(|sensor| sensor.id == "cpu/package")?.heat
}

/// Odczyt, za którym nie stoi usługa, więc nikt niczym nie steruje.
fn unattended(reading: Reading) -> State {
    let fans = reading.fans.into_iter().map(|fan| Shown { fan, driven: None, wish: None }).collect();
    State { sensors: reading.sensors, fans, ..State::default() }
}

impl Fans {
    fn wake(&self) {
        let _ = self.wake.send(Wake::Change);
    }

    /// Najpierw oddaje wentylatory, a dopiero potem cokolwiek zapisuje.
    fn halt(&self) {
        self.halted.store(true, SeqCst);
        self.wake();
    }

    /// Coś zostało włączone.
    fn begin(&self) {
        let mut board = self.board.lock().unwrap();
        if board.status != Status::Works {
            board.status = Status::Starting;
        }
        drop(board);
        self.wake();
    }

    fn look(&self) -> Reply<Reading> {
        let mut peek = self.peek.lock().unwrap();
        if peek.is_none() {
            *peek = Some((Nvidia::open()?, Instant::now()));
            let _ = self.wake.send(Wake::Peek);
        }
        let (card, seen) = peek.as_mut().expect("przed chwilą otwarta");
        *seen = Instant::now();
        let reading = card.read();
        if reading.sensors.iter().all(|sensor| sensor.heat.is_none()) {
            *peek = None; // np. sterownik karty właśnie się aktualizuje; następnym razem otworzymy od nowa
        }
        Ok(reading)
    }

    /// Gniazda, które się jeszcze rozkręcają na próbę.
    fn spinning(&self) -> Vec<String> {
        let mut spun = self.spun.lock().unwrap();
        spun.retain(|_, until| *until > Instant::now());
        spun.keys().cloned().collect()
    }

    /// Za ile skończy się najbliższe rozkręcanie na próbę.
    fn until_still(&self) -> Option<Duration> {
        self.spinning(); // zapomina te, które już się skończyły
        self.spun.lock().unwrap().values().min().map(|until| until.saturating_duration_since(Instant::now()))
    }

    /// Gniazdo, o którym mówi usługa.
    fn socket(&self, id: &str) -> Option<Socket> {
        self.board.lock().unwrap().state.as_ref()?.machine.as_ref()?.fans.iter().find(|socket| socket.fan.id == id).cloned()
    }

    /// Zamyka nieoglądaną kartę. Zwraca, czy jest jeszcze otwarta.
    fn forget(&self) -> bool {
        let mut peek = self.peek.lock().unwrap();
        if peek.as_ref().is_some_and(|(_, seen)| seen.elapsed() >= PEEK) {
            *peek = None;
        }
        peek.is_some()
    }
}

/* ---- rozmowa z usługą ---- */

pub fn start(app: &AppHandle) {
    let (wake, woken) = channel();
    app.manage(Fans { board: Mutex::default(), wake, asking: false.into(), halted: false.into(), blind: false.into(), peek: Mutex::default(), spun: Mutex::default() });
    let app = app.clone();
    thread::spawn(move || run(&app, &woken));
}

fn run(app: &AppHandle, woken: &Receiver<Wake>) {
    let fans = app.state::<Fans>();
    let mut client = None;
    let mut failures = 0;
    let mut truce = Truce::default();
    loop {
        let (card, machine) = app.state::<Store>().peek(|config| (config.fans.on, config.fans.machine));
        // W trakcie instalacji usługa musi być wolna.
        let free = LIVE && !fans.asking.load(SeqCst);
        let card = free && card && !fans.halted.load(SeqCst);
        let machine = free && machine && !fans.blind.load(SeqCst);
        let running = if machine { running() } else { Vec::new() };
        let game = if machine { truce.with(&running, Instant::now()) } else { None };
        let rival = rivals::among(&running);
        fans.board.lock().unwrap().game = game;
        let pause = if card || machine && game.is_none() {
            if client.is_none() && failures == 0 {
                fans.board.lock().unwrap().status = Status::Starting;
            }
            let answer = keep(app, &mut client, card, machine && game.is_none(), rival.is_some());
            let mut board = fans.board.lock().unwrap();
            match answer {
                Ok(state) => {
                    *board = Board { status: Status::Works, state: Some(state), heard: Some(Instant::now()), game, rival, ..Board::default() };
                    failures = 0;
                    // Rozkręcone na próbę gniazdo ma wrócić na czas.
                    Some(fans.until_still().map_or(EVERY, |left| EVERY.min(left)))
                }
                Err(lost) => {
                    client = None;
                    failures += 1;
                    let outdated = matches!(lost, Lost::Outdated);
                    // Pierwsze potknięcie, np. po uśpieniu komputera, naprawia się samo.
                    let status = if failures < 3 && !outdated { Status::Starting } else { Status::Trouble };
                    let trouble = (status == Status::Trouble).then(|| told(&lost));
                    *board = Board { status, trouble, outdated, state: None, heard: None, game, rival };
                    (!outdated).then(|| LONGEST_PAUSE.min(Duration::from_secs(1 << failures.min(6))))
                }
            }
        } else {
            client = None; // rozłączona usługa oddaje wentylatory i się kończy
            failures = 0;
            *fans.board.lock().unwrap() = Board { game, ..Board::default() };
            game.map(|_| EVERY) // pilnujemy, kiedy gra się skończy
        };
        match rest(woken, pause, || fans.forget()) {
            Ok(true) => failures = 0,
            Ok(false) => {}
            Err(_) => return,
        }
    }
}

/// Śpi do końca przerwy albo do zmiany; bez `pause` tylko do zmiany. Zwraca, czy to była zmiana.
/// `forget` zamyka nieoglądaną kartę i mówi, czy jest jeszcze czego pilnować.
fn rest(woken: &Receiver<Wake>, pause: Option<Duration>, forget: impl Fn() -> bool) -> Result<bool, RecvTimeoutError> {
    let start = Instant::now();
    loop {
        let left = pause.map(|pause| pause.saturating_sub(start.elapsed()));
        let watch = forget().then_some(PEEK);
        let woke = match left.into_iter().chain(watch).min() {
            Some(time) => woken.recv_timeout(time),
            None => woken.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match woke {
            Ok(Wake::Change) => {
                while woken.try_recv().is_ok() {}
                return Ok(true);
            }
            Err(RecvTimeoutError::Disconnected) => return Err(RecvTimeoutError::Disconnected),
            _ if pause.is_some_and(|pause| start.elapsed() >= pause) => return Ok(false),
            _ => {}
        }
    }
}

fn told(lost: &Lost) -> String {
    match lost {
        Lost::Outdated => words::pick("Po aktualizacji Dockyarda trzeba odświeżyć pomocnika.", "After updating Dockyard, the helper needs to be refreshed.").into(),
        Lost::Broken(_) if !fans::is_installed() => words::pick("Pomocnika nie ma już w systemie. Wyłącz przełącznik i włącz go jeszcze raz.", "The helper is no longer in the system. Turn the switch off and on again.").into(),
        Lost::Broken(_) => words::pick("Pomocnik nie odpowiada. Dockyard spróbuje znowu.", "The helper does not respond. Dockyard will try again.").into(),
    }
}

/// Podtrzymuje rozmowę, a gdy jej nie ma, uruchamia usługę.
fn keep(app: &AppHandle, client: &mut Option<Client>, card: bool, machine: bool, rival: bool) -> Result<State, Lost> {
    let (curve, options) = app.state::<Store>().peek(|config| (config.curve.clone(), config.fans.clone()));
    let sockets = if machine { sockets(&options, &app.state::<Fans>().spinning()) } else { Vec::new() };
    let rules = |state: &State| -> Vec<Rule> { state.fans.iter().filter_map(|shown| rule(&curve, &options, &shown.fan, &state.sensors)).collect() };
    let ask = |known: Option<&State>| Ask { card, machine, rules: known.filter(|_| card).map(rules).unwrap_or_default(), sockets: sockets.clone(), rival };
    let fresh = client.is_none();
    if fresh {
        *client = Some(connect()?);
    }
    let client = client.as_mut().expect("przed chwilą połączony");
    let before = app.state::<Fans>().board.lock().unwrap().state.clone();
    let before = before.filter(|state| !fresh && !state.fans.is_empty());
    let state = client.ask(&ask(before.as_ref()))?;
    match card && before.is_none() && !state.fans.is_empty() {
        true => client.ask(&ask(Some(&state))), // dopiero teraz wiadomo, jakie są wentylatory
        false => Ok(state),
    }
}

fn connect() -> io::Result<Client> {
    let start = Instant::now();
    loop {
        // Poprzednia usługa może się jeszcze kończyć, więc prosimy do skutku.
        let started = fans::start();
        match started.and_then(|()| Client::connect()) {
            Err(e) if start.elapsed() > WARM_UP => return Err(e),
            Err(_) => thread::sleep(Duration::from_millis(150)),
            client => return client,
        }
    }
}

/* ---- polecenia ---- */

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Reply<T> {
    spawn_blocking(work).await.map_err(|e| e.to_string())
}

pub async fn fans_state(app: AppHandle) -> Reply<View> {
    blocking(move || view(&app)).await
}

pub async fn fans_switch(app: AppHandle, on: bool) -> Reply<View> {
    blocking(move || {
        let fans = app.state::<Fans>();
        if !on {
            fans.halt();
            app.state::<Store>().update(|config| config.fans.on = false)?;
            return Ok(view(&app));
        }
        prepare(&fans)?;
        app.state::<Store>().update(|config| config.fans.on = true)?;
        fans.halted.store(false, SeqCst);
        fans.begin();
        Ok(view(&app))
    })
    .await?
}

/// Odczyt płyty głównej i procesora.
pub async fn fans_machine(app: AppHandle, on: bool) -> Reply<View> {
    blocking(move || {
        let fans = app.state::<Fans>();
        if !on {
            fans.blind.store(true, SeqCst);
            fans.wake();
            app.state::<Store>().update(|config| config.fans.machine = false)?;
            return Ok(view(&app));
        }
        board::ready().map_err(|missing| missing.to_string())?;
        prepare(&fans)?;
        app.state::<Store>().update(|config| config.fans.machine = true)?;
        fans.blind.store(false, SeqCst);
        fans.begin();
        Ok(view(&app))
    })
    .await?
}

/// Zakłada pomocnika, gdy go nie ma albo jest ze starszej wersji. Pyta wtedy o zgodę administratora.
fn prepare(fans: &Fans) -> Reply<()> {
    let outdated = fans.board.lock().unwrap().outdated;
    match outdated || !fans::is_installed() {
        true => administer(fans, fans::install_elevated),
        false => Ok(()),
    }
}

/// Oddaje nam jedno gniazdo płyty albo zwraca je BIOS-owi.
pub async fn fans_socket(app: AppHandle, fan: String, on: bool) -> Reply<View> {
    blocking(move || {
        let fans = app.state::<Fans>();
        let pump = match fans.socket(&fan).filter(|socket| socket.fan.can) {
            Some(socket) => socket.fan.pump,
            None if on => return Err(words::pick("Tym gniazdem nie da się teraz sterować.", "This header cannot be controlled right now.").into()),
            None => false,
        };
        fans.spun.lock().unwrap().remove(&fan);
        app.state::<Store>().update(|config| seize(&mut config.fans, fan, pump, on))?;
        fans.wake();
        Ok(view(&app))
    })
    .await?
}

/// Człowiek mówi, że w tym gnieździe jest pompka albo że jej tam nie ma.
pub async fn fans_pump(app: AppHandle, fan: String, on: bool) -> Reply<View> {
    if !is_socket(&fan) || !is_name(&fan) {
        return Err(words::pick("Nie ma takiego gniazda.", "There is no such header.").into());
    }
    blocking(move || {
        app.state::<Store>().update(|config| {
            let pumps = &mut config.fans.pumps;
            if on { pumps.insert(fan) } else { pumps.remove(&fan) };
        })?;
        app.state::<Fans>().wake();
        Ok(view(&app))
    })
    .await?
}

fn seize(options: &mut Options, fan: String, pump: bool, on: bool) {
    if on {
        let pump = pump || options.pumps.contains(&fan);
        options.own.entry(fan.clone()).or_insert_with(|| Own { curve: usual(pump), sensors: Vec::new() });
        options.sockets.insert(fan);
    } else {
        options.sockets.remove(&fan);
    }
}

/// Rozkręca na chwilę jedno gniazdo, żeby człowiek usłyszał, który to wentylator.
pub async fn fans_spin(app: AppHandle, fan: String) -> Reply<View> {
    blocking(move || {
        let fans = app.state::<Fans>();
        if !fans.socket(&fan).is_some_and(|socket| socket.fan.can) {
            return Err(words::pick("Tym gniazdem nie da się teraz sterować.", "This header cannot be controlled right now.").into());
        }
        fans.spun.lock().unwrap().insert(fan, Instant::now() + SPIN);
        fans.wake();
        Ok(view(&app))
    })
    .await?
}

/// Usuwa usługę z komputera; krzywe zostają w ustawieniach.
pub async fn fans_remove(app: AppHandle) -> Reply<View> {
    blocking(move || {
        let fans = app.state::<Fans>();
        fans.blind.store(true, SeqCst);
        fans.halt();
        app.state::<Store>().update(|config| {
            (config.fans.on, config.fans.machine) = (false, false);
            config.fans.sockets.clear();
        })?;
        administer(&fans, fans::remove_elevated)?;
        Ok(view(&app))
    })
    .await?
}

fn administer(fans: &Fans, work: fn() -> Reply<()>) -> Reply<()> {
    if !LIVE {
        return Err(words::pick("Kopia do prób nie zmienia usług Windows.", "The test copy does not change Windows services.").into());
    }
    if fans.asking.swap(true, SeqCst) {
        return Err(words::pick("Windows czeka już na zgodę administratora.", "Windows is already waiting for administrator consent.").into());
    }
    fans.wake(); // działająca usługa ma się rozłączyć, zanim wymienimy jej plik
    let done = work();
    fans.asking.store(false, SeqCst);
    fans.wake(); // także po odmowie: to, co działało przedtem, ma działać dalej
    done
}

/// Krzywa i czujniki jednego wentylatora albo gniazda, a bez `fan` wspólne dla całej karty.
/// Bez `points` wraca zwykła krzywa, a bez `sensors` czujniki zostają te same.
pub async fn fans_rule(app: AppHandle, fan: Option<String>, points: Option<Curve>, sensors: Option<Vec<String>>) -> Reply<View> {
    if points.as_ref().is_some_and(|points| !points.is_sound()) {
        return Err(words::pick("Ta krzywa ma punkty w złej kolejności.", "This curve has its points in the wrong order.").into());
    }
    if sensors.iter().flatten().any(|id| !is_name(id)) || sensors.as_ref().is_some_and(|all| all.len() > MOST_SENSORS) {
        return Err(words::pick("Nie ma takiego czujnika.", "There is no such sensor.").into());
    }
    blocking(move || {
        let chosen = points.unwrap_or_else(|| match fan.as_deref().filter(|fan| is_socket(fan)) {
            // Gniazdo, o którym nic nie wiadomo, może być pompką.
            Some(fan) => {
                let marked = app.state::<Store>().peek(|config| config.fans.pumps.contains(fan));
                usual(marked || app.state::<Fans>().socket(fan).is_none_or(|socket| socket.fan.pump))
            }
            None => Curve::default(),
        });
        app.state::<Store>().update(|config| choose(&mut config.curve, &mut config.fans, fan, chosen, sensors))?;
        app.state::<Fans>().wake();
        Ok(view(&app))
    })
    .await?
}

fn choose(common: &mut Curve, options: &mut Options, fan: Option<String>, curve: Curve, sensors: Option<Vec<String>>) {
    match fan {
        Some(fan) => {
            let common = if is_socket(&fan) { Vec::new() } else { options.sensors.clone() };
            let before = options.own.get(&fan).map_or(common, |own| own.sensors.clone());
            options.own.insert(fan, Own { curve, sensors: sensors.unwrap_or(before) });
        }
        None => {
            // Wspólna krzywa zastępuje własne, ale tylko na karcie.
            options.own.retain(|fan, _| is_socket(fan));
            *common = curve;
            options.sensors = sensors.unwrap_or_else(|| options.sensors.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    /// Każdy znany tekst pomocnika ma tłumaczenie, a każdy wpis tabeli stoi w kodzie pomocnika.
    #[test]
    fn helper_texts_have_translations() {
        let helper = [include_str!("../crates/board/src/lib.rs"), include_str!("../crates/board/src/nuvoton.rs"), include_str!("../crates/fans/src/machine.rs"), include_str!("../crates/fans/src/nvidia.rs"), include_str!("../crates/fans/src/engine.rs"), include_str!("../crates/fans/src/lazy.rs")];
        for (polish, _) in WORDS {
            let fixed = polish.split("{}").next().unwrap().trim_end(); // numer dopisuje pomocnik
            assert!(helper.iter().any(|source| source.contains(fixed)), "{polish}");
        }
        let seen = [
            "Płyta główna nie odpowiada.", "PawnIO 2.1.0 jest za stary, potrzebna jest wersja 2.2.0 lub nowsza.", "PawnIO nie przyjął modułu nct6687.",
            "Nie ma takiego gniazda na płycie głównej.", "Gniazda płyty nie chcą wrócić do BIOS-u. Dockyard próbuje dalej.", "Obudowa 3",
            "Karta odmówiła zmiany obrotów (błąd 7).", "Nie udało się zapisać, co zmieniamy: brak miejsca", "Pompka", "zajęta",
            "Ta karta nie pozwala programom sterować wentylatorem. Tak jest w większości laptopów.", "Nieznany tekst zostaje.",
        ];
        for text in seen {
            let english = english_text(text);
            assert_eq!(english.is_some(), !text.starts_with("Nieznany"), "{text}");
        }
        assert_eq!(english_text("Karta odmówiła zmiany obrotów (błąd 7).").as_deref(), Some("The card refused the speed change (error 7)."));
        assert_eq!(english_text("Obudowa 3").as_deref(), Some("Case 3"));
    }

    fn fan(id: &str) -> Fan {
        Fan {
            id: id.into(), name: id.into(), device: "Karta".into(), pump: false, min: 30, max: 100, rest: true, own: Some("karta".into()),
            speed: None, rpm: None, hands: None, target: None,
        }
    }

    fn sensors() -> Vec<Sensor> {
        ["karta", "procesor"].map(|id| Sensor { id: id.into(), name: id.into(), heat: Some(50), hot: 88 }).into()
    }

    fn flat(speed: u8) -> Curve {
        Curve(vec![(30, speed), (60, speed)])
    }

    /// Okno czyta pola po nazwach i brak każdej przyjmuje po cichu, więc tu żadna nie ma zwykłej wartości.
    #[test]
    fn the_window_reads_every_field() {
        use ::fans::Hands;
        use face::center::fans::state::{self as seen, Status as Stand};
        let card = Seen { fan: Fan { speed: Some(41), rpm: Some(1200), hands: Some(Hands::Manual), ..fan("karta") }, driven: Some(Driven::Curve), wish: Some(46), curve: flat(33), sensors: vec!["karta".into()] };
        let plug = Plug {
            socket: Socket { fan: board::Fan { id: "board/x".into(), name: "Obudowa".into(), pump: true, known: true, speed: Some(35), rpm: Some(700), can: true, manual: Some(true), target: None }, min: 60, max: 90, driven: Some(Driven::Full), wish: Some(64) },
            on: true, curve: flat(70), sensors: vec!["cpu/package".into()], spinning: true, marked: true,
        };
        let machine = Mainboard {
            on: true, status: Status::Trouble, trouble: Some("a".into()), game: Some("b"), rival: Some("c"), missing: Some("d".into()), fans: vec![plug],
            sensors: vec![board::Sensor { id: "cpu/package".into(), name: "Procesor".into(), heat: Some(55) }],
        };
        let view = View { on: true, status: Status::Works, trouble: Some("e".into()), installed: true, outdated: true, support: Some("f".into()), sensors: sensors(), fans: vec![card], machine };
        let one = seen::Fan { max: 100, can: false, ..Default::default() };
        let texts = |word: &str| Some(word.to_string());
        assert_eq!(crate::bars::to::<seen::State>(&view).unwrap(), seen::State {
            on: true, status: Stand::Works, trouble: texts("e"), installed: true, outdated: true, support: texts("f"),
            sensors: ["karta", "procesor"].map(|id| seen::Sensor { id: id.into(), name: id.into(), heat: Some(50.0) }).into(),
            fans: vec![seen::Fan {
                id: "karta".into(), name: "karta".into(), device: "Karta".into(), min: 30, rest: true, speed: Some(41), rpm: Some(1200), hands: Some(seen::Hands::Manual), driven: Some(seen::Driven::Curve), wish: Some(46),
                curve: vec![(30, 33), (60, 33)], sensors: vec!["karta".into()], ..one
            }],
            machine: seen::Board {
                on: true, status: Stand::Trouble, trouble: texts("a"), game: texts("b"), rival: texts("c"), missing: texts("d"), sensors: vec![seen::Sensor { id: "cpu/package".into(), name: "Procesor".into(), heat: Some(55.0) }],
                fans: vec![seen::Fan {
                    id: "board/x".into(), name: "Obudowa".into(), pump: true, min: 60, max: 90, speed: Some(35), rpm: Some(700), driven: Some(seen::Driven::Full), wish: Some(64), curve: vec![(30, 70), (60, 70)],
                    sensors: vec!["cpu/package".into()], can: true, manual: Some(true), marked: true, on: true, spinning: true, ..Default::default()
                }],
            },
        });
        for (own, theirs) in [(Status::Off, Stand::Off), (Status::Starting, Stand::Starting)] {
            assert_eq!(crate::bars::to::<Stand>(&own), Some(theirs));
        }
        for (own, theirs) in [(Driven::Auto, seen::Driven::Auto), (Driven::Other, seen::Driven::Other)] {
            assert_eq!(crate::bars::to::<seen::Driven>(&own), Some(theirs));
        }
        assert_eq!(crate::bars::to::<seen::Hands>(&Hands::Auto), Some(seen::Hands::Auto));
    }

    #[test]
    fn old_answer_of_the_service_is_not_shown_as_present() {
        let heard = |ago: Duration| Board { state: Some(State::default()), heard: Instant::now().checked_sub(ago), ..Board::default() };
        assert!(heard(Duration::ZERO).fresh().is_some());
        assert!(heard(EVERY * 2).fresh().is_some(), "jedna spóźniona odpowiedź to jeszcze nie cisza");
        assert!(heard(STALE).fresh().is_none());
        assert!(Board::default().fresh().is_none());
    }

    #[test]
    fn own_curve_beats_the_common_one_until_all_change_together() {
        let (mut common, mut options) = (Curve::default(), Options::default());
        let look = |common: &Curve, options: &Options, id: &str| rule(common, options, &fan(id), &sensors()).map(|rule| (rule.curve, rule.sensors)).unwrap();
        assert_eq!(look(&common, &options, "a"), (Curve::default(), vec!["karta".into()]));

        choose(&mut common, &mut options, None, flat(40), Some(vec!["procesor".into()]));
        choose(&mut common, &mut options, Some("a".into()), flat(50), None);
        assert_eq!(look(&common, &options, "a"), (flat(50), vec!["procesor".into()]), "czujniki zostały");
        assert_eq!(look(&common, &options, "b"), (flat(40), vec!["procesor".into()]));

        choose(&mut common, &mut options, None, flat(60), None);
        assert_eq!(look(&common, &options, "a"), (flat(60), vec!["procesor".into()]));
    }

    #[test]
    fn sockets_are_ours_only_one_by_one_and_keep_their_own_curves() {
        let (mut common, mut options) = (Curve::default(), Options { sensors: vec!["karta".into()], ..Options::default() });
        let (pump, case) = ("board/x/fan1".to_owned(), "board/x/fan2".to_owned());
        assert!(sockets(&options, &[]).is_empty());
        choose(&mut common, &mut options, Some(case.clone()), flat(50), None);
        assert!(sockets(&options, &[]).is_empty(), "sama krzywa jeszcze niczego nie przejmuje");

        seize(&mut options, pump.clone(), true, true);
        seize(&mut options, case.clone(), false, true);
        choose(&mut common, &mut options, None, flat(60), Some(vec!["procesor".into()]));
        let rules = sockets(&options, &[]);
        assert_eq!(rules.iter().map(|rule| (&rule.fan, &rule.curve)).collect::<Vec<_>>(), [(&pump, &usual(true)), (&case, &flat(50))]);
        assert!(rules.iter().all(|rule| rule.sensors == [CPU]), "krzywa karty niczego tu nie zmienia");
        assert!(rules.iter().all(|rule| rule.curve.is_sound()) && usual(false).is_sound());

        seize(&mut options, case.clone(), false, false);
        assert_eq!(sockets(&options, &[]).len(), 1);
        let spun = sockets(&options, &[pump.clone(), case.clone()]);
        assert_eq!(spun.iter().map(|rule| (&rule.fan, rule.curve.at(20))).collect::<Vec<_>>(), [(&pump, 100), (&case, 100)]);
        assert_eq!(options.own[&case].curve, flat(50), "krzywa czeka na następny raz");

        // Pompka wpięta w gniazdo obudowy.
        seize(&mut options, case.clone(), false, true);
        options.pumps.insert(case.clone());
        assert_eq!(sockets(&options, &[])[1].curve, flat(60), "najmniej tyle, choć krzywa mówi 50");
    }

    #[test]
    fn a_missing_sensor_falls_back_to_the_cooled_device() {
        let options = Options { sensors: vec!["woda".into()], ..Options::default() };
        assert_eq!(rule(&flat(40), &options, &fan("a"), &sensors()).unwrap().sensors, ["karta"]);
        assert_eq!(rule(&flat(40), &options, &fan("a"), &[]), None, "bez żadnego czujnika nie sterujemy");
    }

    #[test]
    fn looking_at_the_card_does_not_shorten_a_pause() {
        let (wake, woken) = channel();
        let pause = Duration::from_millis(60);
        let start = Instant::now();
        wake.send(Wake::Peek).unwrap();
        assert_eq!(rest(&woken, Some(pause), || true), Ok(false));
        assert!(start.elapsed() >= pause);
        for wakes in [vec![Wake::Change, Wake::Peek, Wake::Change], vec![Wake::Peek, Wake::Change]] {
            wakes.into_iter().for_each(|one| wake.send(one).unwrap());
            assert_eq!(rest(&woken, None, || false), Ok(true));
            assert!(woken.try_recv().is_err(), "kilka zmian naraz to jedna");
        }
        drop(wake);
        assert!(rest(&woken, None, || true).is_err());
    }

    #[test]
    fn broken_settings_do_not_spread() {
        #[derive(Deserialize)]
        struct File {
            #[serde(deserialize_with = "curve_from_file")]
            curve: Curve,
            #[serde(deserialize_with = "options_from_file")]
            fans: Options,
        }
        let read = |curve: Value, fans: Value| serde_json::from_value::<File>(json!({ "curve": curve, "fans": fans })).unwrap();
        let good = read(json!([[30, 40], [60, 40]]), json!({ "on": true, "own": { "a": { "curve": [[30, 50], [60, 50]] }, "b": { "curve": [[60, 1], [30, 0]] } } }));
        assert_eq!((good.curve, good.fans.on), (flat(40), true));
        assert_eq!(good.fans.own.into_keys().collect::<Vec<_>>(), ["a"], "zła krzywa znika sama");
        let sound = json!([[30, 50], [60, 50]]);
        let odd = json!({ "board/x/fan1": { "curve": sound, "sensors": ["", "cpu/package"] }, "board/x/fan2": { "curve": [[60, 1], [30, 0]] }, "fan0": { "curve": sound } });
        let fans = read(json!([]), json!({ "own": odd, "sockets": ["board/x/fan1", "board/x/fan2", "board/x/fan3", "fan0"] })).fans;
        assert_eq!(fans.sockets.iter().collect::<Vec<_>>(), ["board/x/fan1"], "gniazdo bez krzywej wraca do BIOS-u");
        assert_eq!(sockets(&fans, &[])[0].sensors, [CPU]);
        let bad = read(json!("co?"), json!([1, 2]));
        assert_eq!((bad.curve, bad.fans), (Curve::default(), Options::default()));
        let former = read(json!([[30, 22], [45, 30], [58, 46], [70, 68], [80, 92], [90, 100]]), json!({}));
        assert_eq!((former.curve, former.fans.on), (Curve::default(), false));
    }
}
