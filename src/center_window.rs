//! Okno Centrum: zwykłe, więc można je powiększyć, zostawić otwarte i znaleźć na pasku. Tu widok (`face::center`) dostaje od programu
//! dane, a program od widoku prośby.

mod assistant;
mod fans;
mod links;
mod widgets;

use crate::{
    add_gap,
    bars::{self, first, to},
    center, faces, github, glass, groups, items, language, launchpad, limits, load, look, music, open_popup,
    openbot::folder,
    own::Own,
    pane::Pane,
    popups, quit, report, shell, start_icon, trash, update, when_free, win, Popup, Reply,
};
use canvas::{
    geom::Size,
    gfx::Picture,
    host::Host,
    stage::{Cx, Stage},
};
use face::{
    center::{overlays, pad::Kept, parts::Parts, program, start, style, talk::Order, Act, Ask, Left, Note, Said, Window},
    Tell,
};
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::{json, Value};
use std::{
    future::Future,
    rc::Rc,
    sync::{
        mpsc::{channel, Sender},
        Mutex,
    },
    thread,
};
use tauri::{
    async_runtime::{block_on, spawn, spawn_blocking},
    AppHandle, Listener, Manager,
};
use windows::Win32::Foundation::HWND;

pub const LABEL: &str = "center-window";

pub static WINDOW: Own = Own::new(
    LABEL,
    "dockyard:center",
    ("Dockyard", "Dockyard"),
    include_bytes!("../icons/icon.png"),
    (1180.0, 800.0),
    (760.0, 520.0),
    |config| &mut config.center_frame,
);

#[derive(Default)]
pub struct Desk {
    /// Co okno ma zastać po powrocie: dział, miejsce od zębatki, lista zmian i kłopoty z tego, co trwało dłużej niż ono.
    note: Mutex<Value>,
    orders: Mutex<Option<Sender<Act>>>,
}

pub fn start(app: &AppHandle) {
    let (orders, inbox) = channel();
    app.manage(Desk { note: Mutex::default(), orders: Mutex::new(Some(orders)) });
    let owner = app.clone();
    thread::spawn(move || inbox.into_iter().for_each(|act| take(&owner, act))); // po kolei, bo odpowiedzi o stylach mają wracać w kolejności pytań
    listen(app);
}

fn listen(app: &AppHandle) {
    widgets::start(app);
    links::start(app);
    assistant::start(app);
    hear(app, "parts", put_parts);
    hear(app, "music", put_music);
    hear(app, "github-news", put_news);
    hear(app, "items", put_items);
    hear(app, "groups", put_groups);
    hear(app, "trash", put_bin);
    hear(app, "gauges", put_gauges);
    hear(app, "limits", put_limits);
    hear(app, "update", |host, now| put(host, |view, _| view.program.told(now)));
    hear(app, "look", |host, now: Dressed| put(host, |view, cx| view.told(now.style, cx)));
    hear(app, "launchpad-grid", |host, grid| put(host, |view, _| view.overlays.pad.told(grid)));
    hear(app, "landed", |host, _: Value| put(host, |view, _| view.overlays.landed())); // pasek i dok stoją już w nowym miejscu
    let owner = app.clone();
    app.listen_any("wallpaper", move |_| ask_soon(&owner, Ask::Backdrop));
    let owner = app.clone();
    app.listen_any("place", move |_| ask_soon(&owner, Ask::Weather));
}

/* ---- okno ---- */

fn view(app: &AppHandle) -> Window {
    let app = app.clone();
    let tell: Tell<Act> = Rc::new(move |act| {
        if let Some(orders) = &*app.state::<Desk>().orders.lock().unwrap() {
            let _ = orders.send(act);
        }
    });
    Window::new(tell, bars::clock)
}

/// W próbie działa tylko to, co leży w ustawieniach. Konta, agenci, kalendarze i odtwarzacz przychodzą na niby, zdarzeniami.
#[cfg(test)]
fn tried(act: &Act) -> bool {
    use face::center::{connections, widgets};
    match act {
        Act::Ask(what) => !matches!(what, Ask::Music | Ask::News | Ask::Weather | Ask::Parts | Ask::Gauges),
        Act::Widgets(widgets::Act::Ask(what, _)) => matches!(what, widgets::Ask::Place | widgets::Ask::Folder | widgets::Ask::Notes | widgets::Ask::Gauges),
        Act::Widgets(widgets::Act::CheckPrograms | widgets::Act::CheckLimits) | Act::Connections(connections::Act::Ask(..) | connections::Act::Check) => false,
        _ => true,
    }
}

/// Okno ukryte na podanym ekranie.
#[cfg(test)]
pub fn trial(app: &AppHandle, screen: win::Screen, section: usize, at: Option<&str>) -> Option<HWND> {
    if app.try_state::<Desk>().is_none() {
        let (orders, inbox) = channel();
        app.manage(Desk { note: Mutex::default(), orders: Mutex::new(Some(orders)) });
        let owner = app.clone();
        thread::spawn(move || {
            for act in inbox {
                match act {
                    Act::Fans(what) => fans::pretend(&owner, what),
                    Act::Assistant(what) => assistant::pretend(&owner, what),
                    act if tried(&act) => take(&owner, act),
                    _ => {}
                }
            }
        });
        listen(app);
    }
    note(app, json!({ "section": section, "at": at }));
    let viewer = app.clone();
    let hwnd = WINDOW.build(app, false, Some(screen), move || view(&viewer));
    let now = left(app);
    WINDOW.say(app, move |view: &mut Window, cx| view.left(now, cx));
    hwnd
}

/// Otwiera okno albo wyciąga na wierzch to, które już jest. Bez działu zostaje w tym, w którym było.
pub fn open(app: &AppHandle, section: Option<usize>) -> Reply<()> {
    let before = |exists| {
        let Some(section) = section else { return };
        note(app, json!({ "section": section }));
        if exists {
            WINDOW.say(app, move |view: &mut Window, cx| view.section(section, cx));
        }
    };
    let (owner, asks) = (app.clone(), app.clone());
    WINDOW.open(app, false, before, move || view(&owner), move |view, cx| view.left(left(&asks), cx))
}

/// Otwiera okno z miejsca, które nie może na to czekać, np. z menu.
pub fn open_soon(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || {
        when_free(&app);
        if let Err(message) = open(&app, None) {
            report(&app, message);
        }
    });
}

/// Po zmianie języka: to samo okno z nowymi słowami.
pub fn renew(app: &AppHandle) {
    let (owner, now) = (app.clone(), left(app));
    WINDOW.say(app, move |old: &mut Window, cx| {
        old.leaving(cx);
        *old = view(&owner);
        old.left(now, cx);
        old.wake(cx);
    });
}

/// Dopisuje do tego, co już leży. Kłopot z logowaniem nie może skasować działu, w którym było Centrum.
pub fn note(app: &AppHandle, note: Value) {
    add(&mut app.state::<Desk>().note.lock().unwrap(), note);
}

fn add(kept: &mut Value, note: Value) {
    match (kept, note) {
        (Value::Object(kept), Value::Object(note)) => kept.extend(note),
        (kept, note) => *kept = note,
    }
}

fn left(app: &AppHandle) -> Left {
    Left::deserialize(&*app.state::<Desk>().note.lock().unwrap()).unwrap_or_default()
}

/* ---- dane ---- */

fn put(host: &mut Host, work: impl FnOnce(&mut Window, &mut Cx)) {
    host.with(LABEL, |stage: &mut Stage<Window>| work(&mut stage.view, &mut stage.cx));
}

/// Zamknięte okno niczego nie słucha: po otwarciu i tak pyta o wszystko.
fn hear<T: DeserializeOwned + Send + 'static>(app: &AppHandle, event: &'static str, put: fn(&mut Host, T)) {
    let owner = app.clone();
    app.listen_any(event, move |news| {
        if WINDOW.exists() {
            match serde_json::from_str(news.payload()) {
                Ok(news) => faces::post(&owner, move |host| put(host, news)),
                Err(e) => eprintln!("Centrum: {event}: {}", bars::plain(&e)),
            }
        }
    });
}

#[derive(Deserialize)]
struct Dressed {
    style: style::Style,
}

fn put_parts(host: &mut Host, now: Value) {
    put(host, |view, _| view.parts(Parts::read(&now)));
}
fn put_music(host: &mut Host, now: face::music::Data) {
    put(host, |view, _| view.music(now.track.as_ref()));
}
fn put_news(host: &mut Host, now: face::news::Data) {
    let repo = now.latest.and_then(|change| change.repo.split('/').nth(1).map(str::to_owned));
    put(host, |view, _| view.repo(repo));
}
fn put_items(host: &mut Host, now: Vec<face::dock::Pin>) {
    put(host, |view, _| view.items(now));
}
fn put_groups(host: &mut Host, now: Vec<face::dock::Group>) {
    put(host, |view, _| view.groups(now));
}
fn put_bin(host: &mut Host, now: face::dock::Bin) {
    put(host, |view, _| view.bin(now.full));
}
fn put_gauges(host: &mut Host, now: face::meters::Shown) {
    put(host, |view, _| view.gauges([now.cpu, now.memory, now.disk]));
}
fn put_limits(host: &mut Host, now: face::limits::Data) {
    put(host, |view, _| view.apart(now.options.apart));
}

/// Odpowiedź dla jednego działu.
fn say(app: &AppHandle, said: Said) {
    WINDOW.say(app, move |view: &mut Window, cx| view.hear(said, cx));
}

/* ---- prośby ---- */

fn ask_soon(app: &AppHandle, what: Ask) {
    if WINDOW.exists() {
        ask(app, what);
    }
}

fn ask(app: &AppHandle, what: Ask) {
    let app = app.clone();
    match what {
        // Te dwie odpowiedzi liczy widok, więc wracają po kolei.
        Ask::Update => {
            let now = to::<program::Edition>(&block_on(update::update_state(app.clone())));
            WINDOW.say(&app, move |view: &mut Window, _| view.program.edition(now));
        }
        Ask::Left => {
            let now = left(&app);
            WINDOW.say(&app, move |view: &mut Window, cx| view.left(now, cx));
        }
        what => drop(spawn(async move {
            match what {
                Ask::Parts => first(&app, "parts", async { center::state(&app) }, put_parts).await,
                Ask::Gauges => {
                    first(&app, "gauges", async { load::gauges_state(app.clone()) }, put_gauges).await;
                    first(&app, "limits", async { limits::limits_state(app.clone()) }, put_limits).await;
                }
                Ask::Music => first(&app, "music", music::music_state(app.clone()), put_music).await,
                Ask::News => first(&app, "github-news", async { github::github_news(app.clone()) }, put_news).await,
                Ask::Items => first(&app, "items", async { items(app.clone()) }, put_items).await,
                Ask::Groups => first(&app, "groups", async { groups(app.clone()) }, put_groups).await,
                Ask::Trash => first(&app, "trash", async { trash::trash_state(app.clone()) }, put_bin).await,
                Ask::Weather => {
                    let now = popups::news(app.clone()).await.ok();
                    WINDOW.say(&app, move |view: &mut Window, _| view.weather(now));
                }
                Ask::Backdrop => {
                    let raw = WINDOW.hwnd().0 as isize;
                    let wall = spawn_blocking(move || Picture::decode(&glass::behind(HWND(raw as _))?, 1280)).await.ok().flatten();
                    WINDOW.say(&app, move |view: &mut Window, _| view.backdrop(wall));
                }
                Ask::History => {
                    let kept = to(&update::update_history().await).unwrap_or_default();
                    WINDOW.say(&app, move |view: &mut Window, _| view.program.history(kept));
                }
                Ask::Grid => {
                    let kept = to::<Kept>(&launchpad::launchpad_grid_kept(app.clone()));
                    let room = win::screen_of(WINDOW.hwnd()).map(|screen| (launchpad::area(&app, &screen), screen.scale));
                    let size = room.map_or(Size { w: 1920.0, h: 1080.0 }, |(area, scale)| Size { w: ((area.right - area.left) as f64 / scale) as f32, h: ((area.bottom - area.top) as f64 / scale) as f32 });
                    WINDOW.say(&app, move |view: &mut Window, _| view.overlays.pad.kept(kept, size));
                }
                Ask::Language => {
                    let now = json!(language::language_state(app.clone()).await);
                    WINDOW.say(&app, move |view: &mut Window, _| view.program.language(now["chosen"].as_str().unwrap_or("system")));
                }
                Ask::Update | Ask::Left => {}
            }
        })),
    }
}

/// Jak poszła prośba, na którą nie ma innej odpowiedzi.
fn done(app: &AppHandle, act: Act, said: Reply<()>) {
    WINDOW.say(app, move |view: &mut Window, _| view.answered(&act, said));
}

/// Praca, na którą następna prośba nie czeka.
fn away<F: Future<Output = Reply<()>> + Send + 'static>(app: &AppHandle, act: Act, work: impl FnOnce(AppHandle) -> F) {
    let (owner, work) = (app.clone(), work(app.clone()));
    spawn(async move { done(&owner, act, work.await) });
}

fn take(app: &AppHandle, act: Act) {
    match act {
        Act::Ask(what) => ask(app, what),
        Act::Note(what) => note(app, match what {
            Note::Section(at) => json!({ "section": at }),
            Note::Led => json!({ "at": null }),
            Note::Greeted => json!({ "news": false }),
        }),
        Act::Set { part, on } => {
            let said = center::Part::named(part.key()).ok_or_else(String::new).and_then(|part| center::set(app, part, on));
            done(app, act, said);
        }
        Act::Styles(order) => {
            let app = app.clone();
            let said = block_on(async {
                match order {
                    Order::State => look::styles_state(app.clone()).await,
                    Order::Use(id) => look::styles_use(app.clone(), id).await,
                    Order::Change(style) => look::styles_change(app.clone(), to(&style).ok_or_else(String::new)?).await,
                    Order::Save(name) => look::styles_save(app.clone(), name).await,
                    Order::Remove(id) => look::styles_remove(app.clone(), id).await,
                }
            });
            let said = said.and_then(|now| to::<style::State>(&now).ok_or_else(String::new));
            WINDOW.say(&app, move |view: &mut Window, cx| view.styles(said, cx));
        }
        Act::StylesFolder => away(app, act, look::styles_folder),
        Act::Mark(mark) => away(app, act, move |app| async move { start_icon::start_sign(app, serde_json::from_value(mark.into()).map_err(|e| e.to_string())?).await }),
        Act::OwnMark => {
            let app = app.clone();
            thread::spawn(move || {
                if let Some(said) = own_mark(&app).transpose() {
                    done(&app, act, said);
                }
            });
        }
        Act::Grid(grid) => {
            let said = to(&grid).ok_or_else(String::new).and_then(|grid| block_on(launchpad::launchpad_grid(app.clone(), grid)));
            let saved = said.as_ref().ok().and_then(to);
            WINDOW.say(app, move |view: &mut Window, cx| {
                view.overlays.pad.saved(saved, cx.now);
                view.answered(&act, said.map(drop));
            });
        }
        Act::Overlays(ref what) => match what {
            overlays::Act::Picker => {
                let Some(pane) = Pane::of(app, LABEL) else { return };
                away(app, act, |_| async move { open_popup(pane, Popup::Picker, None, None).await });
            }
            overlays::Act::Warm => {} // okienka są gotowe od razu
            overlays::Act::Gap => {
                let said = add_gap(app.clone(), None);
                done(app, act, said);
            }
        },
        Act::Widgets(what) => widgets::take(app, what),
        Act::Connections(what) => links::take(app, what),
        Act::Fans(what) => fans::take(app, what),
        Act::Assistant(what) => assistant::take(app, what),
        Act::Program(ref what) => match what.clone() {
            program::Act::Check => away(app, act, update::update_check),
            program::Act::Install => away(app, act, update::update_install),
            program::Act::Language(chosen) => away(app, act, move |app| async move { language::language_set(app, serde_json::from_value(chosen.into()).map_err(|e| e.to_string())?).await }),
            program::Act::Quit => {
                let said = quit(app.clone());
                done(app, act, said);
            }
        },
    }
}

/// Własny obrazek na Start: pyta o plik, pomniejsza go i stawia. `None`, gdy człowiek się rozmyślił.
fn own_mark(app: &AppHandle) -> Reply<Option<()>> {
    let Some(bytes) = folder::pick_picture(WINDOW.hwnd(), words::pick("Obrazek na przycisk Start", "Picture for the Start button"))? else { return Ok(None) };
    let small = start::shrink(&bytes, &canvas::gfx::Gfx::new().map_err(|e| e.message())?)?;
    block_on(start_icon::start_own(app.clone(), shell::data_uri(&small))).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_adds_to_what_was_left_before() {
        let mut kept = Value::Null;
        add(&mut kept, json!({ "section": 2 }));
        add(&mut kept, json!({ "news": true }));
        assert_eq!(kept, json!({ "section": 2, "news": true }));
        assert_eq!(Left::deserialize(&kept).unwrap(), Left { section: Some(2), news: true, at: None });
    }

    /// Okno i program mówią o stylach, częściach i siatce tymi samymi nazwami.
    #[test]
    fn the_window_and_the_program_mean_the_same() {
        for part in face::center::parts::Part::all() {
            assert!(center::Part::named(part.key()).is_some(), "{}", part.key());
        }
        let style = crate::config::Config::default().look.style().clone();
        let seen = to::<style::Style>(&style).unwrap();
        assert_eq!(to::<crate::style::Style>(&seen), Some(style));
        let grid = face::launchpad::Grid::default();
        assert!(to::<launchpad::Grid>(&grid).is_some());
    }
}
