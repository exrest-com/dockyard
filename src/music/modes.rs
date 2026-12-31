//! Losowa kolejność i powtarzanie. Część odtwarzaczy zgłasza je w Windows (na przykład Spotify), a Aeri mówi o nich
//! tylko przez własne sterowanie (`remote`). Pozostałe nie mają ich wcale i wtedy uczciwie mówimy, że się nie da.

use super::{pick, remote::Stage, source, Music, Shared, Source, EFFECT};
use crate::{dock::Dock, Popup, Reply};
use controls::media::{Action, Media, Modes, Repeat, Session};
use serde::Serialize;
use std::{
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
use crate::events::Emitter;
use tauri::{AppHandle, Listener, Manager};

/// Zmiana, o którą prosi człowiek. Bez wartości: następna z kolei.
#[derive(Clone, Copy)]
pub(super) enum Change {
    Shuffle(Option<bool>),
    Repeat(Option<Repeat>),
}

/// Stan, do którego prowadzi zmiana.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Goal {
    Shuffle(bool),
    Repeat(Repeat),
}

impl Goal {
    pub(super) fn is_met(self, now: Modes) -> bool {
        match self {
            Goal::Shuffle(on) => now.shuffle == Some(on),
            Goal::Repeat(repeat) => now.repeat == Some(repeat),
        }
    }
}

impl Change {
    /// Puste, gdy nie wiadomo, od czego liczyć następną wartość.
    fn goal(self, now: Modes) -> Option<Goal> {
        match self {
            Change::Shuffle(on) => on.or(now.shuffle.map(|on| !on)).map(Goal::Shuffle),
            Change::Repeat(repeat) => repeat.or(now.repeat.map(Repeat::next)).map(Goal::Repeat),
        }
    }
}

/// To, co rysuje okienko.
#[derive(Clone, Default, PartialEq, Debug, Serialize)]
pub struct View {
    /// Odtwarzacz, którego to dotyczy: ten sam co w `music_state`.
    id: Option<String>,
    can: Can,
    #[serde(flatten)]
    modes: Modes,
    /// Tylko przy Aeri: jak stoi sprawa z jego sterowaniem.
    remote: Option<Stage>,
}

#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize)]
struct Can {
    shuffle: bool,
    repeat: bool,
}

/// Czy trzeba pytać samo Aeri. Gdyby kiedyś zgłosiło te przyciski w Windows, połączenie nie będzie potrzebne.
fn asks_aeri(session: &Session, own: Option<&str>) -> bool {
    source(session, own) == Source::Aeri && !session.can.shuffle && !session.can.repeat
}

impl View {
    fn of(session: &Session, own: Option<&str>, (stage, heard): (Stage, Modes)) -> Self {
        let remote = asks_aeri(session, own).then_some(stage);
        let (can, modes) = match remote {
            Some(_) => (Can { shuffle: heard.shuffle.is_some(), repeat: heard.repeat.is_some() }, heard),
            None => (Can { shuffle: session.can.shuffle, repeat: session.can.repeat }, session.modes),
        };
        // Wartość, której nie da się zmienić, tylko by myliła.
        let modes = Modes { shuffle: modes.shuffle.filter(|_| can.shuffle), repeat: modes.repeat.filter(|_| can.repeat) };
        View { id: Some(session.id.clone()), can, modes, remote }
    }
}

fn popup_open(app: &AppHandle) -> bool {
    *app.state::<Dock>().popup.lock().unwrap() == Some(Popup::Music)
}

/// O otwarciu i zamknięciu okienka mówią zdarzenia.
pub(super) fn start(shared: &Arc<Shared>) {
    for event in ["open", "close"] {
        let shared = shared.clone();
        // W osobnym wątku, bo zdarzenie może przyjść w wątku okien, a on nie może czekać.
        shared.app.clone().listen_any(event, move |_| {
            let shared = shared.clone();
            thread::spawn(move || shared.tell_modes());
        });
    }
}

impl Shared {
    fn modes(&self) -> View {
        let heard = self.remote.state();
        let others = self.others();
        let board = self.board.lock().unwrap();
        let own = board.own.as_deref();
        pick(&board.sessions, own, others).map(|session| View::of(session, own, heard)).unwrap_or_default()
    }

    /// Z Aeri rozmawiamy tylko wtedy, gdy okienko jest otwarte i pokazuje właśnie jego.
    fn needs_aeri(&self) -> bool {
        if !popup_open(&self.app) {
            return false;
        }
        let others = self.others();
        let board = self.board.lock().unwrap();
        let own = board.own.as_deref();
        pick(&board.sessions, own, others).is_some_and(|session| asks_aeri(session, own))
    }

    /// Łączy się z Aeri albo rozłącza, a okienku mówi, co się zmieniło.
    pub(super) fn tell_modes(self: &Arc<Self>) {
        let shared = self.clone();
        self.remote.settle(|| self.needs_aeri(), move || shared.tell_modes());
        let mut told = self.told_modes.lock().unwrap();
        let now = self.modes();
        if *told != now {
            *told = now.clone();
            let _ = self.app.emit("music-modes", now);
        }
    }

    /// Odpowiada, czy odtwarzacz pokazał już nową wartość.
    pub(super) fn change(&self, media: &Media, id: &str, change: Change) -> Reply<bool> {
        let find = || {
            let board = self.board.lock().unwrap();
            let session = board.sessions.iter().find(|session| session.id == id)?;
            Some((session.can, session.modes, asks_aeri(session, board.own.as_deref())))
        };
        let (can, now, aeri) = find().ok_or(words::pick("Ten odtwarzacz został już zamknięty.", "This player has already been closed."))?;
        if aeri {
            return self.remote.order(|now| change.goal(now)).map(|()| true);
        }
        let able = match change {
            Change::Shuffle(_) => can.shuffle,
            Change::Repeat(_) => can.repeat,
        };
        let goal = change.goal(now).filter(|_| able);
        let goal = goal.ok_or(words::pick("Ten odtwarzacz na to nie pozwala.", "This player does not allow that."))?;
        media.order(id, match goal {
            Goal::Shuffle(on) => Action::Shuffle(on),
            Goal::Repeat(repeat) => Action::Repeat(repeat),
        })?;
        // Następne kliknięcie liczy od nowego stanu, więc czekamy, aż odtwarzacz go pokaże.
        let since = Instant::now();
        loop {
            let shown = find().map(|(_, now, _)| goal.is_met(now));
            if shown != Some(false) || since.elapsed() >= EFFECT {
                return Ok(shown == Some(true));
            }
            thread::sleep(Duration::from_millis(60));
        }
    }
}

/// Losowa kolejność i powtarzanie w tym, co pokazuje okienko. Zmiany przychodzą zdarzeniem `music-modes`.
/// Strona pyta, gdy człowiek wraca do okienka, więc to też chwila na kolejną próbę z Aeri.
pub async fn music_modes(app: AppHandle) -> View {
    let shared = app.state::<Music>().shared.clone();
    let heard = shared.clone();
    shared.remote.again(move || heard.tell_modes());
    shared.modes()
}

#[cfg(test)]
mod tests {
    use super::{super::tests::session, *};

    fn modes(shuffle: Option<bool>, repeat: Option<Repeat>) -> Modes {
        Modes { shuffle, repeat }
    }

    fn json(view: &View) -> serde_json::Value {
        serde_json::to_value(view).unwrap()
    }

    #[test]
    fn a_player_shows_only_what_it_can_do() {
        let mut spotify = session("Spotify.exe", "Utwór", true, 1);
        (spotify.can.shuffle, spotify.can.repeat) = (true, true);
        spotify.modes = modes(Some(false), Some(Repeat::One));
        let ready = (Stage::Ready, modes(Some(true), Some(Repeat::All)));
        assert_eq!(
            json(&View::of(&spotify, None, ready)),
            serde_json::json!({ "id": "Spotify.exe", "can": { "shuffle": true, "repeat": true }, "shuffle": false, "repeat": "one", "remote": null }),
            "stan Aeri nie miesza się do Spotify"
        );
        let mut browser = session("Chrome", "Film", true, 1);
        browser.modes = modes(Some(false), None);
        assert_eq!(
            json(&View::of(&browser, None, ready)),
            serde_json::json!({ "id": "Chrome", "can": { "shuffle": false, "repeat": false }, "shuffle": null, "repeat": null, "remote": null })
        );
        assert_eq!(
            json(&View::default()),
            serde_json::json!({ "id": null, "can": { "shuffle": false, "repeat": false }, "shuffle": null, "repeat": null, "remote": null })
        );
    }

    #[test]
    fn aeri_says_what_is_missing() {
        let aeri = session("ytm-rs.exe", "Utwór", true, 1);
        let view = |stage, now| json(&View::of(&aeri, None, (stage, now)));
        assert_eq!(
            view(Stage::Ready, modes(Some(true), Some(Repeat::All))),
            serde_json::json!({ "id": "ytm-rs.exe", "can": { "shuffle": true, "repeat": true }, "shuffle": true, "repeat": "all", "remote": "ready" })
        );
        for (stage, name) in [(Stage::Waiting, "waiting"), (Stage::Off, "off"), (Stage::Strange, "strange")] {
            let view = view(stage, Modes::default());
            assert_eq!((&view["remote"], &view["can"]["shuffle"], &view["can"]["repeat"]), (&name.into(), &false.into(), &false.into()));
        }
        // Gdyby Aeri zaczęło mówić o tym Windowsowi, nie trzeba go już pytać.
        let mut newer = aeri.clone();
        newer.can.repeat = true;
        assert!(asks_aeri(&aeri, None) && !asks_aeri(&newer, None));
    }

    #[test]
    fn a_change_without_a_value_takes_the_next_one() {
        let now = modes(Some(true), Some(Repeat::One));
        assert_eq!(Change::Shuffle(None).goal(now), Some(Goal::Shuffle(false)));
        assert_eq!(Change::Repeat(None).goal(now), Some(Goal::Repeat(Repeat::Off)));
        assert_eq!(Change::Repeat(Some(Repeat::All)).goal(now), Some(Goal::Repeat(Repeat::All)));
        assert_eq!(Change::Shuffle(None).goal(Modes::default()), None, "nie wiadomo, co przełączyć");
        assert_eq!(Change::Shuffle(Some(true)).goal(Modes::default()), Some(Goal::Shuffle(true)));
    }

    #[test]
    fn the_popup_reads_the_modes() {
        for stage in [Stage::Waiting, Stage::Ready, Stage::Off, Stage::Strange] {
            let view = View { id: Some("a".into()), can: Can { shuffle: true, repeat: false }, modes: Modes { shuffle: Some(true), repeat: Some(Repeat::One) }, remote: Some(stage) };
            let read = crate::bars::to::<face::music::card::Modes>(&view).unwrap();
            assert!(read.id.as_deref() == Some("a") && read.can.shuffle && !read.can.repeat && read.shuffle == Some(true) && read.repeat == Some(face::music::card::Again::One));
            assert_eq!(read.remote, Some(format!("{stage:?}").to_lowercase()));
        }
    }
}
