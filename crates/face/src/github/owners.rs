//! Organizacje dodane ręcznie i przypięte repozytoria. Pyta się o nie dopiero, gdy są potrzebne.

use super::{
    data::{Account, Lists, Pinned, Repo, Trouble, Visit},
    owner_of, short_name, Ask, GitHub, Wait, FRESH,
};
use canvas::{node::Id, stage::Cx};
use std::collections::HashMap;

/// Odpowiedź, o którą pytamy raz, i co z niej zostało.
pub struct Shelf<T> {
    pub data: Option<T>,
    pub trouble: Option<Trouble>,
    at: i64,
    pub asked: Option<u64>,
}

impl<T> Default for Shelf<T> {
    fn default() -> Self {
        Shelf { data: None, trouble: None, at: i64::MIN / 2, asked: None }
    }
}

impl<T> Shelf<T> {
    /// Czy trzeba zapytać. Po nieudanym pytaniu nie ma czego długo trzymać.
    pub fn stale(&self, now: i64, fresh: i64) -> bool {
        self.asked.is_none() && now - self.at > if self.trouble.is_some() { fresh.min(FRESH) } else { fresh }
    }
    /// Zmiana po naszej stronie. Trwające pytanie już jej nie nadpisze.
    pub fn put(&mut self, data: T, at: i64) {
        *self = Shelf { data: Some(data), trouble: None, at, asked: None };
    }
    pub fn hear(&mut self, turn: u64, reply: Result<T, Trouble>, at: i64) {
        if self.asked != Some(turn) {
            return;
        }
        (self.asked, self.at) = (None, at);
        match reply {
            Ok(data) => (self.data, self.trouble) = (Some(data), None),
            Err(trouble) => self.trouble = Some(trouble),
        }
    }
}

#[derive(Default)]
pub struct Owners {
    pub pins: Shelf<Lists>,
    visits: HashMap<String, Shelf<Visit>>,
}

/// Przypinanie albo odpinanie w toku, po jednym właścicielu.
pub struct Pinning {
    repo: Repo,
    on: bool,
    rest: Vec<String>,
    key: String,
    at: usize,
    entry: Pinned,
    late: bool,
}

impl Owners {
    pub fn visit(&mut self, login: &str) -> &mut Shelf<Visit> {
        self.visits.entry(login.to_owned()).or_default()
    }
    pub fn known(&self, login: &str) -> Option<&Shelf<Visit>> {
        self.visits.get(login)
    }
    fn list(&self, owner: &str) -> Option<&Vec<Pinned>> {
        self.pins.data.iter().flatten().find(|(key, _)| key == owner).map(|(_, list)| list)
    }
    pub fn has(&self, owner: &str) -> bool {
        self.list(owner).is_some()
    }
    /// Zmienia listę jednego właściciela, a o reszcie nie rozstrzyga.
    pub fn change(&mut self, owner: &str, at: i64, change: impl FnOnce(Vec<Pinned>) -> Vec<Pinned>) {
        let mut lists = self.pins.data.take().unwrap_or_default();
        match lists.iter_mut().find(|(key, _)| key == owner) {
            Some((_, list)) => *list = change(std::mem::take(list)),
            None => lists.push((owner.to_owned(), change(Vec::new()))),
        }
        self.pins.put(lists, at);
    }
    /// Przypięte u jednego właściciela, a bez niego u wszystkich, każde raz.
    pub fn pinned(&self, owner: &str) -> Vec<Pinned> {
        let mut found: Vec<Pinned> = Vec::new();
        for (_, list) in self.pins.data.iter().flatten().filter(|(key, _)| owner.is_empty() || key == owner) {
            for repo in list {
                if !found.iter().any(|one| one.repo.name == repo.repo.name) {
                    found.push(repo.clone());
                }
            }
        }
        found
    }
    /// Bez listy właściciela nie wiadomo, czy to repozytorium nie jest już u niego przypięte.
    pub fn can_pin(&self, repo: &str, owner: &str) -> bool {
        self.has(if owner.is_empty() { owner_of(repo) } else { owner })
    }
    pub fn clear(&mut self) {
        *self = Owners::default();
    }
}

impl GitHub {
    pub(super) fn ask_pins(&mut self) {
        let turn = self.ask(Ask::Pinned, Wait::Pins);
        self.owners.pins.asked = Some(turn);
    }
    pub(super) fn ask_visit(&mut self, login: String) {
        let turn = self.ask(Ask::Visit(login.clone()), Wait::Visit(login.clone()));
        self.owners.visit(&login).asked = Some(turn);
    }

    /// Organizacje w kolejności ustawionej przez człowieka, a nieustawione na końcu.
    pub(super) fn everyone(&self) -> Vec<Account> {
        let mut all: Vec<Account> = self.accounts().cloned().collect();
        let order = self.side.order().unwrap_or(&self.data.order);
        all.sort_by_key(|account| order.iter().position(|login| *login == account.login).unwrap_or(usize::MAX));
        all
    }

    /// Repozytoria właściciela; `None`, gdy o dodanym jeszcze nic nie wiadomo.
    pub(super) fn repos_of(&self, login: &str) -> Option<Vec<Repo>> {
        if self.is_added(login) {
            return Some(self.owners.known(login)?.data.as_ref()?.repos.clone());
        }
        Some(self.data.now.iter().flat_map(|now| &now.repos).filter(|repo| login.is_empty() || repo.owner == login).cloned().collect())
    }

    /// Przypina albo odpina. Bez wybranego właściciela liczy się ten, do którego repozytorium należy.
    pub(super) fn pin(&mut self, name: &str, on: bool, cx: &mut Cx) {
        let known = self.repos_of(&self.owner).into_iter().flatten().chain(self.owners.pinned("").into_iter().map(|pinned| pinned.repo)).find(|repo| repo.name == name);
        let Some(repo) = known else { return };
        let rest = if on {
            vec![if self.owner.is_empty() { owner_of(name).to_owned() } else { self.owner.clone() }]
        } else {
            let lists = self.owners.pins.data.iter().flatten();
            lists.filter(|(key, list)| (self.owner.is_empty() || *key == self.owner) && list.iter().any(|one| one.repo.name == name)).map(|(key, _)| key.clone()).rev().collect()
        };
        // Klawiatura zostaje przy tej samej pinezce, a gdy wiersz zniknie z listy, przy następnej.
        let pin = |name: &str| Id::from("pin").of(name);
        if !on && self.tab == super::Tab::Pinned && self.trail.is_empty() && cx.focused(pin(name)) {
            let list = self.owners.pinned(&self.owner);
            let at = list.iter().position(|one| one.repo.name == name).unwrap_or(0);
            match list.get(at + 1).or_else(|| at.checked_sub(1).and_then(|at| list.get(at))) {
                Some(next) => cx.focus(pin(&next.repo.name)),
                None => self.search.focus(cx),
            }
        }
        // To pytanie właśnie przepada, a mogło dotyczyć kogoś nowego na liście.
        let late = self.owners.pins.asked.is_some();
        self.pin_next(Pinning { repo, on, rest, key: String::new(), at: 0, entry: Pinned::default(), late });
    }

    fn pin_next(&mut self, mut step: Pinning) {
        while let Some(key) = step.rest.pop() {
            let name = &step.repo.name;
            let Some(before) = self.owners.list(&key) else { continue };
            let at = before.iter().position(|one| one.repo.name == *name);
            if at.is_some() == step.on {
                continue;
            }
            // Zapisane mogło być jeszcze pod dawną nazwą.
            let entry = at.map_or_else(|| Pinned { repo: step.repo.clone(), saved: name.clone() }, |at| before[at].clone());
            (step.key, step.at, step.entry) = (key.clone(), at.unwrap_or(0), entry.clone());
            let (on, name, unix) = (step.on, name.clone(), self.unix());
            let ask = Ask::Pin { owner: key.clone(), name: name.clone(), saved: entry.saved.clone(), on };
            self.owners.change(&key, unix, |mut list| {
                if on { list.push(entry) } else { list.retain(|one| one.repo.name != name) }
                list
            });
            self.ask(ask, Wait::Pin(Box::new(step)));
            return;
        }
        if step.late {
            self.ask_pins();
        }
    }

    /// Program odpowiedział na jedno przypięcie.
    pub(super) fn pinned_one(&mut self, step: Pinning, trouble: Option<Trouble>) {
        let Some(trouble) = trouble else { return self.pin_next(step) };
        // W międzyczasie mogło się zmienić konto, a wtedy nie ma czego cofać.
        if self.owners.has(&step.key) {
            let Pinning { on, at, entry, key, .. } = &step;
            self.owners.change(key, self.unix(), |mut list| {
                if *on { list.retain(|one| one.repo.name != entry.repo.name) } else { list.insert((*at).min(list.len()), entry.clone()) }
                list
            });
        }
        self.data.trouble = Some(trouble);
        if step.late {
            self.ask_pins();
        }
    }

    /// Nowa kolejność przypiętych u jednego właściciela. Nazwane idą na początek, reszta za nimi.
    pub(super) fn arrange_pins(&mut self, owner: String, names: Vec<String>) {
        let before = self.owners.list(&owner).cloned().unwrap_or_default();
        let late = self.owners.pins.asked.is_some();
        self.owners.change(&owner, self.unix(), |mut list| {
            list.sort_by_key(|one| names.iter().position(|name| *name == one.repo.name).unwrap_or(usize::MAX));
            list
        });
        self.ask(Ask::ArrangePins { owner: owner.clone(), names }, Wait::ArrangePins { owner, before, late });
    }

    pub(super) fn arrange(&mut self, owners: Vec<String>) {
        let before = std::mem::replace(&mut self.data.order, owners.clone());
        self.ask(Ask::Arrange(owners), Wait::Arrange(before));
    }

    pub(super) fn fold(&mut self, login: String, on: bool) {
        let before = self.data.folded.clone();
        self.data.folded.retain(|each| *each != login);
        if on {
            self.data.folded.push(login.clone());
        }
        self.ask(Ask::Fold { login, on }, Wait::Fold(before));
    }

    /// Repozytoria do pokazania pod nazwą: samo repozytorium, a na liście wszystkich razem z właścicielem.
    pub(super) fn named(&self, repo: &str) -> String {
        if self.owner.is_empty() { repo.to_owned() } else { short_name(repo).to_owned() }
    }
}
