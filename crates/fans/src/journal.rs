//! Lista wentylatorów, które trzymamy ręcznie. Sprzęt pamięta ręczne obroty także po śmierci programu, więc
//! usługa zapisuje je, zanim cokolwiek zmieni, a po awarii oddaje je automatowi na podstawie tego pliku.

use std::{
    collections::BTreeSet,
    fs,
    io::{self, ErrorKind, Write},
    path::PathBuf,
};

#[derive(Default)]
pub struct Journal {
    /// W testach pliku nie ma.
    file: Option<PathBuf>,
    taken: BTreeSet<String>,
}

impl Journal {
    pub fn open(file: PathBuf) -> Self {
        let text = fs::read_to_string(&file).unwrap_or_default();
        Self { file: Some(file), taken: text.lines().filter(|line| !line.is_empty()).map(str::to_owned).collect() }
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
        if self.taken.is_empty() {
            return match fs::remove_file(path) {
                Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            };
        }
        let fresh = path.with_extension("nowe");
        let mut file = fs::File::create(&fresh)?;
        file.write_all(self.taken().join("\n").as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(fresh, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
