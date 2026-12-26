//! Lista wentylatorów, które trzymamy ręcznie. Sprzęt pamięta ręczne obroty także po śmierci programu, więc
//! usługa zapisuje je, zanim cokolwiek zmieni, a po awarii oddaje je automatowi na podstawie tego pliku.

use std::{
    collections::BTreeSet,
    fs,
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

#[derive(Default)]
pub struct Journal {
    /// W testach pliku nie ma.
    file: Option<PathBuf>,
    taken: BTreeSet<String>,
}

impl Journal {
    pub fn open(file: PathBuf) -> Self {
        let text = fetch(&file);
        let text = String::from_utf8_lossy(&text);
        Self { taken: text.lines().filter(|line| !line.is_empty()).map(str::to_owned).collect(), file: Some(file) }
    }

    pub fn taken(&self) -> Vec<String> {
        self.taken.iter().cloned().collect()
    }

    pub fn is_empty(&self) -> bool {
        self.taken.is_empty()
    }

    pub fn holds(&self, fan: &str) -> bool {
        self.taken.contains(fan)
    }

    /// Dopiero gdy to się uda, wolno ruszyć wentylator.
    pub fn take(&mut self, fan: &str) -> io::Result<()> {
        if self.taken.insert(fan.to_owned()) {
            self.save().inspect_err(|_| {
                self.taken.remove(fan);
            })?;
        }
        Ok(())
    }

    /// Nieudany zapis nie szkodzi: po awarii oddamy wentylator jeszcze raz.
    pub fn give_back(&mut self, fan: &str) {
        if self.taken.remove(fan) {
            let _ = self.save();
        }
    }

    fn save(&self) -> io::Result<()> {
        let Some(path) = &self.file else { return Ok(()) };
        store(path, (!self.taken.is_empty()).then(|| self.taken().join("\n").into_bytes()))
    }
}

/// Antywirus potrafi na chwilę zablokować plik, a brak treści znaczyłby, że niczego nie trzymamy.
pub(crate) fn fetch(path: &Path) -> Vec<u8> {
    for _ in 0..20 {
        match fs::read(path) {
            Ok(text) => return text,
            Err(e) if e.kind() == ErrorKind::NotFound => break,
            Err(_) => thread::sleep(Duration::from_millis(100)),
        }
    }
    Vec::new()
}

/// Podmienia plik w całości, więc awaria w połowie zapisu niczego nie psuje. Bez treści go usuwa.
pub(crate) fn store(path: &Path, text: Option<Vec<u8>>) -> io::Result<()> {
    let Some(text) = text else {
        return match fs::remove_file(path) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    };
    let fresh = path.with_extension("nowe"); // bez tłumaczenia
    let mut file = fs::File::create(&fresh)?;
    file.write_all(&text)?;
    file.sync_all()?;
    drop(file);
    fs::rename(fresh, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_for_a_file_someone_is_checking() {
        use std::os::windows::fs::OpenOptionsExt;
        let path = std::env::temp_dir().join(format!("dockyard-fans-{}-zajety.txt", std::process::id()));
        fs::write(&path, "a/0").unwrap();
        let busy = fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
        let later = thread::spawn(move || {
            thread::sleep(Duration::from_millis(250));
            drop(busy);
        });
        assert_eq!(Journal::open(path.clone()).taken(), ["a/0"]);
        later.join().unwrap();
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn remembers_through_a_crash() {
        let path = std::env::temp_dir().join(format!("dockyard-fans-{}.txt", std::process::id()));
        let mut journal = Journal::open(path.clone());
        assert!(journal.taken().is_empty());
        journal.take("a/0").unwrap();
        journal.take("a/1").unwrap();
        assert_eq!(Journal::open(path.clone()).taken(), ["a/0", "a/1"]);
        journal.give_back("a/0");
        journal.give_back("a/1");
        assert!(!path.exists());
        let mut nowhere = Journal::open(path.join("nie ma").join("plik"));
        assert!(nowhere.take("a/0").is_err() && nowhere.taken().is_empty());
    }
}
