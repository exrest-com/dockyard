//! Dział Widgety: o co pyta i o co prosi (`face::center::widgets`).

use super::{away, done, hear, put, say, WINDOW};
use crate::{
    accounts,
    bars::{self, to}, find_place, install, launch_on, limits, load, music, my_location, notices,
    openbot::{self, chats, folder, notice},
    place_kept, popups, report, set_place, show_place, weather_option, win, Reply,
};
use canvas::{clip, host::Host};
use face::{
    center::{
        widgets::{accounts::Courses, faces, Act, Ask, Music, Said},
        Act as Order, Said as News,
    },
    openbot::Bot,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::thread;
use tauri::{
    async_runtime::{spawn, spawn_blocking},
    AppHandle, Listener,
};
use windows::Win32::Foundation::HWND;

/// Zdarzenia. Mają numer zero, bo nikt o nie nie pytał.
pub fn start(app: &AppHandle) {
    fn heard(host: &mut Host, said: Said) {
        put(host, |view, cx| view.hear(News::Widgets(said), cx));
    }
    hear(app, "place", |host, ()| heard(host, Said::Moved));
    hear(app, "music", |host, now: Music| heard(host, Said::Music(0, Some(now))));
    hear(app, "install", |host, now| heard(host, Said::Programs(0, now)));
    hear(app, "limits", |host, now| heard(host, Said::Limits(0, Some(bars::timed(now)))));
    hear(app, "accounts", |host, now: Courses| heard(host, Said::Accounts(now)));
    hear(app, "openbot-server", |host, ()| heard(host, Said::Served));
    hear(app, "openbot-chats", |host, now: Chats| heard(host, Said::Chats(0, now.allowed)));
    hear(app, "openbot", |host, now: Bot| heard(host, Said::Bot(0, Some(now))));
    hear(app, "openbot-faces", |host, ()| heard(host, Said::Dressed));
    let owner = app.clone();
    app.listen_any("openbot-faces", move |_| {
        if WINDOW.exists() {
            spawn(bars::portraits(owner.clone()));
        }
    });
}

/// Z rozmów dział chce wiedzieć tylko tyle, czy wolno je czytać.
#[derive(Deserialize)]
struct Chats {
    allowed: Option<bool>,
}

fn answer(app: &AppHandle, said: Said) {
    say(app, News::Widgets(said));
}

/// Odpowiedź przepisana na to, co rozumie okno.
pub fn read<T: DeserializeOwned>(from: Reply<impl Serialize>) -> Reply<T> {
    to(&from?).ok_or_else(String::new)
}

async fn ask(app: AppHandle, what: Ask, turn: u32) {
    let own = app.clone();
    answer(&app, match what {
        Ask::Forecast => Said::Forecast(turn, popups::news(own).await),
        Ask::Place => Said::Place(turn, to(&place_kept(own).await)),
        Ask::Music => Said::Music(turn, to(&music::music_state(own).await)),
        Ask::Programs => Said::Programs(turn, read(install::install_state(own).await).unwrap_or_default()),
        Ask::Limits => Said::Limits(turn, to(&limits::limits_state(own)).map(bars::timed)),
        Ask::Accounts => match read(accounts::accounts_state(own).await) {
            Ok(now) => Said::Accounts(now),
            Err(_) => return,
        },
        Ask::Server => Said::Server(turn, Ok(openbot::openbot_server(own))),
        Ask::Chats => Said::Chats(turn, to::<Chats>(&chats::openbot_chats(own).await).and_then(|now| now.allowed)),
        Ask::Bot => Said::Bot(turn, to::<Option<Bot>>(&openbot::openbot_state(own)).flatten()),
        Ask::Faces => return bars::portraits(own).await,
        Ask::Folder => {
            let folder = to::<Option<_>>(&folder::openbot_folder(own.clone()).await).flatten();
            Said::Folder(turn, Some((folder, openbot::faces::openbot_faces_own(own).await)))
        }
        Ask::Notes => Said::Notes(turn, Some(notice::openbot_notices_state(own))),
        Ask::Bell => Said::Bell(turn, Some(notices::notices_sign(own).number)),
        Ask::Gauges => Said::Gauges(turn, to(&load::gauges_state(own))),
    });
}

/// Okno Windows z pytaniem o plik. Ma własną pętlę, więc staje we własnym wątku.
fn pick(app: &AppHandle, work: impl FnOnce(&AppHandle, HWND) + Send + 'static) {
    let app = app.clone();
    thread::spawn(move || work(&app, WINDOW.hwnd()));
}

pub fn take(app: &AppHandle, act: Act) {
    let order = Order::Widgets(act.clone());
    let own = app.clone();
    match act {
        Act::Ask(what, turn) => drop(spawn(ask(own, what, turn))),
        Act::Weather(change) => away(app, order, |app| async move { weather_option(app, read(Ok(change))?).await }),
        Act::ShowPlace(on) => away(app, order, move |app| show_place(app, on)),
        Act::Find(query) => drop(spawn(async move {
            let places = read(find_place(query.clone()).await);
            answer(&own, Said::Found { query, places });
        })),
        Act::Locate(turn) => drop(spawn(async move {
            let place = read(my_location(own.clone()).await);
            answer(&own, Said::Located(turn, place));
        })),
        Act::Choose(place) => away(app, order, |app| async move { set_place(app, read(Ok(place))?).await }),
        Act::Open(target) => drop(spawn(async move {
            if let Err(message) = launch_on(&own, target.into(), win::screen_of(WINDOW.hwnd())).await {
                report(&own, message);
            }
        })),
        Act::MusicPlace(place) => away(app, order, |app| music::music_place(app, place)),
        Act::MusicOthers(on) => away(app, order, move |app| music::music_others(app, on)),
        Act::CheckPrograms => install::install_check(own),
        Act::Install { id, stale } => done(app, order, read(Ok(id)).and_then(|tool| install::install_start(own, tool, stale))),
        Act::CheckLimits => limits::limits_check(own, false),
        Act::Limits(change) => away(app, order, |app| async move { limits::limits_option(app, read(Ok(change))?).await }),
        Act::ShowAccount { id, on } => done(app, order, limits::limits_show(own, id, on)),
        Act::Forget(id) => away(app, order, |app| accounts::accounts_forget(app, id)),
        Act::AddAccount(kind) => away(app, order, move |app| async move { accounts::accounts_add(app, read(Ok(kind))?).await }),
        Act::CancelAccount(kind) => away(app, order, move |app| async move { accounts::accounts_cancel(app, read(Ok(kind))?).await }),
        Act::OpenAccount(kind) => away(app, order, move |app| async move { accounts::accounts_open(app, read(Ok(kind))?).await }),
        Act::Connect { address, key } => away(app, order, |app| openbot::openbot_connect(app, address, key.0)),
        Act::Disconnect => done(app, order, openbot::openbot_disconnect(own)),
        Act::Notes(on) => done(app, order, notice::openbot_notices_set(own, on)),
        Act::FolderPick => pick(app, move |app, owner| done(app, order, folder::openbot_folder_pick(app, owner))),
        Act::FolderDrop => done(app, order, folder::openbot_folder_drop(own)),
        Act::FacePick(id) => pick(app, move |app, owner| {
            let image = openbot::faces::openbot_face_pick(app, owner, id.clone()).and_then(|bytes| bytes.map(|bytes| faces::read(&bytes)).transpose());
            answer(app, Said::Picked { id, image });
        }),
        Act::Paste(id) => drop(spawn(async move {
            let picture = pasted().await;
            answer(&own, Said::Pasted { id, picture });
        })),
        Act::Face { id, image } => away(app, order, |app| openbot::faces::openbot_face(app, id, image)),
        Act::Bell(on) => away(app, order, move |app| notices::notices_number(app, on)),
        Act::Gauge { gauge, on } => done(app, order, read(Ok(gauge)).and_then(|gauge| load::gauges_set(own, gauge, on))),
    }
}

/// Obrazek, który człowiek właśnie wkleił.
pub async fn pasted() -> Option<canvas::gfx::Picture> {
    spawn_blocking(|| clip::picture(WINDOW.hwnd())).await.ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{accounts::Maker, install::Tool, limits::Detail, load::Gauge, weather::Change};
    use face::center::widgets::{limits as look, weather as sky};

    /// Obie strony nazywają zmiany tak samo, bo inaczej kliknięcie przepadłoby po cichu.
    #[test]
    fn the_window_and_the_program_name_changes_alike() {
        for change in [look::Change::Detail("rings"), look::Change::Windows("week"), look::Change::Size("large"), look::Change::Reset(true), look::Change::Name(true), look::Change::Brand(true), look::Change::Apart(false)] {
            assert!(to::<Detail>(&change).is_some(), "{change:?}");
        }
        for change in [sky::Change::Details(true), sky::Change::Hours(false), sky::Change::Days(true), sky::Change::Unit(face::sky::Unit::Fahrenheit), sky::Change::Beside(face::sky::Beside::default())] {
            assert!(to::<Change>(&change).is_some(), "{change:?}");
        }
        for gauge in ["cpu", "memory", "disk", "cpu_heat", "gpu_heat"] {
            assert!(to::<Gauge>(&gauge).is_some(), "{gauge}");
        }
        assert!(["claude", "codex"].iter().all(|kind| to::<Maker>(kind).is_some()));
        assert!(["claude", "codex", "gemini", "openbot", "aeri"].iter().all(|id| to::<Tool>(id).is_some()));
    }
}
