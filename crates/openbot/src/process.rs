//! Jedno polecenie OpenBota: bez okna, z limitem czasu i pewnością, że nie przeżyje Dockyard.

use crate::Trouble;
use serde_json::Value;
use std::{
    io::Read,
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc::channel,
    thread,
    time::Instant,
};
use windows::{
    core::{Result as WinResult, PCWSTR},
    Win32::{
        Foundation::HANDLE,
        System::{
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
                SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            },
            Threading::CREATE_NO_WINDOW,
        },
    },
};

/// Zadania mają w odpowiedzi także swoje polecenia, a te bywają długie. Więcej nie trzymamy.
const LARGEST: u64 = 4 << 20;
/// Tak OpenBot mówi, że go nie ma albo że na nic nie pozwala.
const UNREACHABLE: i64 = 5;
/// Zmienne, które wskazałyby inny folder OpenBota albo dołożyły coś do Node.js.
const FOREIGN: [&str; 3] = ["OPENBOT_AUTOMATION_DIR", "NODE_OPTIONS", "NODE_PATH"];

/// Uruchamia polecenie i oddaje jego odpowiedź. Po `until` kończy je razem ze wszystkim, co uruchomiło.
pub fn run(node: &Path, cli: &Path, args: &[&str], until: Instant) -> Result<Value, Trouble> {
    let left = |until: Instant| until.saturating_duration_since(Instant::now());
    if left(until).is_zero() {
        return Err(Trouble::Silent);
    }
    let mut command = Command::new(node);
    for name in FOREIGN {
        command.env_remove(name);
    }
    let child = command
        .arg(cli)
        .args(args)
        .arg("--json")
        .current_dir(node.parent().unwrap_or(node)) // folder OpenBota byłby zajęty podczas jego aktualizacji
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()
        .map_err(|_| Trouble::Silent)?;
    let mut held = Held::new(child)?;
    let mut output = held.child.stdout.take().ok_or(Trouble::Silent)?;
    // Osobny wątek, bo na czytanie z potoku nie da się nałożyć limitu. Kończy się razem z programem.
    let (sender, answer) = channel();
    thread::spawn(move || {
        let mut kept = Vec::new();
        let _ = output.by_ref().take(LARGEST).read_to_end(&mut kept);
        let _ = std::io::copy(&mut output, &mut std::io::sink()); // inaczej program utknąłby na pełnym potoku
        let _ = sender.send(kept);
    });
    let text = answer.recv_timeout(left(until)).map_err(|_| Trouble::Silent)?;
    let answer: Value = serde_json::from_slice(&text).map_err(|_| Trouble::Unclear)?;
    match answer["exitCode"].as_i64() {
        Some(0) => Ok(answer),
        Some(UNREACHABLE) => Err(Trouble::Closed),
        _ => Err(Trouble::Unclear),
    }
}

/// Działający program. Porzucony kończy się od razu.
struct Held {
    child: Child,
    job: Option<OwnedHandle>,
}

impl Held {
    fn new(mut child: Child) -> Result<Self, Trouble> {
        match job(&child) {
            Ok(job) => Ok(Self { child, job: Some(job) }),
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                Err(Trouble::Silent)
            }
        }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.job = None;
        let _ = self.child.wait();
    }
}

/// Obiekt zadania Windows: zamknięcie uchwytu, także przez śmierć Dockyard, kończy jego procesy.
fn job(child: &Child) -> WinResult<OwnedHandle> {
    unsafe {
        let job = CreateJobObjectW(None, PCWSTR::null())?;
        let handle = OwnedHandle::from_raw_handle(job.0);
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(job, JobObjectExtendedLimitInformation, &raw const limits as *const _, size_of_val(&limits) as u32)?;
        AssignProcessToJobObject(job, HANDLE(child.as_raw_handle()))?;
        Ok(handle)
    }
}
