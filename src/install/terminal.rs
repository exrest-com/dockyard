//! Uruchamia program w ukrytej konsoli i słucha, co w niej pisze.
//!
//! Winget od wersji 1.30 pokazuje postęp tylko wtedy, gdy widzi konsolę, a do zwykłego potoku pisze same wiersze tekstu.
//! Ta konsola (ConPTY) jest częścią Windows, nie ma okna i znika razem z programem.

use std::{
    ffi::OsStr,
    fs::File,
    io::{self, Read},
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::Path,
    sync::mpsc::{channel, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::{PCWSTR, PWSTR},
    Win32::{
        Foundation::{HANDLE, WAIT_OBJECT_0},
        System::{
            Console::{ClosePseudoConsole, CreatePseudoConsole, COORD, HPCON},
            Threading::{
                CreateProcessW, DeleteProcThreadAttributeList, GetExitCodeProcess, InitializeProcThreadAttributeList, UpdateProcThreadAttribute, WaitForSingleObject, EXTENDED_STARTUPINFO_PRESENT,
                LPPROC_THREAD_ATTRIBUTE_LIST, PROCESS_INFORMATION, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, STARTF_USESTDHANDLES, STARTUPINFOEXW,
            },
        },
    },
};

/// Szeroka, żeby adres pobieranego pliku nie złamał się na dwa wiersze.
const SIZE: COORD = COORD { X: 500, Y: 50 };

struct Console(HPCON);

impl Drop for Console {
    fn drop(&mut self) {
        unsafe { ClosePseudoConsole(self.0) };
    }
}

fn handle(owner: &impl AsRawHandle) -> HANDLE {
    HANDLE(owner.as_raw_handle())
}

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

/// Program i argumenty z naszej zamkniętej listy; żaden nie ma w sobie cudzysłowu ani odstępu na końcu.
fn line(program: &Path, args: &[&str]) -> Vec<u16> {
    let quoted = args.iter().map(|arg| if arg.contains(' ') { format!(" \"{arg}\"") } else { format!(" {arg}") });
    wide(OsStr::new(&format!("\"{}\"{}", program.display(), quoted.collect::<String>())))
}

fn spawn(console: &Console, program: &Path, args: &[&str]) -> io::Result<OwnedHandle> {
    let mut size = 0;
    unsafe {
        // Pierwsze wywołanie tylko podaje rozmiar, więc jego „błąd” nic nie znaczy.
        let _ = InitializeProcThreadAttributeList(None, 1, None, &mut size);
        let mut room = vec![0usize; size.div_ceil(size_of::<usize>())];
        let list = LPPROC_THREAD_ATTRIBUTE_LIST(room.as_mut_ptr().cast());
        InitializeProcThreadAttributeList(Some(list), 1, None, &mut size)?;
        let started = UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize, Some(console.0 .0 as *const _), size_of::<HPCON>(), None, None).and_then(|()| {
            let mut info = STARTUPINFOEXW::default();
            info.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
            // Bez tego program pisałby tam, gdzie pisze Dockyard, a nie do konsoli.
            info.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
            info.lpAttributeList = list;
            let mut process = PROCESS_INFORMATION::default();
            let mut line = line(program, args);
            CreateProcessW(PCWSTR(wide(program.as_os_str()).as_ptr()), Some(PWSTR(line.as_mut_ptr())), None, None, false, EXTENDED_STARTUPINFO_PRESENT, None, PCWSTR::null(), &info.StartupInfo, &mut process)?;
            drop(OwnedHandle::from_raw_handle(process.hThread.0));
            Ok(OwnedHandle::from_raw_handle(process.hProcess.0))
        });
        DeleteProcThreadAttributeList(list);
        Ok(started?)
    }
}

/// Czeka do końca, jak długo by to nie trwało, i zwraca kod wyjścia. `heard` dostaje kolejne kawałki tekstu, a co ułamek sekundy
/// także pusty; `late` jest wołane raz, gdy minie `limit`. Błąd oznacza, że program w ogóle nie ruszył.
pub fn run(program: &Path, args: &[&str], limit: Duration, late: &dyn Fn(), heard: &mut dyn FnMut(&[u8])) -> io::Result<i32> {
    let (theirs, _keys) = io::pipe()?; // klawiatura, na której nikt nie pisze
    let (screen, writes) = io::pipe()?;
    let console = Console(unsafe { CreatePseudoConsole(SIZE, handle(&theirs), handle(&writes), 0) }?);
    drop((theirs, writes)); // konsola ma już własne
    let process = spawn(&console, program, args)?;
    let (sender, pieces) = channel();
    let reading = thread::spawn(move || {
        let (mut screen, mut piece) = (File::from(OwnedHandle::from(screen)), vec![0; 16 * 1024]);
        while let Ok(length @ 1..) = screen.read(&mut piece) {
            // Czyta też wtedy, gdy nikt już nie słucha: bez tego konsola nie dałaby się zamknąć.
            let _ = sender.send(piece[..length].to_vec());
        }
    });
    let (since, mut told) = (Instant::now(), false);
    loop {
        match pieces.recv_timeout(Duration::from_millis(100)) {
            Ok(piece) => heard(&piece),
            Err(RecvTimeoutError::Timeout) => heard(&[]),
            Err(RecvTimeoutError::Disconnected) => thread::sleep(Duration::from_millis(100)),
        }
        if unsafe { WaitForSingleObject(handle(&process), 0) } == WAIT_OBJECT_0 {
            break;
        }
        if !told && since.elapsed() > limit {
            told = true;
            late();
        }
    }
    drop(console);
    let _ = reading.join();
    pieces.try_iter().for_each(|piece| heard(&piece));
    let mut code = 0;
    unsafe { GetExitCodeProcess(handle(&process), &mut code) }?;
    Ok(code as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent_api::winget::{Reader, Stage};
    use std::{cell::Cell, env, path::PathBuf};

    fn cmd() -> PathBuf {
        env::var_os("ComSpec").unwrap().into()
    }

    #[test]
    fn a_program_in_a_hidden_console_is_heard_and_its_code_comes_back() {
        let (mut reader, mut stages, mut said) = (Reader::default(), Vec::new(), Vec::new());
        let script = "echo Downloading https://example.com/a.exe& ping -n 2 127.0.0.1 >nul& echo 12.0 MB / 48.0 MB& ping -n 2 127.0.0.1 >nul& echo 48.0 MB / 48.0 MB& ping -n 2 127.0.0.1 >nul& echo Hash verified& exit 7";
        let code = run(&cmd(), &["/d", "/c", script], Duration::from_secs(60), &|| panic!("za wcześnie"), &mut |piece| {
            said.extend_from_slice(piece);
            let step = reader.feed(piece);
            if stages.last() != Some(&(step.stage, step.share)) {
                stages.push((step.stage, step.share));
            }
        });
        assert_eq!(code.unwrap(), 7);
        assert_eq!(stages, [(Stage::Waiting, None), (Stage::Downloading, None), (Stage::Downloading, Some(0.25)), (Stage::Checking, None), (Stage::Installing, None)], "{}", String::from_utf8_lossy(&said));
    }

    /// Program musi widzieć prawdziwą konsolę, bo dopiero wtedy winget pokazuje postęp.
    #[test]
    fn the_program_sees_a_console() {
        let mut said = Vec::new();
        let powershell = PathBuf::from(env::var_os("SystemRoot").unwrap()).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        let code = run(&powershell, &["-NoProfile", "-Command", "exit [int][Console]::IsOutputRedirected + 40"], Duration::from_secs(60), &|| {}, &mut |piece| said.extend_from_slice(piece));
        assert_eq!(code.unwrap(), 40, "{}", String::from_utf8_lossy(&said));
    }

    #[test]
    fn a_slow_program_is_awaited_and_told_about_once() {
        let told = Cell::new(0);
        let code = run(&cmd(), &["/d", "/c", "ping -n 3 127.0.0.1 >nul& exit 5"], Duration::from_millis(200), &|| told.set(told.get() + 1), &mut |_| {});
        assert_eq!((code.unwrap(), told.get()), (5, 1));
    }

    #[test]
    fn a_missing_program_is_an_error_and_not_a_wait() {
        assert!(run(Path::new(r"C:\nie ma\takiego.exe"), &[], Duration::from_secs(5), &|| {}, &mut |_| {}).is_err());
    }
}
