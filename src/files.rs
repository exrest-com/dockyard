//! Okno Pliki, czyli własny eksplorator: strona `ui/files.html`, a za nią skrzynka `crates/files`, która zna dysk.
//! Tu jest to, co je łączy: okno, polecenia strony i wejścia z półki, ze Startu i z klawiatury.

use crate::{
    center::{self, Part},
    config::{lenient, Store},
    own::{self, Button, Own},
    pins, shell, trash, win, Reply,
};
use ::files::{Act, Acts, Clip, Done, Effect, Entry, Erased, Info, Listing, Places, Text, Watch};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering::SeqCst},
        mpsc, Mutex,
    },
    thread,
    time::Duration,
};
use tauri::{async_runtime::spawn_blocking, AppHandle, Emitter, Manager, WebviewWindow, WindowEvent};
use webview2_com::{
    Microsoft::Web::WebView2::Win32::{ICoreWebView2File, ICoreWebView2WebMessageReceivedEventArgs, ICoreWebView2WebMessageReceivedEventArgs2},
    WebMessageReceivedEventHandler,
};
use webview2_core::{Interface, PWSTR};
use windows_collections::IIterable;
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

pub static WINDOW: Own = Own::new(
    "files",
    "files.html",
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
    /// Numer szukania, na którego wyniki strona jeszcze czeka.
    search: AtomicU32,
}

static WORKING: AtomicU32 = AtomicU32::new(0);
static DRAGGING: AtomicBool = AtomicBool::new(false);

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

/// Wtedy zdarzenia do stron czekają, aż człowiek puści przycisk myszy, więc milczenie paska nic nie znaczy.
pub fn is_dragging() -> bool {
    DRAGGING.load(SeqCst)
}

#[cfg(test)]
impl Files {
    /// Bez pytań Windows, które wyskoczyłyby człowiekowi na ekran. Tylko dla `src/trial.rs`, na jego własnych plikach.
    pub fn quiet() -> Self {
        Files { acts: Acts::quiet(), ..Default::default() }
    }
}

/// Wyłączone: foldery i ikona Pliki otwierają Eksplorator Windows.
pub fn is_on(app: &AppHandle) -> bool {
    center::is_on(app, Part::Files)
}

/// Otwiera okno albo wyciąga na wierzch to, które już jest. Bez folderu zostaje tam, gdzie było.
pub fn open(app: &AppHandle, place: Option<String>, select: Option<String>) -> Reply<()> {
    if !is_on(app) {
        return shell::launch("explorer.exe").map_err(|e| e.message());
    }
    let before = |exists: bool| {
        // Strona mogła się jeszcze nie wczytać, więc przy starcie zapyta o to samo.
        if place.is_some() || !exists {
            *app.state::<Files>().want.lock().unwrap() = Want { place: place.clone(), select: select.clone() };
        }
        if place.is_some() && exists {
            go(app, place, select);
        }
    };
    WINDOW.open(app, before, |window| window.disable_drag_drop_handler(), made)
}

/// Kursor stoi na ikonie Pliki, więc zaraz może paść kliknięcie.
pub fn prepare(app: &AppHandle) -> tauri::Result<()> {
    match is_on(app) {
        true => {
            let fresh = || *app.state::<Files>().want.lock().unwrap() = Want::default(); // folder z poprzedniego otwarcia już nikogo nie obchodzi
            WINDOW.prepare(app, fresh, |window| window.disable_drag_drop_handler(), made)
        }
        false => Ok(()),
    }
}

fn made(window: &WebviewWindow) {
    catch_drops(window);
    hear_drives(window);
    let app = window.app_handle().clone();
    window.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            // Okienko postępu Windows należy do naszego okna i zniknęłoby razem z nim.
            if let Err(words) = finished() {
                api.prevent_close();
                crate::report(&app, words);
            }
        }
        if let WindowEvent::Destroyed = event {
            let files = app.state::<Files>();
            files.search.fetch_add(1, SeqCst);
            *files.watch.lock().unwrap() = None;
        }
    });
}

/// Mówi otwartemu oknu, dokąd ma przejść.
pub fn go(app: &AppHandle, path: Option<String>, select: Option<String>) {
    let _ = app.emit_to(WINDOW.label, "files-go", json!({ "path": path, "select": select }));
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

/// Strona dostaje upuszczone pliki bez ścieżek, bo zwykłej witrynie nie wolno ich znać. Naszej przeglądarka podaje je
/// tą drogą: strona odsyła same pliki, a my odczytujemy, gdzie leżą.
pub fn catch_drops(window: &WebviewWindow) {
    let app = window.app_handle().clone();
    let _ = window.with_webview(move |webview| {
        let heard = WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
            if let Some(drop) = args.and_then(|args| dropped(&args)) {
                let _ = app.emit_to(WINDOW.label, "files-dropped", drop);
            }
            Ok(())
        }));
        let added = unsafe { webview.controller().CoreWebView2().and_then(|core| core.add_WebMessageReceived(&heard, &mut 0)) };
        if let Err(e) = added {
            eprintln!("upuszczanie plików: {e}");
        }
    });
}

/// Mówi stronie o dyskach to, czego sama nie zobaczy: spóźnioną odpowiedź oraz to, że dysk podłączono albo odłączono.
/// O tym drugim Windows zawiadamia każde duże okno, więc nikt nie musi co chwilę sprawdzać.
pub fn hear_drives(window: &WebviewWindow) {
    let app = window.app_handle().clone();
    ::files::on_drive(move |path, drive| {
        if WINDOW.exists() {
            let _ = app.emit_to(WINDOW.label, "files-drive", json!({ "path": path, "drive": drive }));
        }
    });
    let app = window.app_handle().clone();
    let hwnd = owner(window);
    let _ = window.run_on_main_thread(move || unsafe { // wolno tylko z wątku okna
        let app = Box::into_raw(Box::new(app));
        if !SetWindowSubclass(HWND(hwnd as _), Some(on_device), 2, app as usize).as_bool() {
            drop(Box::from_raw(app));
        }
    });
}

unsafe extern "system" fn on_device(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM, _: usize, app: usize) -> LRESULT {
    let app = app as *mut AppHandle;
    match message {
        WM_DEVICECHANGE if is_drive(w, l) => drop((*app).emit_to(WINDOW.label, "files-drives", ())),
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
        let _ = app.emit_to(WINDOW.label, "files-bin", json!({ "count": trash::known(app) }));
    }
}

/// Wiadomość musi być napisem: przy każdej innej biblioteka okien zgłasza błąd i przeglądarka nie pyta już nas.
fn dropped(args: &ICoreWebView2WebMessageReceivedEventArgs) -> Option<Value> {
    let text = |raw: PWSTR| unsafe {
        let text = raw.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(raw.0 as _));
        text
    };
    unsafe {
        let mut message = PWSTR::null();
        args.TryGetWebMessageAsString(&mut message).ok()?;
        let turn: u32 = text(message)?.strip_prefix("files-drop ")?.parse().ok()?;
        let objects = args.cast::<ICoreWebView2WebMessageReceivedEventArgs2>().ok()?.AdditionalObjects().ok()?;
        let mut count = 0;
        objects.Count(&mut count).ok()?;
        let path = |index| {
            let mut path = PWSTR::null();
            objects.GetValueAtIndex(index).ok()?.cast::<ICoreWebView2File>().ok()?.Path(&mut path).ok()?;
            text(path)
        };
        let paths: Vec<String> = (0..count).filter_map(path).collect();
        Some(json!({ "turn": turn, "paths": paths }))
    }
}

/// Dysk potrafi kazać na siebie czekać, więc nigdy nie na wątku okien.
async fn away<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Reply<T> {
    spawn_blocking(work).await.map_err(|e| e.to_string())
}

fn owner(window: &WebviewWindow) -> isize {
    window.hwnd().map_or(0, |hwnd| hwnd.0 as isize)
}

/// Panel boczny. `binned` to liczba rzeczy w Koszu, gdy program ją zna.
#[derive(Serialize)]
pub struct Side {
    #[serde(flatten)]
    places: Places,
    binned: Option<i64>,
}

async fn side(app: &AppHandle) -> Reply<Side> {
    let places = away(::files::places).await?;
    Ok(Side { places, binned: trash::known(app) })
}

#[derive(Serialize)]
pub struct Start {
    #[serde(flatten)]
    want: Want,
    options: Options,
    places: Side,
}

#[tauri::command]
pub async fn files_start(app: AppHandle) -> Reply<Start> {
    let want = std::mem::take(&mut *app.state::<Files>().want.lock().unwrap());
    let options = app.state::<Store>().peek(|config| config.files.clone());
    Ok(Start { want, options, places: side(&app).await? })
}

#[tauri::command]
pub async fn files_options(app: AppHandle, options: Options) -> Reply<()> {
    app.state::<Store>().update(|config| config.files = options).map(drop)
}

#[tauri::command]
pub async fn files_places(app: AppHandle) -> Reply<Side> {
    side(&app).await
}

#[tauri::command]
pub async fn files_list(path: String) -> Reply<Listing> {
    away(move || ::files::list(&path)).await?
}

#[tauri::command]
pub async fn files_info(path: String) -> Reply<Info> {
    away(move || ::files::info(&path)).await?
}

#[tauri::command]
pub async fn files_text(path: String) -> Reply<Option<Text>> {
    away(move || ::files::text(&path)).await
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Thumb,
    Icon,
}

/// Największy obraz, jaki pokazujemy, w pikselach. Większy niczego by na ekranie nie dodał, a długo się pakuje.
const LARGEST: i32 = 1600;

#[tauri::command]
pub async fn files_image(path: String, size: i32, kind: Kind) -> Reply<String> {
    let size = size.clamp(16, LARGEST);
    let read = move || match kind {
        Kind::Thumb => shell::preview_png(&path, size),
        Kind::Icon => shell::icon_png(&path, size),
    };
    away(read).await?.map(|png| shell::data_uri(&png)).map_err(|e| e.message())
}

#[derive(Clone, Serialize)]
struct Found {
    turn: u32,
    entries: Vec<Entry>,
    done: bool,
    all: bool,
}

#[tauri::command]
pub async fn files_find(app: AppHandle, path: String, query: String, hidden: bool, turn: u32) {
    app.state::<Files>().search.store(turn, SeqCst);
    if query.trim().is_empty() {
        return;
    }
    thread::spawn(move || {
        let files = app.state::<Files>();
        let awaited = || files.search.load(SeqCst) == turn;
        let tell = |entries, done, all| {
            awaited() && app.emit_to(WINDOW.label, "files-found", Found { turn, entries, done, all }).is_ok()
        };
        let all = ::files::find(&path, &query, hidden, &mut |entries| tell(entries, false, false));
        tell(Vec::new(), true, all);
    });
}

#[tauri::command]
pub async fn files_watch(app: AppHandle, paths: Vec<String>) {
    let files = app.state::<Files>();
    let mut watch = files.watch.lock().unwrap();
    if !WINDOW.exists() {
        return; // okno zdążyło się zamknąć
    }
    let own = app.clone();
    let watch = watch.get_or_insert_with(|| Watch::new(move |paths| {
        let _ = own.emit_to(WINDOW.label, "files-changed", json!({ "paths": paths }));
    }));
    watch.set(paths);
}

#[tauri::command]
pub async fn files_act(window: WebviewWindow, act: Act) -> Reply<Done> {
    finish(start(window.app_handle(), owner(&window), act)).await
}

/// Usuwa na stałe rzeczy z Kosza. Strona woła to dopiero po odpowiedzi człowieka na jej pytanie.
#[tauri::command]
pub async fn files_erase(window: WebviewWindow, paths: Vec<String>) -> Reply<Erased> {
    let (app, owner) = (window.app_handle().clone(), owner(&window));
    finish(working(move || app.state::<Files>().acts.erase(owner, &paths))).await
}

/// Opróżnia cały Kosz. Pyta o to Windows, tak samo jak przy Koszu na półce.
#[tauri::command]
pub async fn files_empty(window: WebviewWindow) -> Reply<()> {
    let (app, owner) = (window.app_handle().clone(), owner(&window));
    finish(working(move || crate::trash::ask_and_empty(&app, Some(owner)))).await
}

async fn finish<T: Send + 'static>(work: mpsc::Receiver<Reply<T>>) -> Reply<T> {
    away(move || work.recv()).await?.map_err(|_| words::pick("Nie udało się wykonać tej zmiany.", "This change could not be made.").to_owned())?
}

/// Zaczyna zmianę na dysku. Osobny wątek, bo Windows trzyma na nim swoje okno z postępem, czasem przez wiele minut.
/// Asystent zleca tu to samo, co okno, więc jedno „Cofnij” obejmuje zmiany obu.
pub fn start(app: &AppHandle, owner: isize, act: Act) -> mpsc::Receiver<Reply<Done>> {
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
    let seen = app.clone();
    let tell = move |part: Option<u8>| {
        for label in app.webview_windows().into_keys().filter(|label| label.starts_with("panel-") || label.starts_with("bar")) {
            let _ = app.emit_to(&label, "files-progress", part);
        }
    };
    thread::spawn(move || loop {
        let mut told = None;
        thread::sleep(Duration::from_millis(400));
        while WORKING.load(SeqCst) > 0 {
            let now = ::files::progress().filter(|_| crate::pill::is_on(&seen)).map(|part| (part * 100.0) as u8);
            if now != told {
                told = now;
                tell(told);
            }
            thread::sleep(Duration::from_millis(250));
        }
        if told.is_some() {
            tell(None);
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

#[tauri::command]
pub async fn files_copy(paths: Vec<String>, cut: bool) -> Reply<()> {
    away(move || ::files::copy(&paths, cut)).await?
}

#[tauri::command]
pub async fn files_clipboard() -> Reply<Option<Clip>> {
    away(::files::clipboard).await
}

/// Przeciąganie należy do wątku, na którym wciśnięto przycisk myszy, czyli do wątku okien.
#[tauri::command]
pub async fn files_drag(window: WebviewWindow, paths: Vec<String>) -> Reply<Effect> {
    let owner = owner(&window);
    on_window_thread(&window, move || {
        DRAGGING.store(true, SeqCst);
        let end = ::files::drag(owner, &paths);
        DRAGGING.store(false, SeqCst);
        end
    })
    .await
}

async fn on_window_thread<T: Send + 'static>(window: &WebviewWindow, work: impl FnOnce() -> Reply<T> + Send + 'static) -> Reply<T> {
    let (ready, result) = mpsc::channel();
    window.run_on_main_thread(move || drop(ready.send(work()))).map_err(|e| e.to_string())?;
    away(move || result.recv()).await?.map_err(|e| e.to_string())?
}

/// Otwiera plik w jego programie. Folder i skrót do folderu oddaje stronie, żeby do niego przeszła.
#[tauri::command]
pub async fn files_run(path: String) -> Reply<Option<String>> {
    away(move || match ::files::folder_of(&path) {
        Some(folder) => Ok(Some(folder)),
        None => shell::launch(&path).map(|()| None).map_err(|e| e.message()),
    })
    .await?
}

#[tauri::command]
pub async fn files_with(window: WebviewWindow, path: String) -> Reply<()> {
    let owner = owner(&window);
    away(move || {
        win::claim_foreground();
        ::files::open_with(owner, &path)
    })
    .await?
}

#[tauri::command]
pub async fn files_properties(window: WebviewWindow, paths: Vec<String>) -> Reply<()> {
    let owner = owner(&window);
    away(move || {
        win::claim_foreground();
        ::files::properties(owner, &paths)
    })
    .await?
}

#[tauri::command]
pub async fn files_reveal(path: String) -> Reply<()> {
    away(move || shell::reveal(&path)).await?
}

/// Okienko udostępniania z Windows.
#[tauri::command]
pub async fn files_share(window: WebviewWindow, paths: Vec<String>) -> Reply<()> {
    let failed = |e: windows::core::Error| words::say!("Nie udało się otworzyć udostępniania: {}", "Sharing could not be opened: {}", e.message());
    let (name, items) = away(move || {
        let name = Path::new(paths.first().map_or("", String::as_str)).file_name().unwrap_or_default().to_string_lossy().into_owned();
        paths.iter().map(|path| shared(path)).collect::<windows::core::Result<Vec<_>>>().map(|items| (name, items))
    })
    .await?
    .map_err(failed)?;
    let owner = owner(&window);
    on_window_thread(&window, move || unsafe {
        let share = || {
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
        share().map_err(failed)
    })
    .await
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
#[tauri::command]
pub async fn files_pin(app: AppHandle, path: String, name: String) -> Reply<()> {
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

/// Czy to już leży na półce.
#[tauri::command]
pub async fn files_pinned(app: AppHandle, path: String) -> bool {
    pinned(&app, &path).is_some()
}

#[tauri::command]
pub fn files_button(window: WebviewWindow, button: Button) -> Reply<()> {
    own::press(&window, button)
}

#[tauri::command]
pub fn files_maximized(window: WebviewWindow) -> bool {
    window.is_maximized().unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// Te nazwy wysyła strona.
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

    #[test]
    fn page_may_listen() {
        let file: Value = serde_json::from_str(include_str!("../capabilities/default.json")).unwrap();
        for label in [WINDOW.label, "launchpad"] {
            assert!(file["windows"].as_array().unwrap().iter().any(|name| name == label), "{label}");
        }
    }
}
