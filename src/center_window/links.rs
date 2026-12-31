//! Dział Połączenia: o co pyta i o co prosi (`face::center::connections`).

use super::{away, hear, put, say};
use crate::{bars::{self, to}, calendars::{self, google}, github, limits, music, openbot, Reply};
use face::center::{
    connections::{Act, Ask, Said},
    Act as Order, Said as News,
};
use tauri::{async_runtime::spawn, AppHandle};

pub fn start(app: &AppHandle) {
    hear(app, "calendars", |host, now| put(host, |view, cx| view.hear(News::Connections(Said::Calendars(0, Some(now))), cx)));
}

fn answer(app: &AppHandle, said: Said) {
    say(app, News::Connections(said));
}

async fn ask(app: AppHandle, what: Ask, turn: u32) {
    let own = app.clone();
    answer(&app, match what {
        Ask::Calendars => Said::Calendars(turn, to(&calendars::calendars_state(own))),
        Ask::Server => Said::Server(openbot::openbot_server(own)),
        Ask::Bot => Said::Bot(to::<Option<_>>(&openbot::openbot_state(own)).flatten()),
        Ask::Github => Said::Github(to(&github::github_news(own))),
        Ask::Limits => Said::Limits(to(&limits::limits_state(own)).map(bars::timed)),
        Ask::Music => Said::Music(to(&music::music_state(own).await)),
    });
}

pub fn take(app: &AppHandle, act: Act) {
    let order = Order::Connections(act.clone());
    let own = app.clone();
    match act {
        Act::Ask(what, turn) => drop(spawn(ask(own, what, turn))),
        Act::Check => calendars::calendars_check(own),
        Act::Add(address) => drop(spawn(async move {
            let added = calendars::calendars_add(own.clone(), address.0).await;
            answer(&own, Said::Added(added));
        })),
        Act::Change { id, change } => away(app, order, move |app| async move {
            let change = to(&change).ok_or_else(String::new)?;
            calendars::calendars_change(app, id, change).await
        }),
        Act::Remove(id) => away(app, order, move |app| calendars::calendars_remove(app, id)),
        Act::SignIn => away(app, order, google::calendars_sign_in),
        Act::CancelSignIn => away(app, order, |app| async move {
            google::calendars_sign_in_cancel(app).await;
            Reply::Ok(())
        }),
        Act::SignOut => drop(spawn(async move {
            let out = google::calendars_sign_out(own.clone()).await;
            answer(&own, Said::SignedOut(out));
        })),
        Act::Google => away(app, order, calendars::calendars_google),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use face::{calendar::Tone, center::connections::calendars::{Change, Hue}};

    #[test]
    fn the_window_and_the_program_name_calendar_changes_alike() {
        let tones = [Tone::Accent, Tone::Teal, Tone::Green, Tone::Amber, Tone::Coral, Tone::Pink, Tone::Violet, Tone::Slate];
        let colors = tones.into_iter().map(|tone| Change::Color(Hue(tone)));
        for change in colors.chain([Change::Name("Dom".into()), Change::On(false)]) {
            assert!(to::<calendars::Change>(&change).is_some(), "{change:?}");
        }
    }
}
