//! Kolejność w Launchpadzie: programy i foldery. Same rachunki na listach i zawsze nowa lista
//! zamiast zmiany starej.

use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    sync::atomic::{AtomicU32, Ordering},
};

/// Miejsce w zapisanym układzie (`Slot` z src/launchpad.rs): program albo folder.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Slot {
    App { target: String },
    Folder { name: String, items: Vec<String> },
}

/// Po tym poznaje się pozycję w następnej klatce. Do zapisu nie trafia.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Key {
    App(String),
    Folder(u32),
}

#[derive(Clone, PartialEq, Debug)]
pub enum Entry {
    App(String),
    Folder { id: u32, name: String, items: Vec<String> },
}

fn group(name: &str, items: Vec<String>) -> Entry {
    static MADE: AtomicU32 = AtomicU32::new(0);
    Entry::Folder { id: MADE.fetch_add(1, Ordering::Relaxed), name: name.into(), items }
}

impl Entry {
    pub fn key(&self) -> Key {
        match self {
            Entry::App(target) => Key::App(target.clone()),
            Entry::Folder { id, .. } => Key::Folder(*id),
        }
    }
    pub fn is(&self, key: &Key) -> bool {
        match (self, key) {
            (Entry::App(target), Key::App(other)) => target == other,
            (Entry::Folder { id, .. }, Key::Folder(other)) => id == other,
            _ => false,
        }
    }
    pub fn items(&self) -> Option<&[String]> {
        match self {
            Entry::Folder { items, .. } => Some(items),
            Entry::App(_) => None,
        }
    }
    /// Jest tym programem albo go w sobie ma.
    pub fn holds(&self, target: &str) -> bool {
        match self {
            Entry::App(own) => own == target,
            Entry::Folder { items, .. } => items.iter().any(|item| item == target),
        }
    }
}

/// Folder bez ikon znika, a z jedną ikoną ustępuje jej miejsca.
pub fn tidy(list: &[Entry]) -> Vec<Entry> {
    list.iter().flat_map(|one| match one.items() {
        Some(items) if items.len() < 2 => items.iter().cloned().map(Entry::App).collect(),
        _ => vec![one.clone()],
    }).collect()
}

/// Zapisana kolejność bez programów, których już nie ma i bez powtórzeń; nowe stają na końcu, tak jak idą w `apps`.
pub fn settle<'a>(saved: &[Slot], apps: impl Iterator<Item = &'a str> + Clone) -> Vec<Entry> {
    let mut left: HashSet<&str> = apps.clone().collect();
    let mut known = Vec::new();
    for slot in saved {
        match slot {
            Slot::App { target } => known.extend(left.remove(target.as_str()).then(|| Entry::App(target.clone()))),
            Slot::Folder { name, items } => known.push(group(name, items.iter().filter(|target| left.remove(target.as_str())).cloned().collect())),
        }
    }
    let mut all = tidy(&known);
    all.extend(apps.filter(|target| left.remove(target)).map(|target| Entry::App(target.into())));
    all
}

/// Widoczny układ do zapisu.
pub fn bare(list: &[Entry]) -> Vec<Slot> {
    tidy(list).into_iter().map(|one| match one {
        Entry::App(target) => Slot::App { target },
        Entry::Folder { name, items, .. } => Slot::Folder { name, items },
    }).collect()
}

/// Układ do zapisu: to, co widać (`seen`), i programy, których teraz nie ma, tam, gdzie stały w poprzednim zapisie (`old`).
/// Program bywa nieobecny tylko na chwilę, na przykład w trakcie aktualizacji, i ma wrócić na swoje miejsce.
pub fn keep(old: &[Slot], seen: Vec<Slot>) -> Vec<Slot> {
    fn holds(slot: &Slot, target: &str) -> bool {
        match slot {
            Slot::App { target: own } => own == target,
            Slot::Folder { items, .. } => items.iter().any(|item| item == target),
        }
    }
    let place = |next: &[Slot], targets: &[String]| next.iter().rposition(|slot| targets.iter().any(|target| holds(slot, target)));
    let mut next = seen;
    let mut before: Vec<String> = Vec::new();
    for slot in old {
        let mut all: Vec<String> = Vec::new();
        for target in match slot {
            Slot::App { target } => std::slice::from_ref(target),
            Slot::Folder { items, .. } => items,
        } {
            if !all.contains(target) {
                all.push(target.clone());
            }
        }
        let (gone, here): (Vec<String>, Vec<String>) = all.iter().cloned().partition(|target| !next.iter().any(|slot| holds(slot, target)));
        if !gone.is_empty() {
            let folder = next.iter_mut().find_map(|one| match one {
                Slot::Folder { items, .. } if here.iter().any(|target| items.contains(target)) => Some(items),
                _ => None,
            });
            if let Some(items) = folder {
                items.extend(gone);
            } else if let (Slot::Folder { name, .. }, 1) = (slot, here.len()) {
                // Folder, z którego widać jedną ikonę.
                if let Some(at) = place(&next, &here) {
                    next[at] = Slot::Folder { name: name.clone(), items: all.clone() };
                }
            } else {
                let at = place(&next, if here.is_empty() { &before } else { &here }).map_or(0, |at| at + 1);
                next.insert(at, match slot {
                    Slot::Folder { name, .. } => Slot::Folder { name: name.clone(), items: gone },
                    app => app.clone(),
                });
            }
        }
        before = all;
    }
    next
}

/// Przestawia pozycję z `from` na `to`, liczone bez niej samej.
pub fn shift<T: Clone>(list: &[T], from: usize, to: usize) -> Vec<T> {
    let mut next = list.to_vec();
    let one = next.remove(from);
    next.insert(to.min(next.len()), one);
    next
}

/// Program upuszczony na inny program tworzy z nim folder, a upuszczony na folder dokłada się do niego.
pub fn join(list: &[Entry], target: &str, onto: &Key) -> Vec<Entry> {
    list.iter().filter(|one| !matches!(one, Entry::App(own) if own == target)).map(|one| match one {
        one if !one.is(onto) => one.clone(),
        Entry::Folder { id, name, items } => Entry::Folder { id: *id, name: name.clone(), items: items.iter().cloned().chain([target.to_owned()]).collect() },
        Entry::App(first) => group("Folder", vec![first.clone(), target.to_owned()]),
    }).collect()
}

/// Program wyjęty z folderu staje zaraz za nim.
pub fn pull(list: &[Entry], folder: &Key, target: &str) -> Vec<Entry> {
    list.iter().flat_map(|one| match one {
        Entry::Folder { id, name, items } if one.is(folder) => {
            let items = items.iter().filter(|item| *item != target).cloned().collect();
            vec![Entry::Folder { id: *id, name: name.clone(), items }, Entry::App(target.into())]
        }
        _ => vec![one.clone()],
    }).collect()
}

/// Nowa nazwa albo zawartość folderu.
pub fn edit(list: &[Entry], folder: &Key, new_name: Option<&str>, new_items: Option<Vec<String>>) -> Vec<Entry> {
    list.iter().map(|one| match one {
        Entry::Folder { id, name, items } if one.is(folder) => Entry::Folder { id: *id, name: new_name.unwrap_or(name).into(), items: new_items.clone().unwrap_or_else(|| items.clone()) },
        _ => one.clone(),
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str) -> Slot {
        Slot::App { target: name.into() }
    }
    fn pack(name: &str, items: &[&str]) -> Slot {
        Slot::Folder { name: name.into(), items: items.iter().map(|item| item.to_string()).collect() }
    }
    fn now(saved: &[Slot], apps: &[&str]) -> Vec<Entry> {
        settle(saved, apps.iter().copied())
    }

    #[test]
    fn missing_programs_disappear_and_new_ones_stand_at_the_end() {
        let saved = [app("mapy"), app("dawny"), pack("Praca", &["poczta", "dawny", "czat"]), pack("Puste", &["znikły"]), pack("Para", &["notatki", "znikły"]), app("mapy")];
        let list = now(&saved, &["czat", "łączność", "mapy", "notatki", "poczta", "zdrowie"]);
        assert_eq!(bare(&list), [app("mapy"), pack("Praca", &["poczta", "czat"]), app("notatki"), app("łączność"), app("zdrowie")]);
    }

    /// Program bywa nieobecny tylko w trakcie aktualizacji.
    #[test]
    fn a_missing_program_keeps_its_place_in_what_is_saved() {
        let old = [app("mapy"), app("dawny"), pack("Praca", &["poczta", "dawny", "czat"]), pack("Puste", &["znikły"]), pack("Para", &["notatki", "znikły"]), app("mapy")];
        let seen = vec![pack("Praca", &["poczta", "czat"]), app("notatki"), app("mapy"), app("łączność")];
        // `dawny` stoi za Mapami, a folder bez widocznych ikon wraca za tym, co stało przed nim.
        assert_eq!(keep(&old, seen), [pack("Praca", &["poczta", "czat"]), app("notatki"), app("mapy"), app("dawny"), pack("Puste", &["znikły"]), app("łączność")]);
        assert_eq!(keep(&[pack("Para", &["a", "b"]), app("c")], vec![app("c"), app("a")]), [app("c"), pack("Para", &["a", "b"])]);
        assert_eq!(keep(&[app("a"), pack("P", &["b", "c", "d"])], vec![app("x"), pack("Nowa", &["b", "x"]), app("c")]), [app("a"), app("x"), pack("Nowa", &["b", "x", "d"]), app("c")]);
        assert_eq!(keep(&[], vec![app("a")]), [app("a")]);
    }

    #[test]
    fn icons_make_folders_and_leave_them() {
        let list = now(&[], &["a", "b", "c"]);
        let two = join(&list, "a", &Key::App("c".into()));
        assert_eq!(bare(&two), [app("b"), pack("Folder", &["c", "a"])]);
        let key = two[1].key();
        let three = join(&two, "b", &key);
        assert_eq!(bare(&three), [pack("Folder", &["c", "a", "b"])]);
        assert_eq!(bare(&pull(&three, &key, "a")), [pack("Folder", &["c", "b"]), app("a")]);
        let named = edit(&three, &key, Some("Gry"), None);
        assert_eq!(bare(&edit(&named, &key, None, Some(vec!["b".into()]))), [app("b")], "folder z jedną ikoną się rozpada");
        assert_eq!((shift(&[1, 2, 3], 0, 1), shift(&[1, 2, 3], 2, 0)), (vec![2, 1, 3], vec![3, 1, 2]));
    }
}
