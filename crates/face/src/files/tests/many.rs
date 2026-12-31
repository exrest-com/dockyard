use super::*;
use std::time::Instant;

const VIEWS: [(bool, InTiles, InColumns); 6] = [
    (false, InTiles::Grid, InColumns::Columns), (false, InTiles::List, InColumns::Columns), (true, InTiles::Grid, InColumns::Icons),
    (true, InTiles::Grid, InColumns::List), (true, InTiles::Grid, InColumns::Columns), (true, InTiles::Grid, InColumns::Gallery),
];

fn with_many(n: usize, (mac, tiles, columns): (bool, InTiles, InColumns)) -> Page {
    let start = Start { options: Options { tiles, columns, ..Options::default() }, ..started(&at("Wideo"), None) };
    open_with(Setup { mac, start, ..Setup::default() }, |disk| {
        disk.find(&at("Archiwum")).unwrap().inside = Some((1..=n).map(|i| file(&format!("skan {i}.jpg"), 1000 + i as u64, 30.0 + i as f64 / 50.0)).collect());
    })
}

#[test]
fn five_thousand_pictures_in_every_view() {
    for kind in VIEWS {
        let mut t = with_many(5000, kind);
        t.go(&at("Archiwum"));
        t.nap(600.0);
        assert!(t.view().entries().len() == 5000 && t.items().len() < 200, "{kind:?} {}", t.items().len());
        assert!(t.disk.images.0 < 250 && t.disk.images.2 <= 4, "{kind:?} {:?}", t.disk.images);
        t.key(keys::END, NONE);
        t.nap(900.0);
        let (main, last) = (t.room().main, t.item("skan 5000.jpg"));
        assert!(main.contains(last.center()) && t.picked() == ["skan 5000.jpg"], "{kind:?} {last:?}");
        // Wyjście z folderu odwołuje obrazki, które jeszcze nie wyszły.
        t.key(keys::HOME, NONE);
        t.stage.frame(t.now);
        let before = t.disk.images.0;
        t.tell(|window, cx| window.go_to(&at("Puste"), None, cx));
        t.nap(500.0);
        assert!(t.disk.images.0 - before <= 40 && t.disk.images.1 == 0, "{kind:?} {}", t.disk.images.0 - before);
        assert_eq!(t.stage.due(), None, "{kind:?}");
    }
}

#[test]
fn twenty_thousand_files_build_only_what_is_seen() {
    for kind in VIEWS {
        let mut t = with_many(20_000, kind);
        t.go(&at("Archiwum"));
        t.nap(1500.0);
        assert!(t.view().entries().len() == 20_000 && t.items().len() < 200, "{kind:?} {}", t.items().len());
        let p = t.room().main.center();
        t.wheel(p, -40.0, NONE);
        t.nap(3000.0);
        assert!(t.items().len() < 200);
        let frames = t.frames;
        t.nap(5000.0);
        assert_eq!((t.stage.due(), t.frames), (None, frames), "{kind:?}: w spoczynku nie ma klatek");
    }
}

/// `cargo test --release -p face --lib -- --ignored --nocapture how_long_a_frame`
#[test]
#[ignore]
fn how_long_a_frame_takes_with_twenty_thousand_files() {
    for kind in VIEWS {
        let mut t = with_many(20_000, kind);
        t.go(&at("Wideo"));
        let start = Instant::now();
        t.go(&at("Archiwum"));
        let opened = start.elapsed();
        t.nap(1000.0);
        let p = t.room().main.center();
        let mut times: Vec<f64> = (0..300).map(|i| {
            if i % 10 == 0 {
                t.stage.pointer(Pointer::Wheel(-3.0, p), t.now);
            }
            t.now += 8.0;
            let start = Instant::now();
            t.stage.frame(t.now);
            start.elapsed().as_secs_f64() * 1000.0
        }).collect();
        times.sort_by(f64::total_cmp);
        println!("{kind:?}: klatka {:.2} ms, 95% {:.2} ms, najdłuższa {:.2} ms; otwarcie z wczytaniem {opened:.0?}", times[150], times[285], times[299]);
    }
}
