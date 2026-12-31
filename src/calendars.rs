//! Kalendarze z adresów iCal i z Google po zalogowaniu ([`google`]). Człowiek łączy je w Centrum, w dziale Połączenia,
//! a wydarzenia widać w okienku pod zegarem i w dymku zegara. Tylko do odczytu i bez cudzych haseł.
//!
//! Adres otwiera cały kalendarz każdemu, kto go zna. Leży więc w Menedżerze poświadczeń Windows i stąd nie wychodzi:
//! ustawienia, widoki i zdarzenia znają tylko nazwę kalendarza i komputer, z którego jest. Asystent i MCP nie mają tu dostępu.

pub mod google;

use crate::{config::Store, github, hide_popup, report, shell, Reply};
use ::calendar::{
    is_meeting,
    secret::{self, Source},
    Calendar, Kind, Link, Occurrence, Trouble,
};
use serde::{Deserialize, Deserializer, Serialize};
use std::{
    collections::BTreeMap,
    sync::{
        mpsc::{channel, RecvTimeoutError, Sender},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant, SystemTime},
};
use crate::events::Emitter;
use tauri::{async_runtime::spawn_blocking, AppHandle, Manager};

pub const MOST: usize = 8;
/// Co tyle pytamy o każdy włączony kalendarz.
const EVERY: Duration = Duration::from_secs(30 * 60);
/// Przy otwarciu okienka młodsza odpowiedź jest dość świeża.
const FRESH: Duration = Duration::from_secs(5 * 60);
/// Pierwsza powtórka po kłopocie; każda następna czeka dwa razy dłużej, aż do `EVERY`.
const AGAIN: Duration = Duration::from_secs(60);
const LIMIT: Duration = Duration::from_secs(60);
const NAME: usize = 60;
/// Tyle wydarzeń jednego kalendarza dostaje widok.
const SHOWN: usize = 2000;
/// Tu Google pokazuje adresy kalendarzy.
const GOOGLE: &str = "https://calendar.google.com/calendar/r/settings";

/// Kolory do wyboru. Jak wyglądają, wie `face::calendar`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    /// Kolor stylu.
    #[default]
    Accent,
    Teal,
    Green,
    Amber,
    Coral,
    Pink,
    Violet,
    Slate,
}

impl Tone {
    const ALL: [Tone; MOST] = [Tone::Accent, Tone::Teal, Tone::Amber, Tone::Violet, Tone::Green, Tone::Pink, Tone::Coral, Tone::Slate];
}

/// Połączony kalendarz w ustawieniach. Adresu tu nie ma i nie będzie: ten plik ludzie kopiują i pokazują innym.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Entry {
    pub id: u8,
    pub name: String,
    pub color: Tone,
    pub on: bool,
}

/// Czyta każdy wpis osobno, a w nim każde pole, żeby jedno zepsute nie zabrało reszty.
pub fn list_from_file<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<Entry>, D::Error> {
    let saved = serde_json::Value::deserialize(from)?;
    let mut list: Vec<Entry> = Vec::new();
    for one in saved.as_array().into_iter().flatten() {
        // Bez numeru nie wiadomo, który adres do niego należy.
        let Some(id) = one["id"].as_u64().and_then(|id| u8::try_from(id).ok()).filter(|id| *id > 0) else { continue };
        if list.len() < MOST && list.iter().all(|known| known.id != id) {
            let name = tidy(one["name"].as_str().unwrap_or_default());
            list.push(Entry { id, name, color: Tone::deserialize(&one["color"]).unwrap_or_default(), on: one["on"].as_bool().unwrap_or(true) });
        }
    }
    Ok(list)
}

fn tidy(name: &str) -> String {
    let plain: String = name.chars().map(|letter| if letter.is_control() { ' ' } else { letter }).collect();
    plain.trim().chars().take(NAME).collect::<String>().trim_end().to_owned()
}

/// Pod tą nazwą adres widać w Menedżerze poświadczeń. Testy mają własną, żeby nie ruszyć prawdziwych.
fn credential(id: u8) -> String {
    if cfg!(test) { format!("Dockyard test {}: Calendar {id}", std::process::id()) } else { format!("Dockyard: Calendar {id}") }
}

/// Oddaje wpisowi to, co było w nim przed nieudaną zmianą. Pod nowym numerem mógł leżeć adres, o którym ustawienia akurat nie wiedzą.
fn put_back(id: u8, before: Option<Source>) {
    let name = credential(id);
    let _ = before.map_or_else(|| secret::forget(&name), |source| secret::write(&name, &source));
}

/// Co wiemy o jednym kalendarzu. Wydarzenia są tylko tu, w pamięci.
#[derive(Default)]
struct Board {
    /// Skąd jest. `None`: Windows nie ma już tego adresu.
    source: Option<Source>,
    events: Option<Arc<Calendar>>,
    /// Kiedy przyszła ostatnia dobra odpowiedź, w sekundach od 1970 roku.
    seen: Option<u64>,
    /// Kiedy skończyło się ostatnie pytanie, także nieudane.
    tried: Option<Instant>,
    trouble: Option<Trouble>,
    busy: bool,
    failures: u32,
}

impl Board {
    fn of(source: Source) -> Self {
        Self { source: Some(source), ..Self::default() }
    }

    fn with(link: Link, events: Calendar) -> Self {
        let mut board = Self::of(Source::Link(link));
        board.take(Ok(events));
        board
    }

    fn is_google(&self) -> bool {
        matches!(self.source, Some(Source::Google(_)))
    }

    /// Po ponownym zalogowaniu pyta od razu, a poprzednie wydarzenia zostają.
    fn again(&mut self) {
        (self.tried, self.trouble, self.failures) = (None, None, 0);
    }

    fn take(&mut self, found: Result<Calendar, Trouble>) {
        (self.busy, self.tried) = (false, Some(Instant::now()));
        match found {
            Ok(events) => (self.events, self.seen, self.trouble, self.failures) = (Some(Arc::new(events)), Some(seconds()), None, 0),
            // Poprzednie wydarzenia zostają: wczorajszy plan jest lepszy niż żaden.
            Err(trouble) => (self.trouble, self.failures) = (Some(trouble), self.failures.saturating_add(1)),
        }
    }

    /// Ile poczekać z następnym pytaniem. `None`: nie ma o co pytać, pytanie trwa albo najpierw trzeba się zalogować.
    fn until(&self, opened: bool) -> Option<Duration> {
        self.source.as_ref().filter(|_| !self.busy && self.trouble != Some(Trouble::SignedOut))?;
        let gap = match self.failures {
            0 if opened => FRESH,
            0 => EVERY,
            _ if opened => AGAIN,
            times => (AGAIN * 2_u32.saturating_pow(times.min(9) - 1)).min(EVERY),
        };
        Some(self.tried.map_or(Duration::ZERO, |at| gap.saturating_sub(at.elapsed())))
    }

    /// Nazwa, którą kalendarz podaje sam.
    fn own_name(&self) -> Option<String> {
        self.events.as_ref().and_then(|events| events.name.as_deref()).map(tidy).filter(|name| !name.is_empty())
    }

    /// Ta sama, a bez niej komputer, z którego jest. Główny kalendarz Google nazywa adresem e-mail, więc ma naszą.
    fn usual_name(&self) -> String {
        let own = self.own_name();
        match &self.source {
            Some(Source::Google(place)) => own.filter(|name| !(place.main && name.contains('@'))).unwrap_or_else(|| google::name(place)),
            Some(Source::Link(link)) => own.unwrap_or_else(|| link.host()),
            None => own.unwrap_or_default(),
        }
    }

    /// Nazwa, która może zostać w ustawieniach. Cudzy kalendarz w Google też nazywa się adresem e-mail, a takiej tam nie zapisujemy.
    fn kept_name(&self) -> String {
        if self.is_google() { self.own_name().filter(|name| !name.contains('@')).unwrap_or_default() } else { self.usual_name() }
    }
}

pub struct Calendars {
    boards: Mutex<BTreeMap<u8, Board>>,
    /// `true`: otworzyło się okienko albo widok z kalendarzami.
    wake: Sender<bool>,
    /// To, co widoki już wiedzą.
    told: Mutex<Option<View>>,
    /// Zmiany listy idą po kolei, żeby dwa kalendarze nie dostały tego samego numeru.
    turn: Mutex<()>,
    google: google::Desk,
}

impl Calendars {
    /// Numery kalendarzy z konta Google.
    fn of_google(&self) -> Vec<u8> {
        self.boards.lock().unwrap().iter().filter(|(_, board)| board.is_google()).map(|(id, _)| *id).collect()
    }
}

/// To, co widzą widoki.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct View {
    calendars: Vec<Seen>,
    most: usize,
    google: google::Seen,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct Seen {
    #[serde(flatten)]
    entry: Entry,
    /// Sam komputer, bez reszty adresu, albo „Google”.
    host: String,
    seen: Option<u64>,
    busy: bool,
    trouble: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Event {
    calendar: u8,
    #[serde(flatten)]
    one: Occurrence,
}

impl Event {
    /// Początek i koniec w sekundach od 1970 roku, czy trwa cały dzień, i tytuł.
    pub fn when(&self) -> Option<(i64, i64, bool, String)> {
        // Bez „Z” na końcu to czas z zegara na ścianie, taki sam w każdej strefie.
        let read = |text: &str| {
            let at = face::time::read(text)? / 1000;
            Some(if text.ends_with('Z') { at } else { crate::bars::moment(at) })
        };
        Some((read(&self.one.start)?, read(&self.one.end)?, self.one.whole, self.one.title.as_deref().unwrap_or_default().into()))
    }
}

/// Zmiana jednego kalendarza, tak jak prosi o nią Centrum.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase", tag = "option", content = "value")]
pub enum Change {
    /// Pusta wraca do tej, którą kalendarz podaje sam.
    Name(String),
    Color(Tone),
    On(bool),
}

pub fn start(app: &AppHandle) {
    let (wake, asked) = channel();
    let entries = app.state::<Store>().peek(|config| config.calendars.clone());
    let mut boards: BTreeMap<_, _> = entries.iter().map(|entry| (entry.id, Board { source: secret::read(&credential(entry.id)), ..Board::default() })).collect();
    for (entry, source) in left_behind(&entries, |id| secret::read(&credential(id))) {
        boards.insert(entry.id, Board::of(source));
        if let Err(message) = app.state::<Store>().update(|config| config.calendars.push(entry)) {
            eprintln!("kalendarze: {message}");
        }
    }
    app.manage(Calendars { boards: Mutex::new(boards), wake, told: Mutex::default(), turn: Mutex::default(), google: google::Desk::open() });
    let app = app.clone();
    // Bez włączonego kalendarza ten wątek tylko śpi.
    thread::spawn(move || {
        let mut opened = false;
        loop {
            let (due, wait) = next(&app, opened);
            if !due.is_empty() {
                // Każdy osobno, żeby jeden milczący serwer nie wstrzymał pozostałych kalendarzy.
                for id in due {
                    if let Some(source) = begin(&app, id) {
                        let app = app.clone();
                        thread::spawn(move || ask(&app, id, &source));
                    }
                }
                tell(&app);
                opened = false;
                continue;
            }
            let told = match wait {
                Some(wait) => asked.recv_timeout(wait),
                None => asked.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            opened = match told {
                Ok(opened) => asked.try_iter().fold(opened, |any, one| any | one),
                Err(RecvTimeoutError::Timeout) => false,
                Err(RecvTimeoutError::Disconnected) => return,
            };
        }
    });
}

/// O które kalendarze pytać teraz, a jeśli o żaden, to ile poczekać.
fn next(app: &AppHandle, opened: bool) -> (Vec<u8>, Option<Duration>) {
    let on: Vec<_> = app.state::<Store>().peek(|config| config.calendars.iter().filter(|entry| entry.on).map(|entry| entry.id).collect());
    let state = app.state::<Calendars>();
    let boards = state.boards.lock().unwrap();
    let on = || on.iter().filter_map(|id| Some((*id, boards.get(id)?)));
    let due = on().filter(|(_, board)| board.until(opened) == Some(Duration::ZERO)).map(|(id, _)| id).collect();
    (due, on().filter_map(|(_, board)| board.until(false)).min())
}

fn begin(app: &AppHandle, id: u8) -> Option<Source> {
    let state = app.state::<Calendars>();
    let mut boards = state.boards.lock().unwrap();
    let board = boards.get_mut(&id)?;
    board.busy = board.source.is_some();
    board.source.clone()
}

fn ask(app: &AppHandle, id: u8, source: &Source) {
    let found = match source {
        Source::Link(link) => load(link),
        Source::Google(place) => google::load(app, place),
    };
    // W tym czasie kalendarz mogli odłączyć, a pod jego numerem może już być inny.
    let state = app.state::<Calendars>();
    if let Some(board) = state.boards.lock().unwrap().get_mut(&id).filter(|board| board.source.as_ref() == Some(source)) {
        board.take(match found {
            Err(Trouble::SignedOut) if state.google.works() => Err(Trouble::Away), // tamto już się skończyło, ale w tym czasie ktoś zalogował się jeszcze raz
            other => other,
        });
    }
    tell(app);
    wake(app, false); // wątek ma policzyć, kiedy zapyta następnym razem
}

/// Adresy, które zostały w Windows, chociaż ustawienia przepadły. Wracają na listę, bo inaczej nikt by o nich nie wiedział ani nie mógł ich usunąć.
fn left_behind<T>(entries: &[Entry], read: impl Fn(u8) -> Option<T>) -> Vec<(Entry, T)> {
    let mut list = entries.to_vec();
    let mut found = Vec::new();
    for id in 1..=MOST as u8 {
        if list.len() >= MOST || entries.iter().any(|entry| entry.id == id) {
            continue;
        }
        if let Some(source) = read(id) {
            let entry = Entry { id, name: String::new(), color: free_tone(&list), on: true };
            list.push(entry.clone());
            found.push((entry, source));
        }
    }
    found
}

fn load(link: &Link) -> Result<Calendar, Trouble> {
    Calendar::read(&link.fetch(LIMIT)?).ok_or(Trouble::Unclear)
}

fn wake(app: &AppHandle, opened: bool) {
    let _ = app.state::<Calendars>().wake.send(opened);
}

fn seconds() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs()
}

fn view(app: &AppHandle) -> View {
    let entries = app.state::<Store>().peek(|config| config.calendars.clone());
    let state = app.state::<Calendars>();
    let seen = state.google.seen(&app.state::<Store>(), !state.of_google().is_empty());
    let signed_in = state.google.works();
    let boards = state.boards.lock().unwrap();
    let calendars = entries.into_iter().map(|mut entry| {
        let board = boards.get(&entry.id);
        if entry.name.is_empty() {
            entry.name = board.map(Board::usual_name).unwrap_or_default();
        }
        let trouble = board.and_then(|board| board.trouble);
        let (host, trouble) = match board.and_then(|board| board.source.as_ref()) {
            None => (String::new(), Some(lost())),
            Some(Source::Link(link)) => (link.host(), trouble.map(|trouble| sorry(trouble, false))),
            // O wylogowaniu dowiaduje się pierwszy kalendarz, a dotyczy wszystkich.
            Some(Source::Google(_)) => {
                let trouble = if signed_in { trouble } else { Some(Trouble::SignedOut) };
                ("Google".into(), trouble.map(|trouble| sorry(trouble, true)))
            }
        };
        Seen { host, seen: board.and_then(|board| board.seen), busy: board.is_some_and(|board| board.busy), trouble, entry }
    });
    View { calendars: calendars.collect(), most: MOST, google: seen }
}

/// Widoki dowiadują się tylko o zmianach.
fn tell(app: &AppHandle) {
    let state = app.state::<Calendars>();
    let mut told = state.told.lock().unwrap();
    let now = view(app);
    if told.as_ref() != Some(&now) {
        let _ = app.emit("calendars", &now);
        *told = Some(now);
    }
}

fn lost() -> String {
    words::pick("Windows nie ma już adresu tego kalendarza. Odłącz go i połącz jeszcze raz", "Windows no longer has the address of this calendar. Disconnect it and connect it again").into()
}

/// Kłopot z kalendarzem, który już był połączony. `google`: po zalogowaniu, więc nie ma adresu, który można by skopiować.
fn sorry(trouble: Trouble, google: bool) -> String {
    match trouble {
        Trouble::Gone if google => words::pick("Google nie pokazuje już tego kalendarza na tym koncie. Możesz go odłączyć", "Google no longer shows this calendar to this account. You can disconnect it"),
        Trouble::Unclear if google => words::pick("Google odpowiedział inaczej niż zwykle. Dockyard spróbuje ponownie", "Google answered in an unusual way. Dockyard will try again"),
        Trouble::SignedOut => words::pick("Google wylogował Dockyard. Zaloguj się jeszcze raz", "Google signed Dockyard out. Sign in again"),
        Trouble::Stranger => words::pick("Dockyard nie ma się czym przedstawić w Google: brakuje ważnego pliku google-client.json", "Dockyard cannot introduce itself to Google: a valid google-client.json file is missing"),
        Trouble::TurnedOff => words::pick("W projekcie Google Cloud trzeba włączyć Google Calendar API", "Google Calendar API has to be turned on in the Google Cloud project"),
        Trouble::Away => words::pick("Nie udało się połączyć. Dockyard spróbuje ponownie", "Could not connect. Dockyard will try again"),
        Trouble::Gone => words::pick("Adres przestał działać. Skopiuj nowy i połącz kalendarz jeszcze raz", "The address stopped working. Copy the new one and connect the calendar again"),
        Trouble::Unclear => words::pick("Pod tym adresem nie ma teraz kalendarza. Dockyard spróbuje ponownie", "There is no calendar at this address right now. Dockyard will try again"),
        Trouble::TooBig => words::pick("Ten kalendarz jest za duży, żeby go wczytać", "This calendar is too large to load"),
    }
    .into()
}

/// Wklejono adres strony, na którą się patrzy, a nie pliku. To widać od razu, więc nikogo nie pytamy.
fn not_a_file() -> String {
    words::pick("To adres strony Kalendarza Google. Potrzebny jest tajny adres w formacie iCal", "This is the address of the Google Calendar page. The secret address in iCal format is needed").into()
}

/// Dlaczego wklejony adres nie został zapamiętany. `sign_in`: na stronie jest logowanie do Google.
fn refusal(trouble: Trouble, kind: Kind, sign_in: bool) -> String {
    match trouble {
        // Google pokazuje ten adres obok tajnego także wtedy, gdy nic pod nim nie ma, więc ponowne kopiowanie nic by nie dało.
        Trouble::Gone if kind == Kind::Public && sign_in => words::pick(
            "To adres publiczny, a ten kalendarz nie jest publiczny. Potrzebny jest tajny adres w formacie iCal. Możesz też zalogować się przez Google",
            "This is the public address, and this calendar is not public. The secret address in iCal format is needed. You can also sign in with Google",
        ),
        Trouble::Gone if kind == Kind::Public => words::pick(
            "To adres publiczny, a ten kalendarz nie jest publiczny. Potrzebny jest tajny adres w formacie iCal",
            "This is the public address, and this calendar is not public. The secret address in iCal format is needed",
        ),
        Trouble::SignedOut | Trouble::Stranger | Trouble::TurnedOff => return sorry(trouble, true),
        Trouble::Away => words::pick("Serwer kalendarza nie odpowiada. Sprawdź internet i spróbuj ponownie", "The calendar server does not answer. Check the internet and try again"),
        Trouble::Gone => words::pick("Pod tym adresem nie ma kalendarza. Skopiuj cały adres jeszcze raz", "There is no calendar at this address. Copy the whole address again"),
        Trouble::Unclear => words::pick("Ten adres nie prowadzi do kalendarza. Potrzebny jest tajny adres w formacie iCal", "This address does not lead to a calendar. The secret address in iCal format is needed"),
        Trouble::TooBig => words::pick("Ten kalendarz jest za duży, żeby go wczytać", "This calendar is too large to load"),
    }
    .into()
}

pub fn calendars_state(app: AppHandle) -> View {
    view(&app)
}

/// Otworzyło się okienko albo widok z kalendarzami.
pub fn calendars_check(app: AppHandle) {
    wake(&app, true);
}

/// Sprawdza wklejony adres i zapamiętuje go dopiero wtedy, gdy naprawdę jest pod nim kalendarz.
pub async fn calendars_add(app: AppHandle, address: String) -> Reply<u8> {
    let link = Link::new(&address).ok_or_else(|| words::pick("To nie jest adres kalendarza. Powinien zaczynać się od https:// albo webcal://", "This is not a calendar address. It should start with https:// or webcal://").to_owned())?;
    let kind = link.kind();
    if kind == Kind::Page {
        return Err(not_a_file());
    }
    spawn_blocking(move || {
        room(&app, &link)?;
        let state = app.state::<Calendars>();
        let events = load(&link).map_err(|trouble| refusal(trouble, kind, state.google.offered(&app.state::<Store>())))?;
        let _turn = state.turn.lock().unwrap();
        room(&app, &link)?; // przez ten czas mógł dojść inny
        let entries = app.state::<Store>().peek(|config| config.calendars.clone());
        let board = Board::with(link.clone(), events);
        let entry = Entry { id: free_id(&entries), name: board.usual_name(), color: free_tone(&entries), on: true };
        let id = entry.id;
        let before = secret::read(&credential(id));
        secret::write(&credential(id), &Source::Link(link)).map_err(|e| words::say!("Windows nie zapisał adresu: {}", "Windows did not save the address: {}", e.message()))?;
        if let Err(message) = app.state::<Store>().update(|config| config.calendars.push(entry)) {
            put_back(id, before);
            return Err(message);
        }
        state.boards.lock().unwrap().insert(id, board);
        tell(&app);
        wake(&app, false); // wątek ma policzyć, kiedy zapyta następnym razem
        Ok(id)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Czy jest miejsce na jeszcze jeden kalendarz i czy tego jeszcze nie ma.
fn room(app: &AppHandle, link: &Link) -> Reply<()> {
    if app.state::<Store>().peek(|config| config.calendars.len()) >= MOST {
        return Err(words::say!("Można połączyć najwyżej {MOST} kalendarzy", "At most {MOST} calendars can be connected"));
    }
    if app.state::<Calendars>().boards.lock().unwrap().values().any(|board| matches!(&board.source, Some(Source::Link(known)) if known == link)) {
        return Err(words::pick("Ten kalendarz jest już połączony", "This calendar is already connected").into());
    }
    Ok(())
}

fn free_id(entries: &[Entry]) -> u8 {
    (1..=u8::MAX).find(|id| entries.iter().all(|entry| entry.id != *id)).unwrap_or(u8::MAX)
}

fn free_tone(entries: &[Entry]) -> Tone {
    Tone::ALL.into_iter().find(|tone| entries.iter().all(|entry| entry.color != *tone)).unwrap_or_default()
}

pub async fn calendars_change(app: AppHandle, id: u8, change: Change) -> Reply<()> {
    let state = app.state::<Calendars>();
    let _turn = state.turn.lock().unwrap();
    let change = match change {
        Change::Name(name) => match tidy(&name) {
            name if name.is_empty() => Change::Name(state.boards.lock().unwrap().get(&id).map(Board::kept_name).unwrap_or_default()),
            name => Change::Name(name),
        },
        other => other,
    };
    let woken = change == Change::On(true);
    app.state::<Store>().update(|config| {
        if let Some(entry) = config.calendars.iter_mut().find(|entry| entry.id == id) {
            match change {
                Change::Name(name) => entry.name = name,
                Change::Color(color) => entry.color = color,
                Change::On(on) => entry.on = on,
            }
        }
    })?;
    tell(&app);
    wake(&app, woken); // po dłuższym wyłączeniu wydarzenia są stare
    Ok(())
}

/// Zapomina adres i wydarzenia. W Google adres działa dalej, dopóki człowiek go tam nie zresetuje, a zgoda, dopóki się nie wyloguje.
pub async fn calendars_remove(app: AppHandle, id: u8) -> Reply<()> {
    let state = app.state::<Calendars>();
    let _turn = state.turn.lock().unwrap();
    secret::forget(&credential(id)).map_err(|e| words::say!("Windows nie usunął adresu: {}", "Windows did not remove the address: {}", e.message()))?;
    state.boards.lock().unwrap().remove(&id);
    state.google.has_room();
    let kept = app.state::<Store>().update(|config| config.calendars.retain(|entry| entry.id != id));
    tell(&app);
    wake(&app, false);
    kept.map(drop)
}

/// Wydarzenia włączonych kalendarzy między tymi chwilami (sekundy od 1970 roku), z zapasem na godziny bez strefy.
pub async fn calendar_events(app: AppHandle, from: f64, to: f64) -> Reply<Vec<Event>> {
    let on: Vec<_> = app.state::<Store>().peek(|config| config.calendars.iter().filter(|entry| entry.on).map(|entry| entry.id).collect());
    let calendars: Vec<_> = {
        let state = app.state::<Calendars>();
        let boards = state.boards.lock().unwrap();
        on.into_iter().filter_map(|id| Some((id, boards.get(&id)?.events.clone()?))).collect()
    };
    let work = move || calendars.iter().flat_map(|(id, events)| events.between(from as i64, to as i64, SHOWN).into_iter().map(|one| Event { calendar: *id, one })).collect();
    spawn_blocking(work).await.map_err(|e| e.to_string())
}

/// Otwiera spotkanie w przeglądarce.
pub async fn calendar_join(app: AppHandle, address: String) -> Reply<()> {
    if !is_meeting(&address) {
        return Err(words::pick("To nie jest adres spotkania w Google Meet.", "This is not the address of a Google Meet call.").into());
    }
    open(app, address).await
}

/// Ustawienia Kalendarza Google, w których jest tajny adres.
pub async fn calendars_google(app: AppHandle) -> Reply<()> {
    open(app, GOOGLE.into()).await
}

async fn open(app: AppHandle, address: String) -> Reply<()> {
    debug_assert!(github::page(&address));
    hide_popup(&app);
    let opened = spawn_blocking(move || shell::launch(&address)).await.map_err(|e| e.to_string())?;
    opened.map_err(|e| e.message()).inspect_err(|message| report(&app, message.clone()))
}

#[cfg(test)]
impl Calendars {
    fn empty() -> Self {
        Self { boards: Mutex::default(), wake: channel().0, told: Mutex::default(), turn: Mutex::default(), google: google::Desk::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    const FILE: &[u8] = b"BEGIN:VCALENDAR\nX-WR-CALNAME: Praca \nBEGIN:VEVENT\nDTSTART:20261227T090000Z\nSUMMARY:Rozmowa\nEND:VEVENT\nEND:VCALENDAR";

    fn link(name: &str) -> Link {
        Link::new(&format!("https://calendar.example.org/{name}/basic.ics")).unwrap()
    }

    fn entry(id: u8, color: Tone) -> Entry {
        Entry { id, name: "Praca".into(), color, on: true }
    }

    fn read(text: &str) -> Vec<Entry> {
        list_from_file(&mut serde_json::Deserializer::from_str(text)).unwrap()
    }

    #[test]
    fn a_broken_entry_does_not_take_others_with_it() {
        let list = read(r#"[{ "id": 2, "name": " Dom\n", "color": "teal", "on": false }, 7, { "name": "bez numeru" }, { "id": 2, "name": "drugi raz" }, { "id": 300 }, { "id": 0 }, { "id": 5, "name": 1, "color": "tęcza", "on": "tak" }]"#);
        assert_eq!(list, [Entry { id: 2, name: "Dom".into(), color: Tone::Teal, on: false }, Entry { id: 5, name: String::new(), color: Tone::Accent, on: true }]);
        assert!(read("7").is_empty() && read("{}").is_empty() && read("null").is_empty());
        assert_eq!(read(&serde_json::to_string(&(1..=20).map(|id| entry(id, Tone::Pink)).collect::<Vec<_>>()).unwrap()).len(), MOST);
        let config: Config = serde_json::from_str(r#"{ "calendars": "x", "always_visible": true }"#).unwrap();
        assert!(config.calendars.is_empty() && config.always_visible);
    }

    /// Adres nie może trafić ani do ustawień, ani do widoku, ani do komunikatu.
    #[test]
    fn a_wrong_address_of_google_is_named() {
        let page = Link::new("https://calendar.google.com/calendar/u/0/r/settings").unwrap();
        assert_eq!((page.kind(), not_a_file().contains("adres strony") && not_a_file().contains("tajny adres")), (Kind::Page, true));
        let public = Link::new("https://calendar.google.com/calendar/ical/ada%40example.org/public/basic.ics").unwrap().kind();
        let [alone, with_google] = [false, true].map(|sign_in| refusal(Trouble::Gone, public, sign_in));
        assert!(alone.contains("nie jest publiczny") && alone.contains("tajny adres") && !alone.contains("zalogować"), "{alone}");
        assert!(with_google.starts_with(&alone) && with_google.contains("zalogować się przez Google"), "{with_google}");
        // Pozostałe kłopoty i pozostałe adresy mają te same słowa co zawsze.
        for sign_in in [false, true] {
            assert!(refusal(Trouble::Gone, Kind::Other, sign_in).starts_with("Pod tym adresem nie ma kalendarza"));
            assert_eq!(refusal(Trouble::Away, public, sign_in), refusal(Trouble::Away, Kind::Other, sign_in));
        }
        for text in [not_a_file(), alone, with_google] {
            assert!(!text.contains("example.org") && !text.contains("http"), "adresu nie powtarzamy: {text}");
        }
    }

    #[test]
    fn the_address_stays_inside() {
        let board = Board::with(link("private-123"), Calendar::read(FILE).unwrap());
        let seen = Seen { entry: entry(1, Tone::Teal), host: link("private-123").host(), seen: board.seen, busy: false, trouble: Some(sorry(Trouble::Gone, false)) };
        let google = google::Desk::default().seen(&Store::open(std::env::temp_dir().join("dockyard-nie-ma")), false);
        let text = serde_json::to_string(&View { calendars: vec![seen], most: MOST, google }).unwrap();
        assert!(text.contains(r#""id":1,"name":"Praca","color":"teal","on":true,"host":"calendar.example.org""#), "{text}");
        assert!(!text.contains("private-123") && !format!("{:?}", board.source).contains("private-123"));
        let saved = serde_json::to_value(Config { calendars: vec![entry(1, Tone::Teal)], ..Config::default() }).unwrap();
        assert_eq!(saved["calendars"], serde_json::json!([{ "id": 1, "name": "Praca", "color": "teal", "on": true }]));
    }

    #[test]
    fn asks_seldom_and_slower_after_trouble() {
        assert_eq!(Board::default().until(true), None, "bez adresu nie ma o co pytać");
        let mut board = Board::of(Source::Link(link("a")));
        assert_eq!(board.until(false), Some(Duration::ZERO));
        board.tried = Some(Instant::now());
        board.take(Ok(Calendar::read(FILE).unwrap()));
        assert!(board.until(false).unwrap() > EVERY / 2 && board.until(true).unwrap() <= FRESH);
        let mut before = Duration::ZERO;
        for _ in 0..5 {
            board.take(Err(Trouble::Away));
            let wait = board.until(false).unwrap();
            assert!(wait > before && wait <= EVERY && board.until(true).unwrap() <= AGAIN);
            before = wait;
        }
        (0..40).for_each(|_| board.take(Err(Trouble::Gone)));
        assert!(board.until(false).unwrap() <= EVERY);
        assert!(board.events.is_some() && board.seen.is_some(), "ostatnie wydarzenia zostają");
        board.busy = true;
        assert_eq!((board.until(true), board.until(false)), (None, None), "o ten sam kalendarz nie pytamy dwa razy naraz");
        // Serwer milczał całą minutę, a przerwa liczy się od końca.
        board.tried = Instant::now().checked_sub(LIMIT);
        (board.failures, board.busy) = (0, true);
        board.take(Err(Trouble::Away));
        assert!(board.until(false).unwrap() > AGAIN / 2);
        board.take(Ok(Calendar::read(FILE).unwrap()));
        assert_eq!((board.trouble, board.failures), (None, 0));
    }

    #[test]
    fn a_new_calendar_has_a_name_a_number_and_a_colour_of_its_own() {
        let list = [entry(1, Tone::Accent), entry(3, Tone::Teal)];
        assert_eq!((free_id(&list), free_tone(&list)), (2, Tone::Amber));
        assert_eq!((free_id(&[]), free_tone(&[])), (1, Tone::Accent));
        assert_eq!(Board::with(link("a"), Calendar::read(FILE).unwrap()).usual_name(), "Praca");
        assert_eq!(Board::with(link("a"), Calendar::read(b"BEGIN:VCALENDAR").unwrap()).usual_name(), "calendar.example.org");
        let of_google = |place: &str, name: &str| {
            let mut board = Board::of(Source::Google(::calendar::google::Place::read(place).unwrap()));
            let first = board.usual_name();
            board.take(Ok(Calendar::read(format!("BEGIN:VCALENDAR\nX-WR-CALNAME:{name}").as_bytes()).unwrap()));
            [first, board.usual_name(), board.kept_name()]
        };
        assert_eq!(of_google("google-main:ada@example.org", "ada@example.org"), ["Główny kalendarz", "Główny kalendarz", ""]);
        assert_eq!(of_google("google-main:ada@example.org", "Ada"), ["Główny kalendarz", "Ada", "Ada"]);
        assert_eq!(of_google("google:ola@example.org", "ola@example.org"), ["Kalendarz Google", "ola@example.org", ""], "adres widać na stronie, a w ustawieniach nie");
        assert_eq!(tidy(&format!(" a\n{} ", "ż".repeat(99))).chars().count(), NAME);
    }

    #[test]
    fn addresses_come_back_when_the_settings_are_lost() {
        let kept = |id: u8| [2, 3, 5].contains(&id).then_some(id);
        let found = left_behind(&[entry(3, Tone::Accent)], kept);
        let expected = |id, color| (Entry { id, name: String::new(), color, on: true }, id);
        assert_eq!(found, [expected(2, Tone::Teal), expected(5, Tone::Amber)]);
        assert!(left_behind(&[], |_| None::<u8>).is_empty());
        assert_eq!(left_behind(&(20..27).map(|id| entry(id, Tone::Pink)).collect::<Vec<_>>(), kept).len(), 1, "nie więcej, niż się mieści");
    }

    /// Kolory po obu stronach porównuje `center_window::links`.
    #[test]
    fn a_change_is_read_by_its_name() {
        let read = |text: &str| serde_json::from_str::<Change>(text).ok();
        assert_eq!(read(r#"{ "option": "name", "value": "Dom" }"#), Some(Change::Name("Dom".into())));
        assert_eq!(read(r#"{ "option": "on", "value": false }"#), Some(Change::On(false)));
        assert_eq!(read(r#"{ "option": "address", "value": "x" }"#), None);
        for tone in Tone::ALL {
            let name = serde_json::to_value(tone).unwrap();
            let name = name.as_str().unwrap();
            assert_eq!(read(&format!(r#"{{ "option": "color", "value": "{name}" }}"#)), Some(Change::Color(tone)));
        }
    }

    #[test]
    fn events_reach_the_page_with_their_calendar() {
        let found = Calendar::read(FILE).unwrap().between(1_798_329_600, 1_798_416_000, SHOWN);
        let text = serde_json::to_value(Event { calendar: 3, one: found[0].clone() }).unwrap();
        assert_eq!(text, serde_json::json!({ "calendar": 3, "title": "Rozmowa", "place": null, "meeting": null, "start": "2026-12-27T09:00:00Z", "end": "2026-12-27T09:00:00Z", "whole": false }));
        assert!(github::page(GOOGLE));
    }

    #[test]
    fn the_popup_reads_calendars_and_their_events() {
        for color in Tone::ALL {
            let seen = Seen { entry: entry(3, color), host: "example.org".into(), seen: Some(5), busy: true, trouble: Some("nie działa".into()) };
            let read = crate::bars::to::<face::calendar::Calendar>(&seen).unwrap();
            assert!(read.id == 3 && read.on && read.busy && read.seen == Some(5) && read.trouble.is_some());
            assert_eq!(format!("{:?}", read.color), format!("{color:?}"));
        }
        let one = |start: &str, end: &str, whole| Event { calendar: 3, one: Occurrence { title: Some("Rozmowa".into()), place: None, meeting: Some("https://meet.google.com/abc".into()), start: start.into(), end: end.into(), whole } };
        let read = crate::bars::to::<Vec<face::calendar::Event>>(&[one("2026-12-27T09:00:00", "2026-12-27T10:00:00", false), one("2026-12-27T00:00:00", "2026-12-28T00:00:00", true)]).unwrap();
        assert!(read[0].end - read[0].start == 3_600 && read[1].end - read[1].start == 86_400 && read[1].whole && read[0].meeting.is_some());
    }
}
