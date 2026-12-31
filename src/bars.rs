//! Pasek i dok jako okna rysowane przez nas (`face::panel`, `face::dock`). Tu dostają od programu dane, a program od nich prośby.
//!
//! Prośby idą przez jeden wątek po kolei, żeby okna nigdy na nikogo nie czekały. Dane wracają przez `faces::post`. Zdarzenia mają te
//! same nazwy i treść, co dla widoków, więc reszta programu nie wie, kto ich słucha.

use crate::{
    add_paths, agent, agent_sign, app_menu, calendars,
    center,
    click_app,
    config::{read_patiently, Item, Store},
    dock::{self, Dock},
    faces, github, icon, install, launch, limits, load, music, notices, open_popup, openbot,
    pane::Pane,
    pill, pins, popups, preview, proven, quick, reorder, shell, show_menu, start_icon, system,
    taskbar::Taskbar,
    toggle_app, trash, weather,
    win::Screen,
    Popup,
};
use canvas::{
    geom::Size,
    gfx::Picture,
    host::{Host, Spec},
    stage::{Drop, Mods, Stage},
};
use face::{
    album::{self, Key},
    dock as shelf, panel, theme, Tell,
};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fs,
    future::Future,
    path::PathBuf,
    rc::Rc,
    sync::{
        mpsc::{channel, Receiver, RecvTimeoutError, Sender},
        Mutex,
    },
    thread,
    time::{Duration, Instant, SystemTime},
};
use tauri::{
    async_runtime::{block_on, spawn, spawn_blocking},
    AppHandle, Listener, Manager,
};
use windows::Win32::Foundation::{HWND, RECT};

type Bar = Stage<panel::Panel>;
type Shelf = Stage<shelf::Dock>;

enum Order {
    Panel(String, panel::Act),
    Dock(String, shelf::Act),
    /// Prognoza od nowa, bo zmieniło się miejsce albo wygląd.
    Weather,
    /// To, co odpowiedziała prognoza.
    Forecast(Result<face::sky::Weather, String>),
}

pub struct Bars {
    orders: Mutex<Sender<Order>>,
    /// Ile razy przyszło każde zdarzenie. Odpowiedź na pytanie zadane wcześniej jest od niego starsza.
    heard: Mutex<HashMap<&'static str, u32>>,
    /// Szerokości widgetów z poprzedniego razu, osobno dla każdego paska.
    kept: Mutex<HashMap<String, String>>,
}

/// Plik z nimi w folderze ustawień.
const KEPT: &str = "bar-widths.json";
const MEASURE: Duration = Duration::from_secs(2);
const FORECAST: Duration = Duration::from_secs(5 * 60);
/// Zaraz po starcie sieć bywa jeszcze niegotowa, więc pierwsza powtórka jest szybka.
const AGAIN: Duration = Duration::from_secs(5);
const LONGEST: Duration = Duration::from_secs(60);

/// Oddaje to, co zaczyna spełniać prośby. Pasek i dok proszą od pierwszej klatki, a reszta programu powstaje po nich.
pub fn start(app: &AppHandle) -> impl FnOnce() {
    let (orders, inbox) = channel();
    let kept = read_patiently(&app.state::<Store>().folder().join(KEPT)).ok().flatten().and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default();
    app.manage(Bars { orders: Mutex::new(orders), heard: Mutex::default(), kept: Mutex::new(kept) });
    let owner = app.clone();
    faces::post(app, move |_| album::asks(move |key| fetch(&owner, key)));
    hear(app, "groups", |host, groups: Vec<panel::Group>| panels(host, |bar| bar.view.groups(groups.clone())));
    hear(app, "groups", |host, groups: Vec<shelf::Group>| docks(host, |dock| dock.view.groups(groups.clone(), &mut dock.cx)));
    hear(app, "items", put_items);
    hear(app, "status", put_status);
    hear(app, "parts", put_parts);
    hear(app, "volume", |host, now: Option<Volume>| panels(host, |bar| bar.view.volume(now.map(|now| now.level), now.is_some_and(|now| now.muted))));
    hear(app, "landed", |host, number: u32| {
        panels(host, |bar| bar.view.landed(number));
        docks(host, |dock| dock.view.landed(number));
    });
    hear(app, "music", put_music);
    hear(app, "music-volume", put_loudness);
    hear(app, "github-news", put_news);
    hear(app, "limits", put_limits);
    hear(app, "openbot", put_openbot);
    hear(app, "openbot-unread", put_unread);
    hear(app, "openbot-about", put_about);
    hear(app, "notices-sign", put_sign);
    hear(app, "gauges", put_gauges);
    let owner = app.clone();
    app.listen_any("agent", move |event| {
        // Poziom mikrofonu przychodzi wiele razy na sekundę, a pasek go nie pokazuje.
        if let Some(event) = parse::<panel::Event>("agent", event.payload()).filter(|event| event.kind != "level" && event.kind != "caption") {
            mark(&owner, "agent");
            faces::post(&owner, move |host| panels(host, |bar| bar.view.agent(event.clone(), bar.cx.motion.now)));
        }
    });
    let owner = app.clone();
    app.listen_any("openbot-faces", move |_| {
        mark(&owner, "openbot-faces");
        spawn(portraits(owner.clone()));
    });
    let owner = app.clone();
    app.listen_any("calendars", move |_| {
        mark(&owner, "calendars");
        spawn(dates(owner.clone()));
    });
    let owner = app.clone();
    app.listen_any("place", move |_| order(&owner, Order::Weather));
    let clerk = Clerk { app: app.clone(), measuring: HashSet::new(), measured: Instant::now(), forecast: Instant::now() + FORECAST, pause: AGAIN, asking: None };
    move || drop(thread::spawn(move || clerk.run(inbox)))
}

/* ---- okna ---- */

/// Robi ukryty pasek i daje mu wszystko, co ma pokazać.
pub fn open_panel(app: &AppHandle, label: &str) -> Option<HWND> {
    let hwnd = make_panel(app, label)?;
    greet(app);
    proven(app);
    Some(hwnd)
}

pub fn make_panel(app: &AppHandle, label: &str) -> Option<HWND> {
    let kept = app.state::<Bars>().kept.lock().unwrap().get(label).cloned().unwrap_or_default();
    let (whose, owner) = (label.to_owned(), app.clone());
    let hwnd = faces::open(app, Spec::overlay(label, words::pick("Pasek", "Bar"), RECT { right: 400, bottom: 48, ..Default::default() }), move || {
        let tell: Tell<panel::Act> = Rc::new(move |act| match act {
            // Okno ma być przycięte od razu, a robi to ten sam wątek, zaraz po klatce, w której powstał ten kształt.
            panel::Act::Shape(shape, marks) => {
                let (app, label) = (owner.clone(), whose.clone());
                faces::post(&owner, move |_| pill::reshape(&app, &label, &shape, &marks));
            }
            act => order(&owner, Order::Panel(whose.clone(), act)),
        });
        panel::Panel::new(tell, &kept, clock)
    })?;
    let mine = label.to_owned();
    faces::post(app, move |host| {
        host.with::<panel::Panel, _>(&mine, |bar| bar.view.look(theme::look(), theme::now().light, &mut bar.cx));
    });
    Some(hwnd)
}

/// Robi ukryty dok albo półkę. Dopóki program nie wie, jak jest duża, nie ma czego pokazać.
pub fn open_dock(app: &AppHandle, label: &str) -> Option<HWND> {
    let (whose, owner) = (label.to_owned(), app.clone());
    let hwnd = faces::open(app, Spec::overlay(label, words::pick("Półka", "Shelf"), RECT { right: 400, bottom: 108, ..Default::default() }), move || {
        let tell: Tell<shelf::Act> = Rc::new(move |act| order(&owner, Order::Dock(whose.clone(), act)));
        shelf::Dock::new(tell)
    })?;
    let (mine, raw) = (label.to_owned(), hwnd.0 as isize);
    faces::post(app, move |host| {
        crate::win::set_click_through(HWND(raw as _), true);
        host.with::<shelf::Dock, _>(&mine, |dock| dock.view.look(theme::look(), theme::now().light, &mut dock.cx));
    });
    let bar = app.state::<Taskbar>();
    {
        let groups = bar.groups.lock().unwrap(); // pod blokadą, żeby nowsza lista nie przyszła przed tą
        give(app, &*groups, |host, groups: Vec<shelf::Group>| docks(host, |dock| dock.view.groups(groups.clone(), &mut dock.cx)));
    }
    give(app, &trash::trash_state(app.clone()), put_bin);
    give(app, &pins::list(app), put_items);
    proven(app);
    Some(hwnd)
}

/// Styl albo motyw są inne. Woła to `faces`, w wątku okien.
pub fn dress(host: &mut Host) {
    let (look, light) = (theme::look(), theme::now().light);
    panels(host, |bar| bar.view.look(look.clone(), light, &mut bar.cx));
    docks(host, |dock| dock.view.look(look.clone(), light, &mut dock.cx));
}

/// Wszystko, co pasek pokazuje. Pasków jest najwyżej kilka, więc dostają to razem.
fn greet(app: &AppHandle) {
    let bar = app.state::<Taskbar>();
    give(app, &center::state(app), put_parts);
    {
        let groups = bar.groups.lock().unwrap();
        give(app, &*groups, |host, groups: Vec<panel::Group>| panels(host, |bar| bar.view.groups(groups.clone())));
    }
    {
        let status = bar.status.lock().unwrap();
        give(app, &*status, put_status);
    }
    order(app, Order::Weather);
    let app = app.clone();
    spawn(async move {
        first(&app, "github-news", async { github::github_news(app.clone()) }, put_news).await;
        first(&app, "limits", async { limits::limits_state(app.clone()) }, put_limits).await;
        first(&app, "gauges", async { load::gauges_state(app.clone()) }, put_gauges).await;
        first(&app, "notices-sign", async { notices::notices_sign(app.clone()) }, put_sign).await;
        first(&app, "music", music::music_state(app.clone()), put_music).await;
        first(&app, "music-volume", music::loudness::music_volume(app.clone()), put_loudness).await;
        first(&app, "openbot", async { openbot::openbot_state(app.clone()) }, put_openbot).await;
        first(&app, "openbot-about", async { openbot::openbot_about(app.clone()) }, put_about).await;
        first(&app, "openbot-unread", openbot::talks::openbot_unread(app.clone()), put_unread).await;
        first(&app, "agent", async { agent::agent_state(app.clone()) }, |host, now: Talk| panels(host, |bar| bar.view.voice(now.voice.clone()))).await;
        portraits(app.clone()).await;
        dates(app).await;
    });
}

/// Odpowiada na „żyjesz?” wtedy, gdy wątek okien naprawdę pracuje.
pub fn ping(app: &AppHandle, label: &str) {
    let (owner, label) = (app.clone(), label.to_owned());
    faces::post(app, move |_| {
        owner.state::<Taskbar>().alive.lock().unwrap().insert(label);
    });
}

/// Pasek wchodzi na ekran albo z niego schodzi.
pub fn show_panel(app: &AppHandle, label: &str, on: bool) {
    let label = label.to_owned();
    faces::post(app, move |host| {
        host.with::<panel::Panel, _>(&label, |bar| bar.view.shown(on));
        host.show(&label, on);
    });
}

pub fn cover(app: &AppHandle, label: &str, covered: bool) {
    let label = label.to_owned();
    faces::post(app, move |host| {
        host.with::<panel::Panel, _>(&label, |bar| bar.view.covered(covered));
    });
}

/// Z pigułki coś wyrosło albo do niej wróciło.
pub fn grown(app: &AppHandle, label: &str, open: Option<&pill::Open>) {
    let (label, open) = (label.to_owned(), open.and_then(to::<panel::Open>));
    faces::post(app, move |host| {
        host.with::<panel::Panel, _>(&label, |bar| bar.view.grown(open));
    });
}

/// Czy półkę widać i czy przyjmuje kliknięcia. `room` to miejsce na jej ekranie, w pikselach CSS.
pub fn mode(app: &AppHandle, label: &str, mode: &impl Serialize, over: bool, shown: bool) {
    let (label, Some(mode)) = (label.to_owned(), to::<shelf::Mode>(mode)) else { return };
    faces::post(app, move |host| {
        host.with::<shelf::Dock, _>(&label, |dock| dock.view.mode(mode, over, &mut dock.cx));
        if let Some(hwnd) = host.hwnd(&label) {
            crate::win::set_click_through(hwnd, !over);
        }
        host.show(&label, shown);
    });
}

/// Ile miejsca ma półka na swoim ekranie.
pub fn room(app: &AppHandle, label: &str, screen: &Screen) {
    let px = |v: i32| (f64::from(v) / screen.scale) as f32;
    let size = Size { w: px(screen.work.right - screen.work.left), h: px(screen.work.bottom - screen.work.top) };
    let label = label.to_owned();
    faces::post(app, move |host| {
        host.with::<shelf::Dock, _>(&label, |dock| dock.view.screen(size, &mut dock.cx));
    });
}

/// Kłopot do pokazania nad półką.
pub fn problem(app: &AppHandle, message: String) {
    faces::post(app, move |host| {
        host.with::<shelf::Dock, _>(dock::FIRST, |dock| dock.view.problem(message, &mut dock.cx));
    });
}

pub fn bin(app: &AppHandle, now: &impl Serialize) {
    give(app, now, put_bin);
}

/// Ile procent plików już się skopiowało.
pub fn copied(app: &AppHandle, part: Option<u8>) {
    let part = part.map(f32::from);
    faces::post(app, move |host| {
        panels(host, |bar| bar.view.copied(part));
        docks(host, |dock| dock.view.copied(part));
    });
}

/// Co się dzieje z plikami przeciąganymi nad półką.
#[derive(Clone, Copy, PartialEq)]
pub enum Pull {
    Over,
    Leave,
    Done,
}

/// `at` to miejsce w oknie półki, w pikselach CSS.
pub fn files(app: &AppHandle, label: &str, pull: Pull, paths: Vec<String>, at: (f64, f64)) {
    let label = label.to_owned();
    faces::post(app, move |host| {
        let (at, files, mods) = (canvas::geom::pt(at.0 as f32, at.1 as f32), Rc::new(paths), Mods::default());
        let drop = match pull {
            Pull::Over => Drop::Over { at, files, mods },
            Pull::Leave => Drop::Leave,
            Pull::Done => Drop::Done { at, files, mods },
        };
        host.with::<shelf::Dock, _>(&label, |dock| dock.view.files(&drop, &mut dock.cx));
    });
}

/* ---- dane ---- */

fn panels(host: &mut Host, mut put: impl FnMut(&mut Bar)) {
    host.each::<panel::Panel>(|_, bar| put(bar));
}

fn docks(host: &mut Host, mut put: impl FnMut(&mut Shelf)) {
    host.each::<shelf::Dock>(|_, dock| put(dock));
}

#[derive(Clone, Copy, serde::Deserialize)]
struct Volume {
    level: u8,
    muted: bool,
}

#[derive(serde::Deserialize)]
struct Talk {
    voice: panel::Voice,
}

fn put_items(host: &mut Host, items: Vec<shelf::Pin>) {
    docks(host, |dock| dock.view.items(items.clone(), &mut dock.cx));
}
fn put_bin(host: &mut Host, bin: shelf::Bin) {
    docks(host, |dock| dock.view.bin(bin, &mut dock.cx));
}
fn put_status(host: &mut Host, status: Option<panel::Status>) {
    if let Some(status) = status {
        panels(host, |bar| bar.view.status(status.clone()));
    }
}
fn put_parts(host: &mut Host, parts: panel::Parts) {
    panels(host, |bar| bar.view.parts(parts.clone()));
}
fn put_music(host: &mut Host, data: face::music::Data) {
    panels(host, |bar| bar.view.music.set(data.clone(), bar.cx.motion.now));
}
fn put_loudness(host: &mut Host, now: Option<face::music::Loudness>) {
    panels(host, |bar| bar.view.music.loudness(now.clone()));
}
fn put_news(host: &mut Host, data: face::news::Data) {
    panels(host, |bar| bar.view.github(data.clone()));
}
/// Limity razem z tutejszym czasem, od którego liczy się ich odnowienie.
pub fn timed(data: face::limits::Data) -> face::limits::Data {
    let now = seconds();
    face::limits::Data { offset: offset(now) as i32, shift: shift(now), now: now as u64, ..data }
}
fn put_limits(host: &mut Host, data: face::limits::Data) {
    let data = timed(data);
    panels(host, |bar| bar.view.limit(data.clone()));
}
fn put_openbot(host: &mut Host, bot: Option<face::openbot::Bot>) {
    panels(host, |bar| bar.view.agents(bot.clone()));
}
fn put_unread(host: &mut Host, unread: Vec<String>) {
    panels(host, |bar| bar.view.openbot.unread(unread.clone()));
}
fn put_about(host: &mut Host, about: Option<String>) {
    panels(host, |bar| bar.view.openbot.talking(about.clone()));
}
fn put_sign(host: &mut Host, sign: face::bell::Sign) {
    panels(host, |bar| bar.view.bell.set(sign.clone()));
}
fn put_gauges(host: &mut Host, shown: face::meters::Shown) {
    panels(host, |bar| bar.view.meters.show(shown.clone()));
}

fn parse<T: DeserializeOwned>(event: &str, text: &str) -> Option<T> {
    serde_json::from_str(text).inspect_err(|e| eprintln!("pasek: {event}: {}", plain(e))).ok()
}

/// Odpowiedź programu w typie widoku.
pub fn to<T: DeserializeOwned>(from: &impl Serialize) -> Option<T> {
    serde_json::to_value(from).and_then(serde_json::from_value).inspect_err(|e| eprintln!("pasek: {}", plain(e))).ok()
}

/// Opis błędu bez przytoczonej treści: mogłaby to być nazwa kalendarza albo czyjaś wiadomość.
pub fn plain(e: &serde_json::Error) -> String {
    e.to_string().split('"').next().unwrap_or_default().trim_end().to_owned()
}

fn mark(app: &AppHandle, event: &'static str) -> u32 {
    let bars = app.state::<Bars>();
    let mut heard = bars.heard.lock().unwrap();
    let count = heard.entry(event).or_default();
    *count += 1;
    *count
}

pub fn hear<T: DeserializeOwned + Send + 'static>(app: &AppHandle, event: &'static str, put: fn(&mut Host, T)) {
    let owner = app.clone();
    app.listen_any(event, move |news| {
        if let Some(news) = parse(event, news.payload()) {
            mark(&owner, event);
            faces::post(&owner, move |host| put(host, news));
        }
    });
}

pub fn give<T: DeserializeOwned + Send + 'static>(app: &AppHandle, from: &impl Serialize, put: fn(&mut Host, T)) {
    if let Some(news) = to(from) {
        faces::post(app, move |host| put(host, news));
    }
}

/// Pierwsza odpowiedź na pytanie. Zdarzenie, które przyszło w jego trakcie, jest nowsze.
pub async fn first<T: DeserializeOwned + Send + 'static, R: Serialize>(app: &AppHandle, event: &'static str, ask: impl Future<Output = R>, put: fn(&mut Host, T)) {
    let count = |app: &AppHandle| app.state::<Bars>().heard.lock().unwrap().get(event).copied();
    let before = count(app);
    let answer = ask.await;
    if count(app) == before {
        give(app, &answer, put);
    }
}

/// Twarze agentów. Odczytane wcześniej obrazki zostają, więc dekodujemy tylko nowe.
pub async fn portraits(app: AppHandle) {
    let looks = to::<Value>(&openbot::faces::openbot_faces(app.clone()).await);
    let work = move || {
        let looks = looks?;
        let before = faces::ask(&app, |_| face::openbot::faces::now())?;
        let album = before.read(&looks);
        faces::post(&app, move |host| {
            face::openbot::faces::show(album);
            panels(host, |_| {});
        });
        Some(())
    };
    let _ = spawn_blocking(work).await;
}

/// Dzisiejsze wydarzenia dla dymka zegara. Bez połączonego kalendarza o nic nie pytamy.
async fn dates(app: AppHandle) {
    let on = app.state::<Store>().peek(|config| config.calendars.iter().any(|entry| entry.on));
    let (from, to) = today(seconds());
    let found = if on { calendars::calendar_events(app.clone(), from as f64, to as f64).await.unwrap_or_default() } else { Vec::new() };
    let mut list: Vec<_> = found.iter().filter_map(|event| event.when()).filter(|(start, end, ..)| *start < to && (*end > from || *start >= from)).collect();
    list.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0)));
    let dates: Vec<_> = list.into_iter().map(|(start, _, whole, title)| panel::Date { start: start * 1000, whole, title }).collect();
    faces::post(&app, move |host| panels(host, |bar| bar.view.dates(dates.clone())));
}

/* ---- czas ---- */

fn seconds() -> i64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |since| since.as_secs() as i64)
}

/// O ile minut zegar tego komputera wyprzedza wtedy UTC.
pub fn offset(at: i64) -> i64 {
    (calendar::here(at) - at) / 60
}
/// To samo dla chwili w milisekundach: latem godzina jest inna niż zimą.
pub fn zone(ms: i64) -> i64 {
    offset(ms.div_euclid(1000))
}

/// Najbliższa zmiana czasu w ciągu dwóch tygodni; dalej limity nie sięgają.
fn shift(now: i64) -> Option<(u64, i32)> {
    let (mut low, mut high) = (now, now + 14 * 86_400);
    let before = offset(low);
    let after = offset(high);
    if after == before {
        return None;
    }
    while high - low > 1 {
        let middle = low + (high - low) / 2;
        *(if offset(middle) == before { &mut low } else { &mut high }) = middle;
    }
    Some((high as u64, after as i32))
}

pub fn clock() -> (i64, i64) {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
    (since.as_millis() as i64, offset(since.as_secs() as i64))
}

/// Chwila, w której na tutejszym zegarze jest `wall`, czyli sekundy od 1970 roku bez strefy.
pub fn moment(wall: i64) -> i64 {
    let near = wall - offset(wall) * 60;
    wall - offset(near) * 60
}

/// Początek dzisiejszego dnia i następnego. Doba miewa 23 albo 25 godzin.
fn today(now: i64) -> (i64, i64) {
    let day = calendar::here(now).div_euclid(86_400);
    (moment(day * 86_400), moment((day + 1) * 86_400))
}

/* ---- obrazki ---- */

/// Wczytuje obrazek, o który pyta widok.
fn fetch(app: &AppHandle, key: Key) {
    let app = app.clone();
    spawn(async move {
        let picture = match &key {
            Key::Icon(target) => icon(app.clone(), target.clone()).await.ok().and_then(|uri| Picture::decode(&shell::from_data_uri(&uri), 128)),
            Key::Cover(id) => music::music_cover(app.clone(), id.clone()).await.and_then(|uri| Picture::decode(&shell::from_data_uri(&uri), 640)),
            Key::Face(address) => portrait(address.clone()).await,
            Key::Own(name) => own(&app, name).await.and_then(|uri| Picture::decode(&shell::from_data_uri(&uri), 256)),
        };
        faces::post(&app, move |host| {
            album::put(key, picture);
            host.redress();
        });
    });
}

/// Obrazek wybrany przez człowieka na Start albo jako znak asystenta. Numer na końcu nazwy zmienia się z każdym nowym.
async fn own(app: &AppHandle, name: &str) -> Option<String> {
    match name.split(' ').collect::<Vec<_>>()[..] {
        ["start", ..] => start_icon::start_picture(app.clone()).await,
        ["agent", mark, ..] => agent_sign::agent_picture(app.clone(), serde_json::from_value(mark.into()).ok()?).await,
        _ => None,
    }
}

/// Zdjęcie konta z GitHuba. Z żadnego innego miejsca obrazków nie bierzemy.
async fn portrait(address: String) -> Option<Picture> {
    if !is_portrait(&address) {
        return None;
    }
    spawn_blocking(move || {
        let bytes = install::fetch(&address, Duration::from_secs(20), &|_| {}).inspect_err(|e| eprintln!("zdjęcie konta: {e}")).ok()?;
        // Zdjęcia kont są małe, a obrazki z opisów bywają na całą szerokość okna.
        Picture::decode(&bytes, if address.starts_with("https://avatars.") { 128 } else { 1600 })
    })
    .await
    .ok()
    .flatten()
}

fn is_portrait(address: &str) -> bool {
    let host = address.strip_prefix("https://").and_then(|rest| rest.split(['/', '?', '#', ':']).next()).unwrap_or_default();
    let plain = host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-')); // ukośnik w drugą stronę Windows też uznaje za koniec adresu
    plain && (host.ends_with(".githubusercontent.com") || host == "github.githubassets.com")
}

/* ---- prośby ---- */

fn order(app: &AppHandle, order: Order) {
    let _ = app.state::<Bars>().orders.lock().unwrap().send(order);
}

/// Wykonuje prośby okien i pilnuje tego, co pasek ma dostawać co jakiś czas.
struct Clerk {
    app: AppHandle,
    /// Paski, na których widać zegary.
    measuring: HashSet<String>,
    measured: Instant,
    forecast: Instant,
    pause: Duration,
    /// Pytanie o prognozę jest w drodze; `true`, gdy tymczasem poproszono o nią jeszcze raz.
    asking: Option<bool>,
}

impl Clerk {
    fn run(mut self, inbox: Receiver<Order>) {
        loop {
            let next = [Some(self.forecast), (!self.measuring.is_empty()).then_some(self.measured + MEASURE)].into_iter().flatten().min().unwrap();
            match inbox.recv_timeout(next.saturating_duration_since(Instant::now())) {
                Ok(Order::Panel(label, act)) => self.panel(label, act),
                Ok(Order::Dock(label, act)) => self.dock(label, act),
                Ok(Order::Weather) => self.weather(),
                Ok(Order::Forecast(news)) => self.forecast(news),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            let now = Instant::now();
            if !self.measuring.is_empty() && self.measured + MEASURE <= now {
                self.measure();
            }
            if self.forecast <= now {
                self.weather();
            }
        }
    }

    /// Dłuższa praca, na którą następna prośba nie czeka.
    fn away<F: Future<Output = ()> + Send + 'static>(&self, work: impl FnOnce(AppHandle) -> F) {
        spawn(work(self.app.clone()));
    }

    fn panel(&mut self, label: String, act: panel::Act) {
        use panel::Act::*;
        let app = self.app.clone();
        let Some(pane) = Pane::of(&app, &label) else { return };
        match act {
            Click { target, area } => self.away(|_| click_app(pane, target, area.into())),
            Hover { target, area } => preview::hover_app(pane, target, area.into()),
            AppMenu(target) => self.menu(app_menu(pane, Some(target), None)),
            Menu => self.menu(show_menu(pane, None)),
            Popup { name, area, about } => {
                let Ok(popup) = serde_json::from_value(name.into()) else { return };
                self.reply("okienko", open_popup(pane, popup, Some(area.into()), about));
            }
            System(action) => system(action.into()),
            Storage => self.reply("dysk", launch(pane, "ms-settings:storagesense".into())), // bez tłumaczenia
            Turn(by) => self.away(|app| async move {
                if let Err(e) = quick::quick_set(app.clone(), quick::Change::Turn { by: by as i8 }).await {
                    eprintln!("głośność: {e}");
                }
                faces::post(&app, move |host| {
                    host.with::<panel::Panel, _>(&label, |bar| bar.view.turned());
                });
            }),
            Music(act) => self.away(|app| music(app, pane, act)),
            Assistant => self.reply("asystent", agent::toggle_assistant(pane)), // bez tłumaczenia
            Stop => self.away(agent::agent_stop),
            Measure(on) => {
                if !on {
                    self.measuring.remove(&label);
                } else if self.measuring.insert(label) {
                    self.measure();
                }
            }
            Day => self.away(dates),
            Keep(text) => self.keep(label, text),
            Shape(..) => {} // zrobione od razu, w `open_panel`
        }
    }

    fn dock(&mut self, label: String, act: shelf::Act) {
        use shelf::Act::*;
        let app = self.app.clone();
        let Some(pane) = Pane::of(&app, &label) else { return };
        let say = |app: &AppHandle, tell: Box<dyn FnOnce(&mut Shelf) + Send>| {
            let label = label.clone();
            faces::post(app, move |host| {
                host.with::<shelf::Dock, _>(&label, tell);
            });
        };
        match act {
            Size(size) => {
                app.state::<Dock>().size.lock().unwrap().insert(label, (size.w.into(), size.h.into()));
            }
            Icon(target) => self.away(|app| async move {
                let picture = icon(app.clone(), target.clone()).await.ok().and_then(|uri| Picture::decode(&shell::from_data_uri(&uri), 256));
                faces::post(&app, move |host| {
                    host.with::<shelf::Dock, _>(&label, |dock| dock.view.icon(&target, picture, &mut dock.cx));
                });
            }),
            Launch(target) => self.away(|app| async move {
                if let Err(reason) = launch(pane, target.clone()).await {
                    faces::post(&app, move |host| {
                        host.with::<shelf::Dock, _>(&label, |dock| dock.view.refused(&target, &reason, &mut dock.cx));
                    });
                }
            }),
            Click { target, area } => self.away(|_| click_app(pane, target, area.into())),
            Hover { target, area } => preview::hover_app(pane, target, area.into()),
            Menu(target) => self.menu(show_menu(pane, target)),
            AppMenu { target, item } => self.menu(app_menu(pane, Some(target), item)),
            BinMenu => self.menu(trash::trash_menu(pane)),
            Picker => self.reply("okienko", open_popup(pane, crate::Popup::Picker, None, None)),
            Add { paths, index } => self.away(|app| async move {
                let done = add_paths(app.clone(), paths.into_iter().map(PathBuf::from).collect(), Some(index)).await;
                faces::post(&app, move |host| {
                    host.with::<shelf::Dock, _>(&label, |dock| dock.view.added(done, &mut dock.cx));
                });
            }),
            Trash(paths) => self.away(|app| async move {
                let done = trash::trash_take(pane, paths).await.map(|done| to::<shelf::Taken>(&done).unwrap_or_default());
                faces::post(&app, move |host| {
                    host.with::<shelf::Dock, _>(&label, |dock| dock.view.taken(done, &mut dock.cx));
                });
            }),
            // Te trzy po kolei: ustawienie nowej ikony na miejscu ma przyjść po jej przypięciu.
            Unpin(item) => {
                let target = item.target.clone();
                if let Err(reason) = toggle_app(app.clone(), pin(item)) {
                    say(&app, Box::new(move |dock| dock.view.kept(&target, reason, &mut dock.cx)));
                }
            }
            Pin { item, order } => {
                if let Err(reason) = toggle_app(app.clone(), pin(item)).and_then(|_| reorder(app.clone(), order)) {
                    say(&app, Box::new(move |dock| dock.view.problem(reason, &mut dock.cx)));
                }
            }
            Order(order) => {
                if let Err(reason) = reorder(app.clone(), order) {
                    say(&app, Box::new(move |dock| dock.view.problem(reason, &mut dock.cx)));
                }
            }
        }
    }

    fn reply(&self, what: &'static str, work: impl Future<Output = Result<(), String>> + Send + 'static) {
        spawn(async move {
            if let Err(e) = work.await {
                eprintln!("{what}: {e}");
            }
        });
    }

    /// Menu wraca dopiero po zamknięciu, więc dostaje własny wątek.
    fn menu(&mut self, work: impl Future<Output = Result<(), String>> + Send + 'static) {
        thread::spawn(move || {
            if let Err(e) = block_on(work) {
                eprintln!("menu: {e}");
            }
        });
    }

    fn measure(&mut self) {
        self.measured = Instant::now();
        self.away(|app| async move {
            if let Some(load) = load::load_state(app.clone()).await.ok().and_then(|load| to::<face::meters::Load>(&load)) {
                faces::post(&app, move |host| panels(host, |bar| bar.view.meters.set(load.clone())));
            }
        });
    }

    /// Pyta o prognozę. Bez sieci odpowiedź potrafi iść pół minuty, a kliknięcia nie mogą na nią czekać.
    fn weather(&mut self) {
        self.forecast = Instant::now() + FORECAST;
        if self.asking.is_some() {
            self.asking = Some(true);
            return;
        }
        self.asking = Some(false);
        self.away(|app| async move {
            let news = weather(app.clone()).await.and_then(|news| to(&news).ok_or_else(String::new));
            order(&app, Order::Forecast(news));
        });
    }

    /// Gdy się nie uda, zostaje ostatnia, a my próbujemy coraz rzadziej.
    fn forecast(&mut self, news: Result<face::sky::Weather, String>) {
        if self.asking.take() == Some(true) {
            return self.weather(); // ta jest już o starym miejscu
        }
        if news.is_err() {
            self.forecast = Instant::now() + self.pause;
            self.pause = (self.pause * 3).min(LONGEST);
        } else {
            self.pause = AGAIN;
        }
        if let Ok(news) = &news {
            popups::weathered(&self.app, news);
        }
        faces::post(&self.app, move |host| panels(host, |bar| bar.view.weather(news.clone())));
    }

    fn keep(&self, label: String, text: String) {
        let bars = self.app.state::<Bars>();
        let mut kept = bars.kept.lock().unwrap();
        kept.insert(label, text);
        let to = self.app.state::<Store>().folder().join(KEPT);
        let draft = to.with_extension("tmp");
        if let Err(e) = serde_json::to_vec(&*kept).map_err(Into::into).and_then(|text| fs::write(&draft, text)).and_then(|_| fs::rename(&draft, &to)) {
            eprintln!("szerokości paska: {e}");
        }
    }
}

fn pin(item: shelf::Item) -> Item {
    Item { name: item.name, target: item.target }
}

async fn music(app: AppHandle, pane: Pane, act: face::music::Act) {
    use face::music::Act;
    match act {
        Act::Open => {}
        // Gdy samo włączenie się nie uda, okienko muzyki pokaże, co można zrobić.
        Act::Start => {
            if music::music_play(app.clone()).await.is_err() {
                let label = pane.label().to_owned();
                let find = move || faces::ask(&app, move |host| host.with::<panel::Panel, _>(&label, |bar| bar.cx.place("music")).flatten()).flatten();
                let area = spawn_blocking(find).await.ok().flatten();
                if let Err(e) = open_popup(pane, Popup::Music, area.map(Into::into), None).await {
                    eprintln!("muzyka: {e}");
                }
            }
        }
        Act::Press { id, press } => {
            let Ok(what) = serde_json::from_value(press.into()) else { return };
            if let Err(reason) = music::music_press(app.clone(), id, what, None, None, None).await {
                let label = pane.label().to_owned();
                faces::post(&app, move |host| {
                    host.with::<panel::Panel, _>(&label, |bar| bar.view.music.failed(press, reason));
                });
            }
        }
        Act::Turn { id, by } => {
            if let Err(e) = music::loudness::music_turn(app.clone(), id, by as i8).await {
                eprintln!("głośność odtwarzacza: {e}");
            }
            let (owner, label) = (app.clone(), pane.label().to_owned());
            faces::post(&app, move |host| {
                if let Some(next) = host.with::<panel::Panel, _>(&label, |bar| bar.view.music.turned()).flatten() {
                    order(&owner, Order::Panel(label, panel::Act::Music(next)));
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portraits_come_only_from_github() {
        assert!(is_portrait("https://avatars.githubusercontent.com/u/1?v=4") && is_portrait("https://github.githubassets.com/a.png"));
        for strange in ["http://avatars.githubusercontent.com/u/1", "https://githubusercontent.com.example.com/a", "https://example.com/.githubusercontent.com", "https://evilgithubusercontent.com/a", "https://a@example.com#.githubusercontent.com", "https://example.com\\.githubusercontent.com/a", ""] {
            assert!(!is_portrait(strange), "{strange}");
        }
    }

    #[test]
    fn a_mistake_is_told_without_what_was_said() {
        let wrong = serde_json::from_str::<Vec<u8>>(r#"["Urodziny mamy"]"#).unwrap_err();
        assert_eq!(plain(&wrong), "invalid type: string");
    }

    #[test]
    fn a_day_starts_at_midnight_of_this_clock() {
        let now = seconds();
        let (from, to) = today(now);
        assert!(from <= now && now < to && (82_800..=90_000).contains(&(to - from)));
        assert_eq!(calendar::here(from).rem_euclid(86_400), 0);
        if let Some((at, minutes)) = shift(now) {
            assert!(offset(at as i64) == i64::from(minutes) && offset(at as i64 - 1) != i64::from(minutes));
        }
    }
}
