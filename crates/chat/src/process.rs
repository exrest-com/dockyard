//! Proces Claude Code: uruchomienie, potoki i pewność, że nie przeżyje Dockyard.

use crate::{protocol, Setup};
use std::{
    env,
    io::{BufRead, BufReader, Read, Write},
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, ChildStdout, Command, Stdio},
    sync::mpsc::{channel, Sender},
    thread::{self, JoinHandle},
};
use windows::{
    core::{Result as WinResult, PCWSTR},
    Win32::{
        Foundation::HANDLE,
        System::{
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
                SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
                JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK,
            },
            Threading::CREATE_NO_WINDOW,
        },
    },
};

fn missing() -> &'static str {
    words::pick(
        "Nie znalazłem programu Claude Code. Zainstaluj go ze strony claude.com/code i zaloguj się.",
        "Claude Code was not found. Install it from claude.com/code and sign in.",
    )
}

/// `claude.exe` z instalatora albo z PATH. Skryptów `.cmd` nie da się bezpiecznie wywołać z naszymi argumentami.
pub fn find_claude() -> Option<PathBuf> {
    let installed = env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join(r".local\bin"));
    let path = env::var_os("PATH").unwrap_or_default();
    installed.into_iter().chain(env::split_paths(&path)).map(|dir| dir.join("claude.exe")).find(|exe| exe.is_file()).or_else(|| agent_api::winget::find("Anthropic.ClaudeCode", "claude"))
}

/// Claude Code bez okna i bez zmiennych innej sesji. `account` to katalog osobnego konta.
pub fn command(claude: Option<&Path>, account: Option<&Path>) -> Result<Command, String> {
    let claude = claude.map(Path::to_owned).or_else(find_claude).filter(|exe| exe.is_file()).ok_or_else(missing)?;
    let mut command = Command::new(claude);
    for (name, _) in env::vars_os().filter(|(name, _)| foreign(&name.to_string_lossy())) {
        command.env_remove(name);
    }
    if let Some(dir) = account {
        // Token z otoczenia miałby pierwszeństwo przed wybranym kontem.
        command.env_remove("CLAUDE_CODE_OAUTH_TOKEN").env("CLAUDE_CONFIG_DIR", dir);
    }
    command.creation_flags(CREATE_NO_WINDOW.0);
    Ok(command)
}

/// Porzucony zabija program razem z jego serwerem MCP.
pub struct Process {
    input: Sender<String>,
    _job: Job,
}

pub struct Output {
    stdout: BufReader<ChildStdout>,
    stderr: JoinHandle<String>,
}

impl Process {
    pub fn start(setup: &Setup) -> Result<(Self, Output), String> {
        let failed = |reason: String| {
            words::say!("Nie udało się uruchomić Claude: {reason}", "Could not start Claude: {reason}")
        };
        std::fs::create_dir_all(&setup.dir).map_err(|e| failed(e.to_string()))?;

        let mut child = command(setup.claude.as_deref(), setup.account.as_deref())?
            .args(protocol::arguments(setup))
            .envs(protocol::ENVIRONMENT)
            .env(protocol::KEY, &setup.key)
            .current_dir(&setup.dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| failed(e.to_string()))?;
        let job = Job::holding(&child, Children::Inside).map_err(|e| {
            let _ = child.kill();
            failed(e.message())
        })?;

        let (mut stdin, stdout, mut stderr) = match (child.stdin.take(), child.stdout.take(), child.stderr.take()) {
            (Some(stdin), Some(stdout), Some(stderr)) => (stdin, stdout, stderr),
            _ => return Err(failed(words::pick("brak potoków", "no pipes").into())),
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
        let stderr = thread::spawn(move || {
            let mut text = Vec::new();
            let _ = stderr.read_to_end(&mut text);
            String::from_utf8_lossy(&text).into_owned()
        });
        Ok((Process { input, _job: job }, Output { stdout: BufReader::new(stdout), stderr }))
    }

    /// O zamkniętym procesie i tak powie koniec jego wyjścia.
    pub fn write(&self, line: String) {
        let _ = self.input.send(line);
    }
}

impl Output {
    pub fn lines(&mut self) -> impl Iterator<Item = String> + '_ {
        self.stdout.by_ref().lines().map_while(Result::ok)
    }

    /// Ostatnie, co program wypisał jako błąd.
    pub fn complaint(self) -> Option<String> {
        let text = self.stderr.join().ok()?;
        text.lines().map(str::trim).rfind(|line| !line.is_empty()).map(str::to_owned)
    }
}

/// Zmienne innej sesji Claude lub klucza API zmieniłyby konto, adres i zachowanie programu.
fn foreign(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    let ours = ["CLAUDE_CONFIG_DIR", "CLAUDE_CODE_OAUTH_TOKEN"];
    ["CLAUDE", "ANTHROPIC_", "MCP_"].iter().any(|prefix| name.starts_with(prefix)) && !ours.contains(&name.as_str())
}

/// Czy programy uruchomione przez nasz proces kończą się razem z nim.
#[derive(Clone, Copy, PartialEq)]
pub enum Children {
    Inside,
    /// Logowanie otwiera przeglądarkę, a ona ma zostać ze wszystkimi kartami.
    Free,
}

/// Obiekt zadania Windows: zamknięcie uchwytu, także przez śmierć Dockyard, kończy jego procesy.
pub struct Job {
    _handle: OwnedHandle,
}

impl Job {
    pub fn holding(child: &Child, children: Children) -> WinResult<Self> {
        unsafe {
            let job = CreateJobObjectW(None, PCWSTR::null())?;
            let handle = OwnedHandle::from_raw_handle(job.0);
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = match children {
                Children::Inside => JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                Children::Free => JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK,
            };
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

    /// Program uruchomiony przez nasz proces przeżywa go albo nie, zależnie od rodzaju zadania.
    #[test]
    fn browser_outlives_the_login() {
        for (children, survives) in [(Children::Inside, false), (Children::Free, true)] {
            // `start /b` zostawia ping działający dalej, a jego numer znajdujemy po niepowtarzalnym adresie.
            let address = format!("127.0.{}.{}", std::process::id() % 250 + 1, 10 + survives as u8);
            let mut child = Command::new("cmd")
                .args(["/c", "ping -n 2 127.0.0.1 >nul & start /b ping -n 5 "])
                .arg(&address)
                .stdout(Stdio::null())
                .creation_flags(CREATE_NO_WINDOW.0)
                .spawn()
                .unwrap();
            let job = Job::holding(&child, children).unwrap();
            thread::sleep(std::time::Duration::from_millis(2000));
            drop(job);
            let _ = child.wait();
            thread::sleep(std::time::Duration::from_millis(200));
            let find = format!("@(Get-CimInstance Win32_Process -Filter \"Name='PING.EXE'\" | ? CommandLine -match '{address}').Count");
            let found = Command::new("powershell").args(["-NoProfile", "-Command", &find]).output().unwrap();
            assert_eq!(String::from_utf8_lossy(&found.stdout).trim() == "1", survives);
        }
    }

    #[test]
    fn removes_only_foreign_variables() {
        for name in ["CLAUDECODE", "CLAUDE_CODE_ENTRYPOINT", "anthropic_api_key", "MCP_TIMEOUT"] {
            assert!(foreign(name), "{name}");
        }
        for name in ["PATH", "CLAUDE_CONFIG_DIR", "Claude_Code_OAuth_Token", "HTTPS_PROXY"] {
            assert!(!foreign(name), "{name}");
        }
    }
}
