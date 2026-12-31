//! Działania na plikach: kopiowanie, przenoszenie, Kosz, nazwy, półka i pasek „Cofnij”. Każde czeka na odpowiedź w `jobs`, a ścieżki
//! pamięta z chwili, w której się zaczęło.

use super::{
    data::*,
    go::Goal,
    words::*,
    Mode, What, Window, LIST, NAMING,
};
use canvas::{curve::{over, EASE}, geom::Edges, layout::measure, node::{row, text, Node, Place as At, Role}, stage::Cx};
use std::{collections::{HashSet, VecDeque}, rc::Rc};
use words::{pick, say};

/// Pasek na dole okna.
pub(super) struct Toast {
    pub text: String,
    pub button: Option<(&'static str, Deed)>,
    long: bool,
    /// Kiedy zniknie; nic, gdy ktoś trzyma nad nim wskaźnik.
    until: Option<f64>,
    turn: u32,
}

#[derive(Clone, PartialEq, Debug)]
pub(super) enum Deed {
    Undo,
    Restore(Vec<Rc<Entry>>),
}

/// Nazwa, którą ktoś właśnie wpisuje.
pub(super) struct Naming {
    pub entry: Rc<Entry>,
}

/// Prośba, która czeka na odpowiedź programu.
pub(super) struct Job {
    turn: u32,
    what: Work,
}

enum Work {
    Change(Changing),
    Erase,
    Empty,
    Copy(Vec<String>, bool),
    /// Po otwarciu pierwszego idzie następny.
    Run { rest: VecDeque<String>, alone: bool, since: u64 },
    Pin(String, bool),
    /// Schowek: do wklejenia, do sprawdzenia wyciętych albo dla menu.
    Paste { to: String, since: u64, cuts: u64 },
    CheckCut,
    Ask,
}

pub(super) struct Changing {
    change: Change,
    since: u64,
    next: Next,
}

/// Co zrobić po zmianie na dysku.
enum Next {
    Undo,
    /// Zaznaczyć plik, który stał za usuniętymi.
    Bin(Option<String>),
    Restore,
    Rename(Rc<Entry>, String),
    Folder,
    Paste(Option<u64>),
}

/// Co zrobić po odświeżeniu folderu.
pub(super) enum After {
    Nothing,
    Changed(Changing, Option<Done>),
    Cleared,
}

/// Tyle programów naraz nikt nie chce uruchomić przez pomyłkę.
const MANY: usize = 12;

/// Czy któraś ze ścieżek zawiera `to`: folder nie może trafić do siebie samego.
pub(super) fn is_inside(paths: &[String], to: &str) -> bool {
    paths.iter().any(|path| under(path, to))
}

fn paths_of(entries: &[Rc<Entry>]) -> Vec<String> {
    entries.iter().map(|entry| entry.path.clone()).collect()
}

impl Window {
    /* ---- pasek na dole ---- */

    pub(super) fn say(&mut self, text: impl Into<String>, cx: &mut Cx) {
        self.toast(text.into(), None, false, cx);
    }
    /// Błąd czegoś, po czym nie zostaje nic więcej do zrobienia.
    pub fn failed(&mut self, reason: String, cx: &mut Cx) {
        self.toast(super::said(reason), None, true, cx);
    }
    fn toast(&mut self, text: String, button: Option<(&'static str, Deed)>, wrong: bool, cx: &mut Cx) {
        let turn = self.number();
        self.toast = Some(Toast { text, long: wrong || button.is_some(), button, until: None, turn });
        cx.redraw();
    }

    pub(super) fn toast_node(&mut self, cx: &mut Cx) -> Option<Node<super::Msg>> {
        let theme = crate::theme::now();
        let toast = self.toast.as_mut()?;
        let (id, now) = (canvas::node::Id::from("toast"), cx.now);
        // Nie znika, gdy ktoś właśnie po niego sięga.
        toast.until = if cx.hovered(id) { None } else { toast.until.or(Some(now + if toast.long { 8000.0 } else { 4000.0 })) };
        if toast.until.is_some_and(|until| now >= until) {
            self.toast = None;
            return None;
        }
        toast.until.iter().for_each(|until| cx.later(until - now));
        let come = cx.enter(id.of(toast.turn as usize), 0.0, 1.0, over(300.0, EASE));
        let words = text(toast.text.as_str()).font(13.0, 400).lines(0).role(Role::Text, toast.text.as_str());
        let mut node = row([words.pad(Edges::css(3.0, 10.0, 3.0, 0.0))]).gap(14.0).pad(Edges::css(7.0, 8.0, 7.0, 18.0)).min_h(44.0).max_w((cx.size.w - 40.0).min(560.0))
            .round(22.0).fill(theme.primary).ink(theme.on_primary).shadow(0.0, 10.0, 30.0, canvas::color::black(0.34));
        if let Some((name, _)) = &toast.button {
            let button = id.of("button");
            let near = if cx.hovered(button) { 0.22 } else { 0.13 };
            node = node.kid(row([text(*name).font(13.0, 600)]).id(button).h(30.0).pad(Edges::sides(0.0, 14.0)).round(15.0).fill(theme.on_primary.fade(near)).click(super::Msg::Toast).role(Role::Button, *name));
        }
        let bottom = if self.mode() == super::Mode::Gallery { 200.0 } else if self.mac { 44.0 } else { 26.0 };
        let size = measure(&node, Some((cx.size.w - 40.0).min(560.0)), cx.words());
        let left = (cx.size.w - size.w) / 2.0;
        Some(node.id(id).solid().w(size.w).place(At { l: Some(left), b: Some(bottom), ..At::default() }).layer().opacity(come).mat(canvas::geom::Mat::shift(0.0, 14.0 * (1.0 - come))))
    }
    pub(super) fn toast_click(&mut self, cx: &mut Cx) {
        match self.toast.take().and_then(|toast| toast.button) {
            Some((_, Deed::Undo)) => self.undo(cx),
            Some((_, Deed::Restore(entries))) => self.restore(&entries, cx),
            None => {}
        }
    }

    /* ---- zmiany na dysku ---- */

    fn job(&mut self, what: Work) -> u32 {
        let turn = self.number();
        self.jobs.push(Job { turn, what });
        turn
    }
    fn take_job(&mut self, turn: u32) -> Option<Work> {
        let at = self.jobs.iter().position(|job| job.turn == turn)?;
        Some(self.jobs.remove(at).what)
    }

    /// Robi zmianę, a potem odświeża widok i zaznacza to, co powstało, o ile od chwili `since` nikt niczego nie wybrał.
    fn change(&mut self, change: Change, since: u64, next: Next) {
        let turn = self.job(Work::Change(Changing { change: change.clone(), since, next }));
        self.act(Act::Change { turn, change });
    }

    /// Odpowiedź na `Act::Change`.
    pub fn changed(&mut self, turn: u32, answer: Result<Done, String>, cx: &mut Cx) {
        let Some(Work::Change(job)) = self.take_job(turn) else { return };
        let done = match answer {
            Ok(done) => Some(done),
            Err(reason) => {
                self.failed(reason, cx);
                None
            }
        };
        if let (Some(done), true, true) = (&done, self.find.is_some(), self.path != BIN) {
            self.mend(&job.change, done, cx);
        }
        self.refresh(None, After::Changed(job, done), cx);
    }

    pub(super) fn after(&mut self, after: After, cx: &mut Cx) {
        match after {
            After::Nothing => {}
            After::Cleared => {
                self.seek_bin(cx);
                self.read_places();
            }
            After::Changed(job, done) => {
                self.seek_bin(cx);
                if let Some(done) = &done {
                    self.settle(&job, done, cx);
                }
                self.next_after(job, done, cx);
            }
        }
    }

    fn settle(&mut self, job: &Changing, done: &Done, cx: &mut Cx) {
        let made: HashSet<String> = done.made.iter().map(|path| path.to_lowercase()).collect();
        let paths: Vec<String> = self.entries().iter().filter(|entry| made.contains(&entry.path.to_lowercase())).map(|entry| entry.path.clone()).collect();
        if !paths.is_empty() && self.naming.is_none() && job.since == self.hand {
            self.choose(paths, cx);
            self.reveal = true;
        }
        let rest = match job.change {
            _ if !done.stopped => None,
            Change::Undo => Some(pick("Cofnięto tylko część zmian.", "Only some of the changes were undone.")),
            _ => Some(pick("Część została na swoim miejscu.", "Some stayed where they were.")),
        };
        match (&done.undo, rest) {
            (Some(undo), rest) => self.toast([Some(undo.as_str()), rest].into_iter().flatten().collect::<Vec<_>>().join(". "), Some((pick("Cofnij", "Undo"), Deed::Undo)), false, cx),
            (None, Some(rest)) => self.say(rest, cx),
            (None, None) => {}
        }
        self.read_places(); // zmieniło się wolne miejsce
    }

    fn next_after(&mut self, job: Changing, done: Option<Done>, cx: &mut Cx) {
        match job.next {
            Next::Undo => {
                if done.is_some_and(|done| done.undo.is_none() && !done.stopped) {
                    self.say(pick("Cofnięto.", "Undone."), cx);
                }
            }
            Next::Bin(next) => {
                self.binning = false;
                if let Some(next) = next.filter(|next| done.is_some() && job.since == self.hand && self.choice.set.is_empty() && self.entries().iter().any(|entry| entry.path == *next)) {
                    self.choose(vec![next], cx);
                    self.reveal = true;
                }
            }
            Next::Restore => self.binning = false,
            Next::Rename(entry, name) => {
                if done.is_none() {
                    self.name_again(&entry, &name, job.since, cx);
                } else if self.cut.remove(&entry.path) {
                    self.tell(What::Cut, cx);
                }
            }
            Next::Folder => {
                let made = done.and_then(|done| done.made.into_iter().next());
                if let (Some(made), [only]) = (made, &self.chosen()[..]) {
                    if same(&only.path, &made) && self.naming.is_none() {
                        self.start_naming(None, None, cx);
                    }
                }
            }
            Next::Paste(cuts) => self.pasted(cuts, cx),
        }
    }

    /// Szukanie w Koszu przegląda gotową listę, więc idzie dopiero po jej odświeżeniu.
    fn seek_bin(&mut self, cx: &mut Cx) {
        if self.path == BIN {
            self.seek_again(cx);
        }
    }

    /// Wyników szukania nikt nie pilnuje, więc poprawiamy je sami, a gdy nie wiadomo jak, szukamy jeszcze raz.
    fn mend(&mut self, change: &Change, done: &Done, cx: &mut Cx) {
        let Some(find) = &mut self.find else { return };
        match (change, done.made.first()) {
            (Change::Rename { path, name }, Some(made)) => {
                let moved = |old: &str| if under(path, old) { format!("{made}{}", old.get(path.len()..).unwrap_or_default()) } else { old.to_owned() };
                find.entries = find.entries.iter().map(|entry| {
                    let own = entry.path == *path;
                    let name = if own { name } else { &entry.name };
                    Rc::new(Entry { path: moved(&entry.path), place: entry.place.as_deref().map(moved), name: name.clone(), order: Order::new(name), ..(**entry).clone() })
                }).collect();
                find.reorder();
            }
            (Change::Delete { paths } | Change::Move { paths, .. }, _) if !done.stopped => {
                find.entries.retain(|entry| !paths.iter().any(|gone| under(gone, &entry.path)));
                find.reorder();
            }
            _ => self.seek_again(cx),
        }
    }

    pub(super) fn undo(&mut self, _: &mut Cx) {
        self.change(Change::Undo, self.hand, Next::Undo);
    }

    /// Przenosi albo kopiuje do folderu; do Kosza usuwa.
    pub(super) fn put(&mut self, paths: Vec<String>, to: &str, copy: bool, cx: &mut Cx) {
        self.put_then(paths, to, copy, self.hand, None, cx);
    }
    fn put_then(&mut self, paths: Vec<String>, to: &str, copy: bool, since: u64, cuts: Option<u64>, cx: &mut Cx) {
        if to == BIN {
            return self.trash_paths(paths, cx);
        }
        let there = !copy && paths.iter().all(|path| same(&above(path), to)); // już tam jest
        if there || is_inside(&paths, to) {
            if !there {
                self.failed(pick("Folderu nie da się włożyć do niego samego.", "A folder cannot be put inside itself.").into(), cx);
            }
            return self.pasted(cuts, cx);
        }
        let to = to.to_owned();
        self.change(if copy { Change::Copy { paths, to } } else { Change::Move { paths, to } }, since, Next::Paste(cuts));
    }

    pub(super) fn trash(&mut self, entries: &[Rc<Entry>], cx: &mut Cx) {
        if self.path == BIN {
            self.ask_erase(entries, cx);
        } else if !self.is_drives() {
            self.trash_paths(paths_of(entries), cx);
        }
    }
    /// Zawsze do Kosza i bez pytania, bo można to cofnąć. Jedno naraz, bo do końca pierwszego lista jest nieaktualna.
    fn trash_paths(&mut self, paths: Vec<String>, cx: &mut Cx) {
        if paths.is_empty() || self.is_binning(cx) {
            return;
        }
        self.binning = true;
        let (before, gone) = (self.entries(), paths.iter().map(String::as_str).collect::<HashSet<_>>());
        // Klawiatura zostaje w tym miejscu listy: na następnym pliku, a po ostatnim na poprzednim.
        let last = before.iter().rposition(|entry| gone.contains(entry.path.as_str()));
        let stays = |entry: &&Rc<Entry>| !gone.contains(entry.path.as_str());
        let from = last.map_or(0, |last| last + 1);
        let next = before[from..].iter().find(stays).or_else(|| before[..last.unwrap_or(0)].iter().rev().find(stays)).map(|entry| entry.path.clone());
        self.change(Change::Delete { paths: paths.clone() }, self.hand, Next::Bin(next));
    }
    fn is_binning(&mut self, cx: &mut Cx) -> bool {
        if self.binning {
            self.say(pick("Poprzednie usuwanie jeszcze trwa.", "The previous delete is still running."), cx);
        }
        self.binning
    }
    pub(super) fn restore(&mut self, entries: &[Rc<Entry>], _: &mut Cx) {
        // Drugi klik nie znalazłby już tego w Koszu i zakrył „Cofnij” błędem.
        if !entries.is_empty() && !self.binning {
            self.binning = true;
            self.change(Change::Restore { paths: paths_of(entries) }, self.hand, Next::Restore);
        }
    }

    /* ---- na zawsze ---- */

    /// Usuwa z Kosza na stałe. Tego nie da się cofnąć, więc zawsze najpierw pytamy, a ścieżki są z chwili pytania.
    pub(super) fn ask_erase(&mut self, entries: &[Rc<Entry>], cx: &mut Cx) {
        if entries.is_empty() || self.binning {
            return;
        }
        let what = if let [one] = entries { quoted(&one.name) } else { things(entries.len()) };
        self.ask(say!("Usunąć na zawsze: {what}?", "Delete {what} permanently?"), pick("Tego nie da się cofnąć.", "This can't be undone.").into(), pick("Usuń na zawsze", "Delete permanently"), paths_of(entries), cx);
    }
    /// Ktoś nacisnął „Usuń na zawsze”.
    pub(super) fn erase(&mut self, paths: Vec<String>, cx: &mut Cx) {
        if !self.is_binning(cx) {
            self.binning = true;
            let turn = self.job(Work::Erase);
            self.act(Act::Erase { turn, paths });
        }
    }
    /// Cały Kosz, ze wszystkich dysków. Pyta o to Windows.
    pub(super) fn empty(&mut self, cx: &mut Cx) {
        if !self.is_binning(cx) {
            self.binning = true;
            let turn = self.job(Work::Empty);
            self.act(Act::Empty { turn });
        }
    }
    /// Odpowiedź na `Act::Erase`.
    pub fn erased(&mut self, turn: u32, answer: Result<Erased, String>, cx: &mut Cx) {
        if !matches!(self.take_job(turn), Some(Work::Erase)) {
            return;
        }
        match answer {
            Ok(Erased { gone, stopped }) => {
                let rest = if stopped { pick(". Reszta została w Koszu.", ". The rest stayed in the Recycle Bin.") } else { "" };
                self.say(say!("Usunięto na zawsze: {gone}{rest}", "Permanently deleted: {gone}{rest}"), cx);
            }
            Err(reason) => self.failed(reason, cx),
        }
        self.cleared(cx);
    }
    /// Odpowiedź na `Act::Empty`.
    pub fn emptied(&mut self, turn: u32, answer: Result<(), String>, cx: &mut Cx) {
        if !matches!(self.take_job(turn), Some(Work::Empty)) {
            return;
        }
        if let Err(reason) = answer {
            self.failed(reason, cx);
        }
        self.cleared(cx);
    }
    fn cleared(&mut self, cx: &mut Cx) {
        self.binning = false;
        self.refresh(None, After::Cleared, cx);
    }

    /* ---- nazwy ---- */

    /// Bez `path` zmienia nazwę jedynego zaznaczonego. `name` to tekst na początek, gdy poprzedni nie przeszedł.
    pub(super) fn start_naming(&mut self, path: Option<&str>, name: Option<&str>, cx: &mut Cx) {
        if let Some(path) = path.filter(|path| self.choice.set.len() != 1 || !self.choice.set.contains(*path)) {
            if !self.entries().iter().any(|entry| entry.path == path) {
                return;
            }
            self.choose(vec![path.into()], cx);
        }
        let chosen = self.chosen();
        // Galeria nie pokazuje nazw, więc nie ma w niej pola.
        let ([entry], true) = (&chosen[..], self.path != BIN && !self.is_drives() && self.mode() != Mode::Gallery) else { return };
        let name = name.unwrap_or(&entry.name);
        // Bez rozszerzenia, bo rzadko się je zmienia. Skrót go nie pokazuje, a w nazwie folderu kropka nic nie znaczy.
        let dot = name.rfind('.').filter(|dot| *dot > 0 && !entry.folder && entry.path.to_lowercase().ends_with(&name[*dot..].to_lowercase()));
        self.field.set(name);
        self.field.choose(0..dot.unwrap_or(name.len()));
        self.naming = Some(Naming { entry: entry.clone() });
        self.reveal = true;
        self.field.focus(cx);
        self.tell(What::Naming, cx);
    }
    /// Koniec wpisywania. `stay`: klawiatura zostaje przy pliku, a po kliknięciu obok jest już gdzie indziej.
    pub(super) fn end_naming(&mut self, save: bool, stay: bool, cx: &mut Cx) {
        let Some(Naming { entry }) = self.naming.take() else { return };
        if stay || cx.focused(NAMING) {
            cx.focus(LIST);
        }
        self.tell(What::Naming, cx);
        let name = self.field.text().trim().to_owned();
        if save && !name.is_empty() && name != entry.name {
            self.rename(entry, name, stay, cx);
        }
    }
    fn rename(&mut self, entry: Rc<Entry>, name: String, stay: bool, cx: &mut Cx) {
        let since = if stay { self.hand } else { u64::MAX };
        if name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) {
            self.failed(pick("W nazwie nie może być znaków \\ / : * ? \" < > |", "A name cannot contain \\ / : * ? \" < > |").into(), cx);
            return self.name_again(&entry, &name, since, cx);
        }
        self.change(Change::Rename { path: entry.path.clone(), name: name.clone() }, since, Next::Rename(entry, name));
    }
    fn name_again(&mut self, entry: &Entry, name: &str, since: u64, cx: &mut Cx) {
        if since == self.hand {
            self.start_naming(Some(&entry.path), Some(name), cx);
        }
    }

    pub(super) fn new_folder(&mut self, _: &mut Cx) {
        if self.can_put() {
            self.change(Change::Folder { at: self.path.clone(), name: None }, self.hand, Next::Folder);
        }
    }
    /// Czy da się tu coś włożyć.
    pub(super) fn can_put(&self) -> bool {
        self.find.is_none() && self.here().is_some_and(|listing| listing.writable)
    }

    /* ---- schowek ---- */

    pub(super) fn copy(&mut self, entries: &[Rc<Entry>], cut: bool, _: &mut Cx) {
        if entries.is_empty() || self.path == BIN || self.is_drives() {
            return;
        }
        let paths = paths_of(entries);
        let turn = self.job(Work::Copy(paths.clone(), cut));
        self.act(Act::Copy { turn, paths, cut });
    }
    /// Odpowiedź na `Act::Copy`.
    pub fn copied(&mut self, turn: u32, answer: Result<(), String>, cx: &mut Cx) {
        let Some(Work::Copy(paths, cut)) = self.take_job(turn) else { return };
        match answer {
            Ok(()) => self.set_cut(if cut { paths.into_iter().collect() } else { HashSet::new() }, cx),
            Err(reason) => self.failed(reason, cx),
        }
    }
    fn set_cut(&mut self, cut: HashSet<String>, cx: &mut Cx) {
        self.cuts += 1;
        self.cut = cut;
        self.tell(What::Cut, cx);
    }

    fn ask_clipboard(&mut self, why: Work) {
        let turn = self.job(why);
        self.act(Act::Clipboard { turn });
    }
    pub(super) fn paste(&mut self, to: &str, cx: &mut Cx) {
        if is_special(to) || (same(to, &self.path) && !self.can_put()) {
            return self.say(pick("Tutaj nie da się nic wkleić.", "Nothing can be pasted here."), cx);
        }
        self.ask_clipboard(Work::Paste { to: to.into(), since: self.hand, cuts: self.cuts });
    }
    /// Ktoś mógł w tym czasie skopiować coś innego.
    pub(super) fn check_cut(&mut self) {
        if !self.cut.is_empty() {
            self.ask_clipboard(Work::CheckCut);
        }
    }
    /// Menu chce wiedzieć, czy jest co wkleić.
    pub(super) fn ask_paste(&mut self) {
        self.ask_clipboard(Work::Ask);
    }
    /// Odpowiedź na `Act::Clipboard`: nic, gdy w schowku nie ma plików.
    pub fn clipboard(&mut self, turn: u32, answer: Option<Clip>, cx: &mut Cx) {
        let clip = answer.filter(|clip| !clip.paths.is_empty());
        match (self.take_job(turn), clip) {
            (Some(Work::Paste { .. }), None) => self.say(pick("W schowku nie ma plików.", "There are no files in the clipboard."), cx),
            (Some(Work::Paste { to, since, cuts }), Some(clip)) => self.put_then(clip.paths, &to, !clip.cut, since, clip.cut.then_some(cuts), cx),
            (Some(Work::CheckCut), clip) => {
                if !clip.is_some_and(|clip| clip.cut && clip.paths.iter().any(|path| self.cut.contains(path))) {
                    self.forget_cut(cx);
                }
            }
            (Some(Work::Ask), None) => self.no_paste(cx),
            _ => {}
        }
    }
    /// Wklejone wycięte pliki przestają być wycięte, chyba że w tym czasie ktoś wyciął coś innego.
    fn pasted(&mut self, cuts: Option<u64>, cx: &mut Cx) {
        if cuts == Some(self.cuts) {
            self.forget_cut(cx);
        }
    }
    fn forget_cut(&mut self, cx: &mut Cx) {
        if !self.cut.is_empty() {
            self.set_cut(HashSet::new(), cx);
        }
    }

    pub(super) fn copy_path(&mut self, paths: &[String], cx: &mut Cx) {
        cx.clip.clone().write(&paths.join("\r\n"));
        let many = paths.len();
        self.say(if many == 1 { pick("Skopiowano ścieżkę.", "Path copied.").to_owned() } else { say!("Skopiowano ścieżki: {many}.", "{many} paths copied.") }, cx);
    }

    /* ---- otwieranie i reszta ---- */

    pub(super) fn open(&mut self, entries: &[Rc<Entry>], cx: &mut Cx) {
        let Some(first) = entries.first() else { return };
        if self.path == BIN {
            let words = pick("Pliki z Kosza otworzysz po przywróceniu.", "You can open files from the Recycle Bin after restoring them.");
            return self.toast(words.into(), Some((pick("Przywróć", "Restore"), Deed::Restore(entries.to_vec()))), false, cx);
        }
        let alone = entries.len() == 1;
        if alone && first.folder && !first.link {
            return self.go(&first.path, Goal::default(), cx);
        }
        if entries.len() > MANY {
            return self.say(say!("Zaznaczono {}. Naraz otworzę najwyżej {MANY}.", "{} selected. I can open at most {MANY} at once.", things(entries.len())), cx);
        }
        let rest = entries.iter().filter(|entry| alone || !entry.folder).map(|entry| entry.path.clone()).collect();
        self.run_next(rest, alone, self.hand);
    }
    fn run_next(&mut self, mut rest: VecDeque<String>, alone: bool, since: u64) {
        if let Some(path) = rest.pop_front() {
            let turn = self.job(Work::Run { rest, alone, since });
            self.act(Act::Run { turn, path });
        }
    }
    /// Odpowiedź na `Act::Run`: folder, do którego prowadził skrót.
    pub fn ran(&mut self, turn: u32, answer: Result<Option<String>, String>, cx: &mut Cx) {
        let Some(Work::Run { rest, alone, since }) = self.take_job(turn) else { return };
        match answer {
            Ok(Some(place)) if alone && since == self.hand => self.go(&place, Goal::default(), cx),
            Ok(_) => {}
            Err(reason) => self.failed(reason, cx),
        }
        self.run_next(rest, alone, since);
    }

    pub(super) fn share(&mut self, entries: &[Rc<Entry>], cx: &mut Cx) {
        let files: Vec<String> = entries.iter().filter(|entry| !entry.folder).map(|entry| entry.path.clone()).collect();
        if files.is_empty() {
            return self.say(pick("Udostępnić można pliki, a nie całe foldery.", "Only files can be shared, not whole folders."), cx);
        }
        self.act(Act::Share(files));
    }
    pub(super) fn show_place(&mut self, path: &str, cx: &mut Cx) {
        self.go(&above(path), Goal { select: Some(vec![path.into()]), ..Goal::default() }, cx);
    }
    pub(super) fn pin(&mut self, path: String, name: String, on: bool) {
        let turn = self.job(Work::Pin(name.clone(), on));
        self.act(Act::Pin { turn, path, name });
    }
    /// Odpowiedź na `Act::Pin`.
    pub fn pinned(&mut self, turn: u32, answer: Result<(), String>, cx: &mut Cx) {
        let Some(Work::Pin(name, on)) = self.take_job(turn) else { return };
        let name = quoted(&name);
        match answer {
            Ok(()) if on => self.say(say!("Dodano do półki: {name}.", "Added to the shelf: {name}."), cx),
            Ok(()) => self.say(say!("Zdjęto z półki: {name}.", "Removed from the shelf: {name}."), cx),
            Err(reason) => self.failed(reason, cx),
        }
    }

    pub(super) fn toggle_hidden(&mut self, cx: &mut Cx) {
        self.set_options(|options| options.hidden = !options.hidden, cx);
        self.seek_again(cx);
        self.say(if self.options.hidden { pick("Widać też ukryte pliki.", "Hidden files are shown too.") } else { pick("Ukryte pliki są schowane.", "Hidden files are hidden.") }, cx);
    }
}
