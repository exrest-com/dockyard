//! Świeży folder na prawdziwe pliki w testach. Znika razem z testem.

use crate::path;
use std::{fs, sync::atomic::{AtomicU32, Ordering::Relaxed}};

pub struct Temp(pub String);

impl Temp {
    pub fn new(name: &str) -> Self {
        Self::within(std::env::temp_dir(), name)
    }

    /// Obok programu z testami. Folder tymczasowy leży w `AppData`, które Windows zwykle ukrywa, a od tego zależy ocena miejsc.
    pub fn in_sight(name: &str) -> Self {
        Self::within(std::env::current_exe().unwrap().parent().unwrap().into(), name)
    }

    fn within(folder: std::path::PathBuf, name: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let here = folder.join(format!("dockyard-pliki-{}-{}-{name}", std::process::id(), NEXT.fetch_add(1, Relaxed)));
        fs::create_dir_all(&here).unwrap();
        // Folder tymczasowy bywa podany krótką nazwą (`C:\Users\RUNNER~1`), a my oddajemy zawsze długie.
        Temp(path::long(&path::normal(here.to_str().unwrap()).unwrap()))
    }

    pub fn at(&self, name: &str) -> String {
        path::normal(&path::join(&self.0, name)).unwrap()
    }

    pub fn file(&self, name: &str, text: &str) -> String {
        let at = self.at(name);
        fs::create_dir_all(path::raw(&path::parent(&at).unwrap())).unwrap();
        fs::write(path::raw(&at), text).unwrap();
        at
    }

    pub fn folder(&self, name: &str) -> String {
        let at = self.at(name);
        fs::create_dir_all(path::raw(&at)).unwrap();
        at
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(path::raw(&self.0));
    }
}

pub fn read(path: &str) -> String {
    fs::read_to_string(path::raw(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}
