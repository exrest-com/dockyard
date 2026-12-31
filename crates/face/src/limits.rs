//! Limity na pasku: każde konto to para złączonych pierścieni z logo, a obok liczby i to, co ktoś włączył w Centrum. Konta stoją
//! osobno, każde we własnym polu z własnym dymkiem i okienkiem, albo razem w jednym. Widać to, co zostało, a nie to, co poszło.
//! Okienko jest w `card`.

pub mod card;

use crate::{
    meters::{circle, field, grow, grown, pick, GLIDE, VIEW},
    rail::{Rail, Widths},
    theme::{self, Theme},
};
use canvas::{
    color::{rgb, Color, CLEAR},
    curve::TOUCH,
    geom::{Edges, Rect},
    layout::measure,
    node::*,
    stage::Cx,
    text::{Type, Words},
};
use serde::Deserialize;

/// Coraz węższe postacie: cała, bez nazw okien, same liczby, same pierścienie i pierścienie jednego konta.
pub const SHAPES: usize = 5;
const SHORT: usize = 1;
const TIGHT: usize = 2;
const BARE: usize = 3;
const FEW: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Maker {
    Claude,
    Codex,
    Gemini,
}

impl Maker {
    /// Nazwa u kogoś i program, który podaje jego limity.
    pub fn names(self) -> (&'static str, &'static str) {
        match self {
            Maker::Claude => ("Claude", "Claude Code"),
            Maker::Codex => ("Codex", "Codex"),
            Maker::Gemini => ("Gemini", "Antigravity CLI"),
        }
    }

    /// Kolor logo. Codex bierze kolor napisów.
    pub fn own(self, theme: &Theme) -> Color {
        match self {
            Maker::Claude => rgb(0xd97757),
            Maker::Codex => theme.text,
            Maker::Gemini => rgb(0x4c8df6),
        }
    }

    pub fn logo(self) -> &'static str {
        match self {
            Maker::Claude => CLAUDE,
            Maker::Codex => CODEX,
            Maker::Gemini => GEMINI,
        }
    }
}

/// Dlaczego nie ma liczb. Zgodne z `Trouble` w `crates/chat`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Trouble {
    Missing,
    SignedOut,
    NoLimits,
    Offline,
    Silent,
    #[serde(other)]
    Unclear,
}

/// Jedno okno limitu: ile procent poszło i kiedy się odnowi (sekundy od 1970 roku).
#[derive(Clone, Copy, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Window {
    pub used: Option<f64>,
    pub resets: Option<u64>,
}

#[derive(Clone, PartialEq, Debug, Deserialize)]
#[serde(default)]
pub struct Usage {
    pub session: Option<Window>,
    pub week: Option<Window>,
    pub hours: u64,
    pub days: u64,
    pub warning: f64,
    pub critical: f64,
    /// Nazwa planu i limity osobnych modeli; pokazuje je tylko okienko.
    pub plan: Option<String>,
    pub models: Vec<Model>,
}

#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct Model {
    pub name: String,
    #[serde(flatten)]
    pub window: Window,
}

impl Default for Usage {
    fn default() -> Self {
        Usage { session: None, week: None, hours: 5, days: 7, warning: 75.0, critical: 90.0, plan: None, models: Vec::new() }
    }
}

impl Usage {
    fn window(&self, index: usize) -> Option<Window> {
        [self.session, self.week][index]
    }
}

/// Jedno konto, takie jak podaje program.
#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct Source {
    pub id: String,
    pub kind: Maker,
    /// Czy konto ma być na pasku i czy tak wybrał człowiek.
    pub on: bool,
    #[serde(default)]
    pub chosen: bool,
    #[serde(default)]
    pub who: Option<String>,
    #[serde(default)]
    pub usage: Option<Usage>,
    #[serde(default)]
    pub trouble: Option<Trouble>,
    /// Kiedy program ostatnio podał liczby, w sekundach od 1970 roku.
    #[serde(default)]
    pub seen: Option<u64>,
    #[serde(default)]
    pub busy: bool,
}

impl Source {
    /// Numer konta dodanego w Dockyard (`claude-2`, `codex-1`).
    fn added(&self) -> Option<&str> {
        self.id.rsplit_once('-').map(|(_, number)| number).filter(|number| !number.is_empty() && number.bytes().all(|c| c.is_ascii_digit()))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Detail {
    /// Same pierścienie z logo.
    Rings,
    /// Do tego liczby, bez podpisów.
    Numbers,
    /// Liczby i nazwy okien.
    #[default]
    Full,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Windows {
    #[default]
    Both,
    Session,
    Week,
}

impl Windows {
    fn sees(self, index: usize) -> bool {
        self == Windows::Both || self == [Windows::Session, Windows::Week][index]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Size {
    Small,
    #[default]
    Normal,
    Large,
}

/// Ustawienia z Centrum, z działu Widgety. Zgodne z `Options` w `src/limits.rs`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(default)]
pub struct Options {
    pub detail: Detail,
    /// Które okno pokazują pierścienie i liczby.
    pub windows: Windows,
    pub size: Size,
    /// Kiedy limit wróci.
    pub reset: bool,
    pub name: bool,
    /// Pierścienie w kolorze logo zamiast koloru ze stylu.
    pub brand: bool,
    /// Każde konto we własnym polu.
    pub apart: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { detail: Detail::Full, windows: Windows::Both, size: Size::Normal, reset: false, name: false, brand: false, apart: true }
    }
}

/// Wszystko, co program mówi o limitach naraz: `View` z `src/limits.rs` i zegar.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Data {
    pub sources: Vec<Source>,
    pub options: Options,
    /// Jedyne konto w otwartym okienku; pasek z tego nie korzysta.
    pub about: Option<String>,
    /// O ile minut czas lokalny wyprzedza UTC.
    pub offset: i32,
    /// Najbliższa zmiana czasu: od tej chwili `offset` jest inny.
    pub shift: Option<(u64, i32)>,
    /// Obecna chwila w sekundach od 1970 roku. Dalej widget liczy ją sam.
    pub now: u64,
}

/// Ile procent zostało; `None`, gdy nie wiadomo. Program podaje, ile poszło, i tylko tutaj się to odwraca.
/// Po odnowieniu stara liczba jest już nieprawdą.
pub fn remaining(window: Option<Window>, now: u64) -> Option<f64> {
    let window = window.filter(|window| window.resets.is_none_or(|at| at > now))?;
    Some((100.0 - window.used?).clamp(0.0, 100.0))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Calm,
    Warm,
    Hot,
}

/// Poziom, od którego kółko zmienia kolor. `value` to tyle, ile zostało, a progi programy podają od drugiej strony.
pub fn tone(value: Option<f64>, usage: Option<&Usage>) -> Tone {
    match (value, usage) {
        (Some(value), Some(usage)) if value <= 100.0 - usage.critical => Tone::Hot,
        (Some(value), Some(usage)) if value <= 100.0 - usage.warning => Tone::Warm,
        _ => Tone::Calm,
    }
}

/// Kogo pokazać. Konto bez liczb zajmuje miejsce tylko wtedy, gdy ktoś je wybrał albo nie ma nic lepszego.
pub fn visible(sources: &[Source]) -> Vec<&Source> {
    let on = || sources.iter().filter(|source| source.on);
    let good: Vec<&Source> = on().filter(|source| source.usage.is_some() || source.chosen).collect();
    if good.is_empty() { on().take(1).collect() } else { good }
}

/// Podpisy obu okien, krótki i pełny. Zwykle to 5 godzin i tydzień, ale plan może mieć inne.
pub fn spans(usage: Option<&Usage>, en: bool) -> [(String, String); 2] {
    let (hours, days) = usage.map_or((5, 7), |usage| (usage.hours, usage.days));
    let few = matches!(hours % 10, 2..=4) && !(10..=20).contains(&hours);
    let polish = if hours == 1 { "Godzina".to_owned() } else { format!("{hours} {}", if few { "godziny" } else { "godzin" }) };
    let week = match days {
        7 => (pick("Tydz.", "Week", en).to_owned(), pick("Tydzień", "Week", en).to_owned()),
        _ => (pick(format!("{days} dni"), format!("{days} d"), en), pick(format!("{days} dni"), format!("{days} days"), en)),
    };
    [(pick(format!("{hours} godz."), format!("{hours} h"), en), pick(polish, if hours == 1 { "1 hour".into() } else { format!("{hours} hours") }, en)), week]
}

/// Dlaczego nie ma liczb, w paru słowach. Co z tym zrobić, mówi okienko.
pub fn why(source: &Source, trouble: Trouble, en: bool) -> String {
    let program = source.kind.names().1;
    match trouble {
        Trouble::Missing => pick(format!("Brak programu {program}"), format!("{program} is missing"), en),
        Trouble::SignedOut if source.added().is_some() => pick("To konto się wylogowało", "This account has signed out", en).to_owned(),
        Trouble::SignedOut => pick(format!("{program} czeka na logowanie"), format!("{program} is waiting to sign in"), en),
        Trouble::NoLimits => pick("To konto nie ma limitów", "This account has no limits", en).to_owned(),
        Trouble::Offline => pick("Brak połączenia", "No connection", en).to_owned(),
        Trouble::Silent => pick(format!("{program} nie odpowiada"), format!("{program} is not responding"), en),
        Trouble::Unclear => pick("Nie da się odczytać limitów", "The limits cannot be read", en).to_owned(),
    }
}

/// Co z tym zrobić.
pub fn advice(source: &Source, trouble: Trouble, en: bool) -> String {
    let program = source.kind.names().1;
    match trouble {
        Trouble::Missing => pick(format!("Limity podaje {program}. Zainstaluj go i zaloguj się, a liczby pojawią się tutaj."), format!("{program} reports the limits. Install it and sign in, and the numbers will appear here."), en),
        Trouble::SignedOut if source.added().is_some() => pick("Usuń je w Centrum Dockyard, przy limitach, i dodaj jeszcze raz.", "Remove it in Dockyard Center, next to the limits, and add it again.", en).to_owned(),
        Trouble::SignedOut => pick(format!("Uruchom {program}, zaloguj się na swoje konto i sprawdź jeszcze raz."), format!("Start {program}, sign in to your account and check again."), en),
        Trouble::NoLimits => pick("Limity mają plany. Z\u{a0}kluczem API płaci się za użycie.", "Limits apply to plans. With an API key you pay for use.", en).to_owned(),
        Trouble::Offline => pick("Nie udało się pobrać limitów. Sprawdź internet i spróbuj jeszcze raz.", "The limits could not be fetched. Check your internet and try again.", en).to_owned(),
        Trouble::Silent => pick("Spróbuj jeszcze raz za chwilę.", "Try again in a moment.", en).to_owned(),
        Trouble::Unclear => pick(format!("Zaktualizuj {program} i sprawdź jeszcze raz. Jeśli to nie pomoże, trzeba poczekać na nowszy Dockyard."), format!("Update {program} and check again. If that does not help, wait for a newer Dockyard."), en),
    }
}

/// Czyje to limity, gdy konto nie podało adresu.
pub fn owner(source: &Source, en: bool) -> String {
    match (&source.who, source.added()) {
        (Some(who), _) => who.clone(),
        (_, Some(number)) => pick(format!("Konto dodane w Dockyard, nr {number}"), format!("Account {number} added in Dockyard"), en),
        _ if source.id == "claude" => pick("Konto z Claude Code", "Claude Code's account", en).to_owned(),
        _ => source.kind.names().1.to_owned(),
    }
}

// Oba języki stoją tu obok siebie, bez tłumaczenia od tego miejsca.
/// Dni od niedzieli: skrót i w zdaniu, oba po polsku i po angielsku.
const DAYS: [[&str; 4]; 7] = [
    ["niedz.", "w niedzielę", "Sun", "on Sunday"],
    ["pon.", "w poniedziałek", "Mon", "on Monday"],
    ["wt.", "we wtorek", "Tue", "on Tuesday"],
    ["śr.", "w środę", "Wed", "on Wednesday"],
    ["czw.", "w czwartek", "Thu", "on Thursday"],
    ["pt.", "w piątek", "Fri", "on Friday"],
    ["sob.", "w sobotę", "Sat", "on Saturday"],
];
const MONTHS: [(&str, &str); 12] = [
    ("stycznia", "January"), ("lutego", "February"), ("marca", "March"), ("kwietnia", "April"), ("maja", "May"), ("czerwca", "June"),
    ("lipca", "July"), ("sierpnia", "August"), ("września", "September"), ("października", "October"), ("listopada", "November"), ("grudnia", "December"),
];
// I bez tłumaczenia do tego miejsca.

/// Chwila i zegar na ścianie: o ile minut czas lokalny wyprzedza UTC, także po najbliższej zmianie czasu.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Clock {
    pub now: u64,
    pub offset: i32,
    pub shift: Option<(u64, i32)>,
}

impl Clock {
    /// Numer dnia od 1 stycznia 1970 i minuta tego dnia, według zegara na ścianie.
    fn wall(self, at: u64) -> (i64, i64) {
        let offset = self.shift.filter(|(from, _)| at >= *from).map_or(self.offset, |(_, offset)| offset);
        let minutes = at as i64 / 60 + i64::from(offset);
        (minutes.div_euclid(1440), minutes.rem_euclid(1440))
    }

    /// Ile dni dzieli tę chwilę od dzisiaj.
    fn days(self, at: u64) -> i64 {
        self.wall(at).0 - self.wall(self.now).0
    }

    /// Najbliższa północ: po niej „jutro” to już dzisiaj.
    fn midnight(self) -> u64 {
        self.now + ((1440 - self.wall(self.now).1) * 60) as u64 - self.now % 60
    }
}

fn weekday(day: i64) -> [&'static str; 4] {
    DAYS[(day + 4).rem_euclid(7) as usize]
}

fn hour(minutes: i64) -> String {
    format!("{}:{:02}", minutes / 60, minutes % 60)
}

/// Dzień i miesiąc z numeru dnia (algorytm Howarda Hinnanta).
fn date(day: i64) -> (i64, usize) {
    let z = day + 719_468;
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let m = (5 * doy + 2) / 153;
    (doy - (153 * m + 2) / 5 + 1, ((m + 2) % 12) as usize)
}

/// „o 11:20”, „jutro o 4:00”, „w sobotę o 4:00”, a za tydzień i dalej także z datą.
pub fn moment(at: u64, clock: Clock, en: bool) -> String {
    let (day, minutes) = clock.wall(at);
    let time = format!("{} {}", pick("o", "at", en), hour(minutes));
    let name = weekday(day)[pick(1, 3, en)];
    match clock.days(at) {
        0 => time,
        1 => format!("{} {time}", pick("jutro", "tomorrow", en)),
        -1 => format!("{} {time}", pick("wczoraj", "yesterday", en)),
        2..=6 => format!("{name} {time}"),
        days => {
            let (number, month) = date(day);
            let month = pick(MONTHS[month].0, MONTHS[month].1, en);
            format!("{}{number} {month} {time}", if days == 7 { format!("{name}, ") } else { String::new() })
        }
    }
}

/// „za 2 godz. 5 min”; dalej niż dobę wystarcza sam dzień.
fn left(at: u64, now: u64, en: bool) -> Option<String> {
    let minutes = at.saturating_sub(now).div_ceil(60);
    match (minutes / 60, minutes % 60) {
        (24.., _) => None,
        (0, 0..=1) => Some(pick("za chwilę", "in a moment", en).to_owned()),
        (hours, rest) => {
            let hours = if hours > 0 { format!(" {hours} {}", pick("godz.", "h", en)) } else { String::new() };
            let rest = if rest > 0 { format!(" {rest} min") } else { String::new() };
            Some(format!("{}{hours}{rest}", pick("za", "in", en)))
        }
    }
}

/// Kiedy limit się odnowi, całym zdaniem.
pub fn renewal(window: Option<Window>, clock: Clock, en: bool) -> String {
    let Some(window) = window else { return pick("Program nie podaje tego limitu", "The program does not report this limit", en).to_owned() };
    match window.resets {
        None if window.used == Some(0.0) => pick("Jeszcze nic nie poszło", "Nothing used yet", en).to_owned(),
        None => pick("Nie wiadomo, kiedy się odnowi", "Not known when it resets", en).to_owned(),
        Some(at) if at <= clock.now => format!("{} {}", pick("Limit odnowił się", "Limit reset", en), moment(at, clock, en)),
        Some(at) => {
            let left = left(at, clock.now, en).map_or(String::new(), |left| format!(", {left}"));
            format!("{} {}{left}", pick("Odnowi się", "Resets", en), moment(at, clock, en))
        }
    }
}

/// Termin tak krótki, żeby zmieścił się na pasku zamiast podpisu: „o 11:20” albo „sob. 4:00”.
pub fn brief(at: u64, clock: Clock, en: bool) -> String {
    let (day, minutes) = clock.wall(at);
    let head = if clock.days(at) == 0 { pick("o", "at", en) } else { weekday(day)[pick(0, 2, en)] };
    format!("{head} {}", hour(minutes))
}

/// Plan z jednym oknem pokazuje je zawsze, bo pusty pierścień wygląda jak zużyty.
fn shows(source: &Source, options: &Options) -> Windows {
    let usage = source.usage.as_ref().filter(|_| source.kind != Maker::Claude);
    match usage.map(|usage| (usage.session.is_some(), usage.week.is_some())) {
        Some((true, false)) => Windows::Session,
        Some((false, true)) => Windows::Week,
        _ => options.windows,
    }
}

/// Okno, którego plan nie ma, nie zajmuje wiersza. Claude zawsze ma oba, więc u niego brak to brak odpowiedzi.
fn lacks(source: &Source, index: usize) -> bool {
    source.kind != Maker::Claude && source.usage.as_ref().is_some_and(|usage| usage.window(index).is_none())
}

/// Dymek jednego konta, wiersz po wierszu. Mówi też o oknie, którego ktoś nie chce na pasku.
pub fn about(source: &Source, clock: Clock, en: bool) -> Vec<String> {
    let maker = source.kind.names().0;
    let mut lines = vec![source.who.as_ref().map_or(maker.to_owned(), |who| format!("{maker}, {who}"))];
    if let Some(usage) = &source.usage {
        for (index, (_, full)) in spans(Some(usage), en).into_iter().enumerate().filter(|(index, _)| !lacks(source, *index)) {
            let window = usage.window(index);
            let state = match remaining(window, clock.now).map(f64::round) {
                Some(value) => pick(format!("zostało {value}%"), format!("{value}% left"), en),
                None => pick("nie wiadomo", "unknown", en).to_owned(),
            };
            lines.push(format!("{full}: {state}. {}", renewal(window, clock, en)));
        }
    }
    match source.trouble {
        Some(trouble) => lines.push(why(source, trouble, en)),
        None if source.usage.is_some() => {}
        None if source.busy => lines.push(pick("Sprawdzam…", "Checking…", en).to_owned()),
        None => lines.push(pick("Jeszcze nie sprawdzone", "Not checked yet", en).to_owned()),
    }
    lines
}

/// Dymek jednego pola na wszystkie konta. Między kontami stoi pusty wiersz.
pub fn overview(list: &[&Source], clock: Clock, en: bool) -> Vec<String> {
    let mut lines = vec![pick("Limity", "Limits", en).to_owned()];
    for source in list {
        lines.push(String::new());
        lines.extend(about(source, clock, en));
    }
    if list.is_empty() {
        lines.push(pick("Wybierz konta w Centrum Dockyard, w dziale Widgety.", "Choose accounts in Dockyard Center, in the Widgets section.", en).to_owned());
    }
    lines
}

/// Dwa złączone pierścienie z logo w środku: na zewnątrz okno 5 godzin, w środku tydzień. Rozmiar dowolny, wszystko liczy się z `side`.
/// `values` to procenty, które zostały, a `parts` to, ile z nich widać w tej klatce.
pub fn rings<M>(side: f32, source: &Source, shown: Windows, brand: bool, values: [Option<f64>; 2], parts: [f32; 2]) -> Node<M> {
    let theme = theme::now();
    let (k, own) = (side / VIEW, source.kind.own(&theme));
    let single = shown != Windows::Both;
    let circles: Vec<_> = (0..2).filter(|index| shown.sees(*index)).map(|index| {
        let level = tone(values[index], source.usage.as_ref());
        // Pusty pierścień też ma mówić, że limit się skończył.
        let track = if level == Tone::Hot { theme.danger.fade(0.38) } else { theme.text.fade(0.17) };
        let ink = match level {
            Tone::Hot => theme.danger,
            Tone::Warm => theme.sun,
            Tone::Calm => (if brand { own } else { theme.accent }).fade(if index == 1 && !single { 0.72 } else { 1.0 }),
        };
        let r = if single { 24.2 } else { [24.6, 18.0][index] };
        // Krótszy niż procent byłby samą kropką.
        (r * k, track, (parts[index] * 10.0).round() / 10.0, if values[index].is_some_and(|value| value >= 1.0) { ink } else { CLEAR })
    }).collect();
    let width = if single { 5.6 } else { 4.6 } * k;
    let lines = draw(side, side, move |rect: Rect, _| circles.iter().flat_map(|&(r, track, part, ink)| circle(rect.center(), r, width, track, part, ink)).collect());
    let logo = icon(&format!(r#"<svg viewBox="0 0 24 24"><path d="{}"/></svg>"#, source.kind.logo()), side * if single { 0.52 } else { 0.44 }).filled().ink(own);
    stack([lines, logo])
}

/// Nazwa pola w oknie: jednego konta albo wspólnego. Po niej program znajduje miejsce na okienko.
pub fn isle(about: Option<&str>) -> Id {
    about.map_or("limits-all".into(), |id| ("limits", id).into())
}

fn account(id: &str) -> Id {
    ("limits-account", id).into()
}

/// Co rusza się w koncie: ile widać z obu pierścieni i jak są powiększone.
#[derive(Clone, Copy)]
struct Live {
    parts: [f32; 2],
    grow: f32,
}

const STILL: Live = Live { parts: [0.0; 2], grow: 1.0 };

/// Wspólne miary jednego rysowania.
struct Frame<'a> {
    rail: &'a Rail,
    words: &'a Words,
    theme: &'a Theme,
    options: Options,
    clock: Clock,
    shape: usize,
    /// Tło albo obwódka pod wskaźnikiem, po polach.
    glow: &'a dyn Fn(Id) -> f32,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    /// Kliknięte pole jednego konta albo wspólne.
    Open(Option<String>),
}

#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// Okienko limitów: o jednym koncie albo o wszystkich, gdy `about` jest puste. `place` to miejsce klikniętego pola.
    Open { about: Option<String>, place: Option<Rect> },
}

#[derive(Default)]
pub struct Limits {
    data: Option<Data>,
    /// Chwila okna, w której przyszły dane: od niej widget sam liczy czas.
    since: Option<f64>,
}

impl Limits {
    /// Co program mówi o limitach. Dopóki tego nie ma, widget nic nie rysuje.
    pub fn set(&mut self, data: Data) {
        (self.data, self.since) = (Some(data), None);
    }

    /// Czy o każdym koncie już coś wiadomo. Dopiero wtedy szerokość warto zapamiętać na następny start.
    pub fn ready(&self) -> bool {
        self.data.as_ref().is_some_and(|data| data.sources.iter().all(|source| !source.on || source.usage.is_some() || source.trouble.is_some()))
    }

    fn clock(&self, cx: &Cx) -> Clock {
        let gone = self.since.map_or(0.0, |since| (cx.now - since).max(0.0) / 1000.0) as u64;
        self.data.as_ref().map_or(Clock::default(), |data| Clock { now: data.now + gone, offset: data.offset, shift: data.shift })
    }

    /// Szerokości pięciu postaci, od najszerszej.
    pub fn widths(&self, cx: &Cx, rail: &Rail) -> Widths {
        let theme = theme::now();
        (0..SHAPES).map(|shape| measure(&self.tree(rail, &theme, cx.words(), self.clock(cx), shape, &|_| STILL, &|_| 0.0), None, cx.words()).w).collect()
    }

    /// Cały widget w danej postaci.
    pub fn node(&mut self, cx: &mut Cx, rail: &Rail, shape: usize) -> Node<Msg> {
        self.since.get_or_insert(cx.now);
        let (clock, theme) = (self.clock(cx), theme::now());
        let Some(data) = &self.data else { return blank().size(0.0, rail.widget()) };
        let list = visible(&data.sources);
        let apart = data.options.apart && !list.is_empty();
        let isles: Vec<Id> = if apart { list.iter().map(|source| isle(Some(&source.id))).collect() } else { vec![isle(None)] };

        // Także te konta, których w tej postaci nie widać: po powrocie nie ruszają od zera.
        let live: Vec<(Id, Live)> = list.iter().map(|source| {
            let id = account(&source.id);
            let parts = [0, 1].map(|index| {
                let value = remaining(source.usage.as_ref().and_then(|usage| usage.window(index)), clock.now).unwrap_or(0.0) as f32;
                cx.glide(id.of(index), None, value, GLIDE.0, GLIDE.1)
            });
            let over = cx.hovered(isle(apart.then_some(source.id.as_str())));
            (id, Live { parts, grow: grow(cx, id, over) })
        }).collect();
        let glow: Vec<(Id, f32)> = isles.iter().map(|&id| {
            let over = cx.hovered(id);
            // Szkło zmienia obwódkę od razu, a pole na pasie rozjaśnia się łagodnie, jak dotąd.
            (id, if rail.strip { cx.on(id.of("glow"), over, TOUCH) } else { f32::from(over) })
        }).collect();

        // Czas zmienia napisy tylko o północy i przy odnowieniu, a w dymku „za 2 godz. 5 min” starzeje się co minutę.
        let resets = list.iter().filter_map(|source| source.usage.as_ref()).flat_map(|usage| [usage.session, usage.week]).flatten().filter_map(|window| window.resets);
        let next = resets.filter(|at| *at > clock.now).chain([clock.midnight()]).chain(clock.shift.map(|(at, _)| at).filter(|at| *at > clock.now)).min().unwrap_or(u64::MAX) - clock.now;
        let next = if isles.iter().any(|&id| cx.hovered(id)) { next.min(30) } else { next };
        cx.later(next as f64 * 1000.0 + 20.0);

        let find = |id: Id| live.iter().find(|(own, _)| *own == id).map_or(STILL, |(_, live)| *live);
        let lit = |id: Id| glow.iter().find(|(own, _)| *own == id).map_or(0.0, |(_, glow)| *glow);
        self.tree(rail, &theme, cx.words(), clock, shape, &find, &lit)
    }

    #[allow(clippy::too_many_arguments)]
    fn tree(&self, rail: &Rail, theme: &Theme, words: &Words, clock: Clock, shape: usize, live: &dyn Fn(Id) -> Live, glow: &dyn Fn(Id) -> f32) -> Node<Msg> {
        let Some(data) = &self.data else { return blank().size(0.0, rail.widget()) };
        let en = words::english();
        let frame = Frame { rail, words, theme, options: data.options, clock, shape, glow };
        let list = visible(&data.sources);
        // Gdy miejsca starcza na jedno konto, zostaje to, którego limit skończy się najwcześniej.
        let first = first(&list, &data.options, clock.now);
        let kept = || list.iter().enumerate().filter(|(index, _)| shape < FEW || Some(*index) == first).map(|(_, source)| *source);
        let isles = if data.options.apart && !list.is_empty() {
            kept().map(|source| frame.isle(Some(&source.id), vec![frame.account(source, live(account(&source.id)))], &about(source, clock, en))).collect()
        } else {
            let sign = || icon(SIGN, 20.0).stroke(1.5).margin(Edges::css(0.0, 2.0, 0.0, 9.0));
            let inside = if list.is_empty() { vec![sign()] } else { kept().map(|source| frame.account(source, live(account(&source.id)))).collect() };
            vec![frame.isle(None, inside, &overview(&list, clock, en))]
        };
        row(isles).gap(if rail.strip { 4.0 } else { 8.0 })
    }

    pub fn update(&mut self, message: Msg, cx: &mut Cx) -> Option<Act> {
        let Msg::Open(about) = message;
        let place = cx.place(isle(about.as_deref()));
        Some(Act::Open { about, place })
    }
}

/// Konto, którego limit skończy się najwcześniej; przy równych pierwsze z nich.
fn first(list: &[&Source], options: &Options, now: u64) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for (index, source) in list.iter().enumerate() {
        let shown = shows(source, options);
        let low = (0..2).filter(|window| shown.sees(*window)).filter_map(|window| remaining(source.usage.as_ref()?.window(window), now)).fold(100.0, f64::min);
        if best.is_none_or(|(_, least)| low < least) {
            best = Some((index, low));
        }
    }
    best.map(|(index, _)| index)
}

impl Frame<'_> {
    /// Pole z własnym dymkiem i okienkiem. Odstępy idą od najogólniejszej reguły do tej, która ją przykrywa.
    fn isle(&self, about: Option<&str>, inside: Vec<Node<Msg>>, hint: &[String]) -> Node<Msg> {
        let (low, detail) = (self.rail.low, self.options.detail);
        let (mut gap, mut left, mut right) = (13.0, 5.0, if low { 8.0 } else { 12.0 });
        match detail {
            Detail::Numbers => right = 8.0,
            Detail::Rings => (gap, left, right) = (6.0, 5.0, 5.0),
            Detail::Full => {}
        }
        match self.shape {
            TIGHT => (gap, left, right) = (8.0, 4.0, 5.0),
            BARE => (gap, left, right) = (5.0, 5.0, 5.0),
            FEW => (gap, left, right) = (5.0, 4.0, 4.0),
            _ => {}
        }
        if low && (self.shape >= BARE || detail == Detail::Rings) {
            (left, right) = (4.0, 4.0);
        }
        let id = isle(about);
        let said = hint.iter().filter(|line| !line.is_empty()).map(String::as_str).collect::<Vec<_>>().join(". ");
        field(inside, self.rail, left, right, (self.glow)(id))
            // Mysz dosunięta do samej krawędzi ekranu też trafia.
            .when(self.rail.strip, |isle| isle.kid(blank().place(Place { l: Some(0.0), t: Some(-6.0), r: Some(0.0), b: Some(-6.0) }).solid()))
            .gap(gap).pack(Pack::Center).grow(1.0).shrink(0.0).id(id).tip(hint.join("\n")).role(Role::Button, said).click(Msg::Open(about.map(str::to_owned)))
    }

    /// Bok pierścieni.
    fn side(&self) -> f32 {
        let (rail, tight) = (self.rail, self.shape == TIGHT);
        let big = if self.options.size == Size::Small { 0.76 } else { 1.0 };
        match (self.options.size, rail.low) {
            (Size::Large, true) => rail.cell.min(28.0),
            (_, true) => rail.cell.min(24.0) * big,
            // Większe wychodzą poza zwykłą wysokość przycisku, ale nie poza pasek.
            (Size::Large, false) => (rail.cell * 1.16).min(rail.height - 6.0),
            (_, false) => if tight { rail.picture.min(30.0) * big } else { rail.picture * big },
        }
    }

    /// Jedno konto: pierścienie, nazwa i liczby. Leży w przycisku, więc w środku są tylko obrazki i napisy.
    fn account(&self, source: &Source, live: Live) -> Node<Msg> {
        let Frame { rail, words, options, clock, shape, .. } = *self;
        let shown = shows(source, &options);
        let values = [0, 1].map(|index| remaining(source.usage.as_ref().and_then(|usage| usage.window(index)), clock.now));
        let face = rings(self.side(), source, shown, options.brand, values, live.parts).id(account(&source.id).of("rings"));
        let wide = options.detail != Detail::Rings && shape < BARE;
        let mut kids = vec![grown(face, live.grow)];
        if wide && options.name && shape != TIGHT {
            let name = source.who.as_deref().map_or(source.kind.names().0, |who| who.split('@').next().unwrap_or(who));
            let look = Type { size: 12.0, ..Type::default() };
            // Ucięta nazwa zajmuje całe miejsce, choć sam napis z wielokropkiem jest krótszy.
            kids.push(text(name).typed(look).w(words.width(name, look).min(92.0)).shrink(0.0));
        }
        // Bez programu nie będzie też liczb, więc nie trzymamy na nie miejsca.
        if wide && source.trouble != Some(Trouble::Missing) {
            kids.push(self.info(source, shown, values));
        }
        let gap = if rail.low { 6.0 } else if shape == TIGHT { 5.0 } else { 7.0 };
        row(kids).gap(gap).h(rail.cell).shrink(0.0).when(source.usage.is_some() && source.trouble.is_some(), |account| account.opacity(0.5))
    }

    /// Wiersz na każde okno: nazwa, liczba i termin. Na niskim pasku wszystko stoi w jednym rzędzie.
    fn info(&self, source: &Source, shown: Windows, values: [Option<f64>; 2]) -> Node<Msg> {
        let Frame { rail, words, theme, options, clock, shape, .. } = *self;
        let (tight, numbers) = (shape == TIGHT, options.detail == Detail::Numbers);
        let usage = source.usage.as_ref();
        let (size, line) = match () {
            _ if numbers && options.windows != Windows::Both => (14.0, 18.0),
            _ if numbers || tight || rail.low => (12.0, 14.0),
            _ => (11.0, 14.0),
        };
        let en = words::english();
        let write = |words: String, weight: u16, ink: Color| text(words).font(size, weight).line(line).tabular().ink(ink).shrink(0.0);
        let names = spans(usage, en);
        let lines = (0..2).filter(|index| shown.sees(*index) && !lacks(source, *index)).map(|index| {
            let (value, level) = (values[index], tone(values[index], usage));
            let resets = value.and_then(|_| usage?.window(index)?.resets);
            // Przy wyczerpanym limicie najważniejsze jest to, kiedy wróci, więc termin stoi zamiast nazwy.
            let late = resets.filter(|_| level == Tone::Hot && !options.reset);
            let tag = late.map_or_else(|| names[index].0.clone(), |at| brief(at, clock, en));
            let tagged = !(numbers || tight) && (shape != SHORT || level == Tone::Hot);
            let (tag_ink, ink) = match level {
                Tone::Hot => (theme.danger, theme.danger),
                Tone::Warm => (theme.muted, theme.sun),
                Tone::Calm => (theme.muted, theme.text),
            };
            let sign = if numbers || tight { "" } else { "%" };
            let number = value.map_or("–".to_owned(), |value| format!("{}{sign}", value.round()));
            let time = resets.filter(|_| options.reset && !tight).map(|at| write(brief(at, clock, en), 400, theme.muted));
            [tagged.then(|| write(tag, 400, tag_ink)), Some(write(number, 600, ink)), time]
        });
        if rail.low {
            return row(lines.map(|line| row(line.into_iter().flatten()).gap(4.0).shrink(0.0))).gap(if tight { 6.0 } else { 8.0 }).shrink(0.0);
        }
        let mut columns: [Vec<Option<Node<Msg>>>; 3] = Default::default();
        for line in lines {
            columns.iter_mut().zip(line).for_each(|(column, cell)| column.push(cell));
        }
        // Dwa zera, jak `2ch`, albo miejsce na „100%” bez podskakiwania.
        let least = if numbers || tight { 2.0 * words.width("0", Type { size, weight: 600, ..Type::default() }) } else { 29.0 };
        let columns = columns.into_iter().enumerate().filter(|(_, column)| column.iter().any(Option::is_some)).map(|(index, cells)| {
            let cells = cells.into_iter().map(|cell| cell.unwrap_or_else(|| blank().h(line)));
            let node = column(cells).shrink(0.0);
            match index {
                0 => node.align(Side::Start).margin(Edges::css(0.0, 6.0, 0.0, 0.0)),
                1 => node.align(Side::End).min_w(least),
                _ => node.align(Side::Start).margin(Edges::css(0.0, 0.0, 0.0, 6.0)),
            }
        });
        row(columns).shrink(0.0)
    }
}

/// Znak limitów, gdy nie ma żadnego konta: dwa złączone pierścienie.
const SIGN: &str = r#"<svg viewBox="0 0 20 20"><path d="M10 2.800a7.200 7.200 0 1 1-6.700 4.600"/><path d="M10 6.300a3.700 3.700 0 1 1-3.500 4.900"/></svg>"#;

/// Znaki z Simple Icons (CC0), pole 24 na 24. Należą do swoich właścicieli, patrz THIRD-PARTY.md.
const CLAUDE: &str = "m4.7144 15.9555 4.7174-2.6471.079-.2307-.079-.1275h-.2307l-.7893-.0486-2.6956-.0729-2.3375-.0971-2.2646-.1214-.5707-.1215-.5343-.7042.0546-.3522.4797-.3218.686.0608 1.5179.1032 2.2767.1578 1.6514.0972 2.4468.255h.3886l.0546-.1579-.1336-.0971-.1032-.0972L6.973 9.8356l-2.55-1.6879-1.3356-.9714-.7225-.4918-.3643-.4614-.1578-1.0078.6557-.7225.8803.0607.2246.0607.8925.686 1.9064 1.4754 2.4893 1.8336.3643.3035.1457-.1032.0182-.0728-.164-.2733-1.3539-2.4467-1.445-2.4893-.6435-1.032-.17-.6194c-.0607-.255-.1032-.4674-.1032-.7285L6.287.1335 6.6997 0l.9957.1336.419.3642.6192 1.4147 1.0018 2.2282 1.5543 3.0296.4553.8985.2429.8318.091.255h.1579v-.1457l.1275-1.706.2368-2.0947.2307-2.6957.0789-.7589.3764-.9107.7468-.4918.5828.2793.4797.686-.0668.4433-.2853 1.8517-.5586 2.9021-.3643 1.9429h.2125l.2429-.2429.9835-1.3053 1.6514-2.0643.7286-.8196.85-.9046.5464-.4311h1.0321l.759 1.1293-.34 1.1657-1.0625 1.3478-.8804 1.1414-1.2628 1.7-.7893 1.36.0729.1093.1882-.0183 2.8535-.607 1.5421-.2794 1.8396-.3157.8318.3886.091.3946-.3278.8075-1.967.4857-2.3072.4614-3.4364.8136-.0425.0304.0486.0607 1.5482.1457.6618.0364h1.621l3.0175.2247.7892.522.4736.6376-.079.4857-1.2142.6193-1.6393-.3886-3.825-.9107-1.3113-.3279h-.1822v.1093l1.0929 1.0686 2.0035 1.8092 2.5075 2.3314.1275.5768-.3218.4554-.34-.0486-2.2039-1.6575-.85-.7468-1.9246-1.621h-.1275v.17l.4432.6496 2.3436 3.5214.1214 1.0807-.17.3521-.6071.2125-.6679-.1214-1.3721-1.9246L14.38 17.959l-1.1414-1.9428-.1397.079-.674 7.2552-.3156.3703-.7286.2793-.6071-.4614-.3218-.7468.3218-1.4753.3886-1.9246.3157-1.53.2853-1.9004.17-.6314-.0121-.0425-.1397.0182-1.4328 1.9672-2.1796 2.9446-1.7243 1.8456-.4128.164-.7164-.3704.0667-.6618.4008-.5889 2.386-3.0357 1.4389-1.882.929-1.0868-.0062-.1579h-.0546l-6.3385 4.1164-1.1293.1457-.4857-.4554.0608-.7467.2307-.2429 1.9064-1.3114Z";
const CODEX: &str = "M22.2819 9.8211a5.9847 5.9847 0 0 0-.5157-4.9108 6.0462 6.0462 0 0 0-6.5098-2.9A6.0651 6.0651 0 0 0 4.9807 4.1818a5.9847 5.9847 0 0 0-3.9977 2.9 6.0462 6.0462 0 0 0 .7427 7.0966 5.98 5.98 0 0 0 .511 4.9107 6.051 6.051 0 0 0 6.5146 2.9001A5.9847 5.9847 0 0 0 13.2599 24a6.0557 6.0557 0 0 0 5.7718-4.2058 5.9894 5.9894 0 0 0 3.9977-2.9001 6.0557 6.0557 0 0 0-.7475-7.0729zm-9.022 12.6081a4.4755 4.4755 0 0 1-2.8764-1.0408l.1419-.0804 4.7783-2.7582a.7948.7948 0 0 0 .3927-.6813v-6.7369l2.02 1.1686a.071.071 0 0 1 .038.052v5.5826a4.504 4.504 0 0 1-4.4945 4.4944zm-9.6607-4.1254a4.4708 4.4708 0 0 1-.5346-3.0137l.142.0852 4.783 2.7582a.7712.7712 0 0 0 .7806 0l5.8428-3.3685v2.3324a.0804.0804 0 0 1-.0332.0615L9.74 19.9502a4.4992 4.4992 0 0 1-6.1408-1.6464zM2.3408 7.8956a4.485 4.485 0 0 1 2.3655-1.9728V11.6a.7664.7664 0 0 0 .3879.6765l5.8144 3.3543-2.0201 1.1685a.0757.0757 0 0 1-.071 0l-4.8303-2.7865A4.504 4.504 0 0 1 2.3408 7.872zm16.5963 3.8558L13.1038 8.364 15.1192 7.2a.0757.0757 0 0 1 .071 0l4.8303 2.7913a4.4944 4.4944 0 0 1-.6765 8.1042v-5.6772a.79.79 0 0 0-.407-.667zm2.0107-3.0231l-.142-.0852-4.7735-2.7818a.7759.7759 0 0 0-.7854 0L9.409 9.2297V6.8974a.0662.0662 0 0 1 .0284-.0615l4.8303-2.7866a4.4992 4.4992 0 0 1 6.6802 4.66zM8.3065 12.863l-2.02-1.1638a.0804.0804 0 0 1-.038-.0567V6.0742a4.4992 4.4992 0 0 1 7.3757-3.4537l-.142.0805L8.704 5.459a.7948.7948 0 0 0-.3927.6813zm1.0976-2.3654l2.602-1.4998 2.6069 1.4998v2.9994l-2.5974 1.4997-2.6067-1.4997Z";
const GEMINI: &str = "M11.04 19.32Q12 21.51 12 24q0-2.49.93-4.68.96-2.19 2.58-3.81t3.81-2.55Q21.51 12 24 12q-2.49 0-4.68-.93a12.3 12.3 0 0 1-3.81-2.58 12.3 12.3 0 0 1-2.58-3.81Q12 2.49 12 0q0 2.49-.96 4.68-.93 2.19-2.55 3.81a12.3 12.3 0 0 1-3.81 2.58Q2.49 12 0 12q2.49 0 4.68.96 2.19.93 3.81 2.55t2.55 3.81";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::{Bar, Glass};
    use canvas::{
        geom::{self, pt},
        gfx::Gfx,
        stage::{Pointer, Stage, View},
    };
    use std::rc::Rc;

    /// Sobota, 26 grudnia 2026, 13:34 w Polsce.
    const NOW: u64 = 1_798_288_460;

    struct Show {
        limits: Limits,
        rail: Rail,
        shape: usize,
        done: Vec<Act>,
    }

    impl View for Show {
        type Msg = Msg;
        fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
            row([self.limits.node(cx, &self.rail, self.shape)])
        }
        fn update(&mut self, message: Msg, cx: &mut Cx) {
            self.done.extend(self.limits.update(message, cx));
        }
    }

    fn clock() -> Clock {
        Clock { now: NOW, offset: 60, shift: None }
    }

    fn window(used: f64, minutes: u64) -> Option<Window> {
        Some(Window { used: Some(used), resets: Some(NOW + minutes * 60) })
    }

    fn source(id: &str, kind: Maker, who: Option<&str>, session: Option<Window>, week: Option<Window>) -> Source {
        Source { id: id.into(), kind, on: true, chosen: false, who: who.map(str::to_owned), usage: Some(Usage { session, week, ..Usage::default() }), trouble: None, seen: None, busy: false }
    }

    fn three() -> Vec<Source> {
        vec![
            source("claude", Maker::Claude, Some("ania@example.com"), window(41.0, 125), window(9.0, 4320)),
            source("claude-2", Maker::Claude, Some("praca@example.com"), window(12.0, 125), window(80.0, 4320)),
            source("codex", Maker::Codex, None, window(2.0, 125), window(96.0, 4320)),
        ]
    }

    fn stage(sources: Vec<Source>, options: Options, (height, look): (f32, Glass), shape: usize) -> Stage<Show> {
        let rail = Rail::new(&Bar { height, look, ..Bar::default() });
        let mut limits = Limits::default();
        limits.set(Data { sources, options, offset: 60, now: NOW, ..Data::default() });
        let mut stage = Stage::new(Show { limits, rail, shape, done: Vec::new() }, Cx::new(Rc::new(Gfx::new().unwrap()), geom::Size { w: 900.0, h: height }, 1.0));
        stage.frame(0.0);
        stage
    }

    const HIGH: (f32, Glass) = (48.0, Glass::Islands);
    const BARS: [(f32, Glass); 5] = [HIGH, (40.0, Glass::Islands), (32.0, Glass::Strip), (28.0, Glass::Strip), (48.0, Glass::Strip)];

    fn said(stage: &Stage<Show>) -> Vec<&str> {
        stage.said().collect()
    }

    #[test]
    fn hints_say_the_same_in_both_languages() {
        let all = three();
        assert_eq!(about(&all[0], clock(), false), ["Claude, ania@example.com", "5 godzin: zostało 59%. Odnowi się o 15:39, za 2 godz. 5 min", "Tydzień: zostało 91%. Odnowi się we wtorek o 13:34"].map(String::from));
        assert_eq!(about(&all[2], clock(), true), ["Codex", "5 hours: 98% left. Resets at 15:39, in 2 h 5 min", "Week: 4% left. Resets on Tuesday at 13:34"].map(String::from));
        assert_eq!(overview(&[&all[0], &all[2]], clock(), false)[..2], ["Limity", ""].map(String::from));
        assert_eq!(overview(&[], clock(), true), ["Limits", "Choose accounts in Dockyard Center, in the Widgets section."].map(String::from));
    }

    #[test]
    fn a_term_is_told_like_people_say_it() {
        let day = 1440;
        let say = |minutes: i64| [false, true].map(|en| moment((NOW as i64 + minutes * 60) as u64, clock(), en));
        assert_eq!(say(0), ["o 13:34", "at 13:34"]);
        assert_eq!(say(day), ["jutro o 13:34", "tomorrow at 13:34"]);
        assert_eq!(say(-day), ["wczoraj o 13:34", "yesterday at 13:34"]);
        assert_eq!(say(2 * day), ["w poniedziałek o 13:34", "on Monday at 13:34"]);
        assert_eq!(say(7 * day), ["w sobotę, 2 stycznia o 13:34", "on Saturday, 2 January at 13:34"]);
        assert_eq!(say(70 * day - 9 * 60 - 30), ["6 marca o 4:04", "6 March at 4:04"]);
        assert_eq!(brief(NOW + 3600, clock(), false), "o 14:34");
        assert_eq!(brief(NOW + 86_400, clock(), true), "Sun 13:34");
        // Po zmianie czasu ta sama chwila ma już inną godzinę.
        assert_eq!(moment(NOW + 86_400, Clock { shift: Some((NOW + 100, 120)), ..clock() }, false), "jutro o 14:34");
    }

    #[test]
    fn a_renewal_covers_every_case() {
        let say = |window: Option<Window>| [false, true].map(|en| renewal(window, clock(), en));
        assert_eq!(say(None), ["Program nie podaje tego limitu", "The program does not report this limit"]);
        assert_eq!(say(Some(Window { used: Some(0.0), resets: None })), ["Jeszcze nic nie poszło", "Nothing used yet"]);
        assert_eq!(say(Some(Window { used: Some(3.0), resets: None })), ["Nie wiadomo, kiedy się odnowi", "Not known when it resets"]);
        assert_eq!(say(Some(Window { used: Some(3.0), resets: Some(NOW - 600) })), ["Limit odnowił się o 13:24", "Limit reset at 13:24"]);
        assert_eq!(say(window(3.0, 1)), ["Odnowi się o 13:35, za chwilę", "Resets at 13:35, in a moment"]);
        assert_eq!(say(window(3.0, 60)), ["Odnowi się o 14:34, za 1 godz.", "Resets at 14:34, in 1 h"]);
        assert_eq!(say(window(3.0, 1439)), ["Odnowi się jutro o 13:33, za 23 godz. 59 min", "Resets tomorrow at 13:33, in 23 h 59 min"]);
        assert_eq!(say(window(3.0, 1440)), ["Odnowi się jutro o 13:34", "Resets tomorrow at 13:34"]);
    }

    #[test]
    fn hours_and_reasons_are_named_in_both_languages() {
        let full = |hours| [false, true].map(|en| spans(Some(&Usage { hours, ..Usage::default() }), en)[0].1.clone());
        assert_eq!([1, 3, 5, 12, 22].map(full), [["Godzina", "1 hour"], ["3 godziny", "3 hours"], ["5 godzin", "5 hours"], ["12 godzin", "12 hours"], ["22 godziny", "22 hours"]].map(|pair| pair.map(String::from)));
        assert_eq!(spans(Some(&Usage { days: 30, ..Usage::default() }), true)[1], ("30 d".into(), "30 days".into()));
        let [usual, added] = ["codex", "codex-1"].map(|id| Source { usage: None, ..source(id, Maker::Codex, None, None, None) });
        assert_eq!(why(&usual, Trouble::SignedOut, false), "Codex czeka na logowanie");
        assert_eq!(why(&added, Trouble::SignedOut, true), "This account has signed out");
        for (text, trouble) in [("missing", Trouble::Missing), ("signedOut", Trouble::SignedOut), ("noLimits", Trouble::NoLimits), ("offline", Trouble::Offline), ("silent", Trouble::Silent), ("unclear", Trouble::Unclear)] {
            assert_eq!(serde_json::from_str::<Trouble>(&format!("\"{text}\"")).unwrap(), trouble);
            assert_ne!(why(&usual, trouble, false), why(&usual, trouble, true));
        }
        assert_eq!(about(&usual, clock(), false)[1], "Jeszcze nie sprawdzone");
        assert_eq!(about(&Source { busy: true, ..usual }, clock(), true)[1], "Checking…");
    }

    #[test]
    fn settings_missing_from_the_file_are_the_usual_ones() {
        assert_eq!(serde_json::from_str::<Options>("{}").unwrap(), Options { detail: Detail::Full, windows: Windows::Both, size: Size::Normal, reset: false, name: false, brand: false, apart: true });
    }

    #[test]
    fn every_shape_is_as_wide_as_before() {
        // Zmierzone na poprzedniej stronie.
        for (bar, widths) in [(HIGH, [409.6, 326.2, 194.0, 148.0, 42.0]), ((28.0, Glass::Islands), [531.9, 342.0, 212.3, 100.0, 28.0])] {
            let s = stage(three(), Options::default(), bar, 0);
            let seen = s.view.limits.widths(&s.cx, &s.view.rail);
            assert!(seen.iter().zip(widths).all(|(seen, old)| (seen - old).abs() < 0.2), "{bar:?}: {seen:?}");
        }
    }

    #[test]
    fn nothing_sticks_out_of_the_fields() {
        for bar in BARS {
            for shape in 0..SHAPES {
                for detail in [Detail::Rings, Detail::Numbers, Detail::Full] {
                    for size in [Size::Small, Size::Normal, Size::Large] {
                        for apart in [true, false] {
                            let options = Options { detail, size, apart, name: true, reset: true, ..Options::default() };
                            let s = stage(three(), options, bar, shape);
                            let fields: Vec<Rect> = s.roles().map(|(.., r)| r).collect();
                            assert_eq!(fields.len(), if apart && shape < FEW { 3 } else { 1 });
                            for text in s.said() {
                                let r = s.place_of(text).unwrap();
                                assert!(fields.iter().any(|f| r.x >= f.x && r.right() <= f.right() + 0.01 && r.y >= f.y && r.bottom() <= f.bottom()), "{bar:?} {shape} {options:?} {text}: {r:?} w {fields:?}");
                            }
                            for id in ["claude", "claude-2", "codex"] {
                                if let Some(r) = s.cx.place(account(id).of("rings")) {
                                    assert!(fields.iter().any(|f| r.x >= f.x && r.right() <= f.right() && r.y >= f.y && r.bottom() <= f.bottom()), "{bar:?} {shape} {options:?} {id}: {r:?}");
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn labels_go_first_and_the_account_closest_to_its_end_stays() {
        let texts = |shape| said(&stage(three(), Options::default(), HIGH, shape)).into_iter().map(str::to_owned).collect::<Vec<_>>();
        // Teksty w języku próby są polskie; przy wyczerpanym limicie zamiast nazwy stoi termin i nie znika.
        assert_eq!(texts(0).len(), 12);
        assert_eq!(texts(1).len(), 7);
        assert_eq!(texts(2), ["59", "91", "88", "20", "98", "4"]);
        assert!(texts(3).is_empty());
        let s = stage(three(), Options::default(), HIGH, FEW);
        assert!(s.cx.place(isle(Some("codex"))).is_some() && s.cx.place(isle(Some("claude"))).is_none());
        let s = stage(three(), Options { windows: Windows::Session, ..Options::default() }, HIGH, FEW);
        assert!(s.cx.place(isle(Some("claude"))).is_some(), "liczy się tylko okno, które widać");
    }

    #[test]
    fn a_plan_with_one_window_shows_it_whatever_was_chosen() {
        let one = source("codex", Maker::Codex, None, None, window(40.0, 4320));
        let options = Options { windows: Windows::Session, detail: Detail::Numbers, ..Options::default() };
        assert_eq!(shows(&one, &options), Windows::Week);
        assert_eq!(said(&stage(vec![one], options, HIGH, 0)), ["60"]);
        let claude = source("claude", Maker::Claude, None, None, window(40.0, 4320));
        assert_eq!(shows(&claude, &Options::default()), Windows::Both);
        assert_eq!(said(&stage(vec![claude], Options::default(), HIGH, TIGHT)), ["–", "60"]);
    }

    #[test]
    fn a_number_from_before_the_reset_is_no_longer_true() {
        let mut s = stage(vec![source("claude", Maker::Claude, None, window(41.0, 5), window(9.0, 4320))], Options::default(), HIGH, TIGHT);
        assert_eq!(said(&s), ["59", "91"]);
        let due = s.due().unwrap();
        assert!((300_000.0..301_000.0).contains(&due), "budzi się dopiero przy odnowieniu: {due}");
        s.frame(due);
        assert_eq!(said(&s), ["–", "91"]);
    }

    #[test]
    fn at_rest_it_wakes_only_at_midnight() {
        let s = stage(vec![source("claude", Maker::Claude, None, Some(Window { used: Some(3.0), resets: None }), None)], Options::default(), HIGH, 0);
        // Od 13:34:20 do północy.
        assert_eq!((s.due().unwrap() / 1000.0).round(), (10.0 * 60.0 + 26.0) * 60.0 - 20.0);
    }

    #[test]
    fn a_click_tells_which_account_and_where() {
        let mut s = stage(three(), Options::default(), HIGH, 0);
        let place = s.cx.place(isle(Some("codex")));
        s.press(isle(Some("codex")), 10.0);
        assert_eq!(s.view.done, [Act::Open { about: Some("codex".into()), place }]);
        let mut s = stage(three(), Options { apart: false, ..Options::default() }, (32.0, Glass::Strip), 0);
        for (kind, at) in [(Pointer::Down as fn(_, _) -> _, 10.0), (Pointer::Up, 20.0)] {
            s.pointer(kind(canvas::stage::Button::Left, pt(60.0, 0.5)), at);
        }
        assert!(matches!(s.view.done[..], [Act::Open { about: None, place: Some(_) }]), "także od samej krawędzi ekranu");
    }

    #[test]
    fn only_the_pointed_field_grows_its_rings() {
        let mut s = stage(three(), Options::default(), HIGH, BARE);
        let p = s.cx.place(isle(Some("claude-2"))).unwrap().center();
        s.pointer(Pointer::Move(p), 1000.0);
        s.frame(1000.0);
        s.frame(1600.0);
        let sizes: Vec<bool> = s.root.kids.iter().map(|kid| kid.mat.a > 1.06).collect();
        assert_eq!(sizes, [false, true, false]);
    }

    #[test]
    fn before_the_first_news_there_is_nothing() {
        let rail = Rail::new(&Bar::default());
        let limits = Limits::default();
        let cx = Cx::new(Rc::new(Gfx::new().unwrap()), geom::Size { w: 100.0, h: 48.0 }, 1.0);
        assert_eq!((limits.widths(&cx, &rail), limits.ready()), (vec![0.0; SHAPES], false));
        let mut s = stage(three(), Options::default(), HIGH, 0);
        assert!(s.view.limits.ready());
        s.view.limits.set(Data { sources: vec![Source { usage: None, ..three().remove(0) }], now: NOW, ..Data::default() });
        assert!(!s.view.limits.ready());
    }
}
