//! Katalogi kont jednego programu. Katalog nazywa się kolejną liczbą, a plik `3.trwa` obok mówi, że konto 3 dopiero powstaje albo
//! właśnie znika. Taki plik przeżyje też nagły koniec Dockyard, więc po następnym uruchomieniu wiadomo, co posprzątać.

use std::{
    fs, io,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

/// Program, który przed chwilą się skończył, jeszcze przez moment trzyma swoje pliki.
const PATIENCE: Duration = Duration::from_secs(3);
const MARK: &str = "trwa";

#[derive(Clone, Debug)]
pub struct Homes(PathBuf);

impl Homes {
    pub fn at(root: PathBuf) -> Self {
        Self(root)
    }

    pub fn dir(&self, number: u32) -> PathBuf {
        self.0.join(number.to_string())
    }

    fn mark_of(&self, number: u32) -> PathBuf {
        self.0.join(format!("{number}.{MARK}"))
    }

    /// Gotowe konta, bez tych z plikiem obok.
    pub fn numbers(&self) -> Vec<u32> {
        let (mut whole, begun) = self.read();
        whole.retain(|number| !begun.contains(number));
        whole.sort_unstable();
        whole
    }

    /// Konta, które nie powstały do końca albo nie do końca zniknęły.
    pub fn unfinished(&self) -> Vec<u32> {
        self.read().1
    }

    /// Wszystkie katalogi i wszystkie pliki obok.
    fn read(&self) -> (Vec<u32>, Vec<u32>) {
        let names = fs::read_dir(&self.0).into_iter().flatten().flatten().filter_map(|entry| entry.file_name().into_string().ok());
        let (mut whole, mut begun) = (Vec::new(), Vec::new());
        for name in names {
            match name.split_once('.') {
                None => whole.extend(name.parse::<u32>()),
                Some((number, MARK)) => begun.extend(number.parse::<u32>()),
                Some(_) => {}
            }
        }
        (whole, begun)
    }

    /// Zakłada katalog następnego konta. Dopóki nie zrobi się z nim [`Homes::keep`], nikt go nie zobaczy.
    pub fn begin(&self) -> io::Result<u32> {
        fs::create_dir_all(&self.0)?;
        let (whole, begun) = self.read();
        let number = whole.into_iter().chain(begun).max().unwrap_or(0) + 1;
        self.mark(number)?;
        fs::create_dir(self.dir(number)).inspect_err(|_| drop(self.keep(number)))?;
        Ok(number)
    }

    /// Od teraz konta nie widać, a gdyby Dockyard się skończył, posprząta je następne uruchomienie.
    pub fn mark(&self, number: u32) -> io::Result<()> {
        fs::write(self.mark_of(number), "")
    }

    /// Konto jest gotowe albo jednak zostaje.
    pub fn keep(&self, number: u32) -> io::Result<()> {
        gone(fs::remove_file(self.mark_of(number)))
    }

    /// Usuwa katalog konta, a dopiero po nim plik obok: czego nie da się usunąć teraz, posprząta następne uruchomienie.
    pub fn erase(&self, number: u32) -> io::Result<()> {
        let since = Instant::now();
        while let Err(reason) = gone(fs::remove_dir_all(self.dir(number))) {
            if since.elapsed() > PATIENCE {
                return Err(reason);
            }
            thread::sleep(Duration::from_millis(100));
        }
        self.keep(number)
    }
}

/// Czego już nie ma, tego nie trzeba usuwać.
fn gone(done: io::Result<()>) -> io::Result<()> {
    done.or_else(|reason| if reason.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(reason) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;

    fn homes(name: &str) -> Homes {
        let root = std::env::temp_dir().join(format!("dockyard-konta-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        Homes::at(root)
    }

    #[test]
    fn an_account_is_seen_only_when_it_is_ready() {
        let homes = homes("gotowe");
        assert_eq!((homes.numbers(), homes.unfinished()), (vec![], vec![]));
        assert_eq!(homes.begin().unwrap(), 1);
        assert_eq!((homes.numbers(), homes.unfinished()), (vec![], vec![1]));
        assert_eq!(homes.begin().unwrap(), 2, "dwa logowania naraz nie dostaną jednego katalogu");
        homes.keep(1).unwrap();
        homes.keep(2).unwrap();
        assert_eq!((homes.numbers(), homes.unfinished()), (vec![1, 2], vec![]));
        fs::remove_dir_all(&homes.0).unwrap();
    }

    #[test]
    fn a_number_comes_back_only_after_the_folder_is_gone() {
        let homes = homes("numery");
        for number in 1..=3 {
            assert_eq!(homes.begin().unwrap(), number);
            homes.keep(number).unwrap();
        }
        fs::write(homes.dir(3).join("plik"), "").unwrap();
        homes.mark(3).unwrap();
        assert_eq!((homes.numbers(), homes.begin().unwrap()), (vec![1, 2], 4));
        homes.erase(4).unwrap();
        homes.erase(3).unwrap();
        homes.erase(3).unwrap(); // już go nie ma
        assert!(!homes.dir(3).exists() && homes.unfinished().is_empty());
        assert_eq!(homes.begin().unwrap(), 3);
        fs::remove_dir_all(&homes.0).unwrap();
    }

    #[test]
    fn a_folder_in_use_waits_for_the_next_start() {
        let homes = homes("zajete");
        let number = homes.begin().unwrap();
        // Tak otwarty plik trzyma tylko jego program: nikt inny go nie usunie.
        let held = fs::OpenOptions::new().create(true).truncate(true).write(true).share_mode(0).open(homes.dir(number).join("baza")).unwrap();
        assert!(homes.erase(number).is_err());
        assert_eq!((homes.numbers(), homes.unfinished()), (vec![], vec![number]), "nie wraca na listę jako pół konta");
        drop(held);
        homes.erase(number).unwrap();
        assert!(homes.unfinished().is_empty());
        fs::remove_dir_all(&homes.0).unwrap();
    }

    #[test]
    fn other_files_are_not_accounts() {
        let homes = homes("obce");
        fs::create_dir_all(homes.0.join("notatki")).unwrap();
        fs::create_dir_all(homes.0.join("7.kopia")).unwrap();
        fs::write(homes.0.join("x.trwa"), "").unwrap();
        assert_eq!((homes.numbers(), homes.unfinished(), homes.begin().unwrap()), (vec![], vec![], 1));
        fs::remove_dir_all(&homes.0).unwrap();
    }
}
