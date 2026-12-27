//! Uruchamianie razem z Windows.
//!
//! Wpisy z rejestru (`Run`) Windows puszcza dopiero po pulpicie i jeden po drugim, więc jeden ociężały program
//! wstrzymuje wszystkie za sobą, nawet o pół minuty. Pasek ma być od razu, dlatego stoi jako zadanie Harmonogramu,
//! które rusza przy samym logowaniu. Gdy Windows go nie przyjmie, zostaje zwykły wpis.

use crate::{
    shell::Com,
    user, Reply, AUTOSTART,
};
use std::path::{Path, PathBuf};
use tauri::AppHandle;
use tauri_plugin_autostart::ManagerExt;
use windows::{
    core::{Interface, Result, BSTR},
    Win32::System::{
        Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
        TaskScheduler::{IExecAction, IRegisteredTask, ITaskFolder, ITaskService, TaskScheduler, TASK_CREATE_OR_UPDATE, TASK_LOGON_INTERACTIVE_TOKEN},
        Variant::VARIANT,
    },
};
use windows_registry::CURRENT_USER;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
/// Pod tą nazwą program uruchamiał się z Windows, zanim nazwał się Dockyard.
const FORMER: &str = "Polka";

/// Zadanie jednego człowieka. Z komputera może korzystać kilka osób, a zadania leżą we wspólnym miejscu.
struct Task {
    folder: ITaskFolder,
    name: BSTR,
    sid: String,
    _com: Com, // na końcu, bo okna COM zamyka się po wszystkim innym
}

impl Task {
    fn open(prefix: &str) -> Result<Self> {
        let com = Com::new();
        let sid = user::sid()?;
        let nobody = VARIANT::default();
        let folder = unsafe {
            let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
            service.Connect(&nobody, &nobody, &nobody, &nobody)?;
            service.GetFolder(&BSTR::from("\\"))?
        };
        Ok(Self { folder, name: format!("{prefix}-{sid}").into(), sid, _com: com })
    }

    fn find(&self) -> Option<IRegisteredTask> {
        unsafe { self.folder.GetTask(&self.name) }.ok()
    }

    fn is_on(&self) -> bool {
        self.find().is_some_and(|task| unsafe { task.Enabled() }.is_ok_and(|on| on.as_bool()))
    }

    /// Który plik uruchamia.
    fn program(&self) -> Option<PathBuf> {
        let mut path = BSTR::new();
        unsafe { self.find()?.Definition().ok()?.Actions().ok()?.get_Item(1).ok()?.cast::<IExecAction>().ok()?.Path(&mut path) }.ok()?;
        Some(PathBuf::from(path.to_string().trim_matches('"')))
    }

    fn put(&self, exe: &Path, on: bool) -> Result<()> {
        let (text, nobody) = (BSTR::from(definition(&self.sid, exe, on)), VARIANT::default());
        unsafe { self.folder.RegisterTask(&self.name, &text, TASK_CREATE_OR_UPDATE.0, &nobody, &nobody, TASK_LOGON_INTERACTIVE_TOKEN, &nobody) }.map(drop)
    }

    fn remove(&self) -> Result<()> {
        if self.find().is_none() {
            return Ok(());
        }
        unsafe { self.folder.DeleteTask(&self.name, 0) }
    }
}

/// Zwykły priorytet, bo zadania mają domyślnie niższy, i żadnych powodów, by Windows je wstrzymał albo zakończył.
fn definition(sid: &str, exe: &Path, on: bool) -> String {
    let exe = exe.display().to_string().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Author>Dockyard</Author></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{sid}</UserId></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><UserId>{sid}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>false</AllowHardTerminate>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
    <Enabled>{on}</Enabled>
  </Settings>
  <Actions Context="Author"><Exec><Command>"{exe}"</Command><Arguments>{AUTOSTART}</Arguments></Exec></Actions>
</Task>"#
    )
}

/// Kopie do prób nie ruszają tego, co ma prawdziwy program.
const NAME: &str = if cfg!(debug_assertions) { "Dockyard-proba" } else { "Dockyard" };

pub fn is_on(app: &AppHandle) -> bool {
    Task::open(NAME).is_ok_and(|task| task.is_on()) || app.autolaunch().is_enabled().unwrap_or(false)
}

pub fn set(app: &AppHandle, on: bool) -> Reply<()> {
    let failed = |e: String| words::say!("Nie udało się zmienić autostartu: {e}", "Starting with Windows could not be changed: {e}");
    if on {
        return turn_on(app).map_err(failed);
    }
    // Najpierw wpis: jest właśnie wtedy, gdy Harmonogram nie działa, więc jego błąd nie może go zatrzymać.
    let auto = app.autolaunch();
    let listed = auto.is_enabled().unwrap_or(false);
    auto.disable().map_err(|e| failed(e.to_string()))?;
    Task::open(NAME).and_then(|task| task.remove()).or_else(|e| if listed { Ok(()) } else { Err(failed(e.message())) })?;
    // Wpis zrobiony przez administratora zostaje, a system nie zgłasza błędu.
    if is_on(app) {
        return Err(words::pick("Autostart ustawił administrator. Zmień go w Menedżerze zadań, na karcie Aplikacje autostartu.", "An administrator set this. Change it in Task Manager, under Startup apps.").into());
    }
    Ok(())
}

/// Zadanie, a gdy go nie będzie, wpis. Nigdy oba naraz.
fn turn_on(app: &AppHandle) -> std::result::Result<(), String> {
    let auto = app.autolaunch();
    let put = std::env::current_exe().map_err(windows::core::Error::from).and_then(|exe| {
        let task = Task::open(NAME)?;
        task.put(&exe, true)?;
        Ok(task.is_on())
    });
    match put {
        Ok(true) => {
            let _ = auto.disable();
            return Ok(());
        }
        Ok(false) => eprintln!("autostart: zadanie nie działa"),
        Err(e) => eprintln!("autostart, zadanie: {e}"),
    }
    auto.enable().map_err(|e| e.to_string())
}

/// Gdy program już wstał: przenosi dawny wpis na zadanie i poprawia zadanie, gdy program stoi już gdzie indziej.
/// Wyłączony w Menedżerze zadań zostaje wyłączony, a wpis innej kopii, która nadal istnieje, należy do niej.
pub fn settle(app: &AppHandle) {
    let open = |path| CURRENT_USER.options().read().write().open(path).ok();
    let (run, approved) = (open(RUN), open(APPROVED));
    let choice = |name: &str| approved.as_ref().and_then(|key| key.get_value(name).ok());
    let has = |name: &str| run.as_ref().is_some_and(|run| run.get_value(name).is_ok());

    let own = app.package_info().name.as_str();
    let listed: Vec<&str> = [own, FORMER].into_iter().filter(|name| has(name)).collect();
    let here = std::env::current_exe().unwrap_or_default();
    let ours = |name: &str| {
        let command = run.as_ref().and_then(|run| run.get_string(name).ok()).unwrap_or_default();
        name == FORMER || belongs(&command, &here)
    };
    let wanted = listed.iter().any(|name| allowed(choice(name).as_deref()) && ours(name));
    let lost = Task::open(NAME).is_ok_and(|task| task.is_on() && task.program().is_some_and(|exe| !exe.exists()));
    if wanted || lost {
        if let Err(message) = turn_on(app) {
            return eprintln!("autostart: {message}"); // stary wpis zostaje do następnego razu
        }
    }
    if listed.contains(&FORMER) {
        let _ = run.map(|key| key.remove_value(FORMER));
        let _ = approved.map(|key| key.remove_value(FORMER));
    }
}

/// Czy wpis uruchamia ten plik albo taki, którego już nie ma.
fn belongs(command: &str, here: &Path) -> bool {
    let program = program(command);
    program.as_os_str().eq_ignore_ascii_case(here.as_os_str()) || !program.exists()
}

/// Plik z wpisu: w cudzysłowie albo do pierwszego argumentu.
fn program(command: &str) -> &Path {
    let command = command.trim();
    let path = match command.strip_prefix('"') {
        Some(rest) => rest.split('"').next(),
        None => command.split(" --").next(),
    };
    Path::new(path.unwrap_or(command))
}

/// Menedżer zadań zapisuje wyłączony program nieparzystą liczbą na początku.
fn allowed(choice: Option<&[u8]>) -> bool {
    choice.and_then(|bytes| bytes.first()).is_none_or(|first| first % 2 == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autostart_switched_off_in_task_manager_stays_off() {
        assert!(allowed(None) && allowed(Some(&[2, 0, 0])) && allowed(Some(&[6])) && allowed(Some(&[])));
        assert!(!allowed(Some(&[3, 0, 0, 0, 1, 2])) && !allowed(Some(&[7])));
    }

    #[test]
    fn an_entry_of_another_copy_stays_with_it() {
        let (here, there) = (std::env::current_exe().unwrap(), std::env::var("ComSpec").unwrap());
        assert!(belongs(&format!("\"{}\" --autostart", here.display().to_string().to_uppercase()), &here));
        assert!(belongs(&format!("{} --autostart", here.display()), &here));
        assert!(belongs(r"C:\Nie ma\Dockyard.exe --autostart", &here)); // plik przeniesiony
        assert!(!belongs(&format!("\"{there}\" --autostart"), &here) && !belongs(&format!("{there} --autostart"), &here));
    }

    #[test]
    fn a_path_cannot_break_the_definition() {
        let text = definition("S-1-5-21-1", Path::new(r"C:\Tom & Ola\<x>\Dockyard.exe"), true);
        assert!(text.contains(r#"<Command>"C:\Tom &amp; Ola\&lt;x&gt;\Dockyard.exe"</Command><Arguments>--autostart</Arguments>"#));
        assert_eq!(text.matches("S-1-5-21-1").count(), 2); // tylko ten człowiek i tylko na jego prawach
    }

    /// Prawdziwy Harmonogram: zadanie wyłączone, pod osobną nazwą, znika od razu. Nic się od niego nie uruchamia.
    #[test]
    #[ignore]
    fn windows_takes_our_task_without_an_administrator() {
        struct Gone(Task);
        impl Drop for Gone {
            fn drop(&mut self) {
                self.0.remove().expect("zadanie próbne znika");
            }
        }
        let task = Gone(Task::open("Dockyard-test").expect("Harmonogram odpowiada"));
        let exe = Path::new(r"C:\Nie ma & nie będzie\Dockyard.exe");
        task.0.put(exe, false).expect("Windows przyjmuje zadanie");
        assert!(task.0.find().is_some() && !task.0.is_on());
        assert_eq!(task.0.program().as_deref(), Some(exe));
        let since = std::time::Instant::now();
        assert!(!Task::open("Dockyard-test").unwrap().is_on());
        eprintln!("pytanie o zadanie: {:?}", since.elapsed());
        task.0.remove().unwrap();
        assert!(task.0.find().is_none());
    }
}
