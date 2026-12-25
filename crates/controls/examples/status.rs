//! Wypisuje wszystko, co widać na tym komputerze, i czas odczytu. Niczego nie zmienia.
//! Z liczbą sekund jako argumentem nasłuchuje przez ten czas zmian.

use controls::{audio::Audio, battery, bluetooth, brightness, network, Com};
use std::{fmt::Debug, thread, time::{Duration, Instant}};

fn show<T: Debug>(name: &str, read: impl Fn() -> T) {
    let start = Instant::now();
    let value = read();
    println!("\n== {name} ({} ms)\n{value:#?}", start.elapsed().as_millis());
}

fn main() {
    let _com = Com::new();
    let start = Instant::now();
    let _audio = Audio::start(move |sound| println!("\n== dźwięk ({} ms)\n{sound:#?}", start.elapsed().as_millis()));
    show("sieć", network::read);
    show("Bluetooth", bluetooth::read);
    show("jasność", brightness::read);
    show("bateria", battery::read);

    let seconds = std::env::args().nth(1).and_then(|text| text.parse().ok()).unwrap_or(1);
    let say = move |what: &'static str| move || println!("{:>6} ms: {what}", start.elapsed().as_millis());
    let _watch = (network::watch(say("zmiana sieci")), bluetooth::watch(say("zmiana Bluetooth")));
    thread::sleep(Duration::from_secs(seconds));
}
