//! Programy postawione przez winget. Działający program ma PATH sprzed instalacji, więc świeżo zainstalowanych
//! szukamy tam, gdzie winget je kładzie. Jest tu też odczytywanie postępu z tego, co winget pisze w konsoli.

use std::{
    env, fs,
    path::{Path, PathBuf},
};

/// `name.exe` z pakietu `id`: skrót winget albo plik w folderze pakietu.
pub fn find(id: &str, name: &str) -> Option<PathBuf> {
    find_from(&PathBuf::from(env::var_os("LOCALAPPDATA")?), id, name)
}

/// To samo, gdy folder `%LOCALAPPDATA%` jest już znany.
pub fn find_from(local: &Path, id: &str, name: &str) -> Option<PathBuf> {
    find_in(&local.join(r"Microsoft\WinGet"), id, name)
}

fn find_in(home: &Path, id: &str, name: &str) -> Option<PathBuf> {
    let link = home.join("Links").join(format!("{name}.exe"));
    if link.is_file() {
        return Some(link);
    }
    let packages = fs::read_dir(home.join("Packages")).ok()?.flatten();
    let folders = packages.filter(|entry| entry.file_name().to_string_lossy().strip_prefix(id).is_some_and(|rest| rest.starts_with('_')));
    folders.map(|entry| entry.path()).find_map(|folder| in_folder(&folder, name))
}

/// W archiwum plik bywa nazwany razem z procesorem: `codex-x86_64-pc-windows-msvc.exe`.
fn in_folder(folder: &Path, name: &str) -> Option<PathBuf> {
    let exact = folder.join(format!("{name}.exe"));
    if exact.is_file() {
        return Some(exact);
    }
    let long = [format!("{name}-x86_64"), format!("{name}-aarch64")];
    let fits = |path: &PathBuf| {
        let file = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        file.ends_with(".exe") && long.iter().any(|start| file.starts_with(start.as_str()))
    };
    fs::read_dir(folder).ok()?.flatten().map(|entry| entry.path()).find(fits)
}

/* ---- postęp ---- */

/// Co się teraz dzieje z instalowanym programem.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Stage {
    #[default]
    Waiting,
    Downloading,
    Checking,
    Installing,
    Finishing,
}

impl Stage {
    pub fn name(self) -> &'static str {
        match self {
            Stage::Waiting => "waiting",
            Stage::Downloading => "downloading",
            Stage::Checking => "checking",
            Stage::Installing => "installing",
            Stage::Finishing => "finishing",
        }
    }
}

/// Etap i to, co o nim naprawdę wiadomo. Reszta zostaje pusta.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Step {
    pub stage: Stage,
    /// Część całości, od 0 do 1.
    pub share: Option<f64>,
    /// Megabajty: ile już jest i ile ma być.
    pub done: Option<f64>,
    pub all: Option<f64>,
}

impl From<Stage> for Step {
    fn from(stage: Stage) -> Self {
        Step { stage, ..Step::default() }
    }
}

impl Step {
    /// Pobieranie: `done` z `all` megabajtów.
    pub fn download(done: f64, all: Option<f64>) -> Self {
        let all = all.filter(|all| *all > 0.0);
        Step { stage: Stage::Downloading, share: all.map(|all| (done / all).clamp(0.0, 1.0)), done: Some(done), all }
    }
}

const MEGA: f64 = 1024.0 * 1024.0;

pub fn megabytes(bytes: u64) -> f64 {
    bytes as f64 / MEGA
}

#[derive(Default)]
enum Escape {
    #[default]
    No,
    /// Był znak ESC, a rodzaj polecenia dopiero przyjdzie.
    Started,
    /// `ESC [ …`: kolory i ruchy kursora.
    Cursor,
    /// `ESC ] …`: tytuł okna i postęp dla paska zadań.
    Order(Vec<u8>),
}

/// Czyta to, co winget pisze w konsoli. Nie szuka żadnych słów, bo te zależą od języka: poznaje adres pobieranego pliku,
/// liczby („12.0 MB / 48.0 MB”, „45%”) i kolejność wierszy. Czego nie rozumie, to pomija.
#[derive(Default)]
pub struct Reader {
    line: Vec<u8>,
    escape: Escape,
    step: Step,
}

/// Dłuższy wiersz to nie jest nic, co umiemy przeczytać.
const LONGEST: usize = 8 * 1024;

impl Reader {
    /// Kolejny kawałek tekstu, urwany w dowolnym miejscu.
    pub fn feed(&mut self, bytes: &[u8]) -> Step {
        for &byte in bytes {
            self.take(byte);
        }
        // Wiersz z postępem nie ma końca, dopóki nie zacznie się następny.
        if let Some(progress) = progress_in(&text(&self.line)) {
            self.moved(progress);
        }
        self.step
    }

    fn take(&mut self, byte: u8) {
        match &mut self.escape {
            Escape::No => match byte {
                0x1B => self.escape = Escape::Started,
                b'\r' | b'\n' => self.ended(),
                _ if self.line.len() < LONGEST => self.line.push(byte),
                _ => {}
            },
            Escape::Started => {
                self.escape = match byte {
                    b'[' => Escape::Cursor,
                    b']' => Escape::Order(Vec::new()),
                    _ => Escape::No,
                }
            }
            Escape::Cursor => {
                if (0x40..=0x7E).contains(&byte) {
                    self.escape = Escape::No;
                    match byte {
                        b'H' | b'f' | b'E' | b'F' => self.ended(), // kursor stanął gdzie indziej
                        b'C' => self.line.push(b' '),
                        _ => {}
                    }
                }
            }
            Escape::Order(order) => match byte {
                0x07 | 0x1B => {
                    let percent = percent_ordered(&String::from_utf8_lossy(order));
                    // Po ESC jest jeszcze ukośnik, który kończy polecenie.
                    self.escape = if byte == 0x1B { Escape::Started } else { Escape::No };
                    if let Some(percent) = percent {
                        self.moved(Progress::Percent(percent));
                    }
                }
                _ if order.len() < LONGEST => order.push(byte),
                _ => {}
            },
        }
    }

    fn ended(&mut self) {
        let line = text(&std::mem::take(&mut self.line));
        let words: Vec<&str> = line.split_whitespace().collect();
        if let Some(progress) = progress_in(&line) {
            self.moved(progress);
        } else if words.len() < 2 {
            // pusty wiersz albo kręcący się znaczek
        } else if words.len() < 6 && words.last().is_some_and(|word| word.starts_with("https://") || word.starts_with("http://")) {
            self.step = Stage::Downloading.into();
        } else if self.step.stage == Stage::Checking || (self.step.stage == Stage::Downloading && self.step.done.is_none() && self.step.share.is_none()) {
            // Po pobraniu winget pisze, że suma się zgadza, a zaraz potem uruchamia instalator.
            self.step = Stage::Installing.into();
        }
    }

    fn moved(&mut self, progress: Progress) {
        let stage = self.step.stage;
        match progress {
            Progress::Bytes(done, Some(all)) if done >= all => self.step = Stage::Checking.into(),
            // Konsola może narysować pasek jeszcze raz po tym, jak pobieranie się skończyło.
            Progress::Bytes(done, all) if stage != Stage::Installing => self.step = Step::download(done, all),
            Progress::Bytes(..) => {}
            Progress::Percent(share) if stage == Stage::Downloading => {
                if share >= 1.0 {
                    self.step = Stage::Checking.into();
                } else if self.step.all.is_none() {
                    self.step.share = Some(share);
                }
            }
            Progress::Percent(share) if stage == Stage::Installing => self.step.share = (share < 1.0).then_some(share),
            Progress::Percent(_) => {}
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Progress {
    /// Megabajty: ile już jest i, o ile wiadomo, ile ma być.
    Bytes(f64, Option<f64>),
    Percent(f64),
}

fn text(line: &[u8]) -> String {
    String::from_utf8_lossy(line).into_owned()
}

/// Pasek narysowany klockami, a za nim liczby. Wiersz z czymkolwiek więcej to zwykły tekst.
fn progress_in(line: &str) -> Option<Progress> {
    let numbers = line.trim_matches(|c: char| c.is_whitespace() || ('\u{2580}'..='\u{259F}').contains(&c));
    if let Some(percent) = numbers.strip_suffix('%') {
        return percent.trim().parse().ok().filter(|percent| (0.0..=100.0).contains(percent)).map(|percent: f64| Progress::Percent(percent / 100.0));
    }
    match numbers.split_once('/') {
        Some((done, all)) => Some(Progress::Bytes(size_in(done)?, Some(size_in(all).filter(|all| *all > 0.0)?))),
        None => size_in(numbers).map(|done| Progress::Bytes(done, None)),
    }
}

/// `48.0 MB` jako megabajty; polski zapis z przecinkiem też.
fn size_in(text: &str) -> Option<f64> {
    let (number, unit) = text.trim().rsplit_once(char::is_whitespace)?;
    let bytes = match unit {
        "B" => 1.0,
        "KB" => 1024.0,
        "MB" => MEGA,
        "GB" => MEGA * 1024.0,
        "TB" => MEGA * MEGA,
        _ => return None,
    };
    let number: f64 = number.trim().replace(',', ".").parse().ok()?;
    (number.is_finite() && number >= 0.0).then_some(number * bytes / MEGA)
}

/// `9;4;1;45`: tak programy mówią terminalowi, ile ma pokazać na pasku zadań.
fn percent_ordered(order: &str) -> Option<f64> {
    let percent: f64 = order.strip_prefix("9;4;1;")?.parse().ok()?;
    (0.0..=100.0).contains(&percent).then_some(percent / 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Wszystkie kolejne etapy i liczby; to samo dwa razy z rzędu liczy się raz.
    fn story(said: &[u8], piece: usize) -> Vec<(Stage, Option<u32>, Option<f64>)> {
        let (mut reader, mut seen) = (Reader::default(), Vec::new());
        for part in said.chunks(piece) {
            let step = reader.feed(part);
            let now = (step.stage, step.share.map(|share| (share * 100.0).round() as u32), step.all);
            if seen.last() != Some(&now) {
                seen.push(now);
            }
        }
        seen
    }

    fn stages(said: &[u8], piece: usize) -> Vec<Stage> {
        let mut stages: Vec<Stage> = story(said, piece).into_iter().map(|(stage, ..)| stage).collect();
        stages.dedup();
        stages
    }

    const ALL: [Stage; 4] = [Stage::Waiting, Stage::Downloading, Stage::Checking, Stage::Installing];

    /// Zapis z ukrytej konsoli: tak wygląda pasek winget 1.30 po przejściu przez nią (układ wzięty z jego ExecutionProgress.cpp).
    fn console() -> Vec<u8> {
        let mut said = "\x1b[?9001h\x1b[?1004h\x1b[2J\x1b[m\x1b]0;C:\\Program Files\\WindowsApps\\winget.exe\x07\x1b[?25l\x1b]9;4;3;0\x1b\\\x1b[38;2;226;36;26m\x1b[H   - \r   \\ \x1b[m\x1b[H\x1b[K\x1b[120C\x1b]9;4;0;0\x1b\\\x1b[H\x1b[?25h\
            Found \x1b[96mCodex CLI \x1b[m[\x1b[96mOpenAI.Codex\x1b[m] Version 0.180.0\r\nThis application is licensed to you by its owner.\r\nMicrosoft is not responsible for, nor does it grant any licenses to, third-party packages.\r\n\
            Downloading \x1b[94mhttps://github.com/openai/codex/releases/download/rust-v0.180.0/codex.exe.zip\x1b[m\r\n".to_owned();
        for done in [0.0, 3.0, 12.0, 24.0, 36.0, 48.0] {
            let blocks = (done / 48.0 * 30.0) as usize;
            let number = if done < 10.0 { format!("{done:.2}") } else { format!("{done:.1}") };
            said += &format!("\x1b]9;4;1;{}\x1b\\\r  \x1b[48;2;75;12;8m{}{}\x1b[m  {number} MB / 48.0 MB", (done / 48.0 * 100.0) as u32, "█".repeat(blocks), " ".repeat(30 - blocks));
        }
        said += "\x1b]9;4;0;0\x1b\\\r\nSuccessfully verified installer hash\r\nExtracting archive...\r\nSuccessfully extracted archive\r\nStarting package install...\r\nSuccessfully installed\r\n\x1b[?9001l";
        said.into_bytes()
    }

    #[test]
    fn progress_is_read_from_a_console() {
        for piece in [1, 7, 64, 100_000] {
            let seen = stages(&console(), piece);
            assert!(seen == ALL || piece > 7, "{piece}: {seen:?}"); // w dużym kawałku etapy mijają naraz
            assert_eq!(seen.last(), Some(&Stage::Installing), "{piece}");
        }
        let seen = story(&console(), 1);
        let shares: Vec<u32> = seen.iter().filter(|(stage, _, all)| *stage == Stage::Downloading && *all == Some(48.0)).filter_map(|(_, share, _)| *share).collect();
        assert_eq!(shares, [0, 6, 25, 50, 75]);
        assert!(seen.iter().all(|(stage, share, all)| *stage == Stage::Downloading || (share.is_none() && all.is_none())), "{seen:?}");
    }

    /// Starszy winget rysował pasek także wtedy, gdy nikt nie patrzył, i bez kolorów. Od 1.30 do potoku pisze tylko zwykłe wiersze.
    #[test]
    fn progress_is_read_from_a_pipe() {
        let old = "\r   - \r   \\ \r                    \rFound Claude Code [Anthropic.ClaudeCode] Version 2.1.356\r\nDownloading https://downloads.claude.ai/claude.exe\r\n\r  ▒▒▒▒▒▒▒▒▒▒  0 B /  231 MB\r  ███▒▒▒▒▒▒▒  1024 KB /  231 MB\r  █████▒▒▒▒▒  116 MB /  231 MB\r  ██████████   231 MB /  231 MB\r\nSuccessfully verified installer hash\r\nStarting package install...\r\n";
        assert_eq!(stages(old.as_bytes(), 1), ALL);
        assert!(story(old.as_bytes(), 1).contains(&(Stage::Downloading, Some(50), Some(231.0))));
        let new = "Found Claude Code [Anthropic.ClaudeCode] Version 2.1.356\r\nThis application is licensed to you by its owner.\r\nDownloading https://downloads.claude.ai/claude.exe\r\nSuccessfully verified installer hash\r\nStarting package install...\r\n";
        assert_eq!(story(new.as_bytes(), 1), [(Stage::Waiting, None, None), (Stage::Downloading, None, None), (Stage::Installing, None, None)]);
    }

    /// Winget nie ma dziś polskich tekstów, ale to nie one niosą postęp.
    #[test]
    fn progress_does_not_depend_on_the_language() {
        let polish = "Znaleziono Codex CLI [OpenAI.Codex] Wersja 0.180.0\nMicrosoft nie odpowiada za pakiety innych firm ani nie udziela na nie licencji.\nPobieranie https://github.com/x.zip\n\r  ███   1,50 MB / 3,00 MB\r  ██████   3,00 MB / 3,00 MB\nPomyślnie zweryfikowano skrót instalatora\nUruchamianie instalacji pakietu...\n";
        assert_eq!(stages(polish.as_bytes(), 1), ALL);
        assert!(story(polish.as_bytes(), 1).contains(&(Stage::Downloading, Some(50), Some(3.0))));
    }

    #[test]
    fn a_program_that_brings_another_one_downloads_twice() {
        let said = "Downloading https://a/one.exe\n\r  █  1.00 MB / 2.00 MB\r  ██  2.00 MB / 2.00 MB\nSuccessfully verified installer hash\nStarting package install...\n\r  █  40%\r  ██  100%\nSuccessfully installed\nDownloading https://a/two.exe\n\r  █  5.00 MB / 10.0 MB";
        let seen = story(said.as_bytes(), 1);
        assert!(seen.contains(&(Stage::Installing, Some(40), None)), "{seen:?}");
        assert_eq!(seen.last(), Some(&(Stage::Downloading, Some(50), Some(10.0))));
        assert_eq!(stages(said.as_bytes(), 1), [Stage::Waiting, Stage::Downloading, Stage::Checking, Stage::Installing, Stage::Downloading]);
    }

    #[test]
    fn what_cannot_be_read_is_not_guessed() {
        for said in ["", "12.0 M", "███", "12.0 MB / 0 B", "12.0 MB / wiele", "and/or", "-5%", "240%", "NaN MB / 4 MB", "1 z 3", "Release 45% faster"] {
            assert_eq!(progress_in(said), None, "{said}");
        }
        assert_eq!(progress_in("  12.0 MB"), Some(Progress::Bytes(12.0, None)));
        assert_eq!(Step::download(12.0, None), Step { stage: Stage::Downloading, share: None, done: Some(12.0), all: None });
        let mut reader = Reader::default();
        assert_eq!(reader.feed(&[0xFF, 0xFE, 0x1B, b'[', 0x1B, b']', b'9', b';', b'4']), Step::default());
        assert_eq!(reader.feed(&vec![b'x'; 3 * LONGEST]), Step::default());
        assert_eq!(reader.feed(b"See more at https://example.com/a/b and also https://example.com\n"), Step::default());
    }

    #[test]
    fn a_package_is_found_with_and_without_a_link() {
        let home = env::temp_dir().join(format!("dockyard-winget-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let put = |path: &str| {
            let path = home.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, "").unwrap();
            path
        };
        assert_eq!(find_in(&home, "OpenAI.Codex", "codex"), None);
        put(r"Packages\OpenAI.CodexOther_x\codex.exe");
        put(r"Packages\OpenAI.Codex_x\codex-command-runner.exe");
        assert_eq!(find_in(&home, "OpenAI.Codex", "codex"), None);
        let long = put(r"Packages\OpenAI.Codex_x\codex-x86_64-pc-windows-msvc.exe");
        assert_eq!(find_in(&home, "OpenAI.Codex", "codex"), Some(long));
        let link = put(r"Links\codex.exe");
        assert_eq!(find_in(&home, "OpenAI.Codex", "codex"), Some(link));
        fs::remove_dir_all(&home).unwrap();
    }
}
