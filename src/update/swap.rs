//! Podmiana pliku programu. Działającego pliku Windows nie da skasować ani nadpisać, ale pozwala go przemianować,
//! więc stary odchodzi na bok, a nowy staje na jego miejscu. Nazwy są te same co w tools/swap.ps1.

use crate::Reply;
use sha2::{Digest, Sha256};
use std::{
    env, fs, io,
    os::windows::{fs::OpenOptionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION},
    Storage::FileSystem::DELETE,
    System::Threading::CREATE_NO_WINDOW,
};

/// Świeży plik ogląda antywirus i przez chwilę nie daje go ruszyć.
const BUSY: Duration = Duration::from_secs(3);

// Tekst wybieramy w chwili błędu, bo język może się zmienić w czasie działania.
fn damaged() -> &'static str {
    words::pick("Pobrany plik jest uszkodzony, więc nic się nie zmieniło. Spróbuj jeszcze raz.", "The downloaded file is damaged, so nothing has changed. Try again.")
}

/// Miejsce programu na dysku.
pub struct Place {
    exe: PathBuf,
}

impl Place {
    pub fn ours() -> Reply<Self> {
        env::current_exe().map(|exe| Self { exe }).map_err(explain)
    }

    pub fn at(exe: PathBuf) -> Self {
        Self { exe }
    }

    pub fn exe(&self) -> &Path {
        &self.exe
    }

    /// Tu czeka nowy plik: obok, czyli na tym samym dysku. Inaczej niż w tools/swap.ps1, żeby nie weszły sobie w drogę.
    pub fn fresh(&self) -> PathBuf {
        self.exe.with_file_name(format!("{}-nowy.exe", self.stem()))
    }

    fn stem(&self) -> String {
        self.exe.file_stem().unwrap_or_default().to_string_lossy().into_owned()
    }

    /// Początek nazwy odłożonych plików; dalej jest czas i `.exe`.
    fn former(&self) -> String {
        format!("{}-stary-", self.stem())
    }

    /// Pusty nowy plik. Od razu wiadomo, czy w tym folderze wolno zapisywać.
    pub fn create(&self) -> Reply<fs::File> {
        fs::File::create(self.fresh()).map_err(explain)
    }

    pub fn discard(&self) {
        let _ = fs::remove_file(self.fresh());
    }

    /// Czy nowy plik jest dokładnie tym z wydania. `sum` to SHA-256 zapisane szesnastkowo.
    pub fn verify(&self, size: u64, sum: &str) -> Reply<()> {
        let mut file = fs::OpenOptions::new().read(true).write(true).open(self.fresh()).map_err(explain)?;
        file.sync_all().map_err(explain)?; // po braku prądu nazwa bez treści byłaby gorsza niż stary program
        let mut hash = Sha256::new();
        let read = io::copy(&mut file, &mut hash).map_err(explain)?;
        let found: String = hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
        if read == size && found.eq_ignore_ascii_case(sum) { Ok(()) } else { Err(damaged().into()) }
    }

    /// Stawia nowy plik na miejscu działającego i mówi, gdzie leży stary. Po błędzie wszystko jest jak przedtem.
    pub fn swap(&self, time: &str) -> Reply<PathBuf> {
        let old = self.exe.with_file_name(format!("{}{time}.exe", self.former()));
        // Przez chwilę między zmianami nazw programu nie ma, więc na antywirusa czekamy przed nią.
        let free = || fs::OpenOptions::new().access_mode(DELETE.0).open(self.fresh()).map(drop);
        patiently(free).map_err(explain)?;
        patiently(|| fs::rename(&self.exe, &old)).map_err(explain)?;
        if let Err(e) = patiently(|| fs::rename(self.fresh(), &self.exe)) {
            self.restore(&old)?;
            return Err(explain(e));
        }
        Ok(old)
    }

    /// Stary plik wraca na swoje miejsce, także wtedy, gdy stoi tam już nowy.
    pub fn restore(&self, old: &Path) -> Reply<()> {
        let lost = |_| words::say!("Nie udało się przywrócić programu. Jego plik nazywa się teraz {}.", "The program could not be restored. Its file is now called {}.", old.display());
        patiently(|| fs::rename(old, &self.exe)).map_err(lost)
    }

    /// Nowy plik nie działa: odchodzi na bok, a stary wraca.
    pub fn retreat(&self, old: &Path) -> Reply<()> {
        let broken = self.exe.with_file_name(format!("{}0.exe", self.former()));
        patiently(|| fs::rename(&self.exe, &broken)).map_err(explain)?;
        self.restore(old)
    }

    /// Usuwa odłożone pliki i niedokończone pobieranie. Tego, co jeszcze działa, Windows i tak nie skasuje.
    pub fn sweep(&self) {
        self.discard();
        let Some(folder) = self.exe.parent() else { return };
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            if self.is_former(&entry.file_name().to_string_lossy()) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    /// Tylko dokładnie taka nazwa, jaką sami nadajemy, żeby nie ruszyć cudzego pliku.
    fn is_former(&self, name: &str) -> bool {
        let (name, start) = (name.to_lowercase(), self.former().to_lowercase());
        let time = name.strip_prefix(&start).and_then(|rest| rest.strip_suffix(".exe"));
        time.is_some_and(|time| !time.is_empty() && time.bytes().all(|c| c.is_ascii_digit()))
    }
}

/// Uruchamia plik bez okien i sprawdza, czy sam skończył dobrze.
pub fn passes(exe: &Path, args: &[&str], limit: Duration, stop: impl Fn() -> bool) -> io::Result<bool> {
    quiet(exe).args(args).spawn().map(|child| ends_well(child, limit, stop))
}

pub fn quiet(exe: &Path) -> Command {
    let mut command = Command::new(exe);
    command.creation_flags(CREATE_NO_WINDOW.0).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    command
}

fn ends_well(mut child: Child, limit: Duration, stop: impl Fn() -> bool) -> bool {
    let since = Instant::now();
    while since.elapsed() < limit && !stop() {
        match child.try_wait() {
            Ok(None) => thread::sleep(Duration::from_millis(50)),
            Ok(Some(status)) => return status.success(),
            Err(_) => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    false
}

/// Ponawia przez chwilę, bo plik bywa zajęty tylko na moment.
fn patiently(attempt: impl Fn() -> io::Result<()>) -> io::Result<()> {
    let since = Instant::now();
    loop {
        match attempt() {
            Err(e) if e.kind() != io::ErrorKind::NotFound && since.elapsed() < BUSY => thread::sleep(Duration::from_millis(150)),
            result => return result,
        }
    }
}

pub fn explain(e: io::Error) -> String {
    let busy = [ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION].iter().any(|code| e.raw_os_error() == Some(code.0 as i32));
    match e.kind() {
        _ if busy => words::pick("Plik programu jest zajęty przez inną aplikację. Spróbuj za chwilę.", "The program file is in use by another app. Try again in a moment.").into(),
        io::ErrorKind::PermissionDenied => words::pick("Dockyard nie może nic zmienić w swoim folderze. Przenieś go w inne miejsce i spróbuj jeszcze raz.", "Dockyard cannot change anything in its folder. Move it somewhere else and try again.").into(),
        io::ErrorKind::StorageFull => words::pick("Za mało miejsca na dysku.", "Not enough space on the disk.").into(),
        _ => words::say!("Nie udało się podmienić programu: {e}", "The program could not be replaced: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Folder na zwykłe pliki; znika razem ze zmienną.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder = PathBuf::from(env::var("LOCALAPPDATA").unwrap()).join(format!("dockyard-podmiana-{name}-{}", std::process::id()));
            fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }

        /// Program o tej treści i nowy plik obok niego.
        fn place(&self, exe: &str, fresh: &str) -> Place {
            let place = Place { exe: self.0.join("Dockyard.exe") };
            fs::write(&place.exe, exe).unwrap();
            fs::write(place.fresh(), fresh).unwrap();
            place
        }

        fn files(&self) -> Vec<(String, String)> {
            let read = |entry: fs::DirEntry| (entry.file_name().into_string().unwrap(), fs::read_to_string(entry.path()).unwrap_or_default());
            let mut files: Vec<_> = fs::read_dir(&self.0).unwrap().flatten().map(read).collect();
            files.sort();
            files
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            // Windows zwalnia plik chwilę po końcu programu.
            let _ = patiently(|| fs::remove_dir_all(&self.0));
        }
    }

    fn pairs(files: &[(&str, &str)]) -> Vec<(String, String)> {
        files.iter().map(|(name, text)| (name.to_string(), text.to_string())).collect()
    }

    /// Program, który działa, dopóki trzyma się jego wejście.
    fn running(exe: &Path) -> Child {
        fs::copy(Path::new(&env::var("SystemRoot").unwrap()).join(r"System32\cmd.exe"), exe).unwrap();
        let mut command = quiet(exe);
        command.args(["/d", "/q", "/k"]).stdin(Stdio::piped()).spawn().unwrap()
    }

    #[test]
    fn new_file_takes_the_place_of_the_old_one() {
        let folder = Folder::new("zamiana");
        let place = folder.place("stary", "nowy");
        let old = place.swap("20261225100000").unwrap();
        assert_eq!(folder.files(), pairs(&[("Dockyard-stary-20261225100000.exe", "stary"), ("Dockyard.exe", "nowy")]));
        place.restore(&old).unwrap();
        assert_eq!(folder.files(), pairs(&[("Dockyard.exe", "stary")]));
    }

    #[test]
    fn broken_new_file_gives_way_to_the_old_one() {
        let folder = Folder::new("powrot");
        let place = folder.place("stary", "zepsuty");
        let old = place.swap("7").unwrap();
        place.retreat(&old).unwrap();
        assert_eq!(folder.files(), pairs(&[("Dockyard-stary-0.exe", "zepsuty"), ("Dockyard.exe", "stary")]));
        place.sweep();
        assert_eq!(folder.files(), pairs(&[("Dockyard.exe", "stary")]));
    }

    #[test]
    fn half_done_swap_goes_back() {
        let folder = Folder::new("cofniecie");
        let place = folder.place("stary", "nowy");
        place.discard();
        assert!(place.swap("1").is_err());
        assert_eq!(folder.files(), pairs(&[("Dockyard.exe", "stary")]));
    }

    #[test]
    fn busy_file_changes_nothing() {
        let folder = Folder::new("zajety");
        let place = folder.place("stary", "nowy");
        for busy in [place.exe.clone(), place.fresh()] {
            let _held = fs::OpenOptions::new().read(true).share_mode(1).open(busy).unwrap(); // wolno tylko czytać
            assert!(place.swap("1").unwrap_err().contains("zajęty"));
            assert_eq!(folder.files(), pairs(&[("Dockyard-nowy.exe", "nowy"), ("Dockyard.exe", "stary")]));
        }
    }

    #[test]
    fn folder_closed_for_writing_is_told_before_downloading() {
        let folder = Folder::new("zamkniety");
        let place = folder.place("stary", "nowy");
        place.discard();
        let rights = |change: &[&str]| assert!(quiet("icacls.exe".as_ref()).arg(&folder.0).args(change).status().unwrap().success());
        rights(&["/deny", "*S-1-1-0:(WD,AD)"]); // nikt nie doda tu pliku
        let told = place.create().map(drop);
        rights(&["/remove:d", "*S-1-1-0"]);
        assert!(told.unwrap_err().contains("folderze"));
        assert_eq!(folder.files(), pairs(&[("Dockyard.exe", "stary")]));
    }

    #[test]
    fn running_program_can_be_replaced_and_swept_later() {
        let folder = Folder::new("dzialajacy");
        let place = folder.place("", "nowy");
        let mut program = running(&place.exe);
        let old = place.swap("7").unwrap();
        assert_eq!(fs::read_to_string(&place.exe).unwrap(), "nowy");
        place.sweep();
        assert!(old.exists() && program.try_wait().unwrap().is_none());
        drop(program.stdin.take());
        program.wait().unwrap();
        patiently(|| { place.sweep(); if old.exists() { Err(io::ErrorKind::Other.into()) } else { Ok(()) } }).unwrap();
        assert_eq!(folder.files(), pairs(&[("Dockyard.exe", "nowy")]));
    }

    #[test]
    fn sweeps_only_its_own_leftovers() {
        let folder = Folder::new("resztki");
        let place = folder.place("teraz", "urwany");
        let others = ["Dockyard-stary-.exe", "Dockyard-stary-1.txt", "Dockyard-stary-moja.exe", "Inny-stary-1.exe", "notatki.txt"];
        for name in others.iter().chain(&["Dockyard-stary-20261225070600.exe", "dockyard-STARY-2.exe"]) {
            fs::write(folder.0.join(name), "").unwrap();
        }
        place.sweep();
        let left: Vec<_> = folder.files().into_iter().map(|(name, _)| name).filter(|name| name != "Dockyard.exe").collect();
        assert_eq!(left, others);
    }

    #[test]
    fn only_the_file_from_the_release_passes() {
        let folder = Folder::new("suma");
        let place = folder.place("", "abc");
        let sum = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(place.verify(3, sum), Ok(()));
        assert_eq!(place.verify(3, &sum.to_uppercase()), Ok(()));
        assert!(place.verify(4, sum).is_err() && place.verify(3, &sum[1..]).is_err() && place.verify(3, "").is_err());
        fs::write(place.fresh(), "abd").unwrap();
        assert!(place.verify(3, sum).is_err());
    }

    #[test]
    fn new_program_has_to_run_and_agree() {
        let folder = Folder::new("proba");
        let place = folder.place("", "to nie jest program");
        let try_out = |args: &[&str]| passes(&place.fresh(), args, Duration::from_secs(10), || false);
        assert!(try_out(&[]).is_err());
        fs::copy(Path::new(&env::var("SystemRoot").unwrap()).join(r"System32\cmd.exe"), place.fresh()).unwrap();
        assert!(try_out(&["/d", "/c", "exit 0"]).unwrap());
        assert!(!try_out(&["/d", "/c", "exit 1"]).unwrap());
    }

    #[test]
    fn stuck_program_does_not_pass() {
        let folder = Folder::new("zawieszony");
        let exe = folder.0.join("cmd.exe");
        let since = Instant::now();
        assert!(!ends_well(running(&exe), Duration::from_millis(300), || false));
        assert!(!ends_well(running(&exe), Duration::from_secs(60), || true));
        assert!(since.elapsed() < Duration::from_secs(20));
    }

    #[test]
    fn troubles_are_understandable() {
        let told = |code| explain(io::Error::from_raw_os_error(code));
        assert!(told(5).contains("folderze") && told(32).contains("zajęty") && told(112).contains("miejsca"));
    }
}
