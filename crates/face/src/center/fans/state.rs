//! Co naprawdę znaczą dane o wentylatorach: migawka tego, co wiadomo teraz, i słowa o niej.

use serde::Deserialize;
use std::ops::Deref;
use words::{pick, say};

/// Punkty krzywej: stopnie i procent obrotów, od najchłodniejszego.
pub type Points = Vec<(u8, u8)>;

pub const CPU: &str = "cpu/package";

/* ---- to, co mówi program ---- */

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    #[default]
    Off,
    Starting,
    Works,
    Trouble,
}

/// Kto rządzi wentylatorem według usługi.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Driven {
    Curve,
    Auto,
    Full,
    Other,
}

/// Kto trzyma wentylator karty według samego sprzętu.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Hands {
    Auto,
    Manual,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Sensor {
    pub id: String,
    pub name: String,
    pub heat: Option<f32>,
}

/// Wentylator karty albo gniazdo płyty: gniazda mają kilka pól więcej (`Seen` i `Plug` w src/fans.rs).
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Fan {
    pub id: String,
    pub name: String,
    pub device: String,
    pub pump: bool,
    pub min: u8,
    pub max: u8,
    /// Poniżej `min` wolno oddać wentylator karcie.
    pub rest: bool,
    pub speed: Option<u8>,
    pub rpm: Option<u32>,
    pub hands: Option<Hands>,
    pub driven: Option<Driven>,
    pub wish: Option<u8>,
    pub curve: Points,
    pub sensors: Vec<String>,
    /// Umiemy sterować tym gniazdem.
    pub can: bool,
    pub manual: Option<bool>,
    /// Człowiek powiedział, że to pompka.
    pub marked: bool,
    /// Tym gniazdem sterujemy my, a nie BIOS.
    pub on: bool,
    pub spinning: bool,
}

/// Płyta główna i procesor.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Board {
    pub on: bool,
    pub status: Status,
    pub trouble: Option<String>,
    /// Gra, na czas której odczyt jest odłączony.
    pub game: Option<String>,
    /// Inny program od wentylatorów, który teraz działa.
    pub rival: Option<String>,
    pub missing: Option<String>,
    pub sensors: Vec<Sensor>,
    pub fans: Vec<Fan>,
}

/// Odpowiedź na `fans_state` i na każde polecenie `fans_…`.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct State {
    pub on: bool,
    pub status: Status,
    pub trouble: Option<String>,
    pub installed: bool,
    pub outdated: bool,
    /// Czemu tą kartą nie da się sterować.
    pub support: Option<String>,
    pub sensors: Vec<Sensor>,
    pub fans: Vec<Fan>,
    pub machine: Board,
}

/// Karta według Windows, także taka, którą nie umiemy sterować.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Gpu {
    pub name: String,
    pub heat: Option<f32>,
    pub fan: Option<u32>,
}

/// To, czego dział potrzebuje z odpowiedzi na `load_state`.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Load {
    pub cpu_heat: Option<f32>,
    pub gpu: Option<Gpu>,
}

/* ---- migawka ---- */

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Card,
    /// Gniazdo płyty, którym umiemy sterować.
    Socket,
    /// Tylko odczyt.
    Gauge,
}

#[derive(Clone, PartialEq, Debug)]
pub struct One {
    pub fan: Fan,
    pub kind: Kind,
    /// Gniazdo płyty, także takie tylko do odczytu.
    pub plug: bool,
    /// Człowiek oddał go Dockyardowi.
    pub runs: bool,
    /// Zmiany nie zna jeszcze program.
    pub edited: bool,
    /// Gniazdo nie dało dotąd sygnału obrotów.
    pub silent: bool,
    /// Dawało, a przestało.
    pub quieted: bool,
}

impl Deref for One {
    type Target = Fan;
    fn deref(&self) -> &Fan {
        &self.fan
    }
}

/// Polecenie, na które czekamy.
#[derive(Clone, PartialEq, Debug)]
pub struct Busy {
    pub what: What,
    pub on: bool,
    /// Co się teraz dzieje; `None`: nic, co warto by mówić.
    pub about: Option<&'static str>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum What {
    Card,
    Board,
    Socket(String),
}

/// Wszystko, co wiadomo teraz.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Now {
    pub known: bool,
    /// Odczyt się zestarzał, więc nie ma w nim liczb.
    pub old: bool,
    /// Odpowiedzi nie ma już tak długo, że to kłopot.
    pub lost: bool,
    /// Karta może jeszcze stać w trybie ręcznym po nas.
    pub leaving: bool,
    pub busy: Option<Busy>,
    pub on: bool,
    pub status: Status,
    pub trouble: Option<String>,
    pub support: Option<String>,
    pub installed: bool,
    pub outdated: bool,
    pub sensors: Vec<Sensor>,
    pub machine: Option<Board>,
    /// Wentylatory karty, którymi umiemy sterować.
    pub fans: Vec<One>,
    pub plugs: Vec<One>,
    /// Wszystko, co wiadomo o wentylatorach karty.
    pub cards: Vec<One>,
    pub gpu: Option<Gpu>,
    pub loaded: bool,
    /// Procesor według innego programu.
    pub cpu: Option<f32>,
}

impl Now {
    pub fn sockets(&self) -> impl Iterator<Item = &One> {
        self.plugs.iter().filter(|one| one.kind == Kind::Socket)
    }
}

/* ---- krzywa ---- */

/// Ile obrotów daje krzywa przy tylu stopniach. Między punktami rosną równo, a poza nimi się nie zmieniają.
pub fn speed_at(points: &[(u8, u8)], heat: f32) -> u8 {
    let Some(next) = points.iter().position(|(at, _)| *at as f32 >= heat) else { return points.last().map_or(0, |last| last.1) };
    if next == 0 {
        return points[0].1;
    }
    let ((from_heat, from), (to_heat, to)) = (points[next - 1], points[next]);
    (from as f32 + (heat - from_heat as f32) / (to_heat as f32 - from_heat as f32) * (to as f32 - from as f32)).round() as u8
}

/// Najmniejsze obroty, na które pozwala krzywa. Niżej karta decyduje sama, o ile umie, a pompka nie zwalnia nigdy.
pub fn rests(fan: &Fan) -> bool {
    fan.rest && !fan.pump
}
pub fn least(fan: &Fan) -> u8 {
    if rests(fan) { 0 } else { fan.min }
}
pub fn within(points: &[(u8, u8)], low: u8, high: u8) -> Points {
    points.iter().map(|(at, speed)| (*at, (*speed).max(low).min(high))).collect()
}

/// Czy wentylatory mają tę samą krzywą i te same czujniki.
pub fn same_rules(all: &[One]) -> bool {
    let heard = |one: &One| {
        let mut ids = one.sensors.clone();
        ids.sort();
        ids
    };
    all.iter().all(|one| one.curve == all[0].curve && heard(one) == heard(&all[0]))
}

/* ---- co jest teraz ---- */

/// Temperatury, których może słuchać wentylator. Gniazdo płyty słucha także karty.
pub fn sources<'a>(fan: &One, now: &'a Now) -> Vec<&'a Sensor> {
    let board = now.machine.as_ref().filter(|_| fan.kind == Kind::Socket).map_or(&[][..], |board| &board.sensors);
    board.iter().chain(&now.sensors).collect()
}

/// Urządzenie, do którego należy czujnik albo wentylator.
pub fn place(id: &str) -> &str {
    id.rfind('/').map_or("", |at| &id[..at])
}

pub struct Hottest {
    pub name: String,
    pub heat: Option<f32>,
    pub about: String,
}

/// Temperatura, której słucha wentylator: najwyższa z zaznaczonych.
pub fn hottest(fan: &One, now: &Now) -> Hottest {
    let heard: Vec<_> = sources(fan, now).into_iter().filter(|sensor| fan.sensors.contains(&sensor.id)).collect();
    let warm = heard.iter().filter(|sensor| sensor.heat.is_some()).rev().max_by(|a, b| a.heat.unwrap_or(0.0).total_cmp(&b.heat.unwrap_or(0.0)));
    let top = warm.or(heard.first());
    let own = fan.kind == Kind::Card && top.is_some_and(|top| place(&top.id) == place(&fan.id)); // czujnik tej samej karty
    // Wyłączone sterowanie może nie mierzyć. Wtedy tę samą kartę zna też Windows.
    let spare = now.gpu.as_ref().filter(|gpu| own && !now.on && gpu.name == fan.device).and_then(|gpu| gpu.heat);
    let heat = top.and_then(|top| top.heat).or(spare);
    let about = if now.old {
        pick("brak świeżego odczytu", "no fresh reading").into()
    } else if top.is_none() {
        pick("wybranego czujnika teraz nie ma", "the chosen sensor is not there now").into()
    } else if heat.is_none() {
        pick("nie podaje temperatury", "does not report a temperature").into()
    } else if heard.len() > 1 {
        pick("najwyższa z wybranych", "the highest of the chosen").into()
    } else if own {
        fan.device.clone()
    } else {
        pick("według niej działa krzywa", "the curve follows it").into()
    };
    Hottest { name: top.map_or_else(|| pick("Temperatura", "Temperature").into(), |top| top.name.clone()), heat, about }
}

/// Inny program, który trzyma gniazdo. Z nazwy znamy tylko kilka.
pub fn stranger(now: &Now) -> String {
    now.machine.as_ref().and_then(|board| board.rival.clone()).unwrap_or_else(|| pick("inny program", "another program").into())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Who {
    Us,
    /// BIOS albo sama karta.
    Own,
    Other,
    Full,
    Trial,
    Wait,
    Gauge,
    Unknown,
}

/// Kto teraz steruje wentylatorem i jak się nazywa. Kafelek, przełącznik i podpis pod liczbą biorą to stąd, więc zawsze mówią to samo.
pub fn holder(fan: &One, now: &Now) -> (Who, String) {
    let unknown = || (Who::Unknown, pick("nie wiadomo", "unknown").to_string());
    let other = || (Who::Other, pick("inny program", "another program").to_string());
    let card = || (Who::Own, pick("karta", "card").to_string());
    if fan.kind == Kind::Gauge {
        return (Who::Gauge, pick("tylko odczyt", "read only").into());
    }
    if now.old {
        return unknown();
    }
    let board = now.machine.as_ref();
    if fan.kind == Kind::Socket {
        // Dopóki usługa go nie wzięła, na próbę też się nie kręci.
        if fan.spinning && fan.driven.is_some_and(|driven| driven != Driven::Other) {
            return (Who::Trial, pick("na próbę", "trial run").into());
        }
        // Sam tryb ręczny nikogo nie zdradza: niektóre płyty mają w nim gniazda od startu.
        if fan.driven == Some(Driven::Other) || !fan.runs && fan.driven.is_none() && fan.manual == Some(true) && board.is_some_and(|board| board.rival.is_some()) {
            return (Who::Other, stranger(now));
        }
        if !fan.runs {
            return (Who::Own, "BIOS".into());
        }
    } else if !fan.runs {
        // Tryb ręczny karty zaraz po wyłączeniu to jeszcze ślad po nas.
        return match fan.hands {
            Some(Hands::Manual) if now.leaving => (Who::Wait, pick("oddaję karcie…", "handing back to the card…").into()),
            Some(Hands::Manual) => other(),
            Some(Hands::Auto) => card(),
            None => unknown(),
        };
    }
    match fan.driven {
        Some(Driven::Full) => (Who::Full, pick("pełne obroty, dla bezpieczeństwa", "full speed, for safety").into()),
        Some(Driven::Other) => other(),
        Some(Driven::Auto) => card(),
        Some(Driven::Curve) => (Who::Us, "Dockyard".into()),
        None if if fan.kind == Kind::Socket { board.is_some_and(|board| board.trouble.is_some()) } else { now.trouble.is_some() } => unknown(),
        None => (Who::Wait, pick("przejmuję…", "taking over…").into()),
    }
}

pub struct Asks {
    pub heat: Option<f32>,
    /// Miejsce na wykresie przy obecnej temperaturze.
    pub at: Option<u8>,
    /// Liczy usługa, o ile zna już tę krzywą.
    pub speed: Option<u8>,
}

/// Czego chce krzywa. Na próbę usługa dostaje krzywą z samych setek, więc wtedy jej liczba nie jest odpowiedzią.
pub fn asks(fan: &One, now: &Now) -> Asks {
    let heat = hottest(fan, now).heat;
    let at = heat.map(|heat| speed_at(&within(&fan.curve, least(fan), fan.max), heat));
    let told = fan.wish.filter(|_| fan.runs && !fan.edited && !fan.spinning);
    Asks { heat, at, speed: told.map(|told| told.min(fan.max)).or(at) }
}

/// Czemu wentylator kręci się tak, a nie według krzywej; bez powodu mówi, skąd wzięła się liczba.
pub fn reason(fan: &One, now: &Now) -> String {
    let ((who, name), Asks { heat, at, speed }) = (holder(fan, now), asks(fan, now));
    match who {
        Who::Trial => return pick("teraz rozkręcony na próbę", "now spinning up on a trial run").into(),
        Who::Full => return pick("teraz pełne obroty, dla bezpieczeństwa", "now at full speed, for safety").into(),
        Who::Other => return say!("teraz steruje {name}", "now controlled by {name}"),
        Who::Own if !fan.runs => return say!("teraz steruje {name}", "now controlled by {name}"),
        Who::Own => return pick("karta decyduje sama", "the card decides itself").into(),
        Who::Wait if fan.runs => return pick("Dockyard jeszcze nie steruje", "Dockyard does not control it yet").into(),
        Who::Wait => return pick("Dockyard oddaje wentylator karcie", "Dockyard hands the fan back to the card").into(),
        Who::Unknown if now.old => return String::new(),
        Who::Unknown => return pick("nie wiadomo, kto teraz steruje", "not known who controls it now").into(),
        Who::Us | Who::Gauge => {}
    }
    if rests(fan) && speed.is_some_and(|speed| speed < fan.min) {
        return if fan.edited { pick("karta decyduje sama", "the card decides itself") } else { pick("za chwilę zdecyduje sama karta", "the card will decide in a moment") }.into();
    }
    match (heat, speed) {
        (None, None) => String::new(),
        (None, _) => pick("według ostatniej znanej temperatury", "by the last known temperature").into(),
        (Some(heat), speed) if speed == at => say!("obrotów przy {heat}°C", "speed at {heat}°C"),
        _ => pick("Dockyard pomija drobne wahania", "Dockyard ignores small swings").into(),
    }
}

/// Liczba zapisana tak jak w tym języku: po polsku odstęp dopiero od pięciu cyfr.
pub fn number(value: u32) -> String {
    let (mark, least) = if words::english() { (',', 1000) } else { ('\u{a0}', 10_000) };
    let text = value.to_string();
    if value < least {
        return text;
    }
    let mut out = String::new();
    for (at, digit) in text.chars().enumerate() {
        if at > 0 && (text.len() - at) % 3 == 0 {
            out.push(mark);
        }
        out.push(digit);
    }
    out
}

/// Kilka wentylatorów naraz: jedna liczba, gdy jest wspólna, a inaczej od najmniejszej do największej. `None`, gdy któraś jest nieznana:
/// z jednej nie wynika, co robią pozostałe.
pub fn span(values: impl Iterator<Item = Option<u32>>, unit: &str) -> Option<String> {
    let known: Vec<u32> = values.collect::<Option<_>>()?;
    let (low, high) = (*known.iter().min()?, *known.iter().max()?);
    Some(if low == high { format!("{}{unit}", number(low)) } else { format!("{}–{}{unit}", number(low), number(high)) })
}

/// Obroty słowami: liczba i podpis. `speed` to obroty zadane, a nie zmierzone; zmierzone są tylko `rpm`.
/// Zero z gniazda płyty znaczy brak sygnału, a z karty, że wentylator stoi.
pub fn turning(all: &[One], now: &Now) -> (String, String) {
    let none = || "–".to_string();
    if now.old {
        return (none(), pick("brak świeżego odczytu", "no fresh reading").into());
    }
    let (rpm, speed) = (span(all.iter().map(|one| one.rpm), ""), span(all.iter().map(|one| one.speed.map(u32::from)), "%"));
    if all[0].kind == Kind::Socket && all[0].rpm == Some(0) {
        return (speed.unwrap_or_else(none), if all[0].quieted { pick("ustawione, a sygnał obrotów zniknął", "set, but the speed signal is gone") } else { pick("ustawione, bez sygnału obrotów", "set, no speed signal") }.into());
    }
    let Some(rpm) = rpm else {
        return match speed {
            None => (none(), pick("nie podaje obrotów", "does not report speed").into()),
            Some(speed) => (speed, pick("ustawione, obrotów nie podaje", "set, does not report speed").into()),
        };
    };
    let set = speed.map_or(String::new(), |speed| say!(" · ustawione {speed}", " · set to {speed}"));
    if all.iter().all(|one| one.rpm == Some(0)) {
        let set = if all.iter().any(|one| one.speed.is_some_and(|speed| speed > 0)) { set } else { String::new() };
        return (pick(if all.len() > 1 { "Stoją" } else { "Stoi" }, "Stopped").into(), format!("{}{set}", pick("0 obrotów na minutę", "0 rpm")));
    }
    (rpm, format!("{}{set}", pick("obrotów na minutę", "rpm")))
}

/// Temperatura albo kreska.
pub fn degrees(heat: Option<f32>) -> String {
    heat.map_or("–".into(), |heat| format!("{heat}°C"))
}
