//! Organizacje dodane ręcznie i przypięte repozytoria.

use super::{tell_view, Github};
use crate::config::{lenient, Config, Store};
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
    /// Wielkość liter w nazwie nie ma na GitHubie znaczenia.
    fn add(&mut self, account: Account) -> bool {
        let new = self.added.len() < MOST && !self.added.iter().any(|known| known.login.eq_ignore_ascii_case(&account.login));
        if new {
            self.added.push(account);
        }
        new
    }

    fn remove(&mut self, login: &str) {
        self.added.retain(|known| known.login != login);
        self.pins.remove(login);
    }

    fn pin(&mut self, owner: String, mut names: Vec<String>) {
        names.truncate(MOST);
        self.pins.insert(owner, names);
    }

    fn wanted(&self, owners: Vec<String>) -> Vec<Pins> {
        let all = owners.into_iter().chain(self.added.iter().map(|account| account.login.clone()));
        all.map(|owner| (owner.clone(), self.pins.get(&owner).cloned())).collect()
    }
}

fn change(app: &AppHandle, change: impl FnOnce(&mut Options)) -> Result<Config, Trouble> {
    app.state::<Store>().update(|config| change(&mut config.github_more)).map_err(Trouble::Other)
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
            change(&app, |options| _ = options.add(account.clone()))?;
            tell_view(&app);
        }
        Ok(Visit { account, repos })
    })
    .await
}

#[tauri::command]
pub async fn github_remove_owner(app: AppHandle, login: String) -> Result<(), Trouble> {
    change(&app, |options| options.remove(&login))?;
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

/// Cała lista przypiętych u jednego właściciela, w kolejności ze strony.
#[tauri::command]
pub async fn github_pin(app: AppHandle, owner: String, names: Vec<String>) -> Result<(), Trouble> {
    change(&app, |options| options.pin(owner, names)).map(drop)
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
        assert!(options.add(account("Firma")) && !options.add(account("firma")));
        options.pin("Firma".into(), vec!["Firma/panel".into()]);
        options.pin("ada".into(), vec![]);
        let wanted = options.wanted(vec!["ada".into(), "ewa".into()]);
        assert_eq!(wanted, [("ada".into(), Some(vec![])), ("ewa".into(), None), ("Firma".into(), Some(vec!["Firma/panel".into()]))]);
        options.remove("Firma");
        assert!(options.added.is_empty() && options.pins.keys().eq(["ada"]));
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
