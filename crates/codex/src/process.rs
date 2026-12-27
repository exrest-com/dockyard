//! Proces Codexa: uruchomienie, potoki i pewność, że nie przeżyje Dockyard.

use crate::{settings, trouble};
use std::{
    env, fs,
    io::{BufRead, BufReader, Read, Write},
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, ChildStdout, Command, Stdio},
    sync::mpsc::{channel, Receiver, Sender},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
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
use words::{pick, say};

/// Najnowszy `codex.exe` z aplikacji Codex albo ten z PATH.
pub fn find_codex() -> Option<PathBuf> {
    let versions = env::var_os("LOCALAPPDATA").map(|local| PathBuf::from(local).join(r"OpenAI\Codex\bin"));
    let installed = versions.and_then(|dir| fs::read_dir(dir).ok()).into_iter().flatten().flatten();
    let path = env::var_os("PATH").unwrap_or_default();
    newest(installed.map(|entry| entry.path().join("codex.exe")))
        .or_else(|| env::split_paths(&path).map(|dir| dir.join("codex.exe")).find(|exe| exe.is_file()))
        .or_else(|| agent_api::winget::find("OpenAI.Codex", "codex"))
}

/// Obok katalogów z programem bywają takie, które mają tylko jego dodatki.
fn newest(programs: impl Iterator<Item = PathBuf>) -> Option<PathBuf> {
    let dated = programs.filter_map(|exe| {
        let about = fs::metadata(&exe).ok().filter(|about| about.is_file())?;
        Some((about.modified().ok()?, exe))
    });
    dated.max().map(|(_, exe)| exe)
}

/// Porzucony zabija program razem z jego serwerami MCP.
pub struct Process {
    input: Sender<String>,
    _job: Job,
}

pub struct Output {
    stdout: BufReader<ChildStdout>,
    stderr: JoinHandle<String>,
}

impl Process {
    /// `home` to katalog osobnego konta; bez niego Codex działa na swoim zwykłym. `key` widzi tylko nasz serwer MCP,
    /// patrz [`settings::thread`].
    pub fn start(codex: Option<&Path>, home: Option<&Path>, dir: &Path, key: &str) -> Result<(Self, Output), String> {
        let failed = |reason: String| say!("Nie udało się uruchomić Codexa: {reason}", "Could not start Codex: {reason}");
        let codex = codex.map(Path::to_owned).or_else(find_codex).filter(|exe| exe.is_file()).ok_or_else(trouble::missing)?;
        fs::create_dir_all(dir).map_err(|e| failed(e.to_string()))?;

        let mut command = Command::new(codex);
        for (name, _) in env::vars_os().filter(|(name, _)| foreign(&name.to_string_lossy())) {
            command.env_remove(name);
        }
        if let Some(home) = home {
            // Osobne konto ma u siebie także swoją bazę, nawet gdy ktoś przeniósł tę zwykłą.
            command.env_remove("CODEX_SQLITE_HOME").env("CODEX_HOME", home);
        }
        let mut child = command
            .args(settings::arguments())
            .env(settings::KEY, key)
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW.0)
            .spawn()
            .map_err(|e| failed(e.to_string()))?;
        let job = Job::holding(&child).map_err(|e| {
            let _ = child.kill();
            failed(e.message())
        })?;

        let (mut stdin, stdout, stderr) = match (child.stdin.take(), child.stdout.take(), child.stderr.take()) {
            (Some(stdin), Some(stdout), Some(stderr)) => (stdin, stdout, stderr),
            _ => return Err(failed(pick("brak potoków", "no pipes").into())),
        };
        // Osobny wątek, bo zapis do pełnego potoku czeka, a nadawcy czekać nie mogą.
        let (input, lines) = channel::<String>();
        thread::spawn(move || {
            for line in lines {
                if stdin.write_all(line.as_bytes()).and_then(|()| stdin.write_all(b"\n")).is_err() {
                    return;
                }
            }
        });
        let stderr = thread::spawn(move || last_error(stderr));
        Ok((Process { input, _job: job }, Output { stdout: BufReader::new(stdout), stderr }))
    }

    /// O zamkniętym procesie i tak powie koniec jego wyjścia.
    pub fn write(&self, line: String) {
        let _ = self.input.send(line);
    }

    /// Zamyka wejście, a to prosi program o zakończenie. Porzucenie wyniku kończy go siłą.
    pub(crate) fn dismiss(self) -> impl Sized {
        self._job
    }
}

/// Tyle ma program na spokojne zakończenie.
const FAREWELL: Duration = Duration::from_secs(2);

/// Krótka rozmowa: uruchamia Codexa, oddaje `work` wiersze, które wypisuje, i czeka, aż się zamknie.
pub(crate) fn briefly<T>(codex: Option<&Path>, home: Option<&Path>, dir: &Path, work: impl FnOnce(&Process, &Receiver<String>) -> T) -> Result<T, String> {
    let (process, mut output) = Process::start(codex, home, dir, "")?;
    let (sender, lines) = channel();
    thread::spawn(move || {
        for line in output.lines() {
            if sender.send(line).is_err() {
                return;
            }
        }
    });
    let done = work(&process, &lines);
    // Codex mógłby właśnie zapisywać logowanie, więc najpierw prosimy i chwilę czekamy na koniec jego wyjścia.
    let held = process.dismiss();
    let since = Instant::now();
    while lines.recv_timeout(FAREWELL.saturating_sub(since.elapsed())).is_ok() {}
    drop(held);
    Ok(done)
}

impl Output {
    pub fn lines(&mut self) -> impl Iterator<Item = String> + '_ {
        let mut trace = trace();
        self.stdout.by_ref().lines().map_while(Result::ok).inspect(move |line| {
            // Bez wiadomości o koncie i o logowaniu, bo są w nich dane człowieka.
            if let Some(file) = trace.as_mut().filter(|_| !["account", "loginId", "authUrl", "userCode"].iter().any(|word| line.contains(word))) {
                let _ = writeln!(file, "{line}");
            }
        })
    }

    /// Powód, dla którego program nie wystartował. Czytać po jego końcu.
    pub fn complaint(self) -> String {
        self.stderr.join().unwrap_or_default()
    }
}

/// Zapis rozmowy do szukania błędów, tylko w wersji roboczej i tylko do pliku podanego w `DOCKYARD_CODEX_TRACE`.
fn trace() -> Option<fs::File> {
    let path = env::var_os("DOCKYARD_CODEX_TRACE").filter(|_| cfg!(debug_assertions))?;
    fs::OpenOptions::new().create(true).append(true).open(path).ok()
}

/// Codex pisze tu dziennik przez cały czas pracy, więc pamiętamy tylko ostatni wiersz z błędem.
fn last_error(stderr: impl Read) -> String {
    let mut last = String::new();
    let mut reader = BufReader::new(stderr);
    let mut line = Vec::new();
    while reader.read_until(b'\n', &mut line).is_ok_and(|read| read > 0) {
        let text = String::from_utf8_lossy(&line);
        if text.to_ascii_lowercase().contains("error") {
            last = text.trim().to_owned();
        }
        line.clear();
    }
    last
}

/// Zmienne innej sesji Codexa lub klucza API zmieniłyby konto, adres i zachowanie programu.
fn foreign(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    let place = ["CODEX_HOME", "CODEX_SQLITE_HOME", "CODEX_CA_CERTIFICATE"];
    ["CODEX_", "OPENAI_"].iter().any(|prefix| name.starts_with(prefix)) && !place.contains(&name.as_str())
}

/// Obiekt zadania Windows: zamknięcie uchwytu, także przez śmierć Dockyard, kończy jego procesy.
struct Job {
    _handle: OwnedHandle,
}

impl Job {
    fn holding(child: &Child) -> WinResult<Self> {
        unsafe {
            let job = CreateJobObjectW(None, PCWSTR::null())?;
            let handle = OwnedHandle::from_raw_handle(job.0);
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &raw const limits as *const _,
                size_of_val(&limits) as u32,
            )?;
            AssignProcessToJobObject(job, HANDLE(child.as_raw_handle()))?;
            Ok(Job { _handle: handle })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_only_foreign_variables() {
        for name in ["CODEX_THREAD_ID", "codex_api_key", "OPENAI_API_KEY", "OPENAI_BASE_URL"] {
            assert!(foreign(name), "{name}");
        }
        for name in ["PATH", "CODEX_HOME", "Codex_CA_Certificate", "HTTPS_PROXY"] {
            assert!(!foreign(name), "{name}");
        }
    }

    #[test]
    fn takes_the_newest_directory_that_has_the_program() {
        let root = env::temp_dir().join(format!("dockyard-codex-{}", std::process::id()));
        for name in ["a", "b", "bez-programu"] {
            fs::create_dir_all(root.join(name)).unwrap();
        }
        let exe = |name: &str| root.join(name).join("codex.exe");
        fs::write(exe("b"), "").unwrap();
        thread::sleep(std::time::Duration::from_millis(30));
        fs::write(exe("a"), "").unwrap();
        let found = newest(["a", "b", "bez-programu"].map(exe).into_iter());
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(found, Some(exe("a")));
        assert_eq!(newest([exe("a")].into_iter()), None);
    }

    #[test]
    fn remembers_the_last_error_line() {
        let log = "start\nerror: unexpected argument\n\nFor more information, try '--help'.\n";
        assert_eq!(last_error(log.as_bytes()), "error: unexpected argument");
        assert_eq!(last_error("wszystko dobrze".as_bytes()), "");
    }
}
