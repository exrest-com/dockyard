//! Organizacje dodane ręcznie i przypięte repozytoria.

use super::{tell_view, Github};
use crate::config::{lenient, Store};
use github::{Account, Gh, Pins, Repo, Trouble};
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
    /// Własne przypięte. Kogo tu nie ma, ten ma przypięte ze swojego profilu na GitHubie.
    pub pins: BTreeMap<String, Vec<String>>,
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

    /// Zmienia jeden wpis, a reszta listy zostaje: mogą na niej być repozytoria, których to konto nie widzi.
    /// `shown` to przypięte z profilu na GitHubie; liczy się tylko, dopóki człowiek nie ma własnej listy.
    fn pin(&mut self, owner: String, name: String, on: bool, shown: Vec<String>) -> Result<(), Trouble> {
        let mut names = self.pins.get(&owner).cloned().unwrap_or(shown);
        names.retain(|known| !same(known, &name));
        if on {
            if names.len() >= MOST {
                return Err(Trouble::Other(format!("Można przypiąć najwyżej {MOST} repozytoriów.")));
            }
            names.push(name);
        }
        self.pins.insert(owner, names);
        Ok(())
    }

    /// Każdy raz: dodana organizacja mogła się później znaleźć wśród własnych.
    fn wanted(&self, owners: Vec<String>) -> Vec<Pins> {
        let added = self.added.iter().map(|account| account.login.clone()).filter(|login| !owners.iter().any(|own| same(own, login)));
        let all: Vec<String> = owners.iter().cloned().chain(added).collect();
        all.into_iter().map(|owner| (owner.clone(), self.pins.get(&owner).cloned())).collect()
    }
}

/// Wielkość liter w nazwie nie ma na GitHubie znaczenia.
fn same(one: &str, other: &str) -> bool {
    one.eq_ignore_ascii_case(other)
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
pub async fn github_pinned(app: AppHandle) -> Result<Vec<(String, Vec<Repo>)>, Trouble> {
    let owners = {
        let state = app.state::<Github>();
        let board = state.board.lock().unwrap();
        board.now.iter().flat_map(|now| &now.owners).map(|owner| owner.login.clone()).collect()
    };
    let wanted = app.state::<Store>().get().github_more.wanted(owners);
    aside(move || github::pinned(&Gh::find()?, &wanted)).await
}

/// Przypina albo odpina jedno repozytorium u jednego właściciela. `shown` to to, co strona ma u niego przypięte.
#[tauri::command]
pub async fn github_pin(app: AppHandle, owner: String, name: String, on: bool, shown: Vec<String>) -> Result<(), Trouble> {
    change(&app, |options| options.pin(owner, name, on, shown))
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
        options.pin("Firma".into(), "Firma/panel".into(), true, vec![]).unwrap();
        options.pin("ada".into(), "ada/a".into(), false, vec!["ada/a".into()]).unwrap();
        let wanted = options.wanted(vec!["ada".into(), "ewa".into()]);
        assert_eq!(wanted, [("ada".into(), Some(vec![])), ("ewa".into(), None), ("Firma".into(), Some(vec!["Firma/panel".into()]))]);
        assert_eq!(options.wanted(vec!["firma".into()]).len(), 1, "dodana stała się własna");
        options.remove("Firma");
        assert!(options.added.is_empty() && options.pins.keys().eq(["ada"]));
    }

    #[test]
    fn one_pin_leaves_the_rest_alone() {
        let mut options = Options::default();
        let names = |names: &[&str]| names.iter().map(|name| format!("firma/{name}")).collect::<Vec<_>>();
        let mut pin = |name: &str, on, shown: &[&str]| {
            let done = options.pin("firma".into(), format!("firma/{name}"), on, names(shown));
            (done.is_ok(), options.pins["firma"].clone())
        };
        assert_eq!(pin("nowe", true, &["a", "tajne"]), (true, names(&["a", "tajne", "nowe"])), "zaczyna się od tych z profilu");
        assert_eq!(pin("b", true, &["a", "nowe"]), (true, names(&["a", "tajne", "nowe", "b"])), "tajnego to konto nie widzi, ale ono zostaje");
        assert_eq!(pin("a", false, &["a"]), (true, names(&["tajne", "nowe", "b"])));
        assert_eq!(pin("NOWE", true, &[]).1.len(), 3);
        for at in 3..MOST {
            assert!(pin(&at.to_string(), true, &[]).0);
        }
        let (fine, full) = pin("za-duzo", true, &[]);
        assert!(!fine && full.len() == MOST);
    }

    #[test]
    fn broken_entry_does_not_take_other_settings() {
        #[derive(Deserialize)]
        struct File(#[serde(deserialize_with = "options_from_file")] Options);
        let read = |value| serde_json::from_value::<File>(value).unwrap().0;
        assert!(read(json!({ "added": "zepsute" })).added.is_empty());
        let kept = serde_json::to_value(Options { added: vec![account("firma")], pins: [("firma".into(), vec!["firma/a".into()])].into() }).unwrap();
        assert_eq!((read(kept.clone()).added.len(), read(kept).pins["firma"].len()), (1, 1));
    }
}
