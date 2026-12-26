//! Pilnuje pokazywanych folderów, żeby lista była aktualna bez odświeżania.

use crate::path;
use std::{
    collections::{BTreeSet, HashMap},
    fs,
    os::windows::fs::MetadataExt,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows::{
    core::HSTRING,
    Win32::{
        Foundation::{CloseHandle, HANDLE, WAIT_FAILED, WAIT_OBJECT_0, WAIT_TIMEOUT},
        Storage::FileSystem::{
            FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification, FILE_NOTIFY_CHANGE_ATTRIBUTES, FILE_NOTIFY_CHANGE_DIR_NAME,
            FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE,
        },
        System::Threading::{CreateEventW, SetEvent, WaitForMultipleObjects, INFINITE},
    },
};

/// Najwyżej cztery zgłoszenia na sekundę; pierwsze prawie od razu, ale tak, żeby seria zmian była jedną.
const PAUSE: Duration = Duration::from_millis(250);
const GATHER: Duration = Duration::from_millis(80);
/// Windows czeka naraz na 64 rzeczy: jedna to nasz sygnał, a każdy folder zajmuje do dwóch miejsc.
const MOST: usize = 31;

/// Jeden wątek na wszystkie foldery; śpi, dopóki nic się nie zmienia.
pub struct Watch {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

struct Shared {
    signal: Signal,
    state: Mutex<State>,
    applied: Condvar,
}

#[derive(Default)]
struct State {
    folders: Vec<String>,
    stop: bool,
    /// Foldery, od których wątek ma się na chwilę odsunąć.
    away: Vec<Arc<Vec<String>>>,
    /// Numer ostatniej zmiany powyżej i ostatniej, do której wątek się dostosował.
    asked: u64,
    done: u64,
}

struct Signal(HANDLE);

// SAFETY: uchwyt zdarzenia działa z każdego wątku i zamyka go dopiero ostatni właściciel.
unsafe impl Send for Signal {}
unsafe impl Sync for Signal {}

impl Drop for Signal {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change(&self, change: impl FnOnce(&mut State)) -> u64 {
        let mut state = self.state();
        change(&mut state);
        state.asked += 1;
        let _ = unsafe { SetEvent(self.signal.0) };
        state.asked
    }
}

static ALL: Mutex<Vec<Weak<Shared>>> = Mutex::new(Vec::new());

fn all() -> Vec<Arc<Shared>> {
    let mut all = ALL.lock().unwrap_or_else(PoisonError::into_inner);
    all.retain(|watch| watch.strong_count() > 0);
    all.iter().filter_map(Weak::upgrade).collect()
}

/// Dopóki to żyje, nikt nie pilnuje tych folderów ani niczego w nich.
pub struct Away(Vec<(Arc<Shared>, Arc<Vec<String>>)>);

/// Windows nie zmieni nazwy ani miejsca folderu, gdy ktoś trzyma otwarty folder w jego środku, a pilnowanie to właśnie
/// robi. Dlatego przed taką operacją się odsuwamy, a po niej zgłaszamy, że coś mogło się zmienić.
pub fn step_away(paths: &[String]) -> Away {
    let paths = Arc::new(paths.to_vec());
    let near = |shared: &Arc<Shared>| shared.state().folders.iter().any(|folder| covers(&paths, folder));
    let watching: Vec<_> = all().into_iter().filter(near).collect();
    for shared in &watching {
        let asked = shared.change(|state| state.away.push(paths.clone()));
        let waited = shared.applied.wait_timeout_while(shared.state(), Duration::from_secs(2), |state| state.done < asked && !state.stop);
        drop(waited);
    }
    Away(watching.into_iter().map(|shared| (shared, paths.clone())).collect())
}

impl Drop for Away {
    fn drop(&mut self) {
        for (shared, paths) in &self.0 {
            shared.change(|state| state.away.retain(|other| !Arc::ptr_eq(other, paths)));
        }
    }
}

fn covers(paths: &[String], folder: &str) -> bool {
    paths.iter().any(|path| path::inside(folder, path))
}

impl Watch {
    /// `changed` dostaje foldery, w których coś się zmieniło, najwyżej kilka razy na sekundę.
    pub fn new(changed: impl Fn(Vec<String>) + Send + 'static) -> Self {
        let signal = Signal(unsafe { CreateEventW(None, false, false, None) }.unwrap_or_default());
        let shared = Arc::new(Shared { signal, state: Mutex::default(), applied: Condvar::new() });
        let thread = (!shared.signal.0.is_invalid()).then(|| {
            let shared = shared.clone();
            thread::Builder::new().name("pliki: zmiany".into()).spawn(move || Eyes::default().run(&shared, &changed)).ok() // bez tłumaczenia
        });
        let thread = thread.flatten();
        if thread.is_some() {
            ALL.lock().unwrap_or_else(PoisonError::into_inner).push(Arc::downgrade(&shared));
        }
        Watch { shared, thread }
    }

    /// Od teraz pilnuje tylko tych folderów. Pendrive'ów i dysków sieciowych nie, bo nie dałoby się ich odłączyć.
    pub fn set(&self, folders: Vec<String>) {
        let mut folders: Vec<String> = folders.iter().filter_map(|folder| path::normal(folder)).filter(|folder| path::drive_kind(folder) == path::FIXED).collect();
        folders.sort_unstable();
        folders.dedup();
        folders.truncate(MOST);
        self.shared.change(|state| state.folders = folders);
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.shared.change(|state| state.stop = true);
        // Z własnego wątku nie da się na niego poczekać.
        if let Some(thread) = self.thread.take().filter(|thread| thread.thread().id() != thread::current().id()) {
            let _ = thread.join();
        }
    }
}

/// Otwarte pilnowanie jednego folderu.
struct Eye {
    handle: HANDLE,
    path: String,
    /// Zgłosił zmianę i czeka z następną do końca przerwy, żeby zapisywany bez przerwy plik nie budził nas co chwilę.
    resting: bool,
}

impl Eye {
    fn new(path: &str) -> Option<Self> {
        let what = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_ATTRIBUTES | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_LAST_WRITE;
        let handle = unsafe { FindFirstChangeNotificationW(&HSTRING::from(path::raw(path).as_path()), false, what) }.ok()?;
        Some(Eye { handle, path: path.to_owned(), resting: false })
    }
}

impl Drop for Eye {
    fn drop(&mut self) {
        let _ = unsafe { FindCloseChangeNotification(self.handle) };
    }
}

#[derive(Default)]
struct Eyes {
    folders: Vec<String>,
    away: Vec<Arc<Vec<String>>>,
    open: Vec<Eye>,
    /// Kiedy powstał folder pod tą ścieżką; nic, gdy go nie ma. Po tym poznajemy, że zniknął albo jest już inny.
    known: HashMap<String, Option<u64>>,
    dirty: BTreeSet<String>,
}

impl Eyes {
    fn run(mut self, shared: &Shared, changed: &dyn Fn(Vec<String>)) {
        let mut due: Option<Instant> = None;
        let mut last: Option<Instant> = None;
        loop {
            let handles: Vec<HANDLE> = [shared.signal.0].into_iter().chain(self.open.iter().filter(|eye| !eye.resting).map(|eye| eye.handle)).collect();
            let patience = due.map_or(INFINITE, |due| due.saturating_duration_since(Instant::now()).as_millis() as u32 + 1);
            match unsafe { WaitForMultipleObjects(&handles, false, patience) } {
                WAIT_OBJECT_0 => {
                    let mut state = shared.state();
                    if state.stop {
                        return;
                    }
                    self.adapt(state.folders.clone(), state.away.clone());
                    state.done = state.asked;
                    shared.applied.notify_all();
                }
                WAIT_TIMEOUT => {}
                WAIT_FAILED => {
                    // Któryś uchwyt przestał być ważny. Zaczynamy od nowa, ale nie w kółko.
                    self.open.clear();
                    thread::sleep(PAUSE);
                    self.look();
                }
                event => {
                    let handle = handles.get((event.0 - WAIT_OBJECT_0.0) as usize);
                    if let Some(eye) = self.open.iter_mut().find(|eye| Some(&eye.handle) == handle) {
                        eye.resting = true;
                        if self.folders.contains(&eye.path) {
                            self.dirty.insert(eye.path.clone());
                        }
                    }
                }
            }
            let waiting = !self.dirty.is_empty() || self.open.iter().any(|eye| eye.resting);
            let now = Instant::now();
            match due {
                None if waiting => due = Some((now + GATHER).max(last.map_or(now, |last| last + PAUSE))),
                Some(at) if at <= now => {
                    // Najpierw znowu patrzymy, potem mówimy: zmiana w trakcie odświeżania strony też się liczy.
                    self.open.retain_mut(|eye| !eye.resting || { eye.resting = false; unsafe { FindNextChangeNotification(eye.handle) }.is_ok() });
                    self.look();
                    (due, last) = (None, Some(now));
                    let dirty: Vec<String> = std::mem::take(&mut self.dirty).into_iter().collect();
                    if !dirty.is_empty() {
                        changed(dirty);
                    }
                }
                _ => {}
            }
        }
    }

    fn is_away(&self, folder: &str) -> bool {
        self.away.iter().any(|paths| covers(paths, folder))
    }

    fn adapt(&mut self, folders: Vec<String>, away: Vec<Arc<Vec<String>>>) {
        let before = self.folders.iter().filter(|folder| self.is_away(folder)).cloned().collect::<Vec<_>>();
        (self.folders, self.away) = (folders, away);
        self.known.retain(|folder, _| self.folders.contains(folder));
        self.dirty.retain(|folder| self.folders.contains(folder));
        // Przez chwilę nikt nie patrzył, więc nie wiadomo, co się tam zmieniło.
        let back = before.into_iter().filter(|folder| self.folders.contains(folder) && !self.is_away(folder)).collect::<Vec<_>>();
        self.dirty.extend(back);
        self.look();
    }

    /// Sprawdza, czy pilnowane foldery wciąż istnieją, i otwiera to, czego brakuje. Zniknięcie folderu widać tylko
    /// z folderu wyżej, dlatego patrzymy też tam.
    fn look(&mut self) {
        let mut wanted = BTreeSet::new();
        for folder in self.folders.clone() {
            if self.is_away(&folder) {
                continue;
            }
            let born = fs::metadata(path::raw(&folder)).ok().map(|about| about.creation_time());
            if self.known.insert(folder.clone(), born).is_some_and(|before| before != born) {
                self.dirty.insert(folder.clone());
                self.open.retain(|eye| eye.path != folder);
            }
            wanted.extend(path::parent(&folder).filter(|up| !self.is_away(up)));
            if born.is_some() {
                wanted.insert(folder);
            }
        }
        self.open.retain(|eye| wanted.contains(&eye.path));
        for path in wanted {
            if !self.open.iter().any(|eye| eye.path == path) {
                self.open.extend(Eye::new(&path));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{temp::Temp, Act, Acts};
    use std::sync::mpsc::{self, Receiver};

    fn watch(folders: &[&str]) -> (Watch, Receiver<Vec<String>>) {
        let (tell, told) = mpsc::channel();
        let watch = Watch::new(move |folders| drop(tell.send(folders)));
        watch.set(folders.iter().map(|folder| folder.to_string()).collect());
        settle(&watch);
        (watch, told)
    }

    fn settle(watch: &Watch) {
        let asked = watch.shared.state().asked;
        while watch.shared.state().done < asked {
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn next(told: &Receiver<Vec<String>>) -> Vec<String> {
        told.recv_timeout(Duration::from_secs(3)).expect("brak zgłoszenia")
    }

    fn quiet(told: &Receiver<Vec<String>>) {
        assert_eq!(told.recv_timeout(Duration::from_millis(600)).ok(), None);
    }

    #[test]
    fn tells_which_folder_changed() {
        let temp = Temp::new("pilnowanie");
        let (a, b) = (temp.folder("a"), temp.folder("b"));
        let (watch, told) = watch(&[&a, &b, "bin:", r"\\nas\foto"]);
        temp.file(r"a\nowy.txt", "x");
        assert_eq!(next(&told), vec![a.clone()]);
        // Windows dopisuje datę pliku chwilę później, więc drugie zgłoszenie też jest w porządku.
        while let Ok(folders) = told.recv_timeout(Duration::from_millis(600)) {
            assert_eq!(folders, vec![a.clone()]);
        }
        // Folder wyżej pilnujemy tylko po to, żeby zobaczyć zniknięcie.
        temp.file("obok.txt", "x");
        quiet(&told);
        watch.set(vec![b.clone()]);
        settle(&watch);
        temp.file(r"a\drugi.txt", "x");
        quiet(&told);
        temp.file(r"b\trzeci.txt", "x");
        assert_eq!(next(&told), vec![b]);
    }

    #[test]
    fn many_changes_make_few_reports() {
        let temp = Temp::new("seria");
        let (_watch, told) = watch(&[&temp.0]);
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(1000) {
            temp.file("dziennik.txt", &format!("{:?}", start.elapsed()));
            thread::sleep(Duration::from_millis(3));
        }
        thread::sleep(Duration::from_millis(500));
        let reports = told.try_iter().count();
        assert!((2..=6).contains(&reports), "{reports}");
    }

    #[test]
    fn vanished_folder_is_a_change_and_so_is_its_return() {
        let temp = Temp::new("zniknięcie");
        let a = temp.folder("a");
        let (_watch, told) = watch(&[&a]);
        fs::rename(&a, temp.at("b")).unwrap();
        assert_eq!(next(&told), vec![a.clone()]);
        temp.file(r"b\po zmianie nazwy.txt", "");
        quiet(&told);
        temp.folder("a");
        assert_eq!(next(&told), vec![a.clone()]);
        temp.file(r"a\x.txt", "");
        assert_eq!(next(&told), vec![a.clone()]);
        fs::remove_dir_all(&a).unwrap();
        assert_eq!(next(&told), vec![a]);
    }

    /// Kolumny pokazują folder i jego wnętrze naraz, a mimo to nazwę tego wyżej da się zmienić.
    #[test]
    fn own_changes_are_not_blocked() {
        let temp = Temp::new("kolumny");
        let (top, middle, deep) = (temp.folder("a"), temp.folder(r"a\b"), temp.folder(r"a\b\c"));
        let (_watch, told) = watch(&[&temp.0, &top, &middle, &deep]);
        let acts = Acts::quiet();
        let done = acts.run(0, Act::Rename { path: top.clone(), name: "inna".into() }).unwrap();
        assert_eq!(done.made, vec![temp.at("inna")]);
        let mut seen = BTreeSet::new();
        while !(seen.contains(&top) && seen.contains(&deep)) {
            seen.extend(next(&told));
        }
        acts.run(0, Act::Undo).unwrap();
        assert!(path::exists(&deep));
        while told.recv_timeout(Duration::from_millis(600)).is_ok() {}
        temp.file(r"a\b\c\znowu.txt", "");
        assert_eq!(next(&told), vec![deep]);
    }

    #[test]
    fn closes_at_once() {
        let temp = Temp::new("koniec");
        let (watch, told) = watch(&[&temp.0]);
        let start = Instant::now();
        drop(watch);
        assert!(start.elapsed() < Duration::from_millis(500));
        temp.file("po.txt", "");
        assert!(told.recv_timeout(Duration::from_millis(300)).is_err());
        fs::remove_dir_all(&temp.0).unwrap();
    }
}
