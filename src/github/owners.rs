//! Organizacje dodane ręcznie i przypięte repozytoria.

use super::{tell_view, Github};
use crate::config::{lenient, Store};
use github::{same, Account, Gh, Pinned, Pins, Repo, Trouble};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;
use tauri::{async_runtime::spawn_blocking, AppHandle, Manager};

/// Tyle osób i organizacji można dodać, i tyle repozytoriów przypiąć u jednej.
const MOST: usize = 50;

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Options {
    /// Dodane ręcznie: konto nie musi do nich należeć.
    pub added: Vec<Account>,
    /// Co zmienić w przypiętych z profilu na GitHubie, u każdego właściciela osobno.
    pub pins: BTreeMap<String, Pins>,
}

/// Zepsuty wpis wraca do domyślnego i nie zabiera ze sobą innych ustawień.
pub fn options_from_file<'de, D: Deserializer<'de>>(from: D) -> Result<Options, D::Error> {
    lenient(from).map(Option::unwrap_or_default)
}

impl Options {
    fn add(&mut self, account: Account) -> Result<(), Trouble> {
        if self.added.iter().any(|known| same(&known.login, &account.login)) {
            return Ok(());
        }
        if self.added.len() == MOST {
            return Err(Trouble::Other(format!("Na liście jest już {MOST} dodanych. Usuń którąś, żeby zrobić miejsce.")));
        }
        self.added.push(account);
        Ok(())
    }

    fn remove(&mut self, login: &str) {
        self.added.retain(|known| known.login != login);
        self.pins.remove(login);
    }

    /// Przypina albo odpina. Na GitHubie repozytorium może się już nazywać inaczej (`name`) niż wtedy, gdy je zapisano (`saved`).
    fn pin(&mut self, owner: String, name: String, saved: String, on: bool) -> Result<(), Trouble> {
        let pins = self.pins.entry(owner).or_default();
        let other = |known: &String| !same(known, &name) && !same(known, &saved);
        if on && pins.added.iter().filter(|known| other(known)).count() >= MOST {
            return Err(Trouble::Other(format!("Można przypiąć najwyżej {MOST} repozytoriów.")));
        }
        pins.added.retain(other);
        pins.removed.retain(other);
        let list = if on { &mut pins.added } else { &mut pins.removed };
        list.push(name);
        // Na profilu mieści się sześć, więc dawno odpięte nie mają już czego zasłaniać.
        pins.removed.drain(..pins.removed.len().saturating_sub(MOST));
        Ok(())
    }

    /// Każdy raz: dodana organizacja mogła się później znaleźć wśród własnych.
    fn wanted(&self, owners: Vec<String>) -> Vec<(String, Pins)> {
        let added = self.added.iter().map(|account| account.login.clone()).filter(|login| !owners.iter().any(|own| same(own, login)));
        let all: Vec<String> = owners.iter().cloned().chain(added).collect();
        all.into_iter().map(|owner| (owner.clone(), self.pins.get(&owner).cloned().unwrap_or_default())).collect()
    }
}

fn change(app: &AppHandle, change: impl FnOnce(&mut Options) -> Result<(), Trouble>) -> Result<(), Trouble> {
    let mut done = Ok(());
    app.state::<Store>().update(|config| done = change(&mut config.github_more)).map_err(Trouble::Other)?;
    done
}

async fn aside<T: Send + 'static>(work: impl FnOnce() -> Result<T, Trouble> + Send + 'static) -> Result<T, Trouble> {
    spawn_blocking(work).await.map_err(|e| Trouble::Other(e.to_string()))?
}

/// Ktoś z bliska: kim jest i co ma.
#[derive(Serialize)]
pub struct Visit {
    account: Account,
    repos: Vec<Repo>,
}

#[tauri::command]
pub async fn github_visit(login: String) -> Result<Visit, Trouble> {
    aside(move || github::visit(&Gh::find()?, &login).map(|(account, repos)| Visit { account, repos })).await
}

/// Dodaje organizację albo osobę z tego, co człowiek wpisał lub wkleił.
#[tauri::command]
pub async fn github_add_owner(app: AppHandle, text: String) -> Result<Visit, Trouble> {
    aside(move || {
        let login = github::owner_in(&text).ok_or_else(|| Trouble::Other("Wpisz nazwę organizacji albo wklej adres jej strony na GitHubie.".into()))?;
        let (account, repos) = github::visit(&Gh::find()?, login)?;
        let listed = {
            let state = app.state::<Github>();
            let board = state.board.lock().unwrap();
            board.now.iter().flat_map(|now| &now.owners).any(|known| known.login == account.login)
        };
        if !listed {
            change(&app, |options| options.add(account.clone()))?;
            tell_view(&app);
        }
        Ok(Visit { account, repos })
    })
    .await
}

#[tauri::command]
pub async fn github_remove_owner(app: AppHandle, login: String) -> Result<(), Trouble> {
    change(&app, |options| {
        options.remove(&login);
        Ok(())
    })?;
    tell_view(&app);
    Ok(())
}

/// Przypięte u wszystkich naraz: jedno pytanie do GitHuba.
#[tauri::command]
pub async fn github_pinned(app: AppHandle) -> Result<Vec<(String, Vec<Pinned>)>, Trouble> {
    let owners = {
        let state = app.state::<Github>();
        let board = state.board.lock().unwrap();
        board.now.iter().flat_map(|now| &now.owners).map(|owner| owner.login.clone()).collect()
    };
    let wanted = app.state::<Store>().get().github_more.wanted(owners);
    aside(move || github::pinned(&Gh::find()?, &wanted)).await
}

/// Przypina albo odpina jedno repozytorium u jednego właściciela.
#[tauri::command]
pub async fn github_pin(app: AppHandle, owner: String, name: String, saved: String, on: bool) -> Result<(), Trouble> {
    change(&app, |options| options.pin(owner, name, saved, on))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn account(login: &str) -> Account {
        Account { login: login.into(), name: login.into(), avatar: String::new() }
    }

    #[test]
    fn added_owner_comes_once_and_leaves_with_its_pins() {
        let mut options = Options::default();
        assert!(options.add(account("Firma")).is_ok() && options.add(account("firma")).is_ok() && options.added.len() == 1);
        options.pin("Firma".into(), "Firma/panel".into(), "Firma/panel".into(), true).unwrap();
        let wanted = options.wanted(vec!["ada".into()]);
        assert_eq!(wanted, [("ada".into(), Pins::default()), ("Firma".into(), Pins { added: vec!["Firma/panel".into()], removed: vec![] })]);
        assert_eq!(options.wanted(vec!["firma".into()]).len(), 1, "dodana stała się własna");
        options.remove("Firma");
        assert!(options.added.is_empty() && options.pins.is_empty());
    }

    #[test]
    fn only_what_the_person_changed_is_kept() {
        let mut options = Options::default();
        let mut pin = |name: &str, saved: &str, on| {
            let done = options.pin("firma".into(), name.into(), saved.into(), on);
            let Pins { added, removed } = options.pins["firma"].clone();
            (done.is_ok(), added.join(","), removed.join(","))
        };
        let kept = |added: &str, removed: &str| (true, added.to_owned(), removed.to_owned());
        assert_eq!(pin("a", "a", true), kept("a", ""));
        assert_eq!(pin("z-profilu", "z-profilu", false), kept("a", "z-profilu"));
        assert_eq!(pin("Z-Profilu", "Z-Profilu", true), kept("a,Z-Profilu", ""));
        assert_eq!(pin("nowa-nazwa", "a", false), kept("Z-Profilu", "nowa-nazwa"), "zapisane pod dawną nazwą");
        for at in 0..MOST - 1 {
            assert!(pin(&at.to_string(), &at.to_string(), true).0);
        }
        assert!(!pin("za-duzo", "za-duzo", true).0 && pin("7", "7", true).0, "pełna lista przyjmuje to, co już na niej jest");
        for at in 0..MOST + 5 {
            pin(&format!("x{at}"), &format!("x{at}"), false);
        }
        assert!(options.pins["firma"].removed.len() == MOST && options.pins["firma"].added.len() == MOST);
    }

    #[test]
    fn broken_entry_does_not_take_other_settings() {
        #[derive(Deserialize)]
        struct File(#[serde(deserialize_with = "options_from_file")] Options);
        let read = |value| serde_json::from_value::<File>(value).unwrap().0;
        assert!(read(json!({ "added": "zepsute" })).added.is_empty());
        let kept = serde_json::to_value(Options { added: vec![account("firma")], pins: [("firma".into(), Pins { added: vec!["firma/a".into()], removed: vec![] })].into() }).unwrap();
        assert_eq!((read(kept.clone()).added.len(), read(kept).pins["firma"].added.len()), (1, 1));
    }
}
