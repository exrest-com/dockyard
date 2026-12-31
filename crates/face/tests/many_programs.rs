//! Ile trwa klatka przy setkach programów. Uruchamia się ręcznie, w wersji wydaniowej:
//! `cargo test --release -p face --test many_programs -- --ignored --nocapture`.

use canvas::{
    geom::{pt, Size},
    gfx::{Gfx, Picture},
    stage::{Cx, Key, Pointer, Stage, View},
};
use face::{
    album,
    find::App,
    launchpad::{self, Launchpad},
    popup::Popup,
    search::Search,
    start::Start,
};
use std::{rc::Rc, time::Instant};

const COUNT: usize = 400;

fn apps() -> Vec<App> {
    (0..COUNT).map(|i| App { name: format!("Program numer {i:03} z dość długą nazwą"), target: format!("C:\\{i}.exe"), used: (COUNT - i) as u32 }).collect()
}

struct Clock {
    now: f64,
    times: Vec<f64>,
}

impl Clock {
    fn frames<V: View>(&mut self, stage: &mut Stage<V>, count: usize) {
        for _ in 0..count {
            self.now += 7.0;
            let from = Instant::now();
            stage.frame(self.now);
            self.times.push(from.elapsed().as_secs_f64() * 1000.0);
        }
    }
    fn tell(&mut self, what: &str) {
        self.times.sort_by(f64::total_cmp);
        let middle = self.times[self.times.len() / 2];
        let most = *self.times.last().unwrap();
        println!("{what}: {middle:.2} ms, najwięcej {most:.2} ms");
        self.times.clear();
    }
}

fn stage<V: Popup>(view: V, w: f32, h: f32) -> Stage<V> {
    let mut stage = Stage::new(view, Cx::new(Rc::new(Gfx::new().unwrap()), Size { w, h }, 1.0));
    stage.focus(true, 0.0);
    stage.view.frame().open(None, &mut stage.cx);
    stage.view.opened(&mut stage.cx);
    stage
}

#[test]
#[ignore = "mierzy czas, więc tylko ręcznie"]
fn how_long_a_frame_takes() {
    album::asks(|key| album::put(key, Some(Picture::new(8, 8, vec![255; 256]))));
    let mut clock = Clock { now: 0.0, times: Vec::new() };

    let mut start = stage(Start::new(Rc::new(|_| {})), 796.0, 680.0);
    start.view.apps(apps(), &mut start.cx);
    clock.frames(&mut start, 60);
    clock.tell("Start, otwarcie");
    for _ in 0..20 {
        start.pointer(Pointer::Wheel(-1.0, pt(300.0, 400.0)), clock.now);
        clock.frames(&mut start, 10);
    }
    clock.tell("Start, przewijanie");
    for letter in ["p", "r", "o", "g", " ", "3"] {
        start.key(Key::Typed(letter.into()), clock.now);
        clock.frames(&mut start, 10);
    }
    clock.tell("Start, pisanie");

    let mut search = stage(Search::new(Rc::new(|_| {})), 676.0, 640.0);
    search.view.apps(apps(), &mut search.cx);
    clock.frames(&mut search, 30);
    clock.times.clear();
    for letter in ["p", "r", "o", "g", " ", "3"] {
        search.key(Key::Typed(letter.into()), clock.now);
        clock.frames(&mut search, 10);
    }
    clock.tell("Szukanie, pisanie");

    for (grid, name) in [(launchpad::Grid::default(), "7 na 5"), (launchpad::Grid { icon: None, cols: Some(12), rows: Some(8) }, "12 na 8")] {
        let mut pad = stage(Launchpad::new(Rc::new(|_| {})), 2560.0, 1440.0);
        pad.view.state(Ok(launchpad::State { top: 32.0, bottom: 76.0, grid, ..Default::default() }), &mut pad.cx);
        pad.view.apps(Ok(apps()), &mut pad.cx);
        for app in apps() {
            pad.view.icon(app.target, Some(Picture::new(128, 128, vec![255; 128 * 128 * 4])), &mut pad.cx);
        }
        clock.frames(&mut pad, 60);
        clock.tell(&format!("Launchpad {name}, otwarcie"));
        for _ in 0..3 {
            clock.now += 700.0;
            pad.pointer(Pointer::Wheel(-1.0, pt(1280.0, 700.0)), clock.now);
            clock.frames(&mut pad, 80);
        }
        clock.tell(&format!("Launchpad {name}, zmiana strony"));
        for letter in ["p", "r", "o", "g", " ", "3"] {
            pad.key(Key::Typed(letter.into()), clock.now);
            clock.frames(&mut pad, 10);
        }
        clock.tell(&format!("Launchpad {name}, pisanie"));
    }
}
