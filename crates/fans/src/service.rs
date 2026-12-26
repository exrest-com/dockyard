//! Usługa Windows „DockyardFans”: zakładanie, usuwanie, uruchamianie i jej własne `main`.
//!
//! Plik usługi leży w Program Files. Uruchamiana z folderu, w którym człowiek może pisać, oddawałaby prawa
//! systemu każdemu programowi, który podmieniłby jej plik. Z tego samego powodu nowej wersji nie wgrywa sama:
//! wymaga to ponownej zgody administratora.

use crate::{
    engine::Engine,
    journal::Journal,
    lazy::Lazy,
    machine::{Keeper, Lookout},
    server::{self, Desk, PACE, PIPE},
    Nvidia,
};
use pipe::{Event, Listener};
use std::{
    env,
    ffi::c_void,
    fs, io, mem,
    path::PathBuf,
    ptr,
    sync::{
        atomic::{AtomicPtr, Ordering::SeqCst},
        OnceLock,
    },
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::{w, Error, Result as Win, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::*,
        Security::{Authorization::*, *},
        System::{Com::*, Services::*, Threading::*},
        UI::{Shell::*, WindowsAndMessaging::SW_HIDE},
    },
};

const NAME: PCWSTR = w!("DockyardFans");
const TITLE: PCWSTR = w!("Dockyard: temperatury i wentylatory");
const ABOUT: PCWSTR = w!("Czyta temperatury i ustawia obroty wentylatorów dla Dockyarda. Działa tylko razem z nim.");
const FILE: &str = "DockyardFans.exe";
const RUN: &str = "--fans";
const INSTALL: &str = "--fans-install";
const REMOVE: &str = "--fans-remove";
/// Zwykłe prawa do usługi, a do tego zalogowany człowiek może ją uruchomić. Zatrzymuje się sama.
const ACCESS: PCWSTR = w!("D:(A;;CCLCSWRPWPDTLOCRRC;;;SY)(A;;CCDCLCSWRPWPDTLOCRSDRCWDWO;;;BA)(A;;CCLCSWRPLOCRRC;;;IU)");
/// Po takim milczeniu pętli usługa ginie, a Windows uruchamia ją od nowa, żeby oddała wentylatory.
const HUNG: u64 = 20;

/// Co się nie udało w procesie z prawami administratora. Do programu wraca jako kod wyjścia.
#[derive(Clone, Copy)]
enum Fault {
    Rights = 20,
    Folder,
    Busy,
    Copy,
    Service,
    Held,
}

impl Fault {
    fn told(code: u32) -> &'static str {
        match code {
            20 => words::pick("Zabrakło uprawnień administratora.", "Administrator rights are missing."),
            21 => words::pick("Nie udało się założyć folderu w Program Files.", "Could not create the folder in Program Files."),
            22 => words::pick("Poprzedni pomocnik nie chce się zatrzymać. Spróbuj po ponownym uruchomieniu komputera.", "The previous helper will not stop. Try again after restarting the computer."),
            23 => words::pick("Nie udało się skopiować pomocnika do Program Files. Mógł go zatrzymać program antywirusowy.", "Could not copy the helper to Program Files. An antivirus program may have stopped it."),
            24 => words::pick("Windows nie pozwolił założyć albo usunąć pomocnika.", "Windows did not let the helper be installed or removed."),
            25 => words::pick("Karta albo płyta główna nie odpowiada i nie przejęła jeszcze wentylatorów, więc pomocnik musi zostać. Uruchom komputer ponownie i spróbuj jeszcze raz.", "The graphics card or the motherboard is not responding and has not taken over the fans yet, so the helper must stay. Restart the computer and try again."),
            _ => words::pick("Pomocnik nie dokończył pracy.", "The helper did not finish its work."),
        }
    }
}

/// Obsługuje argumenty usługi. `Some` to kod, z jakim ma się skończyć ten proces.
pub fn helper(argument: Option<&str>) -> Option<i32> {
    let code = |done: Result<(), Fault>| done.map_or_else(|fault| fault as i32, |()| 0);
    match argument? {
        RUN => Some(run()),
        INSTALL => Some(code(install())),
        REMOVE => Some(code(remove())),
        _ => None,
    }
}

/* ---- ze strony programu, bez uprawnień ---- */

pub fn is_installed() -> bool {
    open(SC_MANAGER_CONNECT, SERVICE_QUERY_STATUS).is_ok()
}

/// Prosi Windows o uruchomienie usługi. Działająca już usługa to nie błąd.
pub fn start() -> io::Result<()> {
    let service = open(SC_MANAGER_CONNECT, SERVICE_START).map_err(plain)?;
    match unsafe { StartServiceW(service.0, None) } {
        Err(e) if e.code() != ERROR_SERVICE_ALREADY_RUNNING.to_hresult() => Err(plain(e)),
        _ => Ok(()),
    }
}

/// Windows pyta o zgodę administratora; czekamy, aż człowiek odpowie i praca się skończy.
pub fn install_elevated() -> Result<(), String> {
    elevated(INSTALL)
}

pub fn remove_elevated() -> Result<(), String> {
    elevated(REMOVE)
}

fn elevated(argument: &str) -> Result<(), String> {
    let exe = env::current_exe().map_err(|e| e.to_string())?;
    let (exe, argument) = (HSTRING::from(exe.as_path()), HSTRING::from(argument));
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let mut job = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(exe.as_ptr()),
            lpParameters: PCWSTR(argument.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        let started = ShellExecuteExW(&mut job);
        CoUninitialize();
        started.map_err(|e| match e.code() == ERROR_CANCELLED.to_hresult() {
            true => words::pick("Bez zgody administratora Dockyard nie może tego zrobić.", "Dockyard cannot do this without administrator consent.").to_owned(),
            false => words::say!("Nie udało się zapytać o zgodę administratora: {}", "Could not ask for administrator consent: {}", e.message()),
        })?;
        let process = Process(job.hProcess);
        let mut code = u32::MAX;
        if WaitForSingleObject(process.0, 60_000) == WAIT_OBJECT_0 {
            let _ = GetExitCodeProcess(process.0, &mut code);
        }
        match code {
            0 => Ok(()),
            code => Err(Fault::told(code).into()),
        }
    }
}

struct Process(HANDLE);

impl Drop for Process {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

struct Service(SC_HANDLE);

impl Drop for Service {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseServiceHandle(self.0);
        }
    }
}

fn open(manager: u32, service: u32) -> Win<Service> {
    unsafe {
        let manager = Service(OpenSCManagerW(None, None, manager)?);
        OpenServiceW(manager.0, NAME, service).map(Service)
    }
}

fn plain(error: Error) -> io::Error {
    io::Error::from_raw_os_error(error.code().0 & 0xFFFF)
}

/* ---- z prawami administratora ---- */

/// Pytamy Windows, a nie zmienną środowiskową: tę mógłby zmienić każdy program człowieka.
/// Czy usługa nie oddała jeszcze wszystkich gniazd płyty. Widać to także wtedy, gdy nikt z nią nie rozmawia.
pub fn holds_sockets() -> bool {
    folder().is_ok_and(|folder| folder.join(crate::machine::SOCKETS).exists())
}

fn folder() -> Win<PathBuf> {
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, None)?;
        let text = path.to_string();
        CoTaskMemFree(Some(path.0 as *const c_void));
        Ok(PathBuf::from(text?).join("Dockyard"))
    }
}

fn journal() -> Win<Journal> {
    Ok(Journal::open(folder()?.join("wentylatory.txt"))) // bez tłumaczenia
}

fn is_administrator() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let token = Process(token);
        let (mut state, mut size) = (TOKEN_ELEVATION::default(), 0);
        let slot = Some(&raw mut state as *mut c_void);
        GetTokenInformation(token.0, TokenElevation, slot, size_of::<TOKEN_ELEVATION>() as u32, &mut size).is_ok() && state.TokenIsElevated != 0
    }
}

fn install() -> Result<(), Fault> {
    if !is_administrator() {
        return Err(Fault::Rights);
    }
    let folder = folder().map_err(|_| Fault::Folder)?;
    fs::create_dir_all(&folder).map_err(|_| Fault::Folder)?;
    let old = open(SC_MANAGER_CONNECT, SERVICE_ALL_ACCESS).ok();
    if let Some(service) = &old {
        stop(service)?;
    }
    let (exe, fresh) = (folder.join(FILE), folder.join("DockyardFans.nowy")); // bez tłumaczenia
    let copied = env::current_exe().and_then(|own| fs::copy(own, &fresh)).and_then(|_| patiently(|| fs::rename(&fresh, &exe)));
    if copied.is_err() {
        let _ = fs::remove_file(&fresh);
        return Err(Fault::Copy);
    }
    // Cudzysłów, bo w ścieżce jest spacja.
    let command = HSTRING::from(format!("\"{}\" {RUN}", exe.display()));
    set_up(old, &command).map_err(|_| Fault::Service)
}

fn set_up(old: Option<Service>, command: &HSTRING) -> Win<()> {
    let (kind, start, error) = (SERVICE_WIN32_OWN_PROCESS, SERVICE_DEMAND_START, SERVICE_ERROR_NORMAL);
    unsafe {
        if let Some(service) = old {
            ChangeServiceConfigW(service.0, kind, start, error, command, None, None, None, w!("LocalSystem"), None, TITLE)?;
            return finish(&service);
        }
        let manager = Service(OpenSCManagerW(None, None, SC_MANAGER_CONNECT | SC_MANAGER_CREATE_SERVICE)?);
        // Bez podanego konta usługa działa jako system.
        let service = Service(CreateServiceW(manager.0, NAME, TITLE, SERVICE_ALL_ACCESS, kind, start, error, command, None, None, None, None, None)?);
        // Założona do połowy wyglądałaby na gotową i nikt by jej już nie naprawił.
        finish(&service).inspect_err(|_| {
            let _ = DeleteService(service.0);
        })
    }
}

/// Opis, wstawanie po awarii i to, kto może usługę uruchomić.
fn finish(service: &Service) -> Win<()> {
    unsafe {
        let about = SERVICE_DESCRIPTIONW { lpDescription: PWSTR(ABOUT.0 as *mut u16) };
        ChangeServiceConfig2W(service.0, SERVICE_CONFIG_DESCRIPTION, Some(&raw const about as *const c_void))?;
        // Po awarii wstaje, oddaje wentylatory i czeka na program. Ostatni odstęp powtarza się do skutku.
        let mut again = [500, 5000, 30_000].map(|delay| SC_ACTION { Type: SC_ACTION_RESTART, Delay: delay });
        let rescue = SERVICE_FAILURE_ACTIONSW { dwResetPeriod: 300, cActions: again.len() as u32, lpsaActions: again.as_mut_ptr(), ..Default::default() };
        ChangeServiceConfig2W(service.0, SERVICE_CONFIG_FAILURE_ACTIONS, Some(&raw const rescue as *const c_void))?;
        let mut access = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(ACCESS, SDDL_REVISION_1, &mut access, None)?;
        let set = SetServiceObjectSecurity(service.0, DACL_SECURITY_INFORMATION, access);
        LocalFree(Some(HLOCAL(access.0)));
        set
    }
}

fn remove() -> Result<(), Fault> {
    if !is_administrator() {
        return Err(Fault::Rights);
    }
    if let Ok(service) = open(SC_MANAGER_CONNECT, SERVICE_ALL_ACCESS) {
        stop(&service)?;
        return_fans()?;
        stop(&service)?; // po awarii Windows mógł ją w tym czasie wznowić
        unsafe { DeleteService(service.0) }.map_err(|_| Fault::Service)?;
    }
    if let Ok(folder) = folder() {
        let _ = patiently(|| match fs::remove_file(folder.join(FILE)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        });
        let _ = fs::remove_dir(folder);
    }
    Ok(())
}

/// Usługa mogła paść, zanim oddała wentylatory. Po jej usunięciu nie miałby już kto tego zrobić.
fn return_fans() -> Result<(), Fault> {
    let mut engine = Engine::new(journal().map_err(|_| Fault::Folder)?);
    let start = Instant::now();
    while !engine.is_clear() && Nvidia::is_present() {
        if start.elapsed() > Duration::from_secs(10) {
            return Err(Fault::Held);
        }
        match Nvidia::open() {
            Ok(mut card) => engine.give_back_all(&mut card),
            Err(_) => thread::sleep(Duration::from_millis(500)), // sterownik karty może właśnie wstawać
        }
    }
    let mut keeper = Keeper::new(&folder().map_err(|_| Fault::Folder)?);
    while !keeper.is_clear() && board::ready().is_ok() {
        if start.elapsed() > Duration::from_secs(20) {
            return Err(Fault::Held);
        }
        keeper.retire();
        if !keeper.is_clear() {
            thread::sleep(Duration::from_millis(500));
        }
    }
    Ok(())
}

/// Plik zatrzymanej usługi zwalnia się chwilę po niej.
fn patiently(mut work: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    let start = Instant::now();
    loop {
        match work() {
            Err(_) if start.elapsed() < Duration::from_secs(5) => thread::sleep(Duration::from_millis(100)),
            done => return done,
        }
    }
}

fn stop(service: &Service) -> Result<(), Fault> {
    let start = Instant::now();
    loop {
        let mut now = SERVICE_STATUS::default();
        unsafe { QueryServiceStatus(service.0, &mut now) }.map_err(|_| Fault::Service)?;
        if now.dwCurrentState == SERVICE_STOPPED {
            return Ok(());
        }
        if start.elapsed() > Duration::from_secs(15) {
            return Err(Fault::Busy);
        }
        if now.dwCurrentState == SERVICE_RUNNING {
            let _ = unsafe { ControlService(service.0, SERVICE_CONTROL_STOP, &mut now) };
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/* ---- sama usługa ---- */

static STOP: OnceLock<Event> = OnceLock::new();
static STATUS: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());

/// Poza usługą Windows od razu się kończy: bez niej nie ma kto sprawdzić, komu wolno co zrobić.
fn run() -> i32 {
    let table = [
        SERVICE_TABLE_ENTRYW { lpServiceName: PWSTR(NAME.0 as *mut u16), lpServiceProc: Some(main) },
        SERVICE_TABLE_ENTRYW::default(),
    ];
    unsafe { StartServiceCtrlDispatcherW(table.as_ptr()) }.map_or(1, |()| 0)
}

extern "system" fn main(_: u32, _: *mut PWSTR) {
    let Ok(status) = (unsafe { RegisterServiceCtrlHandlerExW(NAME, Some(control), None) }) else { return };
    STATUS.store(status.0, SeqCst);
    report(SERVICE_START_PENDING);
    if work() {
        report(SERVICE_STOPPED);
    } else {
        // Zwykły koniec znaczyłby dla Windows, że wszystko w porządku. Po awarii uruchomi nas jeszcze raz.
        die();
    }
}

/// Zwraca, czy nie zostawiamy za sobą żadnego wentylatora.
fn work() -> bool {
    let (Ok(stop), Ok(journal), Ok(folder)) = (Event::new(), journal(), folder()) else { return true };
    let stop = STOP.get_or_init(|| stop);
    server::alive();
    thread::spawn(watch_over);
    let (mut engine, mut card, mut watch) = (Engine::new(journal), Lazy::new(Nvidia::open), Lookout::new(folder));
    // Najpierw porządek po poprzedniej usłudze, dopiero potem to, w czym ktoś mógłby przeszkodzić.
    // Sterownik karty może dopiero wstawać. Wtedy próbujemy dalej w trakcie rozmowy i na końcu.
    engine.give_back_all(&mut card);
    server::alive();
    if let Ok(listener) = Listener::system(PIPE) {
        report(SERVICE_RUNNING);
        server::serve(listener, stop, &mut Desk::new(&mut card, &mut engine, &mut watch), &PACE);
    }
    server::alive();
    // Bez sterownika i tak nikt by już nie oddał ani wentylatora, ani gniazda.
    let returned = watch.close() || board::ready().is_err();
    returned && (engine.is_clear() || !Nvidia::is_present())
}

/// Koniec bez pożegnania: zwykłe wyjście mogłoby utknąć na sterowniku karty.
fn die() {
    unsafe {
        let _ = TerminateProcess(GetCurrentProcess(), 1);
    }
}

/// Zawieszony sterownik karty zatrzymałby pętlę z ręcznymi obrotami.
fn watch_over() {
    loop {
        thread::sleep(Duration::from_secs(2));
        if server::silent_for() > HUNG {
            die();
        }
    }
}

extern "system" fn control(code: u32, _: u32, _: *mut c_void, _: *mut c_void) -> u32 {
    match code {
        SERVICE_CONTROL_STOP | SERVICE_CONTROL_SHUTDOWN => {
            report(SERVICE_STOP_PENDING);
            if let Some(stop) = STOP.get() {
                stop.set();
            }
            NO_ERROR.0
        }
        SERVICE_CONTROL_INTERROGATE => NO_ERROR.0,
        _ => ERROR_CALL_NOT_IMPLEMENTED.0,
    }
}

fn report(state: SERVICE_STATUS_CURRENT_STATE) {
    let running = state == SERVICE_RUNNING;
    let status = SERVICE_STATUS {
        dwServiceType: SERVICE_WIN32_OWN_PROCESS,
        dwCurrentState: state,
        dwControlsAccepted: if running { SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN } else { 0 },
        dwWaitHint: if running || state == SERVICE_STOPPED { 0 } else { 10_000 },
        ..unsafe { mem::zeroed() }
    };
    unsafe {
        let _ = SetServiceStatus(SERVICE_STATUS_HANDLE(STATUS.load(SeqCst)), &status);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bez praw administratora nic się nie zmienia, a kody mają swoje wyjaśnienia.
    #[test]
    fn refuses_without_rights() {
        if is_administrator() {
            return;
        }
        assert_eq!(helper(Some(INSTALL)), Some(Fault::Rights as i32));
        assert_eq!(helper(Some(REMOVE)), Some(Fault::Rights as i32));
        assert_eq!(helper(Some(RUN)), Some(1), "poza usługą nie działa");
        assert_eq!((helper(Some("--mcp")), helper(None)), (None, None));
        let all = [Fault::Rights, Fault::Folder, Fault::Busy, Fault::Copy, Fault::Service, Fault::Held];
        let told: std::collections::BTreeSet<_> = all.iter().map(|fault| Fault::told(*fault as u32)).collect();
        assert!(told.len() == all.len() && !told.contains(Fault::told(1)));
    }

    #[test]
    fn rights_are_written_correctly() {
        let mut access = PSECURITY_DESCRIPTOR::default();
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(ACCESS, SDDL_REVISION_1, &mut access, None).unwrap();
            LocalFree(Some(HLOCAL(access.0)));
        }
        assert!(folder().unwrap().ends_with("Dockyard"));
    }
}
