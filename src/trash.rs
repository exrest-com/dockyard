//! Kosz na prawym końcu półki: czy coś w nim leży, jego menu i opróżnianie. Upuszczone na niego pliki idą tą samą drogą
//! co usuwane w oknie Pliki (`Acts` ze skrzynki `files`), więc gdy coś zniknęłoby na stałe, zostaje na miejscu.

use crate::{center::{self, Part}, center_window, dock::{self, Dock}, files, popup, report, shell::Com, win, Reply};
use ::files::{Act, Done};
use serde::Serialize;
use std::{
    sync::{
        atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering::SeqCst},
        mpsc::{channel, Sender},
        Mutex,
    },
    thread,
    time::Duration,
};
use tauri::{
    async_runtime::spawn_blocking,
    menu::{MenuBuilder, MenuItemBuilder},
    AppHandle, Emitter, Manager, WebviewWindow,
};
use windows::{
    core::{w, Result, PCWSTR},
    Win32::{
        Foundation::{ERROR_CANCELLED, E_ABORT, E_UNEXPECTED, HANDLE, HWND, LPARAM, LRESULT, WPARAM},
        System::{Com::CoTaskMemFree, LibraryLoader::GetModuleHandleW},
        UI::{
            Shell::{
                FOLDERID_RecycleBinFolder, SHChangeNotification_Lock, SHChangeNotification_Unlock, SHChangeNotifyDeregister, SHChangeNotifyEntry,
                SHChangeNotifyRegister, SHEmptyRecycleBinW, SHGetKnownFolderIDList, SHQueryRecycleBinW, SHCNE_ALLEVENTS, SHCNE_EXTENDED_EVENT, SHCNRF_InterruptLevel,
                SHCNRF_NewDelivery, SHCNRF_ShellLevel, KF_FLAG_DEFAULT, SHQUERYRBINFO,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, KillTimer, PostMessageW, RegisterClassW,
                RegisterWindowMessageW, SetTimer, MSG, WINDOW_EX_STYLE, WM_APP, WM_TIMER, WNDCLASSW, WS_POPUP,
            },
        },
    },
};

/// Tak Kosz nazywa się w Windows. Otwiera się jak każdy folder: w oknie Pliki albo, gdy jest wyłączone, w Eksploratorze.
const PLACE: &str = "shell:RecycleBinFolder";

#[derive(Default)]
pub struct Trash {
    full: AtomicBool,
    /// Ile rzeczy było w nim ostatnio.
    count: AtomicI64,
    /// Okno, które słucha zmian w Koszu (HWND). Jest tylko wtedy, gdy Kosz stoi na półce.
    ear: Mutex<Option<isize>>,
}

/// To, co o Koszu wie półka.
#[derive(Clone, Copy, Serialize)]
pub struct View {
    shown: bool,
    full: bool,
}

fn view(app: &AppHandle) -> View {
    View { shown: center::is_on(app, Part::Trash), full: app.state::<Trash>().full.load(SeqCst) }
}

#[tauri::command]
pub fn trash_state(app: AppHandle) -> View {
    view(&app)
}

/// Mówi, jak wygląda Kosz, tylko tym, którzy go rysują: półkom i dużemu oknu Centrum. Okienko Centrum pyta przy każdym otwarciu.
fn tell(app: &AppHandle) {
    let view = view(app);
    for label in app.webview_windows().into_keys().filter(|label| dock::is_shelf(label) || label == center_window::LABEL) {
        let _ = app.emit_to(label, "trash", view);
    }
}

/// Ile rzeczy leży w Koszach wszystkich dysków.
fn count() -> Option<i64> {
    let mut about = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    unsafe { SHQueryRecycleBinW(PCWSTR::null(), &mut about) }.ok().map(|()| about.i64NumItems)
}

/// Zagląda do Kosza, a półkom mówi tylko o zmianie.
fn look(app: &AppHandle) -> bool {
    let trash = app.state::<Trash>();
    let Some(count) = count() else { return trash.full.load(SeqCst) };
    let full = count > 0;
    if trash.count.swap(count, SeqCst) != count {
        files::tell_bin(app);
    }
    if trash.full.swap(full, SeqCst) != full {
        tell(app);
    }
    full
}

/// Ile rzeczy jest w Koszu, o ile program to wie, bo słucha zmian. Nikogo o to nie pyta.
pub fn known(app: &AppHandle) -> Option<i64> {
    let trash = app.try_state::<Trash>()?;
    let heard = trash.ear.try_lock().is_ok_and(|ear| ear.is_some());
    heard.then(|| trash.count.load(SeqCst))
}

/// Po starcie i po przełączeniu w centrum: słucha zmian w Koszu tylko wtedy, gdy ktoś go widzi.
pub fn settle(app: &AppHandle) {
    let wanted = center::is_on(app, Part::Shelf) && center::is_on(app, Part::Trash);
    let trash = app.state::<Trash>();
    let mut ear = trash.ear.lock().unwrap();
    if wanted && ear.is_none() {
        let app = app.clone();
        *ear = listen(move || {
            look(&app);
        });
    } else if let Some(hwnd) = ear.take_if(|_| !wanted) {
        let _ = unsafe { PostMessageW(Some(HWND(hwnd as _)), LEAVE, WPARAM(0), LPARAM(0)) };
    }
    drop(ear);
    tell(app);
    files::tell_bin(app);
}

/* ---- co da się z nim zrobić ---- */

/// Pliki upuszczone na Kosz. Odmowa wraca słowami, które półka pokazuje nad sobą.
#[tauri::command]
pub async fn trash_take(window: WebviewWindow, paths: Vec<String>) -> Reply<Done> {
    let app = window.app_handle().clone();
    app.state::<Dock>().show_for(Duration::from_millis(1800));
    let done = files::files_act(window, Act::Delete { paths }).await;
    if done.as_ref().map_or(true, |done| done.stopped) {
        app.state::<Dock>().show_for(Duration::from_secs(5)); // tyle na półce widać powód
    }
    let _ = spawn_blocking(move || look(&app)).await;
    done
}

#[tauri::command]
pub async fn trash_menu(window: WebviewWindow) -> Reply<()> {
    let app = window.app_handle();
    let full = look(app);
    let menu = || {
        let empty = MenuItemBuilder::with_id(format!("trash-empty:{}", window.label()), words::pick("Opróżnij Kosz…", "Empty Recycle Bin…")).enabled(full).build(app)?;
        MenuBuilder::new(app).text(format!("open:{PLACE}"), words::pick("Otwórz Kosz", "Open Recycle Bin")).item(&empty).separator().text("trash-hide", words::pick("Ukryj Kosz", "Hide Recycle Bin")).build()
    };
    popup(&window, menu()).map_err(|e| e.to_string())
}

/// Osobno, bo zmiana czeka na inne wątki, a one mogą czekać na wątek menu.
pub fn hide(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || {
        if let Err(message) = center::set(&app, Part::Trash, false) {
            report(&app, message);
        }
    });
}

/// Z menu Kosza: pytanie staje nad półką, na której je otwarto.
pub fn empty(app: &AppHandle, label: &str) {
    let owner = app.get_webview_window(label).and_then(|window| window.hwnd().ok()).map(|hwnd| hwnd.0 as isize);
    let app = app.clone();
    thread::spawn(move || {
        if let Err(message) = ask_and_empty(&app, owner) {
            report(&app, message);
        }
    });
}

/// Zawsze pyta o to Windows. Wraca po wszystkim, więc nie na wątku okien. Nie wolno dodawać tu `SHERB_NOCONFIRMATION`, bo opróżnienia
/// nie da się cofnąć, a próby nie mają prawa tego wołać.
pub fn ask_and_empty(app: &AppHandle, owner: Option<isize>) -> Reply<()> {
    if cfg!(test) {
        return Ok(());
    }
    let _com = Com::new();
    win::claim_foreground(); // pytanie ma stanąć na wierzchu
    let done = unsafe { SHEmptyRecycleBinW(owner.map(|hwnd| HWND(hwnd as _)), PCWSTR::null(), 0) };
    look(app);
    // „Nie” w pytaniu i pusty Kosz to nie kłopoty. O zajętych plikach mówi sam Windows.
    let quiet = [ERROR_CANCELLED.to_hresult(), E_UNEXPECTED, E_ABORT];
    match done {
        Err(e) if !quiet.contains(&e.code()) => Err(words::say!("Nie udało się opróżnić Kosza: {}", "The Recycle Bin could not be emptied: {}", e.message())),
        _ => Ok(()),
    }
}

/* ---- słuchanie ---- */

/// Powłoka zgłasza zmianę.
const NEWS: u32 = WM_APP + 1;
/// Eksplorator wstał od nowa i nie pamięta, kto go słuchał.
const AGAIN: u32 = WM_APP + 2;
const LEAVE: u32 = WM_APP + 3;
/// Usunięcie wielu plików to wiele zgłoszeń. Zaglądamy raz, chwilę po ostatnim.
const GATHER: u32 = 200;
/// Zaraz po zalogowaniu powłoka może jeszcze nie przyjmować próśb.
const PATIENCE: u32 = 5000;
/// Numery budzików.
const SOON: usize = 1;
const RETRY: usize = 2;
static REBORN: AtomicU32 = AtomicU32::new(0);

/// Woła `heard` na początku i po każdej zmianie w Koszu, także zrobionej przez inny program. Oddaje okno, które słucha.
fn listen(heard: impl Fn() + Send + 'static) -> Option<isize> {
    let (ready, made) = channel();
    thread::Builder::new().name("kosz".into()).spawn(move || { // bez tłumaczenia
        if let Err(e) = unsafe { host(ready, &heard) } {
            eprintln!("kosz: {e}");
        }
    }).ok()?;
    made.recv().ok()
}

unsafe fn host(ready: Sender<isize>, heard: &dyn Fn()) -> Result<()> {
    let _com = Com::new();
    let module = GetModuleHandleW(None)?.into();
    let class = w!("DockyardTrash");
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(on_message), hInstance: module, lpszClassName: class, ..Default::default() });
    REBORN.store(RegisterWindowMessageW(w!("TaskbarCreated")), SeqCst);
    // Zwykłe, tylko nigdy nie pokazane: okno do samych wiadomości nie usłyszałoby o nowym Eksploratorze.
    let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), class, None, WS_POPUP, 0, 0, 0, 0, None, None, Some(module), None)?;
    let _ = ready.send(hwnd.0 as isize); // zanim odpowie powłoka: na to okno czeka start programu
    let mut order = register(hwnd);
    heard();
    let mut message = MSG::default();
    while GetMessageW(&mut message, None, 0, 0).as_bool() {
        match message.message {
            WM_TIMER if message.hwnd == hwnd => {
                let _ = KillTimer(Some(hwnd), message.wParam.0);
                if message.wParam.0 == RETRY && order == 0 {
                    order = register(hwnd);
                }
                heard();
            }
            AGAIN => {
                let _ = SHChangeNotifyDeregister(order);
                order = register(hwnd);
                heard();
            }
            LEAVE => break,
            _ => drop(DispatchMessageW(&message)),
        }
    }
    let _ = SHChangeNotifyDeregister(order);
    DestroyWindow(hwnd)
}

/// Prosi powłokę o wieści z Kosza. Pilnuje go Eksplorator, więc nie trzymamy otwartych folderów i dysk da się odłączyć.
unsafe fn register(hwnd: HWND) -> u32 {
    let Ok(bin) = SHGetKnownFolderIDList(&FOLDERID_RecycleBinFolder, KF_FLAG_DEFAULT.0 as u32, None) else { return 0 };
    let entry = SHChangeNotifyEntry { pidl: bin, fRecursive: true.into() };
    let order = SHChangeNotifyRegister(hwnd, SHCNRF_ShellLevel | SHCNRF_InterruptLevel | SHCNRF_NewDelivery, SHCNE_ALLEVENTS.0 as i32, NEWS, 1, &entry);
    CoTaskMemFree(Some(bin as _));
    if order == 0 {
        SetTimer(Some(hwnd), RETRY, PATIENCE, None);
    }
    order
}

/// Tym numerem powłoka mówi, że używano jakiegoś programu. Rozsyła to wszystkim co kilka sekund, a Kosza to nie dotyczy.
const PROGRAM_USED: u32 = 0x19;

/// Czy ta wieść może być o Koszu. Odrzucamy tylko tę jedną, którą znamy: na resztę lepiej zajrzeć niepotrzebnie, niż przegapić.
unsafe fn matters(w: WPARAM, l: LPARAM) -> bool {
    let (mut event, mut about) = (0, std::ptr::null_mut());
    let lock = SHChangeNotification_Lock(HANDLE(w.0 as _), l.0 as u32, Some(&mut about), Some(&mut event));
    if lock.is_invalid() {
        return true;
    }
    // Zamiast adresu folderu jest tu wtedy długość (2 bajty) i numer (4 bajty).
    let first = if about.is_null() { std::ptr::null() } else { *about as *const u8 };
    let extended = event as u32 == SHCNE_EXTENDED_EVENT.0 && !first.is_null() && first.cast::<u16>().read_unaligned() >= 6;
    let noise = extended && first.add(2).cast::<u32>().read_unaligned() == PROGRAM_USED;
    let _ = SHChangeNotification_Unlock(lock);
    !noise
}

unsafe extern "system" fn on_message(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        NEWS => {
            if matters(w, l) {
                SetTimer(Some(hwnd), SOON, GATHER, None);
            }
            LRESULT(0)
        }
        _ if message == REBORN.load(SeqCst) => {
            let _ = PostMessageW(Some(hwnd), AGAIN, WPARAM(0), LPARAM(0));
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, w, l),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, sync::mpsc::RecvTimeoutError, time::Instant};

    /// Własny plik trafia do prawdziwego Kosza i z niego wraca, a za każdym razem słyszymy zmianę. Niczego innego nie rusza.
    #[test]
    #[ignore]
    fn hears_its_own_file_come_and_go() {
        let room = std::env::temp_dir().join(format!("dockyard-kosz-{}", std::process::id()));
        fs::create_dir_all(&room).unwrap();
        let name = format!("dockyard próba Kosza {}.tmp", std::process::id());
        let file = room.join(&name);
        fs::write(&file, "moje").unwrap();
        let path = file.to_string_lossy().into_owned();

        let (tell, told) = channel();
        let ear = listen(move || tell.send(count()).unwrap_or_default()).unwrap();
        let before = told.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
        while told.recv_timeout(Duration::from_millis(800)).is_ok() {}
        let next = |what: &str, wanted: i64| {
            let since = Instant::now();
            loop {
                match told.recv_timeout(Duration::from_secs(5)) {
                    Ok(Some(count)) if count == wanted => break println!("{what}: {count} po {} ms", since.elapsed().as_millis()),
                    Ok(count) => println!("{what}: na razie {count:?}"),
                    Err(RecvTimeoutError::Timeout) => panic!("{what}: cisza, w Koszu {:?}, a miało być {wanted}", count()),
                    Err(e) => panic!("{e}"),
                }
            }
        };
        let acts = ::files::Acts::quiet();
        let since = Instant::now();
        count();
        println!("pytanie o Kosz: {} ms, w środku {before}", since.elapsed().as_millis());
        let gone = thread::scope(|s| s.spawn(|| acts.run(0, Act::Delete { paths: vec![path.clone()] })).join().unwrap());
        gone.unwrap();
        let heard = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| next("do Kosza", before + 1)));
        acts.run(0, Act::Undo).unwrap(); // także wtedy, gdy nic nie usłyszeliśmy
        assert_eq!(fs::read_to_string(&file).unwrap(), "moje");
        heard.unwrap();
        next("z Kosza", before);
        let _ = unsafe { PostMessageW(Some(HWND(ear as _)), LEAVE, WPARAM(0), LPARAM(0)) };
        fs::remove_dir_all(&room).unwrap();
    }
}
