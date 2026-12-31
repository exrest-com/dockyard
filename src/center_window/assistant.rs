//! Dział Asystent: o co pyta i o co prosi (`face::center::assistant`).

use super::{away, done, hear, note, put, say, widgets::{pasted, read}, Desk, WINDOW};
use crate::{agent, agent_sign, bars::{plain, to}, install, openbot::folder, voice};
use canvas::{host::Host, stage::Cx};
use face::center::{
    assistant::{voice::{Live, Load}, accounts::Login, marks, Act, Ask, Left, Said},
    Act as Order, Said as News, Window,
};
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::{json, Value};
use tauri::{
    async_runtime::{block_on, spawn},
    AppHandle, Manager,
};

pub fn start(app: &AppHandle) {
    hear(app, "assistant", |host, now: Value| {
        if let Some(said) = event(&now) {
            heard(host, said);
        }
    });
    hear(app, "install", |host, now| heard(host, Said::Programs(now)));
}

fn heard(host: &mut Host, said: Said) {
    put(host, |view: &mut Window, cx: &mut Cx| view.hear(News::Assistant(said), cx));
}

/// Zdarzenie mówi, czego dotyczy, w polu `kind`.
fn event(now: &Value) -> Option<Said> {
    fn whole<T: DeserializeOwned>(now: &Value) -> Option<T> {
        T::deserialize(now).inspect_err(|e| eprintln!("Centrum: asystent: {}", plain(e))).ok()
    }
    Some(match now["kind"].as_str()? {
        "login" => Said::Login(0, whole::<Login>(now)?),
        "accounts" => Said::Moved,
        "trouble" => Said::Trouble,
        "voice" => Said::Problem(now["problem"].as_str().map(str::to_owned)),
        "voice-live" => Said::Live(whole::<Live>(now)?),
        "voice-load" => Said::Load(whole::<Load>(now)?),
        "voice-over" => Said::Over,
        _ => return None,
    })
}

fn answer(app: &AppHandle, said: Said) {
    say(app, News::Assistant(said));
}

async fn ask(app: AppHandle, what: Ask, turn: u32) {
    let own = app.clone();
    answer(&app, match what {
        Ask::Apps => Said::Apps(turn, read(agent_sign::agent_apps().await).unwrap_or_default()),
        Ask::Accounts => Said::Accounts(turn, read(agent::agent_accounts(own).await)),
        Ask::Login => match read(agent::agent_login(own).await) {
            Ok(now) => Said::Login(turn, now),
            Err(_) => return,
        },
        Ask::Options => Said::Options(turn, to(&agent::kept(&own))),
        Ask::Links => Said::Links(turn, read(agent::agent_connections().await)),
        Ask::Speech => Said::Speech(turn, read(voice::voice_state(own).await)),
        Ask::Programs => Said::Programs(read(install::install_state(own).await).unwrap_or_default()),
        Ask::Left => {
            let left = Left::deserialize(&*own.state::<Desk>().note.lock().unwrap());
            Said::Left(left.unwrap_or_default())
        }
    });
}

/// To, co okno zostawia na swój powrót. Pusty napis zdejmuje kłopot, a brak go nie rusza.
fn kept(trouble: Option<String>, failure: Option<String>) -> Value {
    [("trouble", trouble), ("failure", failure)].into_iter().filter_map(|(name, text)| Some((name.to_owned(), json!(text?)))).collect::<serde_json::Map<_, _>>().into()
}

pub fn take(app: &AppHandle, act: Act) {
    let order = Order::Assistant(act.clone());
    let own = app.clone();
    match act {
        Act::Ask(what, turn) => drop(spawn(ask(own, what, turn))),
        Act::Note { trouble, failure } => note(app, kept(trouble, failure)),
        // Ustawienia i ikona zapisują się po kolei: liczy się ostatni wybór, a następny może przyjść od razu.
        Act::Sign(mark) => {
            let said = read(Ok(mark.name())).and_then(|mark| block_on(agent_sign::agent_sign(own, mark)));
            done(app, order, said);
        }
        Act::Own { image, source } => {
            let said = block_on(agent_sign::agent_own(own, image, source));
            done(app, order, said);
        }
        Act::Set(options) => {
            let said = read(Ok(options)).and_then(|options| block_on(agent::agent_set(own, options)));
            done(app, order, said);
        }
        Act::Speech(options) => {
            let said = read(Ok(options)).and_then(|options| block_on(voice::voice_set(own, options)));
            done(app, order, said);
        }
        Act::Pick => drop(std::thread::spawn(move || {
            let picked = folder::pick_picture(WINDOW.hwnd(), words::pick("Obrazek asystenta", "Picture of the assistant"));
            answer(&own, Said::Picked(picked.and_then(|bytes| bytes.map(|bytes| marks::read(&bytes)).transpose())));
        })),
        Act::Paste => drop(spawn(async move { answer(&own, Said::Pasted(pasted().await)) })),
        Act::Use(name) => away(app, order, |app| agent::agent_use_account(app, name)),
        Act::Add { console } => away(app, order, |app| agent::agent_add_account(app, console)),
        Act::CancelLogin => agent::agent_cancel_login(own),
        Act::Forget(name) => away(app, order, |app| agent::agent_forget_account(app, name)),
        Act::Connect { app: name, on } => away(app, order, |app| agent::agent_connect(app, name, on)),
        Act::Install => done(app, order, read(Ok("claude")).and_then(|tool| install::install_start(own, tool, false))),
        Act::Check => install::install_check(own),
        Act::Download => away(app, order, voice::voice_download),
        Act::CancelDownload => voice::voice_cancel(own),
        Act::Remove => away(app, order, voice::voice_remove),
    }
}

/// Konta, głos i aplikacje na niby. Próba o nic nie pyta programów człowieka i niczego nie zmienia.
#[cfg(test)]
pub fn pretend(app: &AppHandle, act: Act) { // bez tłumaczenia od tego miejsca
    let Act::Ask(what, turn) = act else { return };
    let link = |app: &str, name: &str, on: bool| json!({ "app": app, "name": name, "installed": true, "connected": on, "detail": "" });
    answer(app, match what {
        Ask::Apps => Said::Apps(turn, Vec::new()),
        Ask::Accounts => Said::Accounts(turn, read(Ok(json!([
            { "name": "", "email": "ada@example.org", "organization": "Firma", "plan": "team", "logged_in": true, "current": true },
            { "name": "2", "email": "bruno@example.org", "organization": null, "plan": "max", "logged_in": true, "current": false },
        ])))),
        Ask::Login => Said::Login(turn, Login::default()),
        Ask::Options => Said::Options(turn, to(&agent::Options::default())),
        Ask::Links => Said::Links(turn, read(Ok(json!([link("code", "Claude Code", true), link("desktop", "Aplikacja Claude", false)])))),
        Ask::Speech => Said::Speech(turn, read(Ok(json!({
            "options": voice::Options::default(), "installed": false, "package": { "source": "https://example.org", "download": 500_000_000, "disk": 700_000_000 },
            "voices": [{ "name": "Ola", "language": "pl-PL" }], "live": { "ready": true, "problem": null, "voices": ["marin", "cedar"] }, "loading": null, "problem": null,
        })))),
        Ask::Programs => Said::Programs(Vec::new()),
        Ask::Left => Said::Left(Left::default()),
    });
}
// bez tłumaczenia do tego miejsca

#[cfg(test)]
mod tests {
    use super::*;
    use face::center::assistant::{mind, voice as speech};

    #[test]
    fn the_window_and_the_program_mean_the_same_settings() {
        let mind = mind::Options { model: "opus".into(), ask_first: false, trust_basic: true, allow_others: true };
        let own: agent::Options = to(&mind).unwrap();
        assert_eq!((own.model.as_str(), own.ask_first, own.trust_basic, own.allow_others), ("opus", false, true, true));
        assert_eq!(to(&own), Some(mind));
        for engine in [speech::Engine::OpenAi, speech::Engine::Local] {
            let spoken = speech::Options { wake: true, phrase: "Hej".into(), voice: "Ada".into(), rate: 1.5, read: true, engine, live_voice: "ciche".into() };
            let own: voice::Options = to(&spoken).unwrap();
            assert_ne!(own, voice::Options { engine: own.engine, ..Default::default() });
            assert_eq!(to(&own), Some(spoken));
        }
    }

    #[test]
    fn events_say_what_they_are_about() {
        assert!(matches!(event(&json!({ "kind": "login", "on": true, "link": "https://example.org" })), Some(Said::Login(0, login)) if login.on && login.link.is_some()));
        assert_eq!(event(&json!({ "kind": "voice", "problem": "cisza" })), Some(Said::Problem(Some("cisza".into()))));
        assert_eq!(event(&json!({ "kind": "voice", "problem": null })), Some(Said::Problem(None)));
        assert!(matches!(event(&json!({ "kind": "voice-load", "stage": "unpacking", "done": 3, "total": 4 })), Some(Said::Load(load)) if load.stage == "unpacking" && load.total == 4.0));
        assert!(matches!(event(&json!({ "kind": "voice-live", "ready": true, "voices": ["ciche"] })), Some(Said::Live(live)) if live.ready == Some(true) && live.voices == ["ciche"]));
        assert_eq!(event(&json!({ "kind": "voice-over" })), Some(Said::Over));
        assert_eq!(event(&json!({ "kind": "nowe" })), None);
    }

    #[test]
    fn a_note_changes_only_what_it_names() {
        assert_eq!(kept(Some(String::new()), None), json!({ "trouble": "" }));
        assert_eq!(kept(None, Some("brak sieci".into())), json!({ "failure": "brak sieci" }));
    }
}
