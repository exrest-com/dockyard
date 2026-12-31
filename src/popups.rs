//! Okienka nad paskiem, które rysujemy sami (`face::popup`). Tu dostają od programu dane, a program od nich prośby, tak samo jak pasek
//! w `bars`. Okno powstaje przy pierwszym otwarciu i zostaje: schowane nie trzyma żadnego obrazu, więc nie ma po co go oddawać.

use crate::{
    agent,
    bars::{self, first, hear, to},
    calendars, center,
    config::{Item, Store},
    dock::Dock,
    entry_menu, faces, find_files, find_place, github_window, groups, install, large_icon, launchpad as board, limits, list_apps, load, music, my_location, notices, open_from_popup, open_popup, openbot,
    pane::Pane,
    pill, pins, popup_spot, power, quick, recent_files, set_place, shell, show_place, system, tip, toggle_app, tray, turn_off, user, weather, win, Popup, PopupTurn, Reply,
};
use canvas::{
    gfx::Picture,
    host::{Host, Spec},
    stage::{Cx, Stage, View},
};
use face::{
    calendar as days,
    find::{self, App},
    github,
    launchpad, limits::card as limit, music::card as player, notices as notes,
    openbot::{card as crew, notice},
    picker,
    popup::Popup as Card,
    quick as control, search,
    sky::{self, Kind},
    start, tray as icons, weather as forecast, Tell,
};
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::Value;
use std::{
    collections::HashMap,
    future::Future,
    rc::Rc,
    sync::{
        mpsc::{channel, Receiver, Sender},
        Mutex,
    },
    thread,
};
use tauri::{async_runtime::{block_on, spawn, spawn_blocking}, AppHandle, Listener, Manager};
use windows::Win32::Foundation::{HWND, RECT};

/// O co prosi okienko.
pub enum Order {
    Start(start::Act),
    Search(find::Act),
    Picker(picker::Act),
    Launchpad(launchpad::Act),
    Weather(forecast::Act),
    Calendar(days::Act),
    Tray(icons::Act),
    Notices(notes::Act),
    Quick(control::Act),
    Music(player::Act),
    Limits(limit::Act),
    Openbot(crew::Act),
    /// Karteczka od agenta, nie okienko.
    Notice(notice::Act),
    /// Okna asystenta.
    Assistant(face::assistant::Act),
    Island(face::assistant::island::Act),
}

/// To, od czego zależy żywe tło pod treścią.
#[derive(Clone, Copy, Default)]
struct Mood {
    sky: Option<(Kind, bool)>,
    playing: bool,
}

pub struct Popups {
    orders: Mutex<Sender<Order>>,
    mood: Mutex<Mood>,
    /// Ikony z zasobnika już zamienione na obrazy: pokazują się te same raz za razem.
    pictures: Mutex<HashMap<String, Picture>>,
    /// Niewysłane wiadomości do agentów na czas robienia okienka od nowa. Tylko w pamięci.
    drafts: Mutex<HashMap<String, String>>,
}

/// To samo na widoku każdego z nich, bo każdy jest innego typu.
macro_rules! on {
    ($host:expr, $popup:expr, |$stage:ident| $work:expr) => {{
        let label = $popup.shape().0;
        match $popup {
            Popup::Start => $host.with::<start::Start, _>(label, |$stage| $work),
            Popup::Search => $host.with::<search::Search, _>(label, |$stage| $work),
            Popup::Picker => $host.with::<picker::Picker, _>(label, |$stage| $work),
            Popup::Launchpad => $host.with::<launchpad::Launchpad, _>(label, |$stage| $work),
            Popup::Weather => $host.with::<forecast::Card, _>(label, |$stage| $work),
            Popup::Calendar => $host.with::<days::Card, _>(label, |$stage| $work),
            Popup::Tray => $host.with::<icons::Card, _>(label, |$stage| $work),
            Popup::Notices => $host.with::<notes::Card, _>(label, |$stage| $work),
            Popup::Quick => $host.with::<control::Quick, _>(label, |$stage| $work),
            Popup::Music => $host.with::<player::Card, _>(label, |$stage| $work),
            Popup::Limits => $host.with::<limit::Card, _>(label, |$stage| $work),
            Popup::Openbot => $host.with::<crew::Card, _>(label, |$stage| $work),
            Popup::Github => $host.with::<github::GitHub, _>(label, |$stage| $work),
        }
    }};
}

pub fn start(app: &AppHandle) {
    let (inbox, owner) = (listen(app), app.clone());
    // Jeden wątek, bo prośby mają się wykonać w tej kolejności, w której padły; dłuższe odchodzą na bok.
    thread::spawn(move || inbox.into_iter().for_each(|order| take(&owner, order)));
}

/// Okienka dostają dane, a to, o co proszą, trafia tutaj.
pub fn listen(app: &AppHandle) -> Receiver<Order> {
    let (orders, inbox) = channel();
    app.manage(Popups { orders: Mutex::new(orders), mood: Mutex::default(), pictures: Mutex::default(), drafts: Mutex::default() });
    let owner = app.clone();
    app.listen_any("place", move |_| say(&owner, Popup::Weather, |card: &mut Stage<forecast::Card>| card.view.changed(&mut card.cx)));
    let owner = app.clone();
    app.listen_any("tray", move |_| {
        // Ikony potrafią mrugać kilka razy na sekundę, a zamknięte okienko i tak zapyta o nie przy otwarciu.
        if is_open(&owner, Popup::Tray) {
            order(&owner, Order::Tray(icons::Act::Icons));
        }
    });
    private(app, "calendars", put_calendars);
    private(app, "notices", put_notices);
    hear(app, "items", put_items);
    hear(app, "launchpad-grid", |host, grid| put(host, Popup::Launchpad, |card: &mut Stage<launchpad::Launchpad>| card.view.grid(grid, &mut card.cx)));
    hear(app, "gauges", |host, shown| put(host, Popup::Tray, |card: &mut Stage<icons::Card>| card.view.show(shown, &mut card.cx)));
    hear(app, "parts", put_parts);
    hear(app, "sound", |host, now| put(host, Popup::Quick, |card: &mut Stage<control::Quick>| card.view.sound(now, card.cx.motion.now)));
    hear(app, "network", |host, now| put(host, Popup::Quick, |card: &mut Stage<control::Quick>| card.view.network(now)));
    hear(app, "bluetooth", |host, now| put(host, Popup::Quick, |card: &mut Stage<control::Quick>| card.view.bluetooth(now)));
    hear(app, "screens", |host, now| put(host, Popup::Quick, |card: &mut Stage<control::Quick>| card.view.screens(now, card.cx.motion.now)));
    hear(app, "status", |host, now: Power| put(host, Popup::Quick, |card: &mut Stage<control::Quick>| card.view.battery(now.battery, now.charging)));
    hear(app, "music", put_music);
    hear(app, "music-volume", put_loudness);
    hear(app, "music-modes", put_modes);
    hear(app, "limits", put_limits);
    hear(app, "install", put_programs);
    hear(app, "openbot", put_openbot);
    hear(app, "openbot-unread", put_unread);
    private(app, "openbot-chats", put_chats);
    hear(app, "openbot-talk", |host, agent: String| put(host, Popup::Openbot, |card: &mut Stage<crew::Card>| card.view.changed(&agent)));
    let owner = app.clone();
    app.listen_any("music", move |event| {
        let playing = serde_json::from_str::<face::music::Data>(event.payload()).is_ok_and(|data| data.track.is_some_and(|track| track.playing));
        mood(&owner, |mood| mood.playing = playing);
    });
    inbox
}

/// Jaka jest pogoda za oknem, dla żywego tła.
pub fn weathered(app: &AppHandle, news: &sky::Weather) {
    let now = news.data.as_ref().map(|data| face::life::sky_of(data.current.weather_code, data.current.is_day != 0));
    mood(app, |mood| mood.sky = now.or(mood.sky));
}

fn mood(app: &AppHandle, change: impl FnOnce(&mut Mood)) {
    let mood = {
        let popups = app.state::<Popups>();
        let mut mood = popups.mood.lock().unwrap();
        change(&mut mood);
        *mood
    };
    if let Some(popup) = opened(app) {
        faces::post(app, move |host| {
            on!(host, popup, |stage| suit(stage.view.frame(), mood));
        });
    }
}

fn suit(frame: &mut face::popup::Frame, mood: Mood) {
    frame.play(mood.playing);
    if mood.sky.is_some() {
        frame.sky(mood.sky);
    }
}

/* ---- okna ---- */

fn opened(app: &AppHandle) -> Option<Popup> {
    *app.state::<Dock>().popup.lock().unwrap()
}

fn is_open(app: &AppHandle, popup: Popup) -> bool {
    opened(app) == Some(popup)
}

/// Robi ukryte okno; to, które już jest, zostaje.
fn make(app: &AppHandle, popup: Popup) -> Option<HWND> {
    let (label, title, _) = popup.shape();
    // Zabiera klawiaturę, bo w okienku się pisze i chodzi po nim klawiszami.
    let spec = Spec { quiet: false, ..Spec::overlay(label, title, RECT { right: 400, bottom: 400, ..Default::default() }) };
    fn tell<A: 'static>(app: &AppHandle, order_of: fn(A) -> Order) -> Tell<A> {
        let app = app.clone();
        Rc::new(move |act| order(&app, order_of(act)))
    }
    let owner = app.clone();
    match popup {
        Popup::Start => faces::open(app, spec, move || start::Start::new(tell(&owner, Order::Start))),
        Popup::Search => faces::open(app, spec, move || search::Search::new(tell(&owner, Order::Search))),
        Popup::Picker => faces::open(app, spec, move || picker::Picker::new(tell(&owner, Order::Picker))),
        Popup::Launchpad => faces::open(app, spec, move || launchpad::Launchpad::new(tell(&owner, Order::Launchpad))),
        Popup::Weather => faces::open(app, spec, move || forecast::Card::new(tell(&owner, Order::Weather))),
        Popup::Calendar => faces::open(app, spec, move || days::Card::new(tell(&owner, Order::Calendar), bars::clock).zone(bars::zone)),
        Popup::Tray => faces::open(app, spec, move || icons::Card::new(tell(&owner, Order::Tray))),
        Popup::Notices => faces::open(app, spec, move || notes::Card::new(tell(&owner, Order::Notices), bars::clock).zone(bars::zone)),
        Popup::Quick => faces::open(app, spec, move || control::Quick::new(tell(&owner, Order::Quick))),
        Popup::Music => faces::open(app, spec, move || player::Card::new(tell(&owner, Order::Music))),
        Popup::Limits => faces::open(app, spec, move || limit::Card::new(tell(&owner, Order::Limits))),
        Popup::Openbot => faces::open(app, spec, move || {
            let drafts = std::mem::take(&mut *owner.state::<Popups>().drafts.lock().unwrap());
            crew::Card::new(tell(&owner, Order::Openbot)).with(drafts)
        }),
        Popup::Github => faces::open(app, spec, move || github_window::card(&owner)),
    }
}

/// Menu, które otwiera klawisz Windows.
pub fn menu(app: &AppHandle) -> Popup {
    if board::is_on(app) { Popup::Launchpad } else { Popup::Start }
}

/// To menu ma stać otworem od razu, z programami i ikonami, więc czeka gotowe. Woła się po starcie i po zmianie stylu.
pub fn prepare(app: &AppHandle) {
    let popup = menu(app);
    if popup.native().is_some_and(|(part, _)| !center::is_on(app, part)) {
        return; // otworzy się menu Windows
    }
    away(app, move |app| async move {
        let (Some(hwnd), Some((_, place))) = (make(&app, popup), popup_spot(&app, popup, None, None, false)) else { return };
        let (raw, apps) = (hwnd.0 as isize, programs(false).await);
        let state = to::<launchpad::State>(&board::launchpad_state(app.clone()));
        let (Ok(apps), owner) = (apps, app.clone()) else { return }; // przy otwarciu zapyta jeszcze raz i wtedy powie o kłopocie
        faces::post(&app, move |host| {
            if is_open(&owner, popup) {
                return;
            }
            win::place(HWND(raw as _), &place);
            if popup == Popup::Start {
                put(host, popup, |card: &mut Stage<start::Start>| card.view.apps(apps, &mut card.cx));
            } else {
                host.rehearse(popup.shape().0); // najpierw rozmiar, od którego zależy siatka
                put(host, popup, |card: &mut Stage<launchpad::Launchpad>| {
                    card.view.apps(Ok(apps), &mut card.cx);
                    card.view.state(state.ok_or_else(String::new), &mut card.cx);
                });
            }
            host.rehearse(popup.shape().0);
        });
    });
}

/// Po zmianie języka: schowane okienka powstaną od nowa, z nowymi słowami.
pub fn renew(app: &AppHandle) {
    // Pod blokadą, żeby nie zamknąć okienka, które ktoś właśnie otwiera.
    let turn = app.state::<PopupTurn>();
    let _turn = turn.0.lock().unwrap();
    let now = opened(app);
    if now != Some(Popup::Openbot) {
        let drafts = faces::ask(app, |host| host.with::<crew::Card, _>(Popup::Openbot.shape().0, |card| card.view.drafts())).flatten();
        app.state::<Popups>().drafts.lock().unwrap().extend(drafts.unwrap_or_default());
    }
    Popup::ALL.into_iter().filter(|popup| Some(*popup) != now).for_each(|popup| faces::close(app, popup.shape().0));
    prepare(app);
}

/// Otwiera okienko w tym miejscu, z zapasem na cień. Klawiaturę daje mu dopiero ten, kto woła.
pub fn open(app: &AppHandle, popup: Popup, place: RECT, seed: Option<pill::Seed>) -> Option<HWND> {
    let raw = make(app, popup)?.0 as isize;
    let mood = *app.state::<Popups>().mood.lock().unwrap();
    let seed: Option<face::popup::Seed> = seed.as_ref().and_then(to);
    let title = popup.shape().1;
    match popup {
        Popup::Tray => {
            bars::give(app, &center::state(app), put_parts);
            bars::give(app, &load::gauges_state(app.clone()), |host, shown| put(host, Popup::Tray, |card: &mut Stage<icons::Card>| card.view.show(shown, &mut card.cx)));
        }
        Popup::Music => {
            let dismissed = app.state::<Store>().peek(|config| config.music.told);
            say(app, popup, move |card: &mut Stage<player::Card>| card.view.dismiss(dismissed));
        }
        Popup::Openbot => {
            bars::give(app, &openbot::openbot_state(app.clone()), put_openbot);
            away(app, |app| async move {
                first(&app, "openbot-unread", openbot::talks::openbot_unread(app.clone()), put_unread).await;
                if let Some(now) = hidden(&openbot::chats::openbot_chats(app.clone()).await) {
                    faces::post(&app, move |host| put_chats(host, now));
                }
            });
        }
        _ => {}
    }
    faces::ask(app, move |host| {
        let hwnd = HWND(raw as _);
        win::set_title(hwnd, title); // język mógł się zmienić
        // Na monitorze o innej skali Windows sam zmienia rozmiar przenoszonego okna, stąd drugi raz.
        win::place(hwnd, &place);
        win::place(hwnd, &place);
        if let (Popup::Search, Some(seed)) = (popup, &seed) {
            put(host, popup, |card: &mut Stage<search::Search>| card.view.seed(seed.clone()));
        }
        on!(host, popup, |stage| {
            suit(stage.view.frame(), mood);
            enter(&mut stage.view, seed, &mut stage.cx);
        });
        host.show(popup.shape().0, true);
    })?;
    Some(HWND(raw as _))
}

fn enter(view: &mut impl Card, seed: Option<face::popup::Seed>, cx: &mut Cx) {
    view.frame().open(seed, cx);
    view.opened(cx);
}

fn leave(view: &mut impl Card, cx: &mut Cx) {
    view.frame().close(cx);
    view.closed(cx);
}

/// Okienko zaczyna znikać. Samo okno schowa `put_away`.
pub fn close(app: &AppHandle, popup: Popup) {
    tip::hide(app);
    faces::post(app, move |host| {
        on!(host, popup, |stage| leave(&mut stage.view, &mut stage.cx));
    });
}

/// Chowa okno, jeśli nadal jest zamknięte.
pub fn put_away(app: &AppHandle, popup: Popup) {
    // Pod blokadą, żeby nie schować okienka, które właśnie ktoś otworzył ponownie.
    let turn = app.state::<PopupTurn>();
    let _turn = turn.0.lock().unwrap();
    if !is_open(app, popup) {
        faces::post(app, move |host| host.show(popup.shape().0, false));
    }
}

/* ---- dane ---- */

fn put<V: View>(host: &mut Host, popup: Popup, work: impl FnOnce(&mut Stage<V>)) {
    host.with::<V, _>(popup.shape().0, work);
}

fn say<V: View>(app: &AppHandle, popup: Popup, work: impl FnOnce(&mut Stage<V>) + Send + 'static) {
    faces::post(app, move |host| put(host, popup, work));
}

/// Treść powiadomień i kalendarzy nie może trafić do dziennika, a opis błędu potrafi ją przytoczyć.
fn private<T: DeserializeOwned + Send + 'static>(app: &AppHandle, event: &'static str, put: fn(&mut Host, T)) {
    let owner = app.clone();
    app.listen_any(event, move |news| match serde_json::from_str(news.payload()) {
        Ok(news) => faces::post(&owner, move |host| put(host, news)),
        Err(_) => eprintln!("okienko: niezrozumiałe {event}"),
    });
}

fn hidden<T: DeserializeOwned>(from: &impl serde::Serialize) -> Option<T> {
    serde_json::to_value(from).and_then(serde_json::from_value).ok()
}

#[derive(Deserialize)]
struct Joined {
    calendars: Vec<days::Calendar>,
}

#[derive(Deserialize)]
struct Outside {
    meters: bool,
}

#[derive(Deserialize)]
struct Power {
    #[serde(default)]
    battery: Option<u8>,
    #[serde(default)]
    charging: bool,
}

fn put_items(host: &mut Host, now: Vec<face::dock::Pin>) {
    put(host, Popup::Picker, |card: &mut Stage<picker::Picker>| card.view.items(&now, &mut card.cx));
}
fn put_calendars(host: &mut Host, now: Joined) {
    put(host, Popup::Calendar, |card: &mut Stage<days::Card>| card.view.set(now.calendars, &mut card.cx));
}
fn put_notices(host: &mut Host, now: notes::News) {
    put(host, Popup::Notices, |card: &mut Stage<notes::Card>| card.view.set(now, &mut card.cx));
}
fn put_parts(host: &mut Host, now: Outside) {
    put(host, Popup::Tray, |card: &mut Stage<icons::Card>| card.view.parts(now.meters, &mut card.cx));
}
fn put_music(host: &mut Host, now: face::music::Data) {
    put(host, Popup::Music, |card: &mut Stage<player::Card>| card.view.set(now, card.cx.motion.now));
}
fn put_loudness(host: &mut Host, now: Option<face::music::Loudness>) {
    put(host, Popup::Music, |card: &mut Stage<player::Card>| card.view.loudness(now, card.cx.motion.now));
}
fn put_modes(host: &mut Host, now: Option<player::Modes>) {
    put(host, Popup::Music, |card: &mut Stage<player::Card>| card.view.modes(now));
}
fn put_limits(host: &mut Host, now: face::limits::Data) {
    let now = bars::timed(now);
    put(host, Popup::Limits, |card: &mut Stage<limit::Card>| card.view.set(now, card.cx.motion.now));
}
fn put_programs(host: &mut Host, now: Vec<face::install::Program>) {
    put(host, Popup::Openbot, |card: &mut Stage<crew::Card>| card.view.programs(now.clone(), &mut card.cx));
    put(host, Popup::Limits, |card: &mut Stage<limit::Card>| card.view.programs(now, card.cx.motion.now));
}
fn put_openbot(host: &mut Host, now: Option<face::openbot::Bot>) {
    put(host, Popup::Openbot, |card: &mut Stage<crew::Card>| card.view.set(now, &mut card.cx));
}
fn put_unread(host: &mut Host, now: Vec<String>) {
    put(host, Popup::Openbot, |card: &mut Stage<crew::Card>| card.view.unread(now, &mut card.cx));
}
fn put_chats(host: &mut Host, now: crew::Chats) {
    put(host, Popup::Openbot, |card: &mut Stage<crew::Card>| card.view.chats(now, &mut card.cx));
}

/* ---- prośby ---- */

pub fn order(app: &AppHandle, order: Order) {
    let _ = app.state::<Popups>().orders.lock().unwrap().send(order);
}

/// Co program mówi o instalowaniu, na pytanie okienka.
fn tools(app: &AppHandle) {
    away(app, |app| async move {
        first(&app, "install", async { install::install_state(app.clone()).await.unwrap_or_default() }, put_programs).await;
        install::install_check(app);
    });
}

/// Dłuższa praca, na którą następna prośba nie czeka.
fn away<F: Future<Output = ()> + Send + 'static>(app: &AppHandle, work: impl FnOnce(AppHandle) -> F) {
    spawn(work(app.clone()));
}

/// Zamyka okienko i otwiera coś innego: stronę, ustawienia Windows albo program.
fn go(app: &AppHandle, popup: Popup, target: &str) {
    if let Some(pane) = Pane::of(app, popup.shape().0) {
        spawn(open_from_popup(pane, target.into()));
    }
}

fn settings(app: &AppHandle, widget: center::Widget) {
    away(app, |app| async move {
        let _ = center::widget_settings(app, widget).await; // o kłopocie już powiedziało
    });
}

fn complain(what: &str, done: Reply<()>) {
    if let Err(e) = done {
        eprintln!("{what}: {e}");
    }
}

/// Pogoda dla widoków.
pub async fn news(app: AppHandle) -> Reply<sky::Weather> {
    to(&weather(app).await?).ok_or_else(String::new)
}

fn take(app: &AppHandle, order: Order) {
    match order {
        Order::Start(act) => of_start(app, act),
        Order::Search(act) => seek::<search::Search>(app, Popup::Search, act),
        Order::Picker(act) => of_picker(app, act),
        Order::Launchpad(act) => of_launchpad(app, act),
        Order::Weather(act) => of_weather(app, act),
        Order::Calendar(act) => of_calendar(app, act),
        Order::Tray(act) => of_tray(app, act),
        Order::Notices(act) => of_notices(app, act),
        Order::Quick(act) => of_quick(app, act),
        Order::Music(act) => of_music(app, act),
        Order::Limits(act) => of_limits(app, act),
        Order::Openbot(act) => of_openbot(app, act),
        Order::Notice(act) => openbot::notice::take(app, act),
        Order::Assistant(act) => agent::panes::take(app, act),
        Order::Island(act) => agent::panes::take_island(app, act),
    }
}

/// Programy z menu Start razem z naszymi. Launchpad jest wśród nich tylko tam, gdzie dodaje się je na półkę.
async fn programs(with_launchpad: bool) -> Reply<Vec<App>> {
    list_apps(with_launchpad).await.map(|apps| to(&apps).unwrap_or_default())
}

/// Menu pozycji wraca dopiero po zamknięciu, więc dostaje własny wątek.
fn entry(app: &AppHandle, popup: Popup, item: Item) {
    if let Some(pane) = Pane::of(app, popup.shape().0) {
        thread::spawn(move || complain("menu", block_on(entry_menu(pane, item))));
    }
}

/// Start i wyszukiwarka szukają tego samego i o to samo proszą.
trait Seeks: View {
    fn apps(&mut self, apps: Vec<App>, cx: &mut Cx);
    fn files(&mut self, query: &str, files: Vec<find::File>, cx: &mut Cx);
    fn assistant(&mut self, on: bool, problem: Option<&Value>);
}

macro_rules! seeks {
    ($($view:ty),*) => {$(
        impl Seeks for $view {
            fn apps(&mut self, apps: Vec<App>, cx: &mut Cx) {
                <$view>::apps(self, apps, cx);
            }
            fn files(&mut self, query: &str, files: Vec<find::File>, cx: &mut Cx) {
                <$view>::files(self, query, files, cx);
            }
            fn assistant(&mut self, on: bool, problem: Option<&Value>) {
                <$view>::assistant(self, on, problem);
            }
        }
    )*};
}
seeks!(start::Start, search::Search);

fn seek<V: Seeks>(app: &AppHandle, here: Popup, act: find::Act) {
    use find::Act;
    match act {
        Act::Open(target) => go(app, here, &target),
        Act::Menu { name, target } => entry(app, here, Item { name, target }),
        Act::Assistant(text) => away(app, |app| async move { complain("asystent", agent::ask_assistant(app, text).await) }), // bez tłumaczenia
        Act::Files(query) => away(app, move |app| async move {
            let files = find_files(query.clone()).await.ok().and_then(|files| to(&files)).unwrap_or_default();
            say(&app, here, move |card: &mut Stage<V>| card.view.files(&query, files, &mut card.cx));
        }),
        Act::Apps => away(app, move |app| async move {
            if let Ok(apps) = programs(false).await {
                say(&app, here, move |card: &mut Stage<V>| card.view.apps(apps, &mut card.cx));
            }
        }),
        Act::Assistants => {
            let (on, problem) = (center::is_on(app, center::Part::Assistant), agent::problem(app).map(Value::from));
            say(app, here, move |card: &mut Stage<V>| card.view.assistant(on, problem.as_ref()));
        }
        Act::Close => crate::hide_popup(app),
    }
}

fn of_start(app: &AppHandle, act: start::Act) {
    use start::{Act, Power, Start};
    const HERE: Popup = Popup::Start;
    match act {
        Act::Find(act) => seek::<Start>(app, HERE, act),
        Act::Power(what) => {
            let action = match what {
                Power::Lock => power::Action::Lock,
                Power::Sleep => power::Action::Sleep,
                Power::Restart => power::Action::Restart,
                Power::Shutdown => power::Action::Shutdown,
            };
            away(app, move |app| async move { complain("zasilanie", turn_off(app, action).await) });
        }
        Act::User => away(app, |app| async move {
            let read = || {
                let user = user::user();
                (user.name, user.picture.and_then(|bytes| Picture::decode(&bytes, 128)))
            };
            let Ok((name, picture)) = spawn_blocking(read).await else { return };
            say(&app, HERE, move |card: &mut Stage<Start>| card.view.user(name, picture, &mut card.cx));
        }),
        Act::Recent => away(app, |app| async move {
            let files = recent_files().await.ok().and_then(|files| to(&files)).unwrap_or_default();
            say(&app, HERE, move |card: &mut Stage<Start>| card.view.recent(files, &mut card.cx));
        }),
        Act::Groups => {
            let groups = to(&groups(app.clone())).unwrap_or_default();
            say(app, HERE, move |card: &mut Stage<Start>| card.view.groups(groups, &mut card.cx));
        }
        Act::Launchpad => {
            let slots = to::<launchpad::State>(&board::launchpad_state(app.clone())).unwrap_or_default().slots;
            say(app, HERE, move |card: &mut Stage<Start>| card.view.slots(slots, &mut card.cx));
        }
    }
}

fn of_picker(app: &AppHandle, act: picker::Act) {
    use picker::{Act, Picker};
    const HERE: Popup = Popup::Picker;
    match act {
        Act::Apps => away(app, |app| async move {
            let apps = programs(board::is_on(&app)).await;
            say(&app, HERE, move |card: &mut Stage<Picker>| card.view.apps(apps, &mut card.cx));
        }),
        Act::Items => bars::give(app, &pins::list(app), put_items),
        Act::Toggle { name, target } => {
            if let Err(reason) = toggle_app(app.clone(), Item { name, target }) {
                say(app, HERE, move |card: &mut Stage<Picker>| card.view.refused(reason, &mut card.cx));
            }
        }
        Act::Close => crate::hide_popup(app),
    }
}

fn of_launchpad(app: &AppHandle, act: launchpad::Act) {
    use launchpad::{Act, Launchpad, State};
    const HERE: Popup = Popup::Launchpad;
    match act {
        Act::State => {
            let state = to::<State>(&board::launchpad_state(app.clone())).ok_or_else(String::new);
            say(app, HERE, move |card: &mut Stage<Launchpad>| card.view.state(state, &mut card.cx));
        }
        Act::Apps => away(app, |app| async move {
            let apps = programs(false).await;
            say(&app, HERE, move |card: &mut Stage<Launchpad>| card.view.apps(apps, &mut card.cx));
        }),
        // Zapisy czekają na siebie, żeby ostatni układ był ostatni także na dysku.
        Act::Save(slots) => {
            let saved = to(&slots).ok_or_else(String::new).and_then(|slots| block_on(board::launchpad_save(app.clone(), slots)));
            say(app, HERE, move |card: &mut Stage<Launchpad>| card.view.saved(saved, &mut card.cx));
        }
        Act::Grid(grid) => {
            let saved = to(&grid).ok_or_else(String::new).and_then(|grid| block_on(board::launchpad_grid(app.clone(), grid))).and_then(|grid| to(&grid).ok_or_else(String::new));
            say(app, HERE, move |card: &mut Stage<Launchpad>| card.view.grid_saved(saved, &mut card.cx));
        }
        Act::Icon(target) => away(app, |app| async move {
            let read = {
                let target = target.clone();
                move || large_icon(&target).ok().and_then(|png| Picture::decode(&png, 128))
            };
            let picture = spawn_blocking(read).await.ok().flatten();
            say(&app, HERE, move |card: &mut Stage<Launchpad>| card.view.icon(target, picture, &mut card.cx));
        }),
        Act::Open(target) => go(app, HERE, &target),
        Act::Menu { name, target } => entry(app, HERE, Item { name, target }),
        Act::Close => crate::hide_popup(app),
    }
}

fn of_weather(app: &AppHandle, act: forecast::Act) {
    use forecast::{Act, Card};
    const HERE: Popup = Popup::Weather;
    match act {
        Act::Weather(turn) => away(app, |app| async move {
            let answer = news(app.clone()).await;
            say(&app, HERE, move |card: &mut Stage<Card>| card.view.set(turn, answer, &mut card.cx));
        }),
        Act::Find(query) => away(app, |app| async move {
            let answer = find_place(query.clone()).await.map(|places| to(&places).unwrap_or_default());
            say(&app, HERE, move |card: &mut Stage<Card>| card.view.found(&query, answer, &mut card.cx));
        }),
        Act::Locate(turn) => away(app, |app| async move {
            let answer = my_location(app.clone()).await.and_then(|place| to(&place).ok_or_else(String::new));
            say(&app, HERE, move |card: &mut Stage<Card>| card.view.located(turn, answer, &mut card.cx));
        }),
        Act::Choose(place) => away(app, |app| async move {
            let answer = match to(&place) {
                Some(place) => set_place(app.clone(), place).await,
                None => Err(String::new()),
            };
            say(&app, HERE, move |card: &mut Stage<Card>| card.view.chosen(answer, &mut card.cx));
        }),
        Act::ShowPlace(on) => away(app, |app| async move {
            let answer = show_place(app.clone(), on).await;
            say(&app, HERE, move |card: &mut Stage<Card>| card.view.named(answer, &mut card.cx));
        }),
        Act::Open(target) => go(app, HERE, target),
        Act::Close => crate::hide_popup(app),
    }
}

fn of_calendar(app: &AppHandle, act: days::Act) {
    use days::{Act, Card};
    const HERE: Popup = Popup::Calendar;
    match act {
        Act::State => {
            if let Some(now) = hidden(&calendars::calendars_state(app.clone())) {
                faces::post(app, move |host| put_calendars(host, now));
            }
        }
        Act::Check => calendars::calendars_check(app.clone()),
        Act::Events { turn, part, from, to } => away(app, |app| async move {
            let list = calendars::calendar_events(app.clone(), from as f64, to as f64).await.ok().and_then(|list| hidden(&list)).unwrap_or_default();
            say(&app, HERE, move |card: &mut Stage<Card>| card.view.events(turn, part, list, &mut card.cx));
        }),
        Act::Join(address) => away(app, |app| async move { drop(calendars::calendar_join(app, address).await) }),
        Act::Settings => settings(app, center::Widget::Calendar),
        Act::Notices(area) => {
            if let Some(pane) = Pane::of(app, HERE.shape().0) {
                spawn(async move { complain("okienko", open_popup(pane, Popup::Notices, Some(area.into()), None).await) });
            }
        }
        Act::Weather(turn) => away(app, |app| async move {
            let answer = news(app.clone()).await.ok();
            say(&app, HERE, move |card: &mut Stage<Card>| card.view.weather(turn, answer, &mut card.cx));
        }),
        Act::Open(target) => go(app, HERE, target),
        Act::Close => crate::hide_popup(app),
    }
}

fn of_tray(app: &AppHandle, act: icons::Act) {
    use icons::{Act, Card};
    const HERE: Popup = Popup::Tray;
    match act {
        Act::Icons => {
            let list = tray_list(app);
            say(app, HERE, move |card: &mut Stage<Card>| card.view.set(list, &mut card.cx));
        }
        Act::Click(id, button) => tray::click(app, &id, button),
        Act::Load(turn) => away(app, |app| async move {
            let answer = load::load_state(app.clone()).await.ok().and_then(|load| to(&load));
            say(&app, HERE, move |card: &mut Stage<Card>| card.view.load(turn, answer, &mut card.cx));
        }),
        Act::Tasks => system("tasks".into()),
        Act::Open(target) => go(app, HERE, target),
        Act::Close => crate::hide_popup(app),
    }
}

/// Ukryte ikony z obrazami. Zapamiętane zostają tylko te, które jeszcze są.
fn tray_list(app: &AppHandle) -> Vec<icons::Icon> {
    let list = app.state::<tray::Tray>().view();
    let popups = app.state::<Popups>();
    let mut known = popups.pictures.lock().unwrap();
    let mut next = HashMap::new();
    let list = list
        .into_iter()
        .map(|tray::TrayView { id, tip, image }| {
            let picture = known.remove(&image).or_else(|| next.get(&image).cloned()).or_else(|| Picture::decode(&shell::from_data_uri(&image), 64));
            if let Some(picture) = &picture {
                next.insert(image, picture.clone());
            }
            icons::Icon { id, tip, image: picture }
        })
        .collect();
    *known = next;
    list
}

fn of_notices(app: &AppHandle, act: notes::Act) {
    use notes::Act;
    const HERE: Popup = Popup::Notices;
    match act {
        Act::State => {
            if let Some(now) = hidden(&notices::known(app)) {
                faces::post(app, move |host| put_notices(host, now));
            }
        }
        Act::Check => notices::notices_check(app.clone()),
        Act::Allow => away(app, |app| async move { complain("powiadomienia", notices::notices_allow(app).await) }),
        Act::Remove(ids) => notices::remove(app, ids),
        Act::Clear(ids) => notices::clear(app, ids),
        Act::Launch(group) => {
            if let Some(pane) = Pane::of(app, HERE.shape().0) {
                spawn(notices::launch(pane, group));
            }
        }
        Act::Settings => settings(app, center::Widget::Notices),
        Act::Open(target) => go(app, HERE, target),
        Act::Native => system("notifications".into()),
        Act::Close => crate::hide_popup(app),
    }
}

fn of_quick(app: &AppHandle, act: control::Act) {
    use control::{Act, Quick};
    const HERE: Popup = Popup::Quick;
    match act {
        Act::Ask => away(app, |app| async move {
            if let Some(state) = quick::quick_state(app.clone()).await.ok().and_then(|state| to(&state)) {
                say(&app, HERE, move |card: &mut Stage<Quick>| card.view.set(state, card.cx.motion.now));
            }
        }),
        Act::Change(change) => away(app, |app| async move {
            let answer = match to(&change) {
                Some(change) => quick::quick_set(app.clone(), change).await,
                None => Err(String::new()),
            };
            say(&app, HERE, move |card: &mut Stage<Quick>| card.view.answered(&Act::Change(change), answer, card.cx.motion.now));
        }),
        Act::Settings(target) => go(app, HERE, target),
        Act::Windows => system("quick".into()),
        Act::Close => crate::hide_popup(app),
    }
}

fn of_music(app: &AppHandle, act: player::Act) {
    use player::{Act, Card, Want};
    const HERE: Popup = Popup::Music;
    /// Polecenie dla odtwarzacza i odpowiedź na nie.
    fn press(app: &AppHandle, act: Act, id: String, what: &str, at: Option<u64>, on: Option<bool>, mode: Option<controls::media::Repeat>) {
        let Ok(what) = serde_json::from_value(what.into()) else { return };
        away(app, |app| async move { reply(&app, act, music::music_press(app.clone(), id, what, at, on, mode).await) });
    }
    fn reply(app: &AppHandle, act: Act, answer: Reply<bool>) {
        say(app, HERE, move |card: &mut Stage<Card>| card.view.answered(&act, answer, card.cx.motion.now));
    }
    let done = |answer: Reply<()>| answer.map(|_| true);
    match act.clone() {
        Act::Ask => away(app, |app| async move {
            first(&app, "music", music::music_state(app.clone()), put_music).await;
            first(&app, "music-volume", music::loudness::music_volume(app.clone()), put_loudness).await;
            first(&app, "music-modes", music::modes::music_modes(app.clone()), put_modes).await;
        }),
        Act::AskModes => away(app, |app| async move { first(&app, "music-modes", music::modes::music_modes(app.clone()), put_modes).await }),
        Act::Press { id, press: what } => press(app, act, id, what, None, None, None),
        Act::Seek { id, at } => press(app, act, id, "seek", Some(at.max(0.0) as u64), None, None),
        Act::Mode { id, want: Want::Shuffle(on) } => press(app, act, id, "shuffle", None, Some(on), None),
        Act::Mode { id, want: Want::Repeat(mode) } => press(app, act, id, "repeat", None, None, to(&mode)),
        Act::Level { id, level } => away(app, |app| async move { reply(&app, act, done(music::loudness::music_level(app.clone(), id, level).await)) }),
        Act::Mute { id, muted } => away(app, |app| async move { reply(&app, act, done(music::loudness::music_mute(app.clone(), id, muted).await)) }),
        Act::Turn { id, by } => away(app, |app| async move { reply(&app, act, done(music::loudness::music_turn(app.clone(), id, by.clamp(-100, 100) as i8).await)) }),
        Act::Play => away(app, |app| async move { reply(&app, act, done(music::music_play(app.clone()).await)) }),
        Act::Open(id) => away(app, |app| async move { reply(&app, act, done(music::music_open(app.clone(), id).await)) }),
        Act::Quit => away(app, |app| async move { reply(&app, act, done(music::music_quit(app.clone()).await)) }),
        Act::Dismiss => complain("muzyka", app.state::<Store>().update(|config| config.music.told = true).map(drop)), // bez tłumaczenia
        Act::Settings => settings(app, center::Widget::Music),
        Act::Close => crate::hide_popup(app),
    }
}

fn of_limits(app: &AppHandle, act: limit::Act) {
    use limit::{Act, Card};
    const HERE: Popup = Popup::Limits;
    match act {
        Act::Check { now } => limits::limits_check(app.clone(), now),
        Act::Programs => tools(app),
        Act::Install { id, stale } => {
            let Some(tool) = to(&id) else { return };
            if let Err(reason) = install::install_start(app.clone(), tool, stale) {
                say(app, HERE, move |card: &mut Stage<Card>| card.view.refused(&id, reason));
            }
        }
        Act::Settings => settings(app, center::Widget::Limits),
        Act::Close => crate::hide_popup(app),
    }
}

fn of_openbot(app: &AppHandle, act: crew::Act) {
    use crew::{Act, Card};
    const HERE: Popup = Popup::Openbot;
    fn reply(app: &AppHandle, act: Act, answer: Reply<()>) {
        say(app, HERE, move |card: &mut Stage<Card>| card.view.answer(&act, answer, &mut card.cx));
    }
    match act.clone() {
        Act::Check => openbot::openbot_check(app.clone()),
        Act::About => {
            let about = openbot::openbot_about(app.clone());
            say(app, HERE, move |card: &mut Stage<Card>| card.view.about(about, &mut card.cx));
        }
        Act::Faces => away(app, bars::portraits),
        Act::Programs => tools(app),
        Act::Icon => away(app, |app| async move {
            let icon = openbot::icon().await.and_then(|png| Picture::decode(&png, 96));
            say(&app, HERE, move |card: &mut Stage<Card>| card.view.icon(icon, &mut card.cx));
        }),
        Act::Turn(agent) => openbot::openbot_turn(app.clone(), agent),
        Act::Talk { agent, turn } => away(app, |app| async move {
            let whole = hidden(&openbot::talks::openbot_talk(app.clone(), agent, true).await).unwrap_or_default();
            say(&app, HERE, move |card: &mut Stage<Card>| card.view.talk(turn, whole, &mut card.cx));
        }),
        Act::Say { agent, text } => away(app, |app| async move { reply(&app, act, openbot::talks::openbot_say(app.clone(), agent, text).await) }),
        Act::Again { agent, request } => away(app, |app| async move { reply(&app, act, openbot::talks::openbot_say_again(app.clone(), agent, request).await) }),
        Act::End { agent } => away(app, |app| async move {
            openbot::talks::openbot_talk_end(app.clone(), agent).await;
            reply(&app, act, Ok(()));
        }),
        Act::Older { agent } => away(app, |app| async move { reply(&app, act, openbot::chats::openbot_older(app.clone(), agent).await) }),
        Act::Install => {
            if let Err(reason) = install::install_start(app.clone(), install::Tool::Openbot, false) {
                reply(app, act, Err(reason));
            }
        }
        Act::Open => {
            if let Some(pane) = Pane::of(app, HERE.shape().0) {
                spawn(openbot::openbot_open(pane));
            }
        }
        Act::Home => go(app, HERE, crew::HOME),
        Act::Settings => settings(app, center::Widget::Openbot),
        Act::Close => crate::hide_popup(app),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn our_windows_read_the_programs() {
        let app = crate::App { item: Item { name: "Notatnik".into(), target: "a".into() }, used: 7 };
        assert_eq!(to::<App>(&app), Some(App { name: "Notatnik".into(), target: "a".into(), used: 7 }));
    }
}
