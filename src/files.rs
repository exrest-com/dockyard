//! Okno Pliki, czyli własny eksplorator: widok `face::files`, a za nim skrzynka `crates/files`, która zna dysk.
//! Tu jest to, co je łączy: okno, prośby widoku i wejścia z półki, ze Startu i z klawiatury.

use crate::{
    bars::{self, to},
    center::{self, Part},
    config::{lenient, Store},
    faces,
    own::Own,
    pins, shell, trash, win, Reply,
};
use ::files::{Act, Acts, Done, Entry, Listing, Places, Watch};
use canvas::{
    gfx::Picture,
    stage::{Cx, Stage},
};
use face::{
    files::{self as view, Window},
    Tell,
};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::json;
use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering::SeqCst},
        mpsc::{self, channel, Sender},
        Mutex, Once,
    },
    thread,
    time::Duration,
};
use tauri::{
    async_runtime::{spawn, spawn_blocking},
    AppHandle, Manager,
};
use windows::{
    core::{AgileReference, Interface as _, Ref, HSTRING},
    ApplicationModel::DataTransfer::{DataRequestedEventArgs, DataTransferManager},
    Foundation::TypedEventHandler,
    Storage::{IStorageItem, StorageFile, StorageFolder},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        UI::{
            Shell::{DefSubclassProc, IDataTransferManagerInterop, SetWindowSubclass},
            WindowsAndMessaging::{DBT_DEVICEARRIVAL, DBT_DEVICEREMOVECOMPLETE, DBT_DEVTYP_VOLUME, DEV_BROADCAST_HDR, WM_DEVICECHANGE, WM_NCDESTROY},
        },
    },
};
use windows_collections::IIterable;

pub static WINDOW: Own = Own::new(
    "files",
    "dockyard:files",
    ("Pliki", "Files"), // bez tłumaczenia, wybiera `Own::name`
    include_bytes!("../icons/files.png"),
    (1180.0, 760.0),
    (760.0, 480.0),
    |config| &mut config.files_frame,
);

/// Jak człowiek ogląda pliki. Dla każdego z dwóch wyglądów okna osobny widok.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    tiles: InTiles,
    columns: InColumns,
    sort: Sort,
    /// Od największych, najnowszych albo od Z.
    down: bool,
    /// Czy widać ukryte pliki.
    hidden: bool,
    /// Czy widać panel ze szczegółami.
    side: bool,
    /// Zwinięte grupy w panelu bocznym.
    folded: Vec<Group>,
}

impl Default for Options {
    fn default() -> Self {
        Self { tiles: InTiles::Grid, columns: InColumns::Columns, sort: Sort::Name, down: false, hidden: false, side: true, folded: Vec::new() }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Group {
    Places,
    Drives,
    Other,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum InTiles {
    Grid,
    List,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum InColumns {
    Icons,
    List,
    Columns,
    Gallery,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Sort {
    Name,
    Changed,
    Size,
    Kind,
}

/// Zepsuty wpis wraca do domyślnego i nie zabiera ze sobą innych ustawień.
pub fn options_from_file<'de, D: Deserializer<'de>>(from: D) -> Result<Options, D::Error> {
    lenient(from).map(Option::unwrap_or_default)
}

/// Folder, od którego okno ma zacząć, i to, co ma w nim zaznaczyć.
#[derive(Clone, Default, Serialize)]
struct Want {
    place: Option<String>,
    select: Option<String>,
}

#[derive(Default)]
pub struct Files {
    want: Mutex<Want>,
    acts: Acts,
    /// Powstaje przy pierwszym otwarciu okna.
    watch: Mutex<Option<Watch>>,
    /// Numer szukania, na którego wyniki okno jeszcze czeka.
    search: AtomicU32,
    orders: Mutex<Option<Sender<view::Act>>>,
    /// Tak okno nazywa się teraz na pasku.
    title: Mutex<String>,
}

static WORKING: AtomicU32 = AtomicU32::new(0);

/// Trwa operacja na plikach.
struct Busy;

impl Busy {
    fn new() -> Self {
        WORKING.fetch_add(1, SeqCst);
        Busy
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        WORKING.fetch_sub(1, SeqCst);
    }
}

/// Zamknięty w połowie kopiowania program zostawiłby niepełny plik pod właściwą nazwą.
pub fn finished() -> Reply<()> {
    match WORKING.load(SeqCst) {
        0 => Ok(()),
        _ => Err(words::pick("Trwa praca na plikach. Poczekaj, aż się skończy, albo ją przerwij, i spróbuj jeszcze raz.", "Files are still being copied or moved. Wait until it is done or stop it, and try again.").into()),
    }
}

#[cfg(test)]
impl Files {
    /// Bez pytań Windows, które wyskoczyłyby człowiekowi na ekran. Tylko dla `src/trial.rs`, na jego własnych plikach.
    pub fn quiet() -> Self {
        Files { acts: Acts::quiet(), ..Default::default() }
    }
}

pub fn start(app: &AppHandle) {
    let (orders, inbox) = channel();
    *app.state::<Files>().orders.lock().unwrap() = Some(orders);
    let owner = app.clone();
    thread::spawn(move || inbox.into_iter().for_each(|act| obey(&owner, act))); // po kolei: ustawienia, szukanie i pilnowane foldery liczą się ostatnie
}

/// Wyłączone: foldery i ikona Pliki otwierają Eksplorator Windows.
pub fn is_on(app: &AppHandle) -> bool {
    center::is_on(app, Part::Files)
}

/* ---- okno ---- */

fn window(app: &AppHandle) -> Window {
    let app = app.clone();
    let tell: Tell<view::Act> = Rc::new(move |act| {
        if let Some(orders) = &*app.state::<Files>().orders.lock().unwrap() {
            let _ = orders.send(act);
        }
    });
    Window::new(tell).clock(|| bars::clock().0, bars::zone)
}

/// Otwiera okno albo wyciąga na wierzch to, które już jest. Bez folderu zostaje tam, gdzie było.
pub fn open(app: &AppHandle, place: Option<String>, select: Option<String>) -> Reply<()> {
    if !is_on(app) {
        return shell::launch("explorer.exe").map_err(|e| e.message());
    }
    let before = |exists: bool| match place {
        Some(place) if exists => say(app, move |view, cx| view.go_to(&place, select, cx)),
        _ if exists => {}
        place => *app.state::<Files>().want.lock().unwrap() = Want { place, select }, // okno zaraz o to zapyta
    };
    let (owner, ears) = (app.clone(), app.clone());
    WINDOW.open(app, true, before, move || window(&owner), move |_, _| hear_drives(&ears))
}

/// Okno ukryte na podanym ekranie, otwarte w tym folderze.
#[cfg(test)]
pub fn trial(app: &AppHandle, screen: win::Screen, place: String) -> Option<HWND> {
    app.state::<Files>().want.lock().unwrap().place = Some(place);
    let (owner, ears) = (app.clone(), app.clone());
    let hwnd = WINDOW.build(app, true, Some(screen), move || window(&owner));
    faces::ask(app, move |_| hear_drives(&ears));
    hwnd
}

/// Okienko postępu Windows należy do naszego okna i zniknęłoby razem z nim, więc w trakcie pracy okno zostaje.
pub fn close(app: &AppHandle) {
    if let Err(words) = finished() {
        return crate::report(app, words);
    }
    let files = app.state::<Files>();
    files.search.fetch_add(1, SeqCst);
    *files.watch.lock().unwrap() = None;
    files.title.lock().unwrap().clear();
    WINDOW.close(app);
}

/// Cel z półki, ze Startu albo z wyników szukania: folder otwieramy u siebie. `false`, gdy to nie folder albo okno jest wyłączone.
pub fn take(app: &AppHandle, target: &str) -> Reply<bool> {
    match ::files::folder_of(target).filter(|_| is_on(app)) {
        Some(folder) => open(app, Some(folder), None).map(|()| true),
        None => Ok(false),
    }
}

/// „Pokaż w folderze”.
pub fn reveal(app: &AppHandle, path: &str) -> Reply<()> {
    match Path::new(path).parent().filter(|_| is_on(app)) {
        Some(folder) => open(app, Some(folder.to_string_lossy().into_owned()), Some(path.to_owned())),
        None => shell::reveal(path),
    }
}

/// Mówi coś widokowi. Po każdej odpowiedzi okno mogło stanąć w innym folderze, a od niego bierze nazwę na pasku.
fn say(app: &AppHandle, job: impl FnOnce(&mut Window, &mut Cx) + Send + 'static) {
    let owner = app.clone();
    faces::post(app, move |host| {
        let title = host.with(WINDOW.label, |stage: &mut Stage<Window>| {
            job(&mut stage.view, &mut stage.cx);
            stage.view.caption()
        });
        let files = owner.state::<Files>();
        let mut kept = files.title.lock().unwrap();
        if let Some(title) = title.filter(|title| *title != *kept) {
            win::set_title(WINDOW.hwnd(), &title);
            *kept = title;
        }
    });
}

/// Po zmianie języka: nazwy miejsc i dysków od nowa, a okno zostaje tam, gdzie było.
pub fn renew(app: &AppHandle) {
    if WINDOW.exists() {
        app.state::<Files>().title.lock().unwrap().clear();
        say(app, |view, cx| view.drives_changed(cx));
    }
}

/// Mówi oknu o dyskach to, czego samo nie zobaczy: spóźnioną odpowiedź oraz to, że dysk podłączono albo odłączono.
/// O tym drugim Windows zawiadamia każde duże okno, więc nikt nie musi co chwilę sprawdzać. Wołane w wątku okna.
fn hear_drives(app: &AppHandle) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let app = app.clone();
        ::files::on_drive(move |path, drive| {
            if let Some(heard) = WINDOW.exists().then(|| to::<view::Heard>(&json!({ "path": path, "drive": drive }))).flatten() {
                say(&app, move |view, cx| view.heard(heard, cx));
            }
        });
    });
    unsafe {
        let app = Box::into_raw(Box::new(app.clone()));
        if !SetWindowSubclass(WINDOW.hwnd(), Some(on_device), 2, app as usize).as_bool() {
            drop(Box::from_raw(app));
        }
    }
}

unsafe extern "system" fn on_device(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM, _: usize, app: usize) -> LRESULT {
    let app = app as *mut AppHandle;
    match message {
        WM_DEVICECHANGE if is_drive(w, l) => say(&*app, |view, cx| view.drives_changed(cx)),
        WM_NCDESTROY => drop(Box::from_raw(app)), // ostatnia wiadomość okna
        _ => {}
    }
    DefSubclassProc(hwnd, message, w, l)
}

/// Tylko dyski, także sieciowe i płyta włożona do napędu. O myszy albo słuchawkach Windows mówi tą samą drogą.
unsafe fn is_drive(w: WPARAM, l: LPARAM) -> bool {
    let news = [DBT_DEVICEARRIVAL, DBT_DEVICEREMOVECOMPLETE].contains(&(w.0 as u32));
    news && (l.0 as *const DEV_BROADCAST_HDR).as_ref().is_some_and(|about| about.dbch_devicetype == DBT_DEVTYP_VOLUME)
}

/// W Koszu przybyło albo ubyło. Woła to `src/trash.rs`, gdy i tak już to policzył.
pub fn tell_bin(app: &AppHandle) {
    if WINDOW.exists() {
        let count = trash::known(app).and_then(|count| u64::try_from(count).ok());
        say(app, move |view, cx| view.binned(count, cx));
    }
}

/* ---- prośby ---- */

/// Największy obraz, jaki pokazujemy, w pikselach. Większy niczego by na ekranie nie dodał, a długo się czyta.
const LARGEST: u32 = 1600;

fn obey(app: &AppHandle, act: view::Act) {
    use view::Act::*;
    let owner = WINDOW.hwnd().0 as isize;
    match act {
        Start => ask(app, begin, |view, start, cx| view.started(start.and_then(|start| to(&start).ok_or_else(String::new)), cx)),
        Options(options) => {
            if let Some(options) = to(&options) {
                let _ = app.state::<Store>().update(|config| config.files = options).inspect_err(|e| eprintln!("pliki: {e}"));
            }
        }
        Places { turn } => ask(app, side, move |view, places, cx| view.places(turn, to(&places), cx)),
        List { turn, path } => {
            let place = path.clone();
            ask(app, move |_| ::files::list(&place), move |view, listing, cx| view.listed(turn, &path, listing.map(listed), cx));
        }
        Info { key, path } => ask(app, move |_| ::files::info(&path).ok(), move |view, info, cx| view.facts(&key, info.as_ref().and_then(to), cx)),
        Text { turn, path } => ask(app, move |_| ::files::text(&path), move |view, text, cx| view.text(turn, text.as_ref().and_then(to), cx)),
        Image { key, path, size, kind } => {
            let size = size.clamp(16, LARGEST);
            let read = move |_: &AppHandle| {
                let png = match kind {
                    view::Image::Thumb => shell::preview_png(&path, size as i32),
                    view::Image::Icon => shell::icon_png(&path, size as i32),
                };
                Picture::decode(&png.ok()?, size)
            };
            ask(app, read, move |view, picture, cx| view.picture(&key, picture, cx));
        }
        Find { turn, path, query, hidden } => find(app, turn, path, query, hidden),
        Watch(paths) => watch(app, paths),
        Change { turn, change } => match to::<Act>(&change) {
            Some(act) => finish(app, self::act(app, owner, act), move |view, done, cx| view.changed(turn, done.and_then(|done| to(&done).ok_or_else(String::new)), cx)),
            None => say(app, move |view, cx| view.changed(turn, Err(String::new()), cx)),
        },
        // Widok woła to dopiero po odpowiedzi człowieka na swoje pytanie.
        Erase { turn, paths } => {
            let disk = app.clone();
            let work = working(move || disk.state::<Files>().acts.erase(owner, &paths));
            finish(app, work, move |view, erased, cx| view.erased(turn, erased.and_then(|erased| to(&erased).ok_or_else(String::new)), cx));
        }
        // Pyta o to Windows, tak samo jak przy Koszu na półce.
        Empty { turn } => {
            let disk = app.clone();
            finish(app, working(move || trash::ask_and_empty(&disk, Some(owner))), move |view, said, cx| view.emptied(turn, said, cx));
        }
        Copy { turn, paths, cut } => ask(app, move |_| ::files::copy(&paths, cut), move |view, said, cx| view.copied(turn, said, cx)),
        Clipboard { turn } => ask(app, |_| ::files::clipboard(), move |view, clip, cx| view.clipboard(turn, clip.as_ref().and_then(to), cx)),
        // Przeciąganie ma własną pętlę wiadomości i należy do wątku, na którym wciśnięto przycisk myszy.
        Drag(paths) => {
            let app = app.clone();
            faces::post(&app.clone(), move |host| host.defer(move || {
                let trouble = ::files::drag(owner, &paths).err();
                say(&app, move |view, cx| view.dragged(trouble, cx));
            }));
        }
        // Folder i skrót do folderu wraca do widoku, żeby do niego przeszedł.
        Run { turn, path } => {
            let run = move |_: &AppHandle| match ::files::folder_of(&path) {
                Some(folder) => Ok(Some(folder)),
                None => shell::launch(&path).map(|()| None).map_err(|e| e.message()),
            };
            ask(app, run, move |view, said, cx| view.ran(turn, said, cx));
        }
        With(path) => attempt(app, move || {
            win::claim_foreground();
            ::files::open_with(owner, &path)
        }),
        Share(paths) => attempt(app, {
            let app = app.clone();
            move || share(&app, owner, &paths)
        }),
        Properties(paths) => attempt(app, move || {
            win::claim_foreground();
            ::files::properties(owner, &paths)
        }),
        Reveal(path) => attempt(app, move || shell::reveal(&path)),
        Pin { turn, path, name } => {
            let app = app.clone();
            spawn(async move {
                let said = pin(app.clone(), path, name).await;
                say(&app, move |view, cx| view.pinned(turn, said, cx));
            });
        }
        Pinned { path } => {
            let target = path.clone();
            ask(app, move |app| pinned(app, &target).is_some(), move |view, yes, cx| view.is_pinned(&path, yes, cx));
        }
    }
}

/// Dysk potrafi kazać na siebie czekać, więc nigdy nie na wątku okien ani tam, gdzie czekają następne prośby.
fn ask<T: Send + 'static>(app: &AppHandle, work: impl FnOnce(&AppHandle) -> T + Send + 'static, tell: impl FnOnce(&mut Window, T, &mut Cx) + Send + 'static) {
    let app = app.clone();
    spawn_blocking(move || {
        let answer = work(&app);
        say(&app, move |view, cx| tell(view, answer, cx));
    });
}

/// Odpowiedzią jest dopiero kłopot.
fn attempt(app: &AppHandle, work: impl FnOnce() -> Reply<()> + Send + 'static) {
    ask(app, move |_| work(), |view, said, cx| {
        if let Err(reason) = said {
            view.failed(reason, cx);
        }
    });
}

fn finish<T: Send + 'static>(app: &AppHandle, work: mpsc::Receiver<Reply<T>>, tell: impl FnOnce(&mut Window, Reply<T>, &mut Cx) + Send + 'static) {
    ask(app, move |_| ended(work), tell);
}

fn ended<T>(work: mpsc::Receiver<Reply<T>>) -> Reply<T> {
    work.recv().map_err(|_| words::pick("Nie udało się wykonać tej zmiany.", "This change could not be made.").to_owned())?
}

/// Panel boczny. `binned` to liczba rzeczy w Koszu, gdy program ją zna.
#[derive(Serialize)]
struct Side {
    #[serde(flatten)]
    places: Places,
    binned: Option<i64>,
}

fn side(app: &AppHandle) -> Side {
    Side { places: ::files::places(), binned: trash::known(app) }
}

#[derive(Serialize)]
struct Begin {
    #[serde(flatten)]
    want: Want,
    options: Options,
    places: Side,
}

fn begin(app: &AppHandle) -> Reply<Begin> {
    let want = std::mem::take(&mut *app.state::<Files>().want.lock().unwrap());
    let options = app.state::<Store>().peek(|config| config.files.clone());
    Ok(Begin { want, options, places: side(app) })
}

/// Folder bywa wielki, więc bez drogi przez JSON.
fn listed(from: Listing) -> view::Listing {
    let Listing { path, name, crumbs, up, entries, free, total, writable } = from;
    let crumbs = crumbs.into_iter().map(|crumb| view::Crumb { name: crumb.name, path: crumb.path }).collect();
    view::Listing { path, name, crumbs, up, entries: shown(entries), free, total, writable }
}

fn shown(entries: Vec<Entry>) -> Vec<Rc<view::Entry>> {
    let one = |Entry { name, path, folder, size, changed, kind, hidden, link, place }| Rc::new(view::Entry { name, path, folder, size, changed, kind, hidden, link, place, ..Default::default() });
    entries.into_iter().map(one).collect()
}

fn find(app: &AppHandle, turn: u32, path: String, query: String, hidden: bool) {
    app.state::<Files>().search.store(turn, SeqCst);
    if query.trim().is_empty() {
        return;
    }
    let app = app.clone();
    thread::spawn(move || {
        let files = app.state::<Files>();
        let tell = |entries, done, all| {
            let awaited = WINDOW.exists() && files.search.load(SeqCst) == turn;
            if awaited {
                say(&app, move |view, cx| view.found(view::Found { turn, entries: shown(entries), done, all }, cx));
            }
            awaited
        };
        let all = ::files::find(&path, &query, hidden, &mut |entries| tell(entries, false, false));
        tell(Vec::new(), true, all);
    });
}

fn watch(app: &AppHandle, paths: Vec<String>) {
    let files = app.state::<Files>();
    let mut watch = files.watch.lock().unwrap();
    if faces::hwnd(app, WINDOW.label).is_none() {
        return; // okno zdążyło się zamknąć
    }
    let own = app.clone();
    let watch = watch.get_or_insert_with(|| Watch::new(move |paths| {
        let paths = paths.to_vec();
        say(&own, move |view, cx| view.disk_changed(paths, cx));
    }));
    watch.set(paths);
}

/// Zmiana na dysku razem z czekaniem na jej koniec.
pub async fn change(app: &AppHandle, owner: isize, act: Act) -> Reply<Done> {
    let work = self::act(app, owner, act);
    spawn_blocking(move || ended(work)).await.map_err(|e| e.to_string())?
}

/// Zaczyna zmianę na dysku. Osobny wątek, bo Windows trzyma na nim swoje okno z postępem, czasem przez wiele minut.
/// Asystent zleca tu to samo, co okno, więc jedno „Cofnij” obejmuje zmiany obu.
pub fn act(app: &AppHandle, owner: isize, act: Act) -> mpsc::Receiver<Reply<Done>> {
    let (app, teller) = (app.clone(), app.clone());
    let done = working(move || {
        win::claim_foreground(); // pytanie Windows ma stanąć przed naszym oknem, a nie za nim
        app.state::<Files>().acts.run(owner, act)
    });
    tell_progress(teller);
    done
}

/// Podaje paskowi i półce, ile procent pracy jest już zrobione, a po niej nic. Widać to tylko w wyspie: pierścieniem w pigułce
/// i kreską pod ikoną „Pliki”. Krótka praca kończy się, zanim ktoś by to zauważył, więc o niej nie mówimy.
fn tell_progress(app: AppHandle) {
    static TELLING: AtomicBool = AtomicBool::new(false);
    if TELLING.swap(true, SeqCst) {
        return;
    }
    thread::spawn(move || loop {
        let mut told = None;
        thread::sleep(Duration::from_millis(400));
        while WORKING.load(SeqCst) > 0 {
            let now = ::files::progress().filter(|_| crate::pill::is_on(&app)).map(|part| (part * 100.0) as u8);
            if now != told {
                told = now;
                bars::copied(&app, told);
            }
            thread::sleep(Duration::from_millis(250));
        }
        if told.is_some() {
            bars::copied(&app, None);
        }
        TELLING.store(false, SeqCst);
        // Praca, która zaczęła się dokładnie w tej chwili, uznała, że już o niej mówimy.
        if WORKING.load(SeqCst) == 0 || TELLING.swap(true, SeqCst) {
            break;
        }
    });
}

/// Praca na osobnym wątku. Program nie zamknie się przed jej końcem, także gdy nikt już nie czeka na wynik.
fn working<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> mpsc::Receiver<T> {
    let (tell, done) = mpsc::channel();
    let busy = Busy::new();
    thread::spawn(move || {
        let result = work();
        drop(busy);
        tell.send(result)
    });
    done
}

/// Czego dotknęłoby teraz „Cofnij”, rzecz po rzeczy.
pub fn undoes(app: &AppHandle) -> Option<Vec<Vec<String>>> {
    app.state::<Files>().acts.undoes()
}

/// Okienko udostępniania z Windows. Należy do wątku okna, a pliki dla niego szukamy obok.
fn share(app: &AppHandle, owner: isize, paths: &[String]) -> Reply<()> {
    let failed = |e: windows::core::Error| words::say!("Nie udało się otworzyć udostępniania: {}", "Sharing could not be opened: {}", e.message());
    let name = Path::new(paths.first().map_or("", String::as_str)).file_name().unwrap_or_default().to_string_lossy().into_owned();
    let items = paths.iter().map(|path| shared(path)).collect::<windows::core::Result<Vec<_>>>().map_err(failed)?;
    let show = move || unsafe {
        let hwnd = HWND(owner as _);
        let interop = windows::core::factory::<DataTransferManager, IDataTransferManagerInterop>()?;
        let manager: DataTransferManager = interop.GetForWindow(hwnd)?;
        let token = std::sync::Arc::new(Mutex::new(None));
        let once = token.clone();
        *token.lock().unwrap() = Some(manager.DataRequested(&TypedEventHandler::new(move |manager: Ref<DataTransferManager>, args: Ref<DataRequestedEventArgs>| {
            if let Some(token) = once.lock().unwrap().take() {
                let _ = manager.ok()?.RemoveDataRequested(token); // następne udostępnianie ma swoje pliki
            }
            let data = args.ok()?.Request()?.Data()?;
            data.Properties()?.SetTitle(&HSTRING::from(&name))?;
            let items: Vec<Option<IStorageItem>> = items.iter().map(|item| item.resolve().ok()).collect();
            data.SetStorageItemsReadOnly(&IIterable::from(items))
        }))?);
        interop.ShowShareUIForWindow(hwnd)
    };
    faces::ask(app, move |_| show()).unwrap_or(Ok(())).map_err(failed)
}

/// Plik albo folder w postaci, którą rozumie okienko udostępniania. Powstaje na innym wątku niż ono, stąd pośrednik.
fn shared(path: &str) -> windows::core::Result<AgileReference<IStorageItem>> {
    let place = HSTRING::from(path);
    let item: IStorageItem = if Path::new(path).is_dir() {
        StorageFolder::GetFolderFromPathAsync(&place)?.get()?.cast()?
    } else {
        StorageFile::GetFileFromPathAsync(&place)?.get()?.cast()?
    };
    AgileReference::new(&item)
}

/// Dodaje do półki albo z niej zdejmuje.
async fn pin(app: AppHandle, path: String, name: String) -> Reply<()> {
    if let Some(target) = pinned(&app, &path) {
        return crate::drop_item(&app, &target);
    }
    crate::add_paths(app.clone(), vec![PathBuf::from(&path)], None).await?;
    if Path::new(&path).is_dir() {
        // Folder nazywa się u nas jak w Windows: „Pobrane”, choć na dysku to „Downloads”.
        let named = |config: &mut crate::config::Config| config.items.iter_mut().filter(|item| item.target.eq_ignore_ascii_case(&path)).for_each(|item| item.name = name.clone());
        crate::publish(&app, app.state::<Store>().update(named)?);
    }
    Ok(())
}

/// Pozycja półki, która do tego prowadzi. Skrót ma na półce własną kopię, więc poznajemy go po treści.
fn pinned(app: &AppHandle, path: &str) -> Option<String> {
    let targets = pins::targets(app);
    if let Some(same) = targets.iter().find(|target| target.eq_ignore_ascii_case(path)) {
        return Some(same.clone());
    }
    let is_link = |path: &str| path.to_lowercase().ends_with(".lnk");
    let content = is_link(path).then(|| std::fs::read(path).ok())??;
    targets.into_iter().find(|target| is_link(target) && std::fs::read(target).is_ok_and(|other| other == content))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn a_broken_view_does_not_reset_other_settings() {
        #[derive(Deserialize)]
        struct File(#[serde(deserialize_with = "options_from_file")] Options);
        let read = |value: Value| serde_json::from_value::<File>(value).unwrap().0;
        assert_eq!(read(json!({ "columns": "gallery", "down": true })), Options { columns: InColumns::Gallery, down: true, ..Options::default() });
        assert_eq!(read(json!({ "folded": ["drives"] })), Options { folded: vec![Group::Drives], ..Options::default() });
        assert_eq!(read(json!({ "sort": "kolor" })), Options::default());
        assert_eq!(read(json!([1])), Options::default());
        assert_eq!(serde_json::to_value(Options::default()).unwrap(), json!({ "tiles": "grid", "columns": "columns", "sort": "name", "down": false, "hidden": false, "side": true, "folded": [] }));
    }

    #[test]
    fn only_drives_matter_among_new_devices() {
        let about = |kind| DEV_BROADCAST_HDR { dbch_devicetype: kind, ..Default::default() };
        let (drive, mouse) = (about(DBT_DEVTYP_VOLUME), about(windows::Win32::UI::WindowsAndMessaging::DBT_DEVTYP_DEVICEINTERFACE));
        let heard = |event: u32, about: Option<&DEV_BROADCAST_HDR>| unsafe { is_drive(WPARAM(event as _), LPARAM(about.map_or(0, |about| about as *const _ as _))) };
        assert!(heard(DBT_DEVICEARRIVAL, Some(&drive)) && heard(DBT_DEVICEREMOVECOMPLETE, Some(&drive)));
        assert!(!heard(DBT_DEVICEARRIVAL, Some(&mouse)) && !heard(DBT_DEVICEARRIVAL, None));
        assert!(!heard(7, Some(&drive))); // „coś się zmieniło”, bez wskaźnika na opis
    }

    /// Te nazwy wysyła widok.
    #[test]
    fn the_page_and_the_program_mean_the_same_changes() {
        let act = |value: Value| serde_json::from_value::<Act>(value).unwrap();
        assert_eq!(act(json!({ "what": "undo" })), Act::Undo);
        assert_eq!(act(json!({ "what": "move", "paths": ["a"], "to": "b" })), Act::Move { paths: vec!["a".into()], to: "b".into() });
        assert_eq!(act(json!({ "what": "folder", "at": "a", "name": null })), Act::Folder { at: "a".into(), name: None });
    }

    /// Asystent przestaje czekać po kilku sekundach, a kopiowanie trwa dalej.
    #[test]
    fn work_nobody_waits_for_still_holds_the_program_open() {
        let (go, gate) = mpsc::channel::<()>();
        drop(working(move || gate.recv()));
        assert!(finished().is_err());
        go.send(()).unwrap();
        let ended = (0..500).any(|_| {
            thread::sleep(std::time::Duration::from_millis(10));
            finished().is_ok()
        });
        assert!(ended);
    }

    /// Widok dostaje wszystko, co wie dysk, pod tymi samymi nazwami.
    #[test]
    fn the_window_understands_the_program() {
        let options = to::<view::Options>(&Options { folded: vec![Group::Drives], down: true, ..Options::default() }).unwrap();
        assert_eq!(to::<Options>(&options), Some(Options { folded: vec![Group::Drives], down: true, ..Options::default() }));
        let begin = Begin { want: Want { place: Some("C:\\".into()), select: None }, options: Options::default(), places: Side { places: Places { favorites: Vec::new(), drives: Vec::new() }, binned: Some(3) } };
        let start = to::<view::Start>(&begin).unwrap();
        assert_eq!((start.place.as_deref(), start.places.binned, start.options), (Some("C:\\"), Some(3), view::Options::default()));
        let change = view::Change::Rename { path: "a".into(), name: "b".into() };
        assert_eq!(to::<Act>(&change), Some(Act::Rename { path: "a".into(), name: "b".into() }));
        assert_eq!(to::<Act>(&view::Change::Undo), Some(Act::Undo));
        let entry = Entry { name: "x".into(), path: "C:\\x".into(), folder: false, size: Some(5), changed: Some(7), kind: "Plik".into(), hidden: true, link: false, place: None };
        let seen = &shown(vec![entry])[0];
        assert_eq!((seen.name.as_str(), seen.size, seen.changed, seen.hidden), ("x", Some(5), Some(7), true));
    }
}
