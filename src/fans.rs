//! Wentylatory w Centrum: krzywe i przełącznik. Samo sterowanie robi usługa z uprawnieniami administratora
//! (`crates/fans`), a stąd idą do niej krzywe i sygnał, że program żyje. Domyślnie wyłączone i wtedy usługi nie ma.
//!
//! Ta sama usługa czyta płytę główną i procesor. To osobny przełącznik, bo korzysta ze sterownika PawnIO,
//! którego nie lubią niektóre gry (`games`).

mod games;

use crate::{config::Store, Reply};
use fans::{board, Ask, Client, Curve, Driven, Fan, Lost, Nvidia, Reading, Rule, Sensor, Shown, Source, State};
use games::Truce;
use serde::{de::DeserializeOwned, Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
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
/// Tyle czekamy, aż uruchomiona usługa zacznie słuchać.
const WARM_UP: Duration = Duration::from_secs(6);
const LONGEST_PAUSE: Duration = Duration::from_secs(60);
/// Tyle po ostatnim pytaniu trzymamy otwartą bibliotekę karty, gdy sterowanie jest wyłączone.
const PEEK: Duration = Duration::from_secs(10);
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
    /// Wentylatory z własną krzywą.
    pub own: BTreeMap<String, Own>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Own {
    pub curve: Curve,
    #[serde(default)]
    pub sensors: Vec<String>,
}

/// Popsuty wpis wraca do zwykłego, zamiast pociągnąć za sobą wszystkie ustawienia.
fn lenient<'de, D: Deserializer<'de>, T: DeserializeOwned>(file: D) -> Result<Option<T>, D::Error> {
    Ok(serde_json::from_value(Value::deserialize(file)?).ok())
}

pub fn options_from_file<'de, D: Deserializer<'de>>(file: D) -> Result<Options, D::Error> {
    let mut options: Options = lenient(file)?.unwrap_or_default();
    options.own.retain(|_, own| own.curve.is_sound());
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
    /// Gra, na czas której nie czytamy płyty.
    game: Option<&'static str>,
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
}

/// Wszystko dla działu „Temperatury”.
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
    /// Czego brakuje, żeby dało się włączyć.
    missing: Option<String>,
    sensors: Vec<board::Sensor>,
    fans: Vec<board::Fan>,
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
    let (status, lost, outdated, state, game) = {
        let board = fans.board.lock().unwrap();
        (board.status, board.trouble.clone(), board.outdated, board.state.clone(), board.game)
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
    let machine = {
        let on = options.machine && !fans.blind.load(SeqCst);
        let seen = state.as_ref().and_then(|state| state.machine.clone()).filter(|_| on).unwrap_or_default();
        let known = !seen.sensors.is_empty() || !seen.fans.is_empty();
        Mainboard {
            on,
            status: proven(on, known),
            trouble: lost.or(seen.trouble).filter(|_| on),
            game: game.filter(|_| on),
            missing: if known { None } else { board::ready().err().map(|missing| missing.to_string()) },
            sensors: seen.sensors,
            fans: seen.fans,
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
    View {
        on,
        status: proven(on, served),
        trouble,
        installed: fans::is_installed(),
        outdated,
        support,
        fans: state.fans.clone().into_iter().map(seen).collect(),
        sensors: state.sensors,
        machine,
    }
}

/// Temperatura procesora dla liczników na pasku.
pub fn cpu_heat(app: &AppHandle) -> Option<u8> {
    let fans = app.try_state::<Fans>()?;
    let board = fans.board.lock().unwrap();
    let machine = board.state.as_ref()?.machine.as_ref()?;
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
    app.manage(Fans { board: Mutex::default(), wake, asking: false.into(), halted: false.into(), blind: false.into(), peek: Mutex::default() });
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
        let game = if machine { truce.with(&running(), Instant::now()) } else { None };
        fans.board.lock().unwrap().game = game;
        let pause = if card || machine && game.is_none() {
            if client.is_none() && failures == 0 {
                fans.board.lock().unwrap().status = Status::Starting;
            }
            let answer = keep(app, &mut client, card, machine && game.is_none());
            let mut board = fans.board.lock().unwrap();
            match answer {
                Ok(state) => {
                    *board = Board { status: Status::Works, state: Some(state), game, ..Board::default() };
                    failures = 0;
                    Some(EVERY)
                }
                Err(lost) => {
                    client = None;
                    failures += 1;
                    let outdated = matches!(lost, Lost::Outdated);
                    // Pierwsze potknięcie, np. po uśpieniu komputera, naprawia się samo.
                    let status = if failures < 3 && !outdated { Status::Starting } else { Status::Trouble };
                    let trouble = (status == Status::Trouble).then(|| told(&lost));
                    *board = Board { status, trouble, outdated, state: None, game };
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
        Lost::Outdated => "Po aktualizacji Dockyarda trzeba odświeżyć pomocnika.".into(),
        Lost::Broken(_) if !fans::is_installed() => "Pomocnika nie ma już w systemie. Wyłącz przełącznik i włącz go jeszcze raz.".into(),
        Lost::Broken(_) => "Pomocnik nie odpowiada. Dockyard spróbuje znowu.".into(),
    }
}

/// Podtrzymuje rozmowę, a gdy jej nie ma, uruchamia usługę.
fn keep(app: &AppHandle, client: &mut Option<Client>, card: bool, machine: bool) -> Result<State, Lost> {
    let (curve, options) = app.state::<Store>().peek(|config| (config.curve.clone(), config.fans.clone()));
    let rules = |state: &State| -> Vec<Rule> { state.fans.iter().filter_map(|shown| rule(&curve, &options, &shown.fan, &state.sensors)).collect() };
    let ask = |known: Option<&State>| Ask { card, machine, rules: known.filter(|_| card).map(rules).unwrap_or_default() };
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

#[tauri::command]
pub async fn fans_state(app: AppHandle) -> Reply<View> {
    blocking(move || view(&app)).await
}

#[tauri::command]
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
#[tauri::command]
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

/// Usuwa usługę z komputera; krzywe zostają w ustawieniach.
#[tauri::command]
pub async fn fans_remove(app: AppHandle) -> Reply<View> {
    blocking(move || {
        let fans = app.state::<Fans>();
        fans.blind.store(true, SeqCst);
        fans.halt();
        app.state::<Store>().update(|config| (config.fans.on, config.fans.machine) = (false, false))?;
        administer(&fans, fans::remove_elevated)?;
        Ok(view(&app))
    })
    .await?
}

fn administer(fans: &Fans, work: fn() -> Reply<()>) -> Reply<()> {
    if !LIVE {
        return Err("Kopia do prób nie zmienia usług Windows.".into());
    }
    if fans.asking.swap(true, SeqCst) {
        return Err("Windows czeka już na zgodę administratora.".into());
    }
    fans.wake(); // działająca usługa ma się rozłączyć, zanim wymienimy jej plik
    let done = work();
    fans.asking.store(false, SeqCst);
    fans.wake(); // także po odmowie: to, co działało przedtem, ma działać dalej
    done
}

/// Krzywa i czujniki jednego wentylatora, a bez `fan` wspólne dla wszystkich.
/// Bez `points` wraca zwykła krzywa, a bez `sensors` czujniki zostają te same.
#[tauri::command]
pub async fn fans_rule(app: AppHandle, fan: Option<String>, points: Option<Curve>, sensors: Option<Vec<String>>) -> Reply<View> {
    let chosen = points.unwrap_or_default();
    if !chosen.is_sound() {
        return Err("Ta krzywa ma punkty w złej kolejności.".into());
    }
    if sensors.iter().flatten().any(|id| id.is_empty() || id.len() > 128) || sensors.as_ref().is_some_and(|all| all.len() > 8) {
        return Err("Nie ma takiego czujnika.".into());
    }
    blocking(move || {
        app.state::<Store>().update(|config| choose(&mut config.curve, &mut config.fans, fan, chosen, sensors))?;
        app.state::<Fans>().wake();
        Ok(view(&app))
    })
    .await?
}

fn choose(common: &mut Curve, options: &mut Options, fan: Option<String>, curve: Curve, sensors: Option<Vec<String>>) {
    match fan {
        Some(fan) => {
            let before = options.own.get(&fan).map_or(&options.sensors, |own| &own.sensors).clone();
            options.own.insert(fan, Own { curve, sensors: sensors.unwrap_or(before) });
        }
        None => {
            // Wspólna krzywa zastępuje własne.
            options.own.clear();
            *common = curve;
            options.sensors = sensors.unwrap_or_else(|| options.sensors.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
        let bad = read(json!("co?"), json!([1, 2]));
        assert_eq!((bad.curve, bad.fans), (Curve::default(), Options::default()));
        let former = read(json!([[30, 22], [45, 30], [58, 46], [70, 68], [80, 92], [90, 100]]), json!({}));
        assert_eq!((former.curve, former.fans.on), (Curve::default(), false));
    }
}
