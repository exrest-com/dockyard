//! Co widać z GitHuba: okienko nad paskiem i ten sam widok w zwykłym, dużym oknie. Duże można powiększyć, zostawić otwarte
//! obok pracy i znaleźć na pasku. Tu widok dostaje od programu dane, a program od widoku prośby.

use crate::{
    bars::{self, to},
    faces,
    github::{self as gh, accounts, owners},
    hide_popup,
    own::Own,
    report, win, Popup, Reply,
};
use canvas::stage::{Cx, Stage};
use face::{
    github::{Act, Ask, Data, GitHub, Look, Spot, Trouble},
    Tell,
};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    rc::Rc,
    sync::{
        mpsc::{channel, Sender},
        Mutex,
    },
    thread,
};
use tauri::{async_runtime::spawn, AppHandle, Manager};

pub static WINDOW: Own = Own::new(
    "github-window",
    "dockyard:github",
    ("GitHub", "GitHub"),
    include_bytes!("../icons/github.png"),
    (1280.0, 860.0),
    (760.0, 480.0),
    |config| &mut config.github_frame,
);

#[derive(Default)]
pub struct Desk {
    /// Gdzie człowiek był w okienku. Zabiera to stąd duże okno.
    place: Mutex<Option<Spot>>,
    orders: Mutex<Option<Sender<(&'static str, Act)>>>,
}

pub fn start(app: &AppHandle) {
    let (orders, inbox) = channel();
    app.manage(Desk { place: Mutex::default(), orders: Mutex::new(Some(orders)) });
    let app = app.clone();
    thread::spawn(move || inbox.into_iter().for_each(|(here, act)| take(&app, here, act)));
}

/// Widok mówi nam, czego chce, i nie czeka.
fn ear(app: &AppHandle, here: &'static str) -> Tell<Act> {
    let app = app.clone();
    Rc::new(move |act| {
        if let Some(orders) = &*app.state::<Desk>().orders.lock().unwrap() {
            let _ = orders.send((here, act));
        }
    })
}

/// Widok okienka nad paskiem.
pub fn card(app: &AppHandle) -> GitHub {
    GitHub::new(ear(app, Popup::Github.shape().0), bars::clock).zone(bars::zone)
}

pub fn put(app: &AppHandle, here: &'static str, work: impl FnOnce(&mut GitHub, &mut Cx) + Send + 'static) {
    faces::post(app, move |host| {
        host.with(here, |stage: &mut Stage<GitHub>| work(&mut stage.view, &mut stage.cx));
    });
}

/// Otwiera okno albo wyciąga na wierzch to, które już jest. Bez miejsca zostaje tam, gdzie było.
pub fn open(app: &AppHandle, place: Option<Spot>) -> Reply<()> {
    let before = |exists| {
        if place.is_some() {
            *app.state::<Desk>().place.lock().unwrap() = place;
            if exists {
                put(app, WINDOW.label, |view, _| view.place_changed());
            }
        }
    };
    let owner = app.clone();
    WINDOW.open(app, false, before, move || GitHub::window(ear(&owner, WINDOW.label), bars::clock).zone(bars::zone), |_, _| {})
}

/// Duże okno ukryte na podanym ekranie.
#[cfg(test)]
pub fn trial(app: &AppHandle, screen: win::Screen) -> Option<windows::Win32::Foundation::HWND> {
    let owner = app.clone();
    WINDOW.build(app, false, Some(screen), move || GitHub::window(ear(&owner, WINDOW.label), bars::clock).zone(bars::zone))
}

fn take(app: &AppHandle, here: &'static str, act: Act) {
    match act {
        Act::State => {
            if let Some(now) = to::<Data>(&gh::github_state(app.clone())) {
                put(app, here, |view, cx| view.set(now, cx));
            }
        }
        Act::Signing => {
            let step = to(&accounts::github_signing(app.clone()));
            put(app, here, |view, cx| view.signing(step, cx));
        }
        Act::Place => {
            let place = app.state::<Desk>().place.lock().unwrap().take();
            put(app, here, |view, cx| view.place(place, cx));
        }
        Act::Refresh => gh::github_refresh(app.clone()),
        Act::Seen => drop(spawn(gh::github_seen(app.clone()))),
        Act::Open(url) => drop(spawn(gh::github_open(app.clone(), url))), // o kłopocie już powiedziało
        Act::Window(place) => {
            let app = app.clone();
            thread::spawn(move || open(&app, Some(*place)).inspect_err(|message| report(&app, message.clone()))); // okienko już się schowało
        }
        Act::StopSigning => accounts::github_sign_in_stop(app.clone()),
        Act::Title(title) => faces::hwnd(app, here).into_iter().for_each(|hwnd| win::set_title(hwnd, &title)),
        Act::Close => hide_popup(app),
        Act::Ask(turn, ask) => {
            let app = app.clone();
            spawn(async move {
                let reply = answer(app.clone(), ask).await.map_err(|trouble| to(&trouble).unwrap_or_else(|| Trouble::other("")));
                put(&app, here, move |view, cx| view.answer(turn, reply, cx));
            });
        }
    }
}

async fn answer(app: AppHandle, ask: Ask) -> Result<Value, github::Trouble> {
    fn told(done: Result<impl Serialize, github::Trouble>) -> Result<Value, github::Trouble> {
        serde_json::to_value(done?).map_err(|e| github::Trouble::Other(e.to_string()))
    }
    match ask {
        Ask::Repo(name) => told(gh::github_repo(name).await),
        Ask::Look { look, after } => gh::github_look(question(&look, after)?).await,
        Ask::Pinned => told(owners::github_pinned(app).await),
        Ask::Visit(login) => told(owners::github_visit(login).await),
        Ask::AddOwner(text) => told(owners::github_add_owner(app, text).await),
        Ask::RemoveOwner(login) => told(owners::github_remove_owner(app, login).await),
        Ask::Pin { owner, name, saved, on } => told(owners::github_pin(app, owner, name, saved, on).await),
        Ask::Arrange(owners) => told(owners::github_arrange(app, owners).await),
        Ask::ArrangePins { owner, names } => told(owners::github_arrange_pins(app, owner, names).await),
        Ask::Fold { login, on } => told(owners::github_fold(app, login, on).await),
        Ask::Accounts => told(accounts::github_accounts().await),
        Ask::Switch(login) => told(accounts::github_switch(app, login).await),
        Ask::SignIn => told(accounts::github_sign_in(app).await),
    }
}

/// Widok pyta własnymi słowami, a dalszy ciąg listy zaczyna się od `after`.
fn question(look: &Look, after: Option<String>) -> Result<github::Look, github::Trouble> {
    let asked = serde_json::to_value(look).and_then(|mut look| {
        if after.is_some() {
            look["after"] = json!(after);
        }
        serde_json::from_value(look)
    });
    asked.map_err(|e| github::Trouble::Other(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use face::github::data::State;

    #[test]
    fn the_program_understands_what_the_window_asks() {
        let repo = || "firma/panel".to_owned();
        let looks = [
            Look::Files { repo: repo(), branch: None, path: String::new(), url: None },
            Look::Pulls { repo: repo(), state: State::Open },
            Look::Pull { repo: repo(), number: 3 },
            Look::Issues { repo: repo(), state: State::Closed },
        ];
        for look in looks {
            assert!(question(&look, None).is_ok(), "{look:?}");
        }
        let more = question(&Look::Pulls { repo: repo(), state: State::Merged }, Some("dalej".into())).unwrap();
        assert!(matches!(more, github::Look::Pulls { after: Some(after), .. } if after == "dalej"));
        assert_eq!(to::<Trouble>(&github::Trouble::Offline).map(|trouble| trouble.kind), Some("offline".into()));
        assert_eq!(to::<Trouble>(&github::Trouble::Other("x".into())), Some(Trouble::other("x")));
    }
}
