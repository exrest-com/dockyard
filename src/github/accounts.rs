//! Konta z okna GitHuba: które wybrać i logowanie do następnego. Wszystko trzyma `gh`, więc zmiana działa w całym komputerze.

use super::{forget, tell, Github};
use github::{Gh, Login, Trouble};
use serde::Serialize;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc,
    },
    thread,
};
use tauri::{async_runtime::spawn_blocking, AppHandle, Manager};

/// Trwające logowanie.
#[derive(Clone, Default)]
pub struct Signing {
    stop: Arc<AtomicBool>,
    code: Option<String>,
}

/// Jak stoi logowanie, dla strony.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Step {
    on: bool,
    /// Kod do przepisania na stronie GitHuba; `None`, dopóki `gh` go nie poda.
    code: Option<String>,
    trouble: Option<Trouble>,
    /// Które to z kolei wieści. Wychodzą z kilku wątków, więc starsze mogą dojść po nowszych.
    turn: u64,
}

/// Logowanie jest najwyżej jedno. Po „Anuluj” następne może się zacząć, zanim poprzednie zdąży się skończyć,
/// więc każde odzywa się tylko we własnym imieniu.
#[derive(Default)]
pub struct Desk {
    now: Option<Signing>,
    /// Dlaczego się nie udało, gdy żadne okno nie było otwarte. Czeka na pierwsze, które zapyta.
    untold: Option<Trouble>,
    turn: u64,
}

impl Desk {
    fn step(&mut self) -> Step {
        self.turn += 1;
        let code = self.now.as_ref().and_then(|now| now.code.clone());
        Step { on: self.now.is_some(), code, trouble: self.untold.clone(), turn: self.turn }
    }

    /// `None`, gdy logowanie już trwa.
    fn begin(&mut self) -> Option<Signing> {
        self.untold = None;
        self.now.is_none().then(|| self.now.insert(Signing::default()).clone())
    }

    fn is(&self, signing: &Signing) -> bool {
        self.now.as_ref().is_some_and(|now| Arc::ptr_eq(&now.stop, &signing.stop))
    }

    fn coded(&mut self, signing: &Signing, code: String) {
        if self.is(signing) {
            self.now = Some(Signing { code: Some(code), ..signing.clone() });
        }
    }

    fn stop(&mut self) {
        self.untold = None;
        if let Some(signing) = self.now.take() {
            signing.stop.store(true, Relaxed);
        }
    }

    /// `false`, gdy to logowanie ktoś już przerwał i jego koniec nikogo nie obchodzi.
    fn end(&mut self, signing: &Signing, trouble: Option<Trouble>) -> bool {
        let last = self.is(signing);
        if last {
            (self.now, self.untold) = (None, trouble);
        }
        last
    }
}

#[tauri::command]
pub async fn github_accounts() -> Result<Vec<Login>, Trouble> {
    spawn_blocking(|| Gh::find()?.logins()).await.map_err(|e| Trouble::Other(e.to_string()))?
}

#[tauri::command]
pub async fn github_switch(app: AppHandle, login: String) -> Result<(), Trouble> {
    spawn_blocking(move || {
        Gh::find()?.switch(&login)?;
        forget(&app);
        Ok(())
    })
    .await
    .map_err(|e| Trouble::Other(e.to_string()))?
}

/// Pyta o to strona, która właśnie się otworzyła. Kłopot, o którym nikt nie słyszał, mówimy raz.
#[tauri::command]
pub fn github_signing(app: AppHandle) -> Step {
    let state = app.state::<Github>();
    let mut desk = state.signing.lock().unwrap();
    let step = desk.step();
    desk.untold = None;
    step
}

fn tell_step(app: &AppHandle) {
    let state = app.state::<Github>();
    let step = state.signing.lock().unwrap().step();
    if tell(app, "github-signing", &step) && step.trouble.is_some() {
        state.signing.lock().unwrap().untold = None;
    }
}

/// Zaczyna logowanie i mówi, jak stoi; gdy już trwa, razem z kodem. O kodzie i o końcu strona dowiaduje się ze zdarzenia,
/// bo okienko można w tym czasie zamknąć.
#[tauri::command]
pub async fn github_sign_in(app: AppHandle) -> Result<Step, Trouble> {
    let gh = Gh::find()?;
    let (begun, step) = {
        let state = app.state::<Github>();
        let mut desk = state.signing.lock().unwrap();
        (desk.begin(), desk.step())
    };
    let Some(signing) = begun else { return Ok(step) };
    tell_step(&app);
    thread::spawn(move || {
        let state = app.state::<Github>();
        let done = gh.sign_in(&signing.stop, &mut |code| {
            state.signing.lock().unwrap().coded(&signing, code);
            tell_step(&app);
        });
        let last = state.signing.lock().unwrap().end(&signing, done.clone().err());
        if done == Ok(true) {
            forget(&app);
        }
        if last {
            tell_step(&app);
        }
    });
    Ok(step)
}

#[tauri::command]
pub fn github_sign_in_stop(app: AppHandle) {
    app.state::<Github>().signing.lock().unwrap().stop();
    tell_step(&app);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(desk: &mut Desk) -> (bool, Option<String>, Option<Trouble>) {
        let Step { on, code, trouble, .. } = desk.step();
        (on, code, trouble)
    }

    #[test]
    fn next_sign_in_does_not_hear_the_one_given_up() {
        let mut desk = Desk::default();
        let first = desk.begin().unwrap();
        desk.coded(&first, "AB12-CD34".into());
        assert!(desk.begin().is_none(), "trwa jedno");
        assert_eq!(told(&mut desk), (true, Some("AB12-CD34".into()), None));
        desk.stop();
        assert!(first.stop.load(Relaxed) && told(&mut desk) == (false, None, None));

        let second = desk.begin().unwrap();
        desk.coded(&first, "AB12-CD34".into());
        assert!(!desk.end(&first, Some(Trouble::Offline)) && !second.stop.load(Relaxed));
        assert_eq!(told(&mut desk), (true, None, None));
        assert!(desk.end(&second, None) && told(&mut desk) == (false, None, None));
        let (older, newer) = (desk.step(), desk.step());
        assert!(newer.turn > older.turn);
    }

    #[test]
    fn trouble_waits_for_someone_and_goes_away_with_the_next_try() {
        let mut desk = Desk::default();
        let signing = desk.begin().unwrap();
        assert!(desk.end(&signing, Some(Trouble::Offline)));
        assert_eq!(told(&mut desk), (false, None, Some(Trouble::Offline)));
        assert!(desk.begin().is_some());
        assert_eq!(told(&mut desk), (true, None, None));
    }
}
