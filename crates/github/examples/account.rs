//! Czyta prawdziwe konto i wypisuje same liczby oraz czasy: `cargo run -p github --example account`.
use github::{now, Ask, Gh, Watch};
use std::{sync::Arc, time::Instant};

fn main() {
    let gh: Arc<dyn Ask> = Arc::new(Gh::find().unwrap());
    let mut watch = Watch::new(gh.clone(), now());
    for _ in 0..2 {
        let since = Instant::now();
        let (seen, _) = watch.pulse(&now()).unwrap();
        println!("{} ms: repozytoria {}, właściciele {}, zmiany {}", since.elapsed().as_millis(), seen.repos.len(), seen.owners.len(), seen.changes.len());
        for change in seen.changes.iter().take(6) {
            println!("  {:?} x{} {} {}", change.kind, change.count, change.repo, change.when);
        }
        // Opcjonalny plik na całe dane, do obejrzenia okienka poza programem.
        if let Some(file) = std::env::args().nth(1) {
            std::fs::write(file, serde_json::to_vec(&seen).unwrap()).unwrap();
        }
        if let Some(repo) = seen.repos.first() {
            let since = Instant::now();
            let near = github::view(&*gh, &repo.name).unwrap();
            if let Some(file) = std::env::args().nth(2) {
                std::fs::write(file, serde_json::to_vec(&near).unwrap()).unwrap();
            }
            println!("  z bliska {} ms: PR {}, zmiany {}, testy {:?}", since.elapsed().as_millis(), near.pulls.len(), near.changes.len(), near.ci);
        }
    }
}
