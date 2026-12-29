//! Operacje na plikach wykonywane przez Windows (`IFileOperation`) i to, co z nich wyszło.

use crate::{com, path, watch, Reply};
use std::{cell::{Cell, RefCell}, collections::{HashMap, HashSet}, ffi::c_void, rc::Rc, sync::atomic::{AtomicU64, Ordering::Relaxed}};
use windows::{
    core::{implement, Ref, Result, HRESULT, PCWSTR},
    Win32::{
        Foundation::{
            ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_CANCELLED, ERROR_DISK_FULL, ERROR_FILENAME_EXCED_RANGE,
            ERROR_FILE_EXISTS, ERROR_FILE_NOT_FOUND, ERROR_HANDLE_DISK_FULL, ERROR_LOCK_VIOLATION, ERROR_NOT_READY,
            ERROR_PATH_NOT_FOUND, ERROR_SHARING_VIOLATION, ERROR_WRITE_PROTECT, E_ABORT, HWND,
        },
        System::Com::{CoCreateInstance, CLSCTX_ALL},
        UI::Shell::*,
    },
};
use words::{pick, say};

pub struct Ops {
    pub owner: isize,
    /// Bez okien Windows; tylko w testach, bo wtedy na każde pytanie pada „tak”.
    pub quiet: bool,
}

/// Wpis z listy zleconych, który naprawdę powstał albo zmienił miejsce.
#[derive(Clone, Debug)]
pub struct Landed {
    pub from: String,
    /// Nowe miejsce; dla usuniętego jego plik w Koszu.
    pub to: Option<String>,
}

#[derive(Default, Debug)]
pub struct Outcome {
    pub landed: Vec<Landed>,
    /// Człowiek coś pominął albo przerwał.
    pub stopped: bool,
    pub failed: Option<HRESULT>,
    /// Czego nie usunęliśmy, bo zniknęłoby na stałe.
    pub refused: Option<String>,
    /// Coś się zmieniło w środku wpisu, który w całości nigdzie nie trafił.
    pub halfway: bool,
}

impl Outcome {
    /// Zdanie o błędzie, ale tylko wtedy, gdy nic się nie udało i nie przerwał tego człowiek.
    pub fn check(self) -> Reply<Self> {
        match self.failed {
            Some(code) if self.landed.is_empty() && !self.stopped => Err(words(code)),
            _ => Ok(self),
        }
    }
}

/// Ile pracy mają przed sobą trwające operacje i ile z niej już zrobiły, w jednostkach, w których liczy Windows.
static WHOLE: AtomicU64 = AtomicU64::new(0);
static DONE: AtomicU64 = AtomicU64::new(0);

/// Jaka część trwającej pracy jest już zrobiona, od 0 do 1. Nic, dopóki Windows jej nie policzył.
pub fn progress() -> Option<f64> {
    let (whole, done) = (WHOLE.load(Relaxed), DONE.load(Relaxed));
    (whole > 0).then(|| (done as f64 / whole as f64).min(1.0))
}

/// Udział jednej operacji w `WHOLE` i `DONE`. Znika razem z nią, więc przerwana nie zostawia po sobie reszty.
#[derive(Default)]
struct Share(Cell<(u64, u64)>);

impl Share {
    fn set(&self, whole: u64, done: u64) {
        let (before, did) = self.0.replace((whole, done));
        // `fetch_add` zawija się przy przepełnieniu, więc dodana ujemna różnica po prostu odejmuje.
        WHOLE.fetch_add(whole.wrapping_sub(before), Relaxed);
        DONE.fetch_add(done.wrapping_sub(did), Relaxed);
    }
}

impl Drop for Share {
    fn drop(&mut self) {
        self.set(0, 0);
    }
}

impl Ops {
    /// `paths`: ścieżki zleconych wpisów. Windows melduje też każdy plik w środku folderów, a te nas nie obchodzą.
    pub fn perform(&self, flags: FILEOPERATION_FLAGS, paths: &[String], order: impl FnOnce(&IFileOperation) -> Result<()>) -> Reply<Outcome> {
        let seen = Rc::new(RefCell::new(Outcome::default()));
        let recycling = flags.contains(FOFX_RECYCLEONDELETE);
        let wanted = paths.iter().map(|path| (as_told(path).to_lowercase(), path.clone())).collect();
        let sink: IFileOperationProgressSink = Sink { seen: seen.clone(), wanted, landed: RefCell::default(), recycling, share: Share::default() }.into();
        let _away = watch::step_away(paths);
        let run = || unsafe {
            let operation: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            // Strona „page.html” ciągnie za sobą folder „page_files”. Ruszamy tylko to, co człowiek zaznaczył.
            let flags = flags | FOF_NO_CONNECTED_ELEMENTS;
            operation.SetOperationFlags(if self.quiet { flags | FOF_NO_UI } else { flags })?;
            if self.owner != 0 {
                let _ = operation.SetOwnerWindow(HWND(self.owner as *mut c_void)); // okno mogło się już zamknąć
            }
            let ticket = operation.Advise(&sink)?;
            order(&operation)?;
            let result = operation.PerformOperations();
            let stopped = operation.GetAnyOperationsAborted().is_ok_and(|stopped| stopped.as_bool());
            let _ = operation.Unadvise(ticket);
            Ok::<_, windows::core::Error>((result, stopped))
        };
        let (result, stopped) = run().map_err(|e| words(e.code()))?;
        let mut outcome = seen.take();
        outcome.stopped |= stopped && outcome.refused.is_none();
        if let Err(e) = result {
            if cancelled(e.code()) {
                outcome.stopped |= outcome.refused.is_none();
            } else {
                outcome.failed.get_or_insert(e.code());
            }
        }
        Ok(outcome)
    }
}

#[implement(IFileOperationProgressSink)]
struct Sink {
    seen: Rc<RefCell<Outcome>>,
    /// Zlecone wpisy: jak nazwie je powłoka (małymi literami) → jak nazywamy je my.
    wanted: HashMap<String, String>,
    /// Te z nich, które już trafiły na miejsce, małymi literami.
    landed: RefCell<HashSet<String>>,
    recycling: bool,
    share: Share,
}

/// Długą ścieżkę powłoka oddaje z przedrostkiem `\\?\`, a na dysku z krótkimi nazwami skróconą (`C:\DOCUME~1\ALA~1.TXT`).
fn told(item: &IShellItem) -> Option<String> {
    path::normal(&com::shown(item, SIGDN_FILESYSPATH)?)
}

/// Jak powłoka nazwie ten wpis. Pytamy przed operacją, bo po niej wpisu już tu nie ma i skróconej nazwy nie da się rozwinąć.
fn as_told(path: &str) -> String {
    let asked = (path.encode_utf16().count() >= SHORTENED).then(|| com::item(path).ok().and_then(|item| told(&item)));
    asked.flatten().unwrap_or_else(|| path.to_owned())
}

/// Od ok. 260 znaków powłoka zaczyna skracać; z zapasem.
const SHORTENED: usize = 200;

fn place(item: Ref<IShellItem>) -> Option<String> {
    told(item.as_ref()?).map(|path| path::long(&path))
}

impl Sink {
    fn note(&self, item: Ref<IShellItem>, code: HRESULT, new: Ref<IShellItem>) {
        let Ok(mut seen) = self.seen.try_borrow_mut() else { return };
        if cancelled(code) || [COPYENGINE_S_USER_IGNORED, COPYENGINE_S_NOT_HANDLED].contains(&code) {
            seen.stopped = true;
        } else if code.is_err() {
            seen.failed.get_or_insert(code);
        } else if let Some(from) = item.as_ref().and_then(told) {
            let mut landed = self.landed.borrow_mut();
            if let Some(from) = self.wanted.get(&from.to_lowercase()) {
                landed.insert(from.to_lowercase());
                seen.landed.push(Landed { from: from.clone(), to: place(new) });
            } else {
                seen.halfway |= !path::under(&path::long(&from).to_lowercase(), &landed);
            }
        }
    }
}

impl IFileOperationProgressSink_Impl for Sink_Impl {
    fn PostRenameItem(&self, _: u32, item: Ref<IShellItem>, _: &PCWSTR, code: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        self.note(item, code, new);
        Ok(())
    }

    fn PostMoveItem(&self, _: u32, item: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, code: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        self.note(item, code, new);
        Ok(())
    }

    fn PostCopyItem(&self, _: u32, item: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, code: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        self.note(item, code, new);
        Ok(())
    }

    /// Ostatnia chwila przed usunięciem. Bez tej flagi plik nie trafi do Kosza, tylko zniknie, więc przerywamy.
    fn PreDeleteItem(&self, flags: u32, item: Ref<IShellItem>) -> Result<()> {
        if self.recycling && flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
            if let Ok(mut seen) = self.seen.try_borrow_mut() {
                seen.refused = Some(place(item).unwrap_or_default());
            }
            return Err(E_ABORT.into());
        }
        Ok(())
    }

    fn PostDeleteItem(&self, _: u32, item: Ref<IShellItem>, code: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        self.note(item, code, new);
        Ok(())
    }

    fn PostNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, code: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        if let Ok(mut seen) = self.seen.try_borrow_mut() {
            match place(new) {
                Some(to) if code.is_ok() => seen.landed.push(Landed { from: String::new(), to: Some(to) }),
                _ if cancelled(code) => seen.stopped = true,
                _ => drop(seen.failed.get_or_insert(code)),
            }
        }
        Ok(())
    }

    fn UpdateProgress(&self, whole: u32, done: u32) -> Result<()> {
        self.share.set(whole.into(), done.into());
        Ok(())
    }

    fn StartOperations(&self) -> Result<()> { Ok(()) }
    fn FinishOperations(&self, _: HRESULT) -> Result<()> { Ok(()) }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> { Ok(()) }
    fn ResetTimer(&self) -> Result<()> { Ok(()) }
    fn PauseTimer(&self) -> Result<()> { Ok(()) }
    fn ResumeTimer(&self) -> Result<()> { Ok(()) }
}

pub fn cancelled(code: HRESULT) -> bool {
    [ERROR_CANCELLED.to_hresult(), COPYENGINE_E_USER_CANCELLED, COPYENGINE_E_CANCELLED, E_ABORT].contains(&code)
}

/// Błąd Windows jako zdanie dla człowieka.
pub fn words(code: HRESULT) -> String {
    let is = |codes: &[HRESULT]| codes.contains(&code);
    let win = |error: windows::Win32::Foundation::WIN32_ERROR| error.to_hresult();
    if is(&[win(ERROR_ACCESS_DENIED), COPYENGINE_E_ACCESS_DENIED_SRC, COPYENGINE_E_ACCESS_DENIED_DEST, COPYENGINE_E_ACCESSDENIED_READONLY, COPYENGINE_E_REQUIRES_ELEVATION]) {
        pick("Windows nie pozwala na to bez zgody administratora.", "Windows doesn't allow this without an administrator's permission.")
    } else if is(&[win(ERROR_SHARING_VIOLATION), win(ERROR_LOCK_VIOLATION), COPYENGINE_E_SHARING_VIOLATION_SRC, COPYENGINE_E_SHARING_VIOLATION_DEST]) {
        pick("Coś z tego jest otwarte w innym programie. Zamknij je i spróbuj ponownie.", "Some of this is open in another program. Close it and try again.")
    } else if is(&[win(ERROR_DISK_FULL), win(ERROR_HANDLE_DISK_FULL), COPYENGINE_E_DISK_FULL, COPYENGINE_E_DISK_FULL_CLEAN, COPYENGINE_E_REMOVABLE_FULL]) {
        pick("Na dysku brakuje miejsca.", "There is not enough space on the drive.")
    } else if is(&[win(ERROR_FILE_NOT_FOUND), win(ERROR_PATH_NOT_FOUND), COPYENGINE_E_PATH_NOT_FOUND_SRC, COPYENGINE_E_PATH_NOT_FOUND_DEST]) {
        pick("Tego pliku albo folderu już nie ma.", "This file or folder no longer exists.")
    } else if is(&[win(ERROR_FILENAME_EXCED_RANGE), COPYENGINE_E_PATH_TOO_DEEP_SRC, COPYENGINE_E_PATH_TOO_DEEP_DEST, COPYENGINE_E_NEWFILE_NAME_TOO_LONG, COPYENGINE_E_NEWFOLDER_NAME_TOO_LONG, COPYENGINE_E_RECYCLE_PATH_TOO_LONG]) {
        pick("Ścieżka jest za długa dla Windows. Skróć nazwy folderów i spróbuj ponownie.", "The path is too long for Windows. Shorten the folder names and try again.")
    } else if is(&[win(ERROR_ALREADY_EXISTS), win(ERROR_FILE_EXISTS), COPYENGINE_E_ALREADY_EXISTS_NORMAL, COPYENGINE_E_ALREADY_EXISTS_FOLDER, COPYENGINE_E_ALREADY_EXISTS_READONLY, COPYENGINE_E_ALREADY_EXISTS_SYSTEM]) {
        pick("Ta nazwa jest już zajęta.", "This name is already taken.")
    } else if is(&[win(ERROR_WRITE_PROTECT)]) {
        pick("Ten dysk jest tylko do odczytu.", "This drive is read-only.")
    } else if is(&[win(ERROR_NOT_READY), COPYENGINE_E_NET_DISCONNECT_SRC, COPYENGINE_E_NET_DISCONNECT_DEST]) {
        pick("Ten dysk nie odpowiada.", "This drive is not responding.")
    } else if is(&[COPYENGINE_E_FILE_TOO_LARGE]) {
        pick("Ten dysk nie przyjmie tak dużego pliku.", "This drive can't take a file this large.")
    } else if is(&[com::OTHER]) {
        pick("Windows myli tę nazwę z innym plikiem, więc oba zostają na miejscu.", "Windows confuses this name with another file, so both stay in place.")
    } else if is(&[COPYENGINE_E_DEST_SUBTREE, COPYENGINE_E_DEST_SAME_TREE]) {
        pick("Folder nie może trafić sam do siebie.", "A folder can't go into itself.")
    } else {
        pick("Windows nie dokończył tej operacji.", "Windows did not finish this operation.")
    }
    .to_owned()
}

/// Nazwa w cudzysłowie, do zdań.
pub fn quoted(path: &str) -> String {
    say!("„{}”", "“{}”", path::last(path))
}
