//! Zmiany na dysku i ich cofanie.

use crate::{
    bin,
    com::{self, Com},
    list,
    ops::{quoted, Ops, Outcome},
    path, Reply,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{hash_map::DefaultHasher, HashMap, HashSet},
    fs,
    hash::{Hash, Hasher},
    iter,
    os::windows::fs::MetadataExt,
    path::Path,
    slice,
    sync::{Mutex, MutexGuard, PoisonError},
};
use windows::{
    core::{HSTRING, PCWSTR},
    Win32::{
        Storage::FileSystem::FILE_ATTRIBUTE_DIRECTORY,
        UI::Shell::{FILEOPERATION_FLAGS, FOFX_RECYCLEONDELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_RENAMEONCOLLISION, FOF_WANTNUKEWARNING},
    },
};
use words::{pick, say};

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "what", rename_all = "lowercase")]
pub enum Act {
    Copy { paths: Vec<String>, to: String },
    Move { paths: Vec<String>, to: String },
    /// Do Kosza. Nigdy na stałe.
    Delete { paths: Vec<String> },
    Rename { path: String, name: String },
    /// Bez nazwy: „Nowy folder”, „Nowy folder (2)”…
    Folder { at: String, name: Option<String> },
    /// Z Kosza tam, gdzie leżały. `paths` to ścieżki z listy `bin:`.
    Restore { paths: Vec<String> },
    /// Cofa ostatnią zmianę zrobioną przez ten program.
    Undo,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Done {
    /// Gdzie teraz leży to, co powstało albo zmieniło miejsce. Strona to zaznacza.
    pub made: Vec<String>,
    /// Co się stało, krótko i w języku programu, gdy da się to cofnąć: „Przeniesiono do Kosza: 3”.
    pub undo: Option<String>,
    /// Człowiek przerwał albo część plików została pominięta.
    pub stopped: bool,
    /// `undo` już mówi, co zostawiono, bo nie mieści się w Koszu (zdanie z „bez …”).
    pub skipped: bool,
    /// Czego zmiana dotknęła, także gdy trafiło do Kosza i nie ma tego w `made`. Te trzy pola czyta tylko asystent.
    #[serde(skip)]
    pub changed: Vec<String>,
    /// Co miało się zmienić, a zostało po staremu.
    #[serde(skip)]
    pub left: Vec<String>,
    /// Praca stanęła w środku folderu albo pliku, więc część zawartości mogła się już zmienić.
    #[serde(skip)]
    pub halfway: bool,
}

/// Co wyszło z usuwania na stałe.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Erased {
    pub gone: usize,
    /// Coś zostało w Koszu.
    pub stopped: bool,
}

/// Pamięta zmiany, żeby dało się je cofnąć. Jedna na cały program.
#[derive(Default)]
pub struct Acts {
    changes: Mutex<Vec<Change>>,
    /// Bez okien Windows, tylko w próbach.
    quiet: bool,
}

/// Tyle zmian wstecz pamiętamy.
const REMEMBERED: usize = 20;

/// Jedna zmiana człowieka i to, co trzeba zrobić, żeby ją odwrócić.
struct Change {
    steps: Vec<Step>,
    /// Zmiana, której nie da się cofnąć w całości, też zajmuje miejsce na stosie. Bez niej „Cofnij” ruszyłoby coś
    /// starszego, o czym człowiek już nie myśli.
    lost: Option<Lost>,
}

#[derive(Clone, Debug)]
enum Step {
    /// Wraca na dawne miejsce albo do dawnej nazwy.
    Back { now: String, was: String, born: Option<u64> },
    /// Coś, co sami zrobiliśmy, idzie do Kosza, o ile nikt tam od tamtej pory nic nie zmienił.
    Scrap { now: String, born: Option<u64>, print: Print },
    /// Wraca z Kosza.
    Revive { bin: String, was: String },
}

/// Tani odcisk pliku albo zawartości folderu: ile czego jest oraz suma skrótów z nazw, rozmiarów i dat zapisu.
/// Pusty folder ma same zera.
#[derive(Clone, Debug, Default, PartialEq)]
struct Print {
    count: usize,
    sum: u64,
}

/// Tyle plików i folderów najwyżej przeglądamy po jednej zmianie. Przy większej nie obiecujemy cofnięcia.
const COUNTED: usize = 100_000;

/// Dlaczego kroku nie da się zrobić.
enum Block {
    /// Już nigdy się nie da.
    Gone(String),
    /// Da się, gdy człowiek zrobi miejsce.
    Busy(String),
}

/// Dlaczego zmiany nie da się cofnąć w całości. Słowa dobieramy dopiero przy pokazaniu, bo język mógł się zmienić.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Lost {
    Replaced,
    Halfway,
    TooMany,
    NotInBin,
    Erased,
}

impl Lost {
    fn words(self) -> &'static str {
        match self {
            Lost::Replaced => pick("Tej zmiany nie da się cofnąć, bo zastąpiła inne pliki.", "This change can't be undone, because it replaced other files."),
            Lost::Halfway => pick("Tej zmiany nie da się cofnąć, bo zatrzymała się w połowie.", "This change can't be undone, because it stopped halfway."),
            Lost::TooMany => pick("Tej zmiany nie da się cofnąć, bo objęła za dużo plików, żeby sprawdzić, co się w nich później zmieniło.", "This change can't be undone, because it covered too many files to check what changed in them later."),
            Lost::Erased => pick("Tego nie da się cofnąć, bo zostało usunięte na zawsze.", "This can't be undone, because it was deleted permanently."),
            Lost::NotInBin => pick("Tego nie da się cofnąć, bo Windows usunął to na stałe.", "This can't be undone, because Windows deleted it permanently."),
        }
    }
}

/// Zwykłe pytania zostają włączone: gdyby Windows mimo wszystko chciał usunąć coś na stałe, najpierw o to zapyta.
const TO_BIN: FILEOPERATION_FLAGS = FILEOPERATION_FLAGS(FOF_ALLOWUNDO.0 | FOFX_RECYCLEONDELETE.0 | FOF_WANTNUKEWARNING.0);

impl Acts {
    /// Wołane na osobnym, świeżym wątku: Windows pokazuje w nim swoje okna i wraca dopiero po wszystkim.
    pub fn run(&self, owner: isize, act: Act) -> Reply<Done> {
        let _com = Com::new();
        let ops = Ops { owner, quiet: self.quiet };
        match act {
            Act::Copy { paths, to } => self.transfer(&ops, &paths, &to, true),
            Act::Move { paths, to } => self.transfer(&ops, &paths, &to, false),
            Act::Delete { paths } => self.delete(&ops, &paths),
            Act::Rename { path, name } => self.rename(&ops, &path, &name),
            Act::Folder { at, name } => self.folder(&ops, &at, name),
            Act::Restore { paths } => self.restore(&ops, &paths),
            Act::Undo => self.undo(&ops),
        }
    }

    /// Usuwa na stałe, ale tylko to, co już leży w Koszu. Celowo nie jest to `Act`: asystent i „Cofnij” tego nie znają,
    /// a okno Pliki woła to dopiero po odpowiedzi człowieka. Windows o nic już nie pyta.
    pub fn erase(&self, owner: isize, paths: &[String]) -> Reply<Erased> {
        let paths = unique(paths.iter().filter_map(|path| path::normal(path)));
        if paths.is_empty() || !paths.iter().all(|path| path::in_bin(path)) {
            return Err(pick("Na zawsze usuwamy tylko to, co leży w Koszu. Nic nie zostało usunięte.", "Only things in the Recycle Bin can be deleted permanently. Nothing was deleted.").into());
        }
        let _com = Com::new();
        let binned = bin::find(&paths)?; // to, co naprawdę widać w Koszu, a nie ścieżki ze strony
        if binned.is_empty() {
            return Err(pick("Tego już nie ma w Koszu.", "This is no longer in the Recycle Bin.").into());
        }
        let own: Vec<String> = binned.iter().map(|binned| binned.path.clone()).collect();
        let outcome = Ops { owner, quiet: self.quiet }.perform(FOF_NOCONFIRMATION, &own, |operation| {
            for binned in &binned {
                unsafe { operation.DeleteItem(&bin::shell_item(binned)?, None)? };
            }
            Ok(())
        })?;
        own.iter().for_each(|path| bin::forget(path));
        let gone = own.iter().filter(|path| !path::exists(path)).count();
        if gone > 0 || outcome.halfway {
            self.remember(Change { steps: Vec::new(), lost: Some(Lost::Erased) }); // „Cofnij” nie ruszy zamiast tego czegoś starszego
        }
        outcome.check()?;
        Ok(Erased { gone, stopped: gone < own.len() })
    }

    /// Tylko do prób na własnych plikach! Windows o nic wtedy nie pyta, a na każde pytanie, także o zastąpienie pliku,
    /// pada „tak”.
    #[doc(hidden)]
    pub fn quiet() -> Self {
        Acts { quiet: true, ..Default::default() }
    }

    /// Czego dotknie teraz „Cofnij”, rzecz po rzeczy: skąd coś zabierze i gdzie to odłoży. Nic, gdy nie ma czego cofnąć.
    pub fn undoes(&self) -> Option<Vec<Vec<String>>> {
        self.changes().last().map(|change| change.steps.iter().map(|step| step.touches().map(str::to_owned).collect()).collect())
    }

    fn changes(&self) -> MutexGuard<'_, Vec<Change>> {
        self.changes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn remember(&self, change: Change) {
        if change.steps.is_empty() && change.lost.is_none() {
            return;
        }
        let mut changes = self.changes();
        changes.push(change);
        let extra = changes.len().saturating_sub(REMEMBERED);
        changes.drain(..extra);
    }

    fn transfer(&self, ops: &Ops, paths: &[String], to: &str, copy: bool) -> Reply<Done> {
        let to = target_folder(to)?;
        let goal = path::real(&to);
        let (paths, missing) = sources(paths)?;
        let mut stopped = missing;
        let (mut beside, mut away) = (Vec::new(), Vec::new());
        for path in paths {
            let own = path::real_place(&path);
            if is_real_folder(&path) && path::inside(&goal, &own) {
                return Err(say!("Folder {} nie może trafić sam do siebie.", "The folder {} can't go into itself.", quoted(&path)));
            }
            match path::parent(&own).is_some_and(|up| path::same(&up, &goal)) {
                true if copy => beside.push(path),
                true => {} // już tu leży
                false => away.push(path),
            }
        }
        // Co leżało tu wcześniej pod tą samą nazwą. Jeśli po wszystkim coś stoi w tym miejscu, to znaczy, że zostało
        // zastąpione albo dwa foldery się połączyły.
        let before: Vec<_> = away.iter().map(|path| path::long(&path::join(&to, path::last(path)))).map(|at| (stamp(&at), at.to_lowercase())).collect();
        let mut taken: HashSet<String> = before.iter().filter(|(stamp, _)| stamp.is_some()).map(|(_, at)| at.clone()).collect();
        let onto = !taken.is_empty();
        let all = [&beside[..], &away[..]].concat();

        let (mut landed, mut halfway) = (Vec::new(), false);
        let mut trouble = None;
        for (paths, flags) in [(beside, FOF_ALLOWUNDO | FOF_RENAMEONCOLLISION), (away, FOF_ALLOWUNDO)] {
            if paths.is_empty() {
                continue;
            }
            let outcome = ops.perform(flags, &paths, |operation| {
                let folder = com::item(&to)?;
                for path in &paths {
                    let item = com::item(path)?;
                    unsafe {
                        match copy {
                            true => operation.CopyItem(&item, &folder, PCWSTR::null(), None)?,
                            false => operation.MoveItem(&item, &folder, PCWSTR::null(), None)?,
                        }
                    }
                }
                Ok(())
            });
            halfway |= outcome.as_ref().is_ok_and(|outcome| outcome.halfway);
            match outcome.and_then(Outcome::check) {
                Ok(outcome) => {
                    stopped |= outcome.stopped || outcome.failed.is_some();
                    landed.extend(outcome.landed.into_iter().filter_map(|l| Some((l.from, l.to?))));
                }
                Err(words) => trouble = Some(words),
            }
        }
        // Przerwana operacja mogła zostawić pół pliku albo zabrać ten, który miała zastąpić, i nic o tym nie powiedzieć.
        let there: HashSet<String> = landed.iter().map(|(_, now): &(String, String)| now.to_lowercase()).collect();
        halfway |= (stopped || trouble.is_some()) && before.iter().any(|(then, at)| !there.contains(at) && stamp(at) != *then);
        // O folderze połączonym z istniejącym Windows nie melduje, więc patrzymy, czy na starym miejscu coś zostało.
        if !copy && trouble.is_none() && !all.iter().any(|path| path::exists(path)) {
            stopped = missing;
        }
        // Drugi plik o tej samej nazwie mógł zastąpić pierwszy.
        let fresh: Vec<_> = landed.iter().filter(|(_, now)| taken.insert(now.to_lowercase())).collect();
        let steps = match copy {
            true => scraps(fresh.iter().map(|(_, now)| now)),
            false => fresh.iter().map(|(was, now)| Step::Back { now: now.clone(), was: was.clone(), born: born(now) }).collect(),
        };
        let fresh = fresh.len();
        let moved: HashSet<String> = landed.iter().map(|(was, _)| was.to_lowercase()).collect();
        let (changed, left) = all.into_iter().partition(|path| moved.contains(&path.to_lowercase()) || !copy && !path::exists(path));
        let made: Vec<String> = unique(landed.into_iter().map(|(_, now)| now));
        let undo = told(if copy { pick("Skopiowano", "Copied") } else { pick("Przeniesiono", "Moved") }, &made, steps.len());
        self.remember(Change { lost: lost(fresh < made.len() || halfway && onto, steps.len() < fresh, halfway), steps });
        match trouble {
            Some(words) if made.is_empty() => Err(words),
            _ => Ok(Done { made, undo, stopped: stopped || trouble.is_some(), skipped: false, changed, left, halfway }),
        }
    }

    fn delete(&self, ops: &Ops, paths: &[String]) -> Reply<Done> {
        let (paths, missing) = sources(paths)?;
        let outcome = to_bin(ops, &paths)?;
        let gone: Vec<String> = outcome.landed.iter().map(|landed| landed.from.clone()).collect();
        let steps: Vec<Step> = outcome.landed.iter().filter_map(|landed| Some(Step::Revive { bin: landed.to.clone()?, was: landed.from.clone() })).collect();
        let mut undo = told(pick("Przeniesiono do Kosza", "Moved to the Recycle Bin"), &gone, steps.len());
        // Przed sprawdzeniem błędów, bo i po nieudanej operacji mogło coś zniknąć ze środka folderu.
        self.remember(Change { lost: (steps.len() < gone.len()).then_some(Lost::NotInBin).or(outcome.halfway.then_some(Lost::Halfway)), steps });
        let outcome = outcome.check()?;
        if let Some(refused) = outcome.refused.as_ref().filter(|_| outcome.landed.is_empty()) {
            return Err(will_not_fit(refused));
        }
        if let (Some(undo), Some(refused)) = (&mut undo, &outcome.refused) {
            undo.push_str(&say!(", bez {}, bo nie zmieści się w Koszu", ", without {}, because it won't fit in the Recycle Bin", quoted(refused)));
        }
        let stopped = missing || outcome.stopped || outcome.failed.is_some() || outcome.refused.is_some();
        let skipped = undo.is_some() && outcome.refused.is_some();
        let left = paths.into_iter().filter(|path| !gone.contains(path)).collect();
        Ok(Done { made: Vec::new(), undo, stopped, skipped, changed: gone, left, halfway: outcome.halfway })
    }

    fn rename(&self, ops: &Ops, path: &str, name: &str) -> Reply<Done> {
        let path = source(path)?;
        if !path::exists(&path) {
            return Err(gone(&path));
        }
        let mut name = check_name(name)?;
        // Strona zna skrót bez rozszerzenia, a bez niego przestałby być skrótem.
        let ending = list::without_ending(path::last(&path)).filter(|_| !is_real_folder(&path)).map(|start| &path::last(&path)[start.len()..]);
        if let Some(ending) = ending.filter(|ending| !name.to_lowercase().ends_with(&ending.to_lowercase())) {
            name.push_str(ending);
        }
        let old = path::last(&path);
        // Windows pokazuje „Pobrane”, choć folder nazywa się `Downloads`. Zatwierdzenie tej samej nazwy nic nie zmienia.
        if name == old || is_real_folder(&path) && name == list::name_of(&path) {
            return Ok(Done { made: vec![path], ..Default::default() });
        }
        let up = path::parent(&path).ok_or_else(not_this)?;
        if !path::same(&name, old) && path::exists(&path::join(&up, &name)) {
            return Err(taken_name(&name));
        }
        let outcome = change_name(ops, &path, &name)?.check()?;
        let Some(now) = outcome.landed.into_iter().find_map(|landed| landed.to) else {
            return Ok(Done { stopped: true, left: vec![path], ..Default::default() });
        };
        let undo = Some(say!("Zmieniono nazwę na {}", "Renamed to {}", quoted(&now)));
        self.remember(Change { steps: vec![Step::Back { born: born(&now), now: now.clone(), was: path.clone() }], lost: None });
        Ok(Done { made: vec![now], undo, changed: vec![path], ..Default::default() })
    }

    fn folder(&self, ops: &Ops, at: &str, name: Option<String>) -> Reply<Done> {
        let at = target_folder(at)?;
        let free = |name: &str| !path::exists(&path::join(&at, name));
        let name = match name {
            Some(name) => check_name(&name).and_then(|name| if free(&name) { Ok(name) } else { Err(taken_name(&name)) })?,
            None => iter::once(pick("Nowy folder", "New folder").to_owned())
                .chain((2..10_000).map(|i| say!("Nowy folder ({i})", "New folder ({i})")))
                .find(|name| free(name))
                .ok_or_else(|| pick("Za dużo tu nowych folderów. Nadaj nazwę któremuś z nich.", "There are too many new folders here. Give one of them a name."))?,
        };
        let outcome = ops
            .perform(FOF_ALLOWUNDO, &[], |operation| unsafe { operation.NewItem(&com::item(&at)?, FILE_ATTRIBUTE_DIRECTORY.0, &HSTRING::from(&name), PCWSTR::null(), None) })?
            .check()?;
        let Some(now) = outcome.landed.into_iter().find_map(|landed| landed.to) else {
            return Ok(Done { stopped: true, ..Default::default() });
        };
        self.remember(Change { steps: vec![Step::Scrap { now: now.clone(), born: born(&now), print: Print::default() }], lost: None });
        Ok(Done { undo: Some(say!("Utworzono folder {}", "Created the folder {}", quoted(&now))), changed: vec![now.clone()], made: vec![now], ..Default::default() })
    }

    fn restore(&self, ops: &Ops, paths: &[String]) -> Reply<Done> {
        let paths = unique(paths.iter().filter_map(|path| path::normal(path)));
        let mut pairs = Vec::new();
        for binned in bin::find(&paths)? {
            if let Some(home) = binned.home() {
                pairs.push((binned, home));
            }
        }
        if pairs.is_empty() {
            return Err(pick("Tego już nie ma w Koszu.", "This is no longer in the Recycle Bin.").into());
        }
        let mut stopped = pairs.len() < paths.len();
        let mut taken: HashSet<String> = pairs.iter().filter(|(_, home)| path::exists(home)).map(|(_, home)| home.to_lowercase()).collect();
        let onto = !taken.is_empty();
        let outcome = from_bin(ops, &pairs)?;
        let made = unique(outcome.landed.iter().filter_map(|landed| landed.to.clone()));
        let fresh: Vec<_> = made.iter().filter(|now| taken.insert(now.to_lowercase())).collect();
        let steps = scraps(fresh.iter().copied());
        let undo = told(pick("Przywrócono", "Restored"), &made, steps.len());
        self.remember(Change { lost: lost(fresh.len() < made.len() || outcome.halfway && onto, steps.len() < fresh.len(), outcome.halfway), steps });
        let outcome = outcome.check()?;
        stopped |= outcome.stopped || outcome.failed.is_some();
        Ok(Done { changed: made.clone(), made, undo, stopped, ..Default::default() })
    }

    fn undo(&self, ops: &Ops) -> Reply<Done> {
        // Zdejmujemy od razu: okno Windows może stać długo, a drugie „Cofnij” nie może robić tego samego naraz.
        let change = self.changes().pop().ok_or_else(|| pick("Nie ma już czego cofnąć.", "There is nothing left to undo."))?;
        let (mut ready, mut gone, mut busy) = (Vec::new(), None, None);
        let mut stays = Vec::new();
        for step in change.steps {
            match step.blocked() {
                None => ready.push(step),
                Some(Block::Gone(words)) => {
                    stays.push(step.place().to_owned());
                    gone.get_or_insert(words);
                }
                Some(Block::Busy(words)) => {
                    busy.get_or_insert((words, Vec::new())).1.push(step);
                }
            }
        }
        let mut stopped = gone.is_some() || busy.is_some() || change.lost.is_some();
        let (busy, mut left) = busy.unzip();
        if ready.is_empty() {
            if let Some(words) = busy {
                self.remember(Change { steps: left.unwrap_or_default(), lost: change.lost });
                return Err(words);
            }
            return Err(gone.or(change.lost.map(|lost| lost.words().to_owned())).unwrap_or_else(|| pick("Nie ma już czego cofnąć.", "There is nothing left to undo.").into()));
        }

        let mut made = Vec::new();
        let (mut trouble, mut halfway) = (None, false);
        let mut finished = HashSet::new();
        for part in [Step::is_back, Step::is_scrap, Step::is_revive] {
            let steps: Vec<&Step> = ready.iter().filter(|step| part(step)).collect();
            if steps.is_empty() {
                continue;
            }
            match reverse(ops, &steps).and_then(Outcome::check) {
                Ok(outcome) => {
                    stopped |= outcome.stopped || outcome.failed.is_some() || outcome.refused.is_some();
                    halfway |= outcome.halfway;
                    finished.extend(outcome.landed.iter().map(|landed| landed.from.to_lowercase()));
                    // To, co poszło do Kosza, nie jest już nigdzie do zaznaczenia.
                    made.extend(outcome.landed.into_iter().filter(|_| !steps[0].is_scrap()).filter_map(|landed| landed.to));
                    trouble = trouble.or(outcome.refused.map(|path| will_not_fit(&path)));
                }
                Err(words) => trouble = trouble.or(Some(words)),
            }
        }
        // Czego człowiek nie dokończył, może cofnąć jeszcze raz.
        let (back, mut ready): (Vec<Step>, Vec<Step>) = ready.into_iter().partition(|step| finished.contains(&step.from().to_lowercase()));
        ready.extend(left.take().unwrap_or_default());
        stays.extend(ready.iter().map(|step| step.place().to_owned()));
        self.remember(Change { steps: ready, lost: None });
        match trouble {
            Some(words) if finished.is_empty() => Err(words),
            _ => Ok(Done {
                made: unique(made),
                stopped: stopped || trouble.is_some(),
                changed: back.iter().map(|step| step.goal().to_owned()).collect(),
                left: stays,
                halfway,
                ..Default::default()
            }),
        }
    }
}

impl Step {
    fn from(&self) -> &str {
        match self {
            Step::Back { now, .. } | Step::Scrap { now, .. } => now,
            Step::Revive { bin, .. } => bin,
        }
    }

    /// Gdzie ta rzecz leży przed cofnięciem; dla wyrzuconej jej dawne miejsce, bo nazwa w Koszu nic nie mówi.
    fn place(&self) -> &str {
        match self {
            Step::Back { now, .. } | Step::Scrap { now, .. } => now,
            Step::Revive { was, .. } => was,
        }
    }

    /// Gdzie ma leżeć po cofnięciu; dla tej, która idzie do Kosza, skąd zniknie.
    fn goal(&self) -> &str {
        match self {
            Step::Back { was, .. } | Step::Revive { was, .. } => was,
            Step::Scrap { now, .. } => now,
        }
    }

    /// Miejsca poza Koszem.
    fn touches(&self) -> impl Iterator<Item = &str> {
        let (one, two) = match self {
            Step::Back { now, was, .. } => (now, Some(was)),
            Step::Scrap { now, .. } => (now, None),
            Step::Revive { was, .. } => (was, None),
        };
        iter::once(one).chain(two).map(String::as_str)
    }

    fn is_back(&self) -> bool {
        matches!(self, Step::Back { .. })
    }

    fn is_scrap(&self) -> bool {
        matches!(self, Step::Scrap { .. })
    }

    fn is_revive(&self) -> bool {
        matches!(self, Step::Revive { .. })
    }

    /// Od tamtej pory ktoś mógł te pliki ruszyć. Wtedy nie zgadujemy, tylko mówimy, co stoi na drodze.
    fn blocked(&self) -> Option<Block> {
        let changed = |now: &str, then: &Option<u64>| !path::exists(now) || born(now) != *then;
        let busy = |was: &str| Block::Busy(say!("Na dawnym miejscu jest już inne {}. Przenieś je albo zmień mu nazwę i cofnij jeszcze raz.", "There is already another {} in the old place. Move or rename it, then undo again.", quoted(was)));
        match self {
            Step::Back { now, was, born } => {
                let up = path::parent(was)?;
                if changed(now, born) {
                    Some(Block::Gone(say!("Nie da się tego cofnąć, bo {} nie ma już tam, gdzie trafiło.", "This can't be undone, because {} is no longer where it was put.", quoted(now))))
                } else if !path::exists(&up) {
                    Some(Block::Gone(say!("Nie da się tego cofnąć, bo nie ma już folderu {}.", "This can't be undone, because the folder {} no longer exists.", quoted(&up))))
                } else {
                    (!path::same(now, was) && path::exists(was)).then(|| busy(was))
                }
            }
            Step::Scrap { now, born, print } => {
                if changed(now, born) {
                    Some(Block::Gone(say!("Nie da się tego cofnąć, bo {} nie ma już tam, gdzie było.", "This can't be undone, because {} is no longer where it was.", quoted(now))))
                } else if self::print(now, print.count).as_ref() != Some(print) {
                    let now = quoted(now);
                    Some(Block::Gone(match print.count {
                        0 => say!("Folder {now} nie jest już pusty, więc zostaje.", "The folder {now} is no longer empty, so it stays."),
                        _ => say!("{now} ma już nowsze zmiany, więc zostaje.", "{now} has newer changes, so it stays."),
                    }))
                } else {
                    bin::refuses(slice::from_ref(now)).map(Block::Busy)
                }
            }
            Step::Revive { bin, was } => {
                if !path::exists(bin) {
                    Some(Block::Gone(say!("W Koszu nie ma już {}.", "{} is no longer in the Recycle Bin.", quoted(was))))
                } else {
                    path::exists(was).then(|| busy(was))
                }
            }
        }
    }
}

/// Kroki jednego rodzaju.
fn reverse(ops: &Ops, steps: &[&Step]) -> Reply<Outcome> {
    let from: Vec<String> = steps.iter().map(|step| step.from().to_owned()).collect();
    if steps.iter().any(|step| step.is_scrap()) {
        return to_bin(ops, &from);
    }
    if steps.iter().any(|step| step.is_revive()) {
        let homes: HashMap<String, &String> = steps.iter().filter_map(|step| if let Step::Revive { bin, was } = step { Some((bin.to_lowercase(), was)) } else { None }).collect();
        let pairs: Vec<_> = bin::find(&from)?.into_iter().filter_map(|binned| Some((homes.get(&binned.path.to_lowercase())?.to_string(), binned))).map(|(home, binned)| (binned, home)).collect();
        return if pairs.is_empty() { Err(pick("Tego już nie ma w Koszu.", "This is no longer in the Recycle Bin.").into()) } else { from_bin(ops, &pairs) };
    }
    ops.perform(FOF_ALLOWUNDO, &from, |operation| {
        for step in steps {
            let Step::Back { now, was, .. } = step else { continue };
            let (item, name) = (com::item(now)?, HSTRING::from(path::last(was)));
            let up = path::parent(was).unwrap_or_default();
            unsafe {
                match path::parent(now).is_some_and(|here| path::same(&here, &up)) {
                    true => operation.RenameItem(&item, &name, None)?,
                    false => operation.MoveItem(&item, &com::item(&up)?, &name, None)?,
                }
            }
        }
        Ok(())
    })
}

/// Tędy idzie każde usunięcie poza Koszem. Najpierw sami liczymy, czy Kosz je przyjmie.
fn to_bin(ops: &Ops, paths: &[String]) -> Reply<Outcome> {
    if let Some(why) = bin::refuses(paths) {
        return Err(why);
    }
    ops.perform(TO_BIN, paths, |operation| {
        for path in paths {
            unsafe { operation.DeleteItem(&com::item(path)?, None)? };
        }
        Ok(())
    })
}

fn from_bin(ops: &Ops, pairs: &[(bin::Binned, String)]) -> Reply<Outcome> {
    pairs.iter().try_for_each(|(_, home)| firm(home))?;
    let paths: Vec<String> = pairs.iter().map(|(binned, _)| binned.path.clone()).collect();
    for (_, home) in pairs {
        // Folder, w którym leżały, też mógł zniknąć. Windows odtwarza go tak samo.
        let up = path::parent(home).ok_or_else(not_this)?;
        fs::create_dir_all(path::raw(&up)).map_err(|_| say!("Nie da się odtworzyć folderu {}, z którego to usunięto.", "Could not recreate the folder {} this was deleted from.", quoted(&up)))?;
    }
    let outcome = ops.perform(FOF_ALLOWUNDO, &paths, |operation| {
        for (binned, home) in pairs {
            let up = com::item(&path::parent(home).unwrap_or_default())?;
            unsafe { operation.MoveItem(&bin::shell_item(binned)?, &up, &HSTRING::from(path::last(home)), None)? };
        }
        Ok(())
    })?;
    outcome.landed.iter().for_each(|landed| bin::forget(&landed.from));
    Ok(outcome)
}

fn change_name(ops: &Ops, path: &str, name: &str) -> Reply<Outcome> {
    ops.perform(FOF_ALLOWUNDO, &[path.to_owned()], |operation| unsafe { operation.RenameItem(&com::item(path)?, &HSTRING::from(name), None) })
}

fn not_this() -> &'static str {
    pick("Tego nie da się zmienić.", "This can't be changed.")
}

fn gone(path: &str) -> String {
    say!("{} już nie ma.", "{} no longer exists.", quoted(path))
}

fn taken_name(name: &str) -> String {
    say!("Nazwa „{name}” jest już tu zajęta. Wybierz inną.", "The name “{name}” is already taken here. Choose another one.")
}

fn will_not_fit(path: &str) -> String {
    say!("{} nie trafi do Kosza, tylko zniknie na stałe, więc zostaje na miejscu.", "{} would be deleted permanently instead of going to the Recycle Bin, so it stays in place.", quoted(path))
}

/// Folder, do którego coś trafi.
fn target_folder(path: &str) -> Reply<String> {
    let path = path::normal(path).ok_or_else(|| pick("Tu nie da się nic włożyć.", "Nothing can be put here."))?;
    if path::in_bin(&path) {
        return Err(pick("Tu nie da się nic włożyć.", "Nothing can be put here.").into());
    }
    firm(&path)?;
    let path = path::long(&path);
    match fs::metadata(path::raw(&path)) {
        Ok(about) if about.is_dir() => Ok(path),
        Ok(_) => Err(say!("{} to nie folder.", "{} is not a folder.", quoted(&path))),
        Err(e) => Err(list::trouble(&path, &e)),
    }
}

fn source(path: &str) -> Reply<String> {
    let path = path::normal(path).filter(|path| !path::is_root(path)).ok_or_else(not_this)?;
    if path::in_bin(&path) {
        return Err(say!("{} leży w Koszu. Najpierw przywróć.", "{} is in the Recycle Bin. Restore it first.", quoted(&path)));
    }
    firm(&path)?;
    Ok(path::long(&path))
}

/// Odmawia, gdy Windows wziąłby tę ścieżkę za inną.
fn firm(path: &str) -> Reply<()> {
    path::slippery(path).map_or(Ok(()), |name| {
        Err(say!("Nazwa „{name}” kończy się kropką albo spacją. Windows gubi taką końcówkę i mógłby ruszyć inny plik, więc nic nie zostało zmienione.", "The name “{name}” ends with a dot or a space. Windows drops such an ending and could touch another file, so nothing was changed."))
    })
}

/// Pliki do ruszenia, każdy raz, i czy któregoś już nie ma. Plik z folderu, który też jest zaznaczony, idzie razem z nim.
fn sources(paths: &[String]) -> Reply<(Vec<String>, bool)> {
    let paths = unique(paths.iter().map(|path| source(path)).collect::<Reply<Vec<_>>>()?);
    let (there, missing): (Vec<_>, Vec<_>) = paths.into_iter().partition(|path| path::exists(path));
    match missing.first() {
        Some(first) if there.is_empty() => Err(if missing.len() == 1 { gone(first) } else { pick("Tych plików już nie ma.", "These files no longer exist.").into() }),
        first => Ok((tops(there), first.is_some())),
    }
}

/// Bez tego, co leży w innym folderze z listy.
fn tops(mut paths: Vec<String>) -> Vec<String> {
    let all: HashSet<String> = paths.iter().map(|path| path.to_lowercase()).collect();
    paths.retain(|path| !path::under(&path.to_lowercase(), &all));
    paths
}

fn unique(paths: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = HashSet::new();
    paths.into_iter().filter(|path| seen.insert(path.to_lowercase())).collect()
}

/// Folder, a nie dowiązanie do folderu.
fn is_real_folder(path: &str) -> bool {
    fs::symlink_metadata(path::raw(path)).is_ok_and(|about| about.is_dir())
}

/// Chwila utworzenia zostaje przy pliku mimo zapisywania i przenoszenia, więc odróżnia go od innego o tej samej nazwie.
fn born(path: &str) -> Option<u64> {
    stamp(path).map(|(born, ..)| born)
}

/// Utworzenie, ostatni zapis i rozmiar; nic, gdy pod tą ścieżką niczego nie ma.
fn stamp(path: &str) -> Option<(u64, u64, u64)> {
    let about = fs::symlink_metadata(path::raw(path)).ok()?;
    Some((about.creation_time(), about.last_write_time(), about.file_size()))
}

/// Nic, gdy jest tego więcej niż `most` albo nie wszystko da się przeczytać.
fn print(path: &str, most: usize) -> Option<Print> {
    let mut print = Print::default();
    let mut add = |path: &Path, about: &fs::Metadata| {
        // Data i rozmiar folderu mówią tylko o jego wpisach, a te i tak liczymy.
        let own = (!about.is_dir()).then(|| (about.last_write_time(), about.file_size()));
        let mut hash = DefaultHasher::new();
        (path, own).hash(&mut hash);
        print.count += 1;
        print.sum = print.sum.wrapping_add(hash.finish());
        print.count <= most
    };
    let start = path::raw(path);
    let about = fs::symlink_metadata(&start).ok()?;
    let whole = if about.is_dir() { path::walk(start, |entry, about| add(&entry.path(), about)) } else { add(&start, &about) };
    whole.then_some(print)
}

/// Kroki, które wyrzucą te świeże rzeczy. Bez tych, których nie dało się policzyć.
fn scraps<'a>(fresh: impl Iterator<Item = &'a String>) -> Vec<Step> {
    let mut left = COUNTED;
    fresh
        .filter_map(|now| {
            let print = print(now, left)?;
            left -= print.count;
            Some(Step::Scrap { now: now.clone(), born: born(now), print })
        })
        .collect()
}

/// Dlaczego zmiany nie da się cofnąć w całości.
fn lost(replaced: bool, uncounted: bool, halfway: bool) -> Option<Lost> {
    match (replaced, uncounted) {
        (true, _) => Some(Lost::Replaced),
        (_, true) => Some(Lost::TooMany),
        _ => halfway.then_some(Lost::Halfway),
    }
}

fn told(what: &str, paths: &[String], undoable: usize) -> Option<String> {
    let all = match paths {
        [one] => format!("{what}: {}", quoted(one)),
        _ => format!("{what}: {}", paths.len()),
    };
    match undoable {
        0 => None,
        n if n < paths.len() => Some(say!("{all}, da się cofnąć {n}", "{all}, {n} can be undone")),
        _ => Some(all),
    }
}

/// Nazwa, którą Windows przyjmie, bez odstępów i kropek na końcu, bo te i tak by zgubił.
pub fn check_name(name: &str) -> Reply<String> {
    let name = name.trim_start().trim_end_matches(|c: char| c.is_whitespace() || c == '.');
    if name.is_empty() {
        return Err(pick("Nazwa nie może być pusta.", "The name can't be empty.").into());
    }
    if name.contains(|c: char| c < ' ' || r#"\/:*?"<>|"#.contains(c)) {
        return Err(pick(r#"Nazwa nie może zawierać znaków \ / : * ? " < > |"#, r#"The name can't contain the characters \ / : * ? " < > |"#).into());
    }
    if name.encode_utf16().count() > 255 {
        return Err(pick("Ta nazwa jest za długa.", "This name is too long.").into());
    }
    let start = name.split('.').next().unwrap_or_default().trim_end().to_uppercase();
    let port = |kind| start.strip_prefix(kind).is_some_and(|n: &str| ["1", "2", "3", "4", "5", "6", "7", "8", "9", "¹", "²", "³"].contains(&n));
    if ["CON", "PRN", "AUX", "NUL"].contains(&start.as_str()) || port("COM") || port("LPT") {
        return Err(say!("Nazwę „{name}” Windows trzyma dla siebie. Wybierz inną.", "Windows keeps the name “{name}” for itself. Choose another one."));
    }
    Ok(name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{list::list, temp::{read, Temp}, BIN};
    use std::os::windows::fs::OpenOptionsExt;

    fn acts() -> Acts {
        Acts::quiet()
    }

    fn copy(acts: &Acts, paths: &[&String], to: &str) -> Reply<Done> {
        acts.run(0, Act::Copy { paths: paths.iter().map(|p| p.to_string()).collect(), to: to.into() })
    }

    fn shift(acts: &Acts, paths: &[&String], to: &str) -> Reply<Done> {
        acts.run(0, Act::Move { paths: paths.iter().map(|p| p.to_string()).collect(), to: to.into() })
    }

    fn rename(acts: &Acts, path: &str, name: &str) -> Reply<Done> {
        acts.run(0, Act::Rename { path: path.into(), name: name.into() })
    }

    #[test]
    fn acts_come_from_the_page() {
        use serde::de::value::{Error, MapDeserializer};
        let read = |fields: &[(&'static str, &'static str)]| Act::deserialize(MapDeserializer::<_, Error>::new(fields.iter().copied())).unwrap();
        assert_eq!(read(&[("what", "undo")]), Act::Undo);
        assert_eq!(read(&[("what", "rename"), ("path", r"C:\a"), ("name", "b")]), Act::Rename { path: r"C:\a".into(), name: "b".into() });
    }

    #[test]
    fn moves_and_moves_back() {
        let (temp, acts) = (Temp::new("przenoszenie"), acts());
        let (a, b, to) = (temp.file("a.txt", "a"), temp.file(r"folder\b.txt", "b"), temp.folder("cel"));
        let folder = temp.at("folder");
        let done = shift(&acts, &[&a, &folder], &to).unwrap();
        assert_eq!((done.made.clone(), done.undo.as_deref(), done.stopped), (vec![temp.at(r"cel\a.txt"), temp.at(r"cel\folder")], Some("Przeniesiono: 2"), false));
        assert!(!path::exists(&a) && !path::exists(&b));
        let back = acts.run(0, Act::Undo).unwrap();
        assert_eq!((back.made.len(), back.stopped), (2, false));
        assert_eq!((read(&a), read(&b)), ("a".into(), "b".into()));
        assert!(!path::exists(&temp.at(r"cel\a.txt")));
        assert_eq!(acts.run(0, Act::Undo).unwrap_err(), "Nie ma już czego cofnąć.");
    }

    #[test]
    fn moving_to_the_same_place_changes_nothing() {
        let (temp, acts) = (Temp::new("miejsce"), acts());
        let a = temp.file("a.txt", "a");
        assert_eq!(shift(&acts, &[&a], &temp.0.to_uppercase()).unwrap(), Done::default());
        assert_eq!(read(&a), "a");
    }

    #[test]
    fn copying_beside_makes_another_one() {
        let (temp, acts) = (Temp::new("obok"), acts());
        let (a, folder) = (temp.file("a.txt", "a"), temp.folder("f"));
        temp.file(r"f\w.txt", "w");
        let done = copy(&acts, &[&a, &folder], &temp.0).unwrap();
        assert_eq!(done.made.len(), 2);
        assert!(done.made.iter().all(|made| path::exists(made) && *made != a && *made != folder));
        assert_eq!(read(&a), "a");
    }

    #[test]
    fn folder_does_not_enter_itself() {
        let (temp, acts) = (Temp::new("siebie"), acts());
        let (folder, inside) = (temp.folder("f"), temp.folder(r"f\g"));
        for result in [copy(&acts, &[&folder], &inside), shift(&acts, &[&folder], &inside), shift(&acts, &[&folder], &folder)] {
            assert_eq!(result.unwrap_err(), "Folder „f” nie może trafić sam do siebie.");
        }
        // Podobna nazwa to nie to samo miejsce.
        assert!(copy(&acts, &[&folder], &temp.folder("f2")).is_ok());
    }

    #[test]
    fn replaced_file_is_not_promised_back() {
        let (temp, acts) = (Temp::new("zamiana"), acts());
        let (a, b, to) = (temp.file("a.txt", "nowy"), temp.file("b.txt", "b"), temp.folder("cel"));
        temp.file(r"cel\a.txt", "stary");
        let done = shift(&acts, &[&a, &b], &to).unwrap();
        assert_eq!(done.undo.as_deref(), Some("Przeniesiono: 2, da się cofnąć 1"));
        let back = acts.run(0, Act::Undo).unwrap();
        assert_eq!((back.made, back.stopped), (vec![b.clone()], true));
        assert_eq!((back.changed, back.left), (vec![b.clone()], vec![]));
        assert_eq!(read(&temp.at(r"cel\a.txt")), "nowy");

        // Gdy nic nie da się cofnąć, „Cofnij” mówi dlaczego i nie rusza niczego starszego.
        let c = temp.file("c.txt", "c");
        shift(&acts, &[&c], &to).unwrap();
        let again = temp.file("a.txt", "jeszcze nowszy");
        assert_eq!(copy(&acts, &[&again], &to).unwrap().undo, None);
        assert_eq!(acts.run(0, Act::Undo).unwrap_err(), Lost::Replaced.words());
        assert!(path::exists(&temp.at(r"cel\c.txt")));
        acts.run(0, Act::Undo).unwrap();
        assert_eq!(read(&c), "c");
    }

    #[test]
    fn merged_folder_stays() {
        let (temp, acts) = (Temp::new("łączenie"), acts());
        temp.file(r"f\nowy.txt", "n");
        temp.file(r"cel\f\stary.txt", "s");
        let done = copy(&acts, &[&temp.at("f")], &temp.at("cel")).unwrap();
        assert_eq!((read(&temp.at(r"cel\f\stary.txt")), read(&temp.at(r"cel\f\nowy.txt"))), ("s".into(), "n".into()));
        assert_eq!(done.undo, None);
    }

    #[test]
    fn undo_steps_aside_when_things_changed() {
        let (temp, acts) = (Temp::new("zmiany"), acts());
        let (a, to) = (temp.file("a.txt", "a"), temp.folder("cel"));
        shift(&acts, &[&a], &to).unwrap();
        temp.file("a.txt", "inny");
        assert!(acts.run(0, Act::Undo).unwrap_err().contains("inne „a.txt”"));
        assert_eq!((read(&a), read(&temp.at(r"cel\a.txt"))), ("inny".into(), "a".into()));
        // Po zrobieniu miejsca to samo „Cofnij” działa.
        fs::rename(&a, temp.at("b.txt")).unwrap();
        acts.run(0, Act::Undo).unwrap();
        assert_eq!(read(&a), "a");

        shift(&acts, &[&a], &to).unwrap();
        fs::remove_file(temp.at(r"cel\a.txt")).unwrap();
        assert!(acts.run(0, Act::Undo).unwrap_err().contains("nie ma już tam"));
        assert_eq!(acts.run(0, Act::Undo).unwrap_err(), "Nie ma już czego cofnąć.");
    }

    /// Asystent musi wiedzieć, co z tego wróciło: druga prośba o cofnięcie ruszyłaby już starszą zmianę.
    #[test]
    fn undo_in_part_says_what_stayed() {
        let (temp, acts) = (Temp::new("część"), acts());
        let (a, b, c, to) = (temp.file("a.txt", "a"), temp.file("b.txt", "b"), temp.file("c.txt", "c"), temp.folder("cel"));
        let done = shift(&acts, &[&a, &b, &c], &to).unwrap();
        assert_eq!((done.changed, done.left, done.halfway), (vec![a.clone(), b.clone(), c.clone()], vec![], false));
        assert_eq!(acts.undoes().unwrap()[0], [temp.at(r"cel\a.txt"), a.clone()]);
        fs::rename(temp.at(r"cel\b.txt"), temp.at("gdzie indziej.txt")).unwrap(); // tego nie da się już cofnąć
        temp.file("c.txt", "inny"); // a to dopiero, gdy ktoś zrobi miejsce
        let back = acts.run(0, Act::Undo).unwrap();
        assert_eq!((back.changed, back.stopped, back.undo), (vec![a.clone()], true, None));
        assert_eq!(back.left, [temp.at(r"cel\b.txt"), temp.at(r"cel\c.txt")]);
        assert_eq!((read(&a), read(&c), read(&temp.at(r"cel\c.txt"))), ("a".into(), "inny".into(), "c".into()));
    }

    #[test]
    fn a_long_copy_says_how_far_it_is() {
        let temp = Temp::new("postęp");
        let big = temp.file("duży", &"x".repeat(48 << 20));
        let to = temp.folder("tam");
        let work = std::thread::spawn({
            let to = to.clone();
            move || copy(&Acts::quiet(), &[&big], &to).map(drop)
        });
        let mut parts = Vec::new();
        while !work.is_finished() {
            parts.extend(crate::progress());
            std::thread::yield_now();
        }
        work.join().unwrap().unwrap();
        assert!(!parts.is_empty() && parts.iter().all(|part| (0.0..=1.0).contains(part)), "{} razy", parts.len());
    }

    #[test]
    fn copy_in_part_says_what_stayed() {
        let (temp, acts) = (Temp::new("część kopii"), acts());
        let (a, b, to) = (temp.file("a.txt", "a"), temp.file("b.txt", "b"), temp.folder("cel"));
        let locked = fs::OpenOptions::new().read(true).share_mode(0).open(&b).unwrap();
        let done = copy(&acts, &[&a, &b], &to).unwrap();
        drop(locked);
        assert_eq!((done.changed, done.left, done.stopped), (vec![a], vec![b], true));
        assert!(path::exists(&temp.at(r"cel\a.txt")) && !path::exists(&temp.at(r"cel\b.txt")));
    }

    #[test]
    fn renames_and_takes_it_back() {
        let (temp, acts) = (Temp::new("nazwy"), acts());
        let a = temp.file("a.txt", "a");
        temp.file("zajęta.txt", "");
        assert_eq!(rename(&acts, &a, "ZAJĘTA.txt").unwrap_err(), "Nazwa „ZAJĘTA.txt” jest już tu zajęta. Wybierz inną.");
        let done = rename(&acts, &a, " Żółw 😀.md. ").unwrap();
        assert_eq!((done.made, done.undo.as_deref()), (vec![temp.at("Żółw 😀.md")], Some("Zmieniono nazwę na „Żółw 😀.md”")));
        assert_eq!(acts.run(0, Act::Undo).unwrap().made, vec![a.clone()]);
        assert_eq!(read(&a), "a");
        // Sama wielkość liter to też zmiana, i też się cofa.
        assert_eq!(rename(&acts, &a, "A.txt").unwrap().made, vec![temp.at("A.txt")]);
        assert_eq!(acts.run(0, Act::Undo).unwrap().made, vec![a.clone()]);
        assert_eq!(rename(&acts, &a, "a.txt").unwrap(), Done { made: vec![a], ..Default::default() });
    }

    /// Na dysku z krótkimi nazwami `RAPORT~1.TXT` po zmianie nazwy może być skrótem nowej, a to dalej ten sam plik.
    #[test]
    fn a_name_like_a_short_one_can_be_changed() {
        let (temp, acts) = (Temp::new("krótkie"), acts());
        let a = temp.file("RAPORT~1.TXT", "a");
        let done = rename(&acts, &a, "Raport roczny za rok.txt").unwrap();
        assert_eq!((done.made, done.stopped), (vec![temp.at("Raport roczny za rok.txt")], false));
    }

    #[test]
    fn shortcut_stays_a_shortcut() {
        let (temp, acts) = (Temp::new("skrót"), acts());
        let link = temp.file("Program.lnk", "to nie jest prawdziwy skrót");
        assert_eq!(rename(&acts, &link, "Gra").unwrap().made, vec![temp.at("Gra.lnk")]);
        assert_eq!(rename(&acts, &temp.at("Gra.lnk"), "Gra 2.LNK").unwrap().made, vec![temp.at("Gra 2.LNK")]);
    }

    #[test]
    fn new_folders_get_free_names() {
        let (temp, acts) = (Temp::new("nowe"), acts());
        let new = |name: Option<&str>| acts.run(0, Act::Folder { at: temp.0.clone(), name: name.map(str::to_owned) });
        assert_eq!(new(None).unwrap().made, vec![temp.at("Nowy folder")]);
        assert_eq!(new(None).unwrap().made, vec![temp.at("Nowy folder (2)")]);
        assert_eq!(new(Some("Zdjęcia")).unwrap().undo.as_deref(), Some("Utworzono folder „Zdjęcia”"));
        assert!(new(Some("zdjęcia")).unwrap_err().contains("zajęta"));
        temp.file(r"Zdjęcia\a.jpg", "");
        assert_eq!(acts.run(0, Act::Undo).unwrap_err(), "Folder „Zdjęcia” nie jest już pusty, więc zostaje.");
        assert!(path::exists(&temp.at(r"Zdjęcia\a.jpg")));
    }

    #[test]
    fn wrong_names_and_places_are_explained() {
        for (name, why) in [("  ", "pusta"), ("...", "pusta"), ("a/b", "znaków"), ("a\u{7}", "znaków"), ("nul.txt", "dla siebie"), ("Com1", "dla siebie"), (&"ż".repeat(256), "za długa")] {
            assert!(check_name(name).unwrap_err().contains(why), "{name}");
        }
        for name in ["Console", "COM10", ".gitignore", "a.b. c"] {
            assert_eq!(check_name(name).unwrap(), name);
        }
        let (temp, acts) = (Temp::new("miejsca"), acts());
        let a = temp.file("a.txt", "a");
        for to in [BIN, "computer:", &a, &temp.at("nie ma")] {
            assert!(copy(&acts, &[&a], to).is_err(), "{to}");
        }
        for path in [r"C:\", "bin:", r"C:\$Recycle.Bin\x"] {
            assert!(acts.run(0, Act::Delete { paths: vec![path.into()] }).is_err(), "{path}");
        }
        assert_eq!(shift(&acts, &[&temp.at("nie ma.txt")], &temp.0).unwrap_err(), "„nie ma.txt” już nie ma.");
        // Czego nie ma, zostaje pominięte, reszta idzie.
        let done = shift(&acts, &[&temp.at("nie ma.txt"), &a], &temp.folder("cel")).unwrap();
        assert_eq!((done.made.len(), done.stopped), (1, true));
    }

    #[test]
    fn long_paths_can_be_moved() {
        let (temp, acts) = (Temp::new("długie"), acts());
        let deep = temp.folder(&format!("{}{}", "x".repeat(90), format!("\\{}", "ż".repeat(90)).repeat(3)));
        let a = temp.file("a.txt", "a");
        let there = path::join(&deep, "a.txt");
        assert_eq!(shift(&acts, &[&a], &deep).unwrap().made, vec![there.clone()]);
        // Długa nazwa pliku też nie może wrócić skrócona.
        let name = format!("{}.txt", "ó".repeat(60));
        assert_eq!(rename(&acts, &there, &name).unwrap().made, vec![path::join(&deep, &name)]);
        assert_eq!(acts.run(0, Act::Undo).unwrap().made, vec![there]);
        assert_eq!(acts.run(0, Act::Undo).unwrap().made, vec![a.clone()]);
        assert_eq!(read(&a), "a");
    }

    #[test]
    fn remembers_only_the_last_changes() {
        let (temp, acts) = (Temp::new("pamięć"), acts());
        let mut a = temp.file("0.txt", "a");
        for i in 1..=REMEMBERED + 3 {
            a = rename(&acts, &a, &format!("{i}.txt")).unwrap().made.remove(0);
        }
        for _ in 0..REMEMBERED {
            acts.run(0, Act::Undo).unwrap();
        }
        assert!(acts.run(0, Act::Undo).is_err() && path::exists(&temp.at("3.txt")));
    }

    /// Usuwanie na końcu: gdyby ochrona kiedyś zawiodła, test padnie, zanim coś trafi do prawdziwego Kosza.
    #[test]
    fn name_with_a_dot_does_not_move_its_neighbour() {
        let (temp, acts) = (Temp::new("kropka"), acts());
        let (plain, dotted, to) = (temp.file("dane", "bez"), temp.file("dane.", "z kropką"), temp.folder("cel"));
        let (folder, neighbour) = (temp.folder("f "), temp.folder("f"));
        let refused = |result: Reply<Done>| {
            let why = result.unwrap_err();
            assert!(why.contains("kończy się kropką albo spacją"), "{why}");
            assert_eq!((read(&plain), read(&dotted)), ("bez".into(), "z kropką".into()));
        };
        refused(shift(&acts, &[&dotted], &to));
        refused(copy(&acts, &[&plain, &dotted], &to));
        refused(copy(&acts, &[&plain], &folder));
        refused(rename(&acts, &dotted, "inne"));
        refused(acts.run(0, Act::Folder { at: folder.clone(), name: None }));
        for folder in [&to, &folder, &neighbour] {
            assert_eq!(fs::read_dir(path::raw(folder)).unwrap().count(), 0, "{folder}");
        }
        // Nową nazwę przycinamy sami, więc od razu widać, że jest zajęta.
        let other = temp.file("inne", "");
        assert!(rename(&acts, &other, "dane. ").unwrap_err().contains("zajęta"));
        assert!(acts.changes().is_empty());
        refused(acts.run(0, Act::Delete { paths: vec![dotted.clone()] }));
    }

    #[test]
    fn restoring_does_not_land_on_a_neighbour() {
        let (_com, temp) = (Com::new(), Temp::new("powrót"));
        let a = temp.file("a", "a");
        let item = windows::core::Interface::cast(&com::item(&a).unwrap()).unwrap();
        let binned = bin::Binned { item, path: a.clone(), name: "dane.".into(), place: temp.at("dawny") };
        let home = binned.home().unwrap();
        assert!(from_bin(&Ops { owner: 0, quiet: true }, &[(binned, home)]).unwrap_err().contains("„dane.”"));
        assert!(path::exists(&a) && !path::exists(&temp.at("dawny")));
    }

    #[test]
    fn short_paths_are_known_by_their_long_names() {
        if path::exists(r"C:\PROGRA~1") {
            let long = path::long(r"C:\PROGRA~1");
            assert_eq!(source(r"C:\PROGRA~1\nie ma").unwrap(), path::join(&long, "nie ma"));
            assert_eq!(target_folder(r"C:\PROGRA~1").unwrap(), long);
            // Kosz też pamięta dawne miejsce tak, jak podał je program, który usuwał.
            let _com = Com::new();
            let item = windows::core::Interface::cast(&com::item(&long).unwrap()).unwrap();
            let binned = bin::Binned { item, path: String::new(), name: "a.txt".into(), place: r"C:\PROGRA~1".into() };
            assert_eq!(binned.home().unwrap(), path::join(&long, "a.txt"));
        }
    }

    /// „Cofnij”, które ma odmówić. Najpierw samo sprawdzenie, żeby przy błędzie nic nie trafiło do prawdziwego Kosza.
    fn refusal(acts: &Acts) -> String {
        let why = blocked(acts).expect("cofnięcie byłoby dozwolone");
        assert_eq!(acts.run(0, Act::Undo).unwrap_err(), why);
        why
    }

    /// Czy ostatnią zmianę wolno jeszcze cofnąć.
    fn blocked(acts: &Acts) -> Option<String> {
        let changes = acts.changes();
        let change = changes.last().unwrap();
        assert!(change.lost.is_none() && !change.steps.is_empty());
        change.steps.iter().find_map(Step::blocked).map(|(Block::Gone(why) | Block::Busy(why))| why)
    }

    #[test]
    fn later_work_is_not_thrown_away() {
        let (temp, acts) = (Temp::new("praca"), acts());
        let (a, to) = (temp.file("a.txt", "stary"), temp.folder("cel"));
        copy(&acts, &[&a], &to).unwrap();
        assert_eq!(blocked(&acts), None);
        temp.file(r"cel\a.txt", "nowy!"); // tyle samo znaków
        assert_eq!(refusal(&acts), "„a.txt” ma już nowsze zmiany, więc zostaje.");
        assert_eq!(read(&temp.at(r"cel\a.txt")), "nowy!");

        temp.file(r"f\g\b.txt", "b");
        temp.folder(r"f\pusty");
        type Edit = fn(&str);
        let changes: [(&str, Edit); 4] = [
            ("zapis", |at| fs::write(format!(r"{at}\g\b.txt"), "c").unwrap()),
            ("nowy plik", |at| fs::write(format!(r"{at}\pusty\c.txt"), "").unwrap()),
            ("inna nazwa", |at| fs::rename(format!(r"{at}\g\b.txt"), format!(r"{at}\g\d.txt")).unwrap()),
            ("mniej", |at| fs::remove_dir(format!(r"{at}\pusty")).unwrap()),
        ];
        for (what, change) in changes {
            let to = temp.folder(what);
            copy(&acts, &[&temp.at("f")], &to).unwrap();
            assert_eq!(blocked(&acts), None, "{what}");
            change(&path::join(&to, "f"));
            assert_eq!(refusal(&acts), "„f” ma już nowsze zmiany, więc zostaje.", "{what}");
            assert!(path::exists(&path::join(&to, "f")));
        }

        // Pusta kopia jest jak nowy folder.
        copy(&acts, &[&temp.at(r"f\pusty")], &to).unwrap();
        assert_eq!(blocked(&acts), None);
        temp.file(r"cel\pusty\c.txt", "");
        assert_eq!(refusal(&acts), "Folder „pusty” nie jest już pusty, więc zostaje.");
    }

    #[test]
    fn too_many_files_to_check_are_not_promised_back() {
        let temp = Temp::new("dużo");
        for i in 0..3 {
            temp.file(&format!(r"f\{i}.txt"), "");
        }
        assert_eq!(print(&temp.at("f"), 3).unwrap().count, 3);
        assert_eq!((print(&temp.at("f"), 2), print(&temp.at(r"f\1.txt"), 0), print(&temp.at("nie ma"), 9)), (None, None, None));
        assert_eq!((lost(false, true, true), lost(true, true, false), lost(false, false, false)), (Some(Lost::TooMany), Some(Lost::Replaced), None));
    }

    /// Windows nie melduje wtedy przeniesienia całego folderu, a pliki z niego są już gdzie indziej.
    #[test]
    fn unfinished_change_shields_the_older_one() {
        let (temp, acts) = (Temp::new("połowa"), acts());
        let (a, to) = (temp.file("a.txt", "a"), temp.folder("cel"));
        shift(&acts, &[&a], &to).unwrap();
        temp.file(r"f\g\nowy.txt", "n");
        temp.file(r"cel\f\g\stary.txt", "s");
        assert!(!shift(&acts, &[&temp.at("f")], &to).unwrap().stopped); // połączone w całości
        assert_eq!(read(&temp.at(r"cel\f\g\nowy.txt")), "n");
        assert_eq!(acts.run(0, Act::Undo).unwrap_err(), Lost::Replaced.words());
        assert!(path::exists(&temp.at(r"cel\a.txt")));

        // Plików z kropką Windows nie umie skopiować, więc folder zostaje skopiowany do połowy.
        temp.file(r"g\a.txt", "a");
        for name in [r"g\a.txt.", r"g\b.", r"g\c.\d.txt"] {
            temp.file(name, "b");
        }
        let done = copy(&acts, &[&temp.at("g")], &to).unwrap();
        assert_eq!((done.undo, done.stopped, done.halfway), (None, true, true));
        assert!(path::exists(&temp.at(r"cel\g\a.txt")) && !path::exists(&temp.at(r"cel\g\b.")));
        // Najpierw to, bo inaczej „Cofnij” użyłoby prawdziwego Kosza.
        assert!(acts.changes().last().is_some_and(|change| change.steps.is_empty()));
        assert_eq!(acts.run(0, Act::Undo).unwrap_err(), Lost::Halfway.words());
        assert!(path::exists(&temp.at(r"cel\a.txt")) && path::exists(&temp.at(r"cel\g\a.txt")));

        // Gdy nic się nie zmieniło, nie ma czego pamiętać.
        let held = temp.file(r"h\a.txt", "a");
        let hold = fs::OpenOptions::new().read(true).share_mode(0).open(&held).unwrap();
        assert_eq!(shift(&acts, &[&temp.at("h")], &to).unwrap(), Done { stopped: true, left: vec![temp.at("h")], ..Default::default() });
        drop(hold);
        assert_eq!(acts.run(0, Act::Undo).unwrap().made, vec![a.clone()]);
        assert_eq!(read(&a), "a");
    }

    #[test]
    fn file_goes_with_its_folder() {
        let (temp, acts) = (Temp::new("razem"), acts());
        let (inside, to) = (temp.file(r"f\g\a.txt", "a"), temp.folder("cel"));
        for run in [copy, shift] {
            let done = run(&acts, &[&inside, &temp.at("f")], &to).unwrap();
            assert_eq!((done.made, done.stopped), (vec![temp.at(r"cel\f")], false));
            assert!(path::exists(&temp.at(r"cel\f\g\a.txt")) && !path::exists(&temp.at(r"cel\a.txt")));
            fs::remove_dir_all(temp.at(r"cel\f")).unwrap();
        }
    }

    /// Porównywanie każdego z każdym trwałoby tu wiele minut, a zbiór radzi sobie w ułamku sekundy.
    #[test]
    fn thousands_of_paths_are_sifted_at_once() {
        let mut paths: Vec<String> = (0..60_000).map(|i| format!(r"C:\Zdjęcia\{}\plik {i}.jpg", i % 100)).collect();
        paths.extend([r"C:\zdjęcia\7".into(), r"C:\Zdjęcia\70 inne".into()]);
        let (tell, told) = std::sync::mpsc::channel();
        std::thread::spawn(move || tell.send(tops(paths)));
        let left = told.recv_timeout(std::time::Duration::from_secs(30)).expect("za wolno");
        assert_eq!(left.len(), 60_000 - 600 + 2);
    }

    #[test]
    fn nothing_outside_the_bin_is_erased() {
        let (temp, acts) = (Temp::new("na-zawsze"), acts());
        let a = temp.file("a.txt", "ważne");
        for paths in [vec![a.clone()], vec![r"C:\$Recycle.Bin\S-1\$RABC.txt".into(), a.clone()], vec![]] {
            assert!(acts.erase(0, &paths).unwrap_err().contains("Nic nie zostało usunięte"));
        }
        assert_eq!(read(&a), "ważne");
    }

    /// Prawdziwy Kosz: własny plik i własny folder znikają na stałe, a trzeci własny plik zostaje. Tylko na żądanie.
    #[test]
    #[ignore]
    fn only_the_chosen_things_leave_the_bin_for_good() {
        let (temp, acts) = (Temp::new("na-zawsze"), acts());
        let name = |what: &str| format!("dockyard próba {} {what}", std::process::id());
        let (a, b, c) = (temp.file(&name("a.txt"), "a"), temp.folder(&name("b")), temp.file(&name("c.txt"), "c"));
        temp.file(&format!(r"{}\w środku.txt", name("b")), "b");
        let far = temp.file(r"obok\daleki.txt", "daleki");
        let link = format!("{b}\\łącze");
        assert!(std::process::Command::new("cmd").args(["/c", "mklink", "/J", &link, &temp.at("obok")]).output().unwrap().status.success());
        acts.run(0, Act::Delete { paths: vec![a, b] }).unwrap();
        acts.run(0, Act::Delete { paths: vec![c.clone()] }).unwrap();
        let (_com, before) = (Com::new(), list(BIN).unwrap().entries);
        let find = |what: &str| before.iter().find(|entry| entry.name == name(what)).expect("rzecz w Koszu").path.clone();
        let (paths, stays) = (vec![find("a.txt"), find("b")], find("c.txt"));
        assert_eq!(acts.erase(0, &paths).unwrap(), Erased { gone: 2, stopped: false });
        for path in &paths {
            let (folder, file) = path.rsplit_once('\\').unwrap();
            assert!(!path::exists(path) && !path::exists(&format!("{folder}\\{}", file.replacen("$R", "$I", 1))), "ślad w Koszu");
        }
        assert!(path::exists(&stays));
        assert_eq!(read(&far), "daleki", "za łączem nic nie znika");
        // Cudze rzeczy leżą, jak leżały. Pliki innych prób mogą w tym czasie przychodzić i odchodzić.
        let after: HashSet<String> = list(BIN).unwrap().entries.into_iter().map(|entry| entry.path).collect();
        assert!(before.iter().filter(|entry| !entry.name.starts_with("dockyard próba")).all(|entry| after.contains(&entry.path)));
        assert!(acts.erase(0, &paths).unwrap_err().contains("już nie ma"));
        assert!(acts.run(0, Act::Undo).unwrap_err().contains("na zawsze"));
        assert_eq!(acts.run(0, Act::Undo).unwrap().made, [c.clone()]);
        assert_eq!(read(&c), "c");
        assert!(acts.run(0, Act::Undo).unwrap_err().contains("nie ma już")); // tego nie da się już cofnąć
    }

    /// Prawdziwy Kosz: jeden własny plik tam i z powrotem. Tylko na żądanie.
    #[test]
    #[ignore]
    fn bin_gives_the_file_back() {
        let (temp, acts) = (Temp::new("kosz"), acts());
        let name = format!("dockyard próba {}.txt.txt", std::process::id());
        let a = temp.file(&name, "ważne");
        let gone = acts.run(0, Act::Delete { paths: vec![a.clone()] }).unwrap();
        assert_eq!(gone, Done { undo: Some(format!("Przeniesiono do Kosza: „{name}”")), changed: vec![a.clone()], ..Default::default() });
        assert!(!path::exists(&a));
        let entry = list(BIN).unwrap().entries.into_iter().find(|entry| entry.name == name).expect("plik w Koszu");
        assert_eq!((entry.place.as_deref(), entry.size), (Some(temp.0.as_str()), Some("ważne".len() as u64)));
        let (folder, file) = entry.path.rsplit_once('\\').unwrap();
        let note = format!("{folder}\\{}", file.replacen("$R", "$I", 1));
        assert!(path::exists(&note));
        let back = acts.run(0, Act::Restore { paths: vec![entry.path.clone()] }).unwrap();
        assert_eq!((back.made, back.undo), (vec![a.clone()], Some(format!("Przywrócono: „{name}”"))));
        assert_eq!(read(&a), "ważne");
        assert!(!path::exists(&entry.path) && !path::exists(&note), "ślad w Koszu");
        assert!(list(BIN).unwrap().entries.iter().all(|entry| entry.name != name));

        // Cofnięte przywrócenie: plik znowu trafia do Kosza, a stamtąd na miejsce.
        assert_eq!(acts.run(0, Act::Undo).unwrap(), Done { changed: vec![a.clone()], ..Default::default() });
        assert!(!path::exists(&a));
        let entry = list(BIN).unwrap().entries.into_iter().find(|entry| entry.name == name).expect("plik w Koszu");
        acts.run(0, Act::Restore { paths: vec![entry.path] }).unwrap();
        assert_eq!(read(&a), "ważne");

        // To samo przez „Cofnij”.
        acts.run(0, Act::Delete { paths: vec![a.clone()] }).unwrap();
        assert!(!path::exists(&a));
        assert_eq!(acts.run(0, Act::Undo).unwrap(), Done { made: vec![a.clone()], changed: vec![a.clone()], ..Default::default() });
        assert_eq!(read(&a), "ważne");
    }
}
