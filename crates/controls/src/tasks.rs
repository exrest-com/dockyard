//! Które programy zajmują najwięcej pamięci i procesora, i kończenie takiego, który nie daje się zamknąć.

use crate::{
    program::{self, Program},
    Reply,
};
use std::{
    collections::HashMap,
    thread,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{CloseHandle, FILETIME, HANDLE, STILL_ACTIVE},
    System::{
        ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2},
        Threading::{
            GetExitCodeProcess, GetProcessTimes, OpenProcess, TerminateProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
        },
    },
};

/// Krótszy pomiar procesora skacze od zera do stu.
const SAMPLE: Duration = Duration::from_millis(400);

/// Program razem ze wszystkimi swoimi procesami, tak jak widzi go człowiek.
#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    pub program: Program,
    /// Procesy samego programu. Wbudowana przeglądarka kończy się razem z nim.
    pub processes: Vec<Process>,
    /// Własna pamięć w bajtach, razem z wbudowaną przeglądarką.
    pub memory: u64,
    /// Procent całego procesora.
    pub cpu: f32,
}

/// Numer procesu wraca po jego końcu do obiegu, więc dopiero z chwilą startu wskazuje ten właściwy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Process {
    pub id: u32,
    pub born: u64,
}

/// Programy, do których mamy dostęp, bez kolejności. Trwa tyle, co pomiar procesora.
pub fn read() -> Vec<Task> {
    let all = program::all();
    let before: HashMap<Process, u64> = all.iter().filter_map(|(id, _)| look(*id, |process| times(process, *id))?).collect();
    let start = Instant::now();
    thread::sleep(SAMPLE);
    let whole = start.elapsed().as_nanos() as f64 / 100.0 * thread::available_parallelism().map_or(1, usize::from) as f64;

    let mut tasks: Vec<Task> = Vec::new();
    for (id, owner) in &all {
        let measured = look(*id, |process| Some((times(process, *id)?, memory(process)?))).flatten();
        let Some(((process, busy), memory)) = measured else { continue };
        let cpu = before.get(&process).map_or(0.0, |then| (busy.saturating_sub(*then) as f64 / whole * 100.0) as f32);
        let known = tasks.iter_mut().find(|task| task.program.exe.eq_ignore_ascii_case(&owner.program.exe));
        let task = match known {
            Some(task) => task,
            None => {
                tasks.push(Task { program: owner.program.clone(), processes: Vec::new(), memory: 0, cpu: 0.0 });
                tasks.last_mut().expect("przed chwilą dodany")
            }
        };
        task.memory += memory;
        task.cpu += cpu;
        if owner.itself {
            task.processes.push(process);
        }
    }
    tasks
}

/// Kończy procesy od razu, bez pytania o zapis. Te, które zdążyły się skończyć same, pomija.
pub fn end(processes: &[Process]) -> Reply<()> {
    let mut refused = false;
    for wanted in processes {
        unsafe {
            let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE, false, wanted.id) else {
                refused |= look(wanted.id, |process| times(process, wanted.id)).flatten().is_some_and(|(now, _)| now == *wanted);
                continue;
            };
            if times(process, wanted.id).is_some_and(|(now, _)| now == *wanted) {
                refused |= TerminateProcess(process, 1).is_err() && is_running(process);
            }
            let _ = CloseHandle(process);
        }
    }
    match refused {
        true => Err(words::pick(
            "Windows nie pozwolił zakończyć tego programu. Może działać jako administrator.",
            "Windows did not let this program be ended. It may be running as administrator.",
        )
        .into()),
        false => Ok(()),
    }
}

/// Skończony proces zostaje w systemie, dopóki ktoś trzyma jego uchwyt.
fn is_running(process: HANDLE) -> bool {
    let mut code = 0;
    unsafe { GetExitCodeProcess(process, &mut code) }.is_ok() && code == STILL_ACTIVE.0 as u32
}

fn look<T>(id: u32, read: impl FnOnce(HANDLE) -> T) -> Option<T> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok()?;
        let found = read(process);
        let _ = CloseHandle(process);
        Some(found)
    }
}

/// Kiedy proces ruszył i ile dotąd pracował, w setkach nanosekund.
fn times(process: HANDLE, id: u32) -> Option<(Process, u64)> {
    let (mut born, mut ended, mut kernel, mut user) = Default::default();
    unsafe { GetProcessTimes(process, &mut born, &mut ended, &mut kernel, &mut user) }.ok()?;
    let whole = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
    Some((Process { id, born: whole(born) }, whole(kernel) + whole(user)))
}

/// Tyle samo pokazuje Menedżer zadań: pamięć, której nikt inny nie używa.
fn memory(process: HANDLE) -> Option<u64> {
    let size = size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
    let mut now = PROCESS_MEMORY_COUNTERS_EX2 { cb: size, ..Default::default() };
    let slot = &mut now as *mut _ as *mut PROCESS_MEMORY_COUNTERS;
    unsafe { K32GetProcessMemoryInfo(process, slot, size) }.as_bool().then_some(now.PrivateWorkingSetSize as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{os::windows::io::AsRawHandle, process::Command};

    #[test]
    fn measures_programs_of_this_computer() {
        let tasks = read();
        let own = std::env::current_exe().unwrap().to_string_lossy().into_owned();
        let own = tasks.iter().find(|task| task.program.exe.eq_ignore_ascii_case(&own)).unwrap();
        assert!(own.memory > 100_000 && own.processes.iter().any(|process| process.id == std::process::id()), "{own:?}");
        assert!(tasks.iter().all(|task| task.cpu >= 0.0) && tasks.iter().map(|task| task.cpu).sum::<f32>() <= 110.0);
    }

    /// Tylko na procesie, który sami uruchomiliśmy.
    #[test]
    fn ends_only_the_process_it_was_shown() {
        let mut child = Command::new("ping").args(["-n", "60", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        let (known, _) = times(HANDLE(child.as_raw_handle()), child.id()).unwrap();
        end(&[Process { born: known.born + 1, ..known }]).unwrap();
        assert!(child.try_wait().unwrap().is_none(), "to inny proces o tym samym numerze");
        end(&[known]).unwrap();
        assert_eq!(child.wait().unwrap().code(), Some(1));
        end(&[known]).unwrap(); // już go nie ma
    }
}
