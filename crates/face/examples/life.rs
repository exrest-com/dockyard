//! Żywe tła i koszt: `cargo run -p face --example life -- <folder> [nazwa…]` zapisuje wszystkie tła jedno pod drugim, na pasku
//! i w okienku, a liczba w nazwie to milisekundy od początku ruchu. Z `LIFE_BENCH=1` wypisuje, ile milisekund malowania przypada
//! na sekundę ruchu (pigułka 640 × 40, bez zegara). Niczego nie pokazuje na ekranie.

mod desk;

use canvas::{
    color::rgb,
    geom::Size,
    node::{stack, Node},
    stage::{Cx, View},
};
use desk::Desk;
use face::{life::Life, sky::Kind};
use std::time::Instant;

/// Nazwa malowania, niebo i czy gra muzyka.
type Case = (&'static str, Option<(Kind, bool)>, bool);

const CASES: [Case; 13] = [
    ("wave", None, true),
    ("wave", None, false),
    ("aurora", None, false),
    ("light", None, false),
    ("weather", Some((Kind::Clear, true)), false),
    ("weather", Some((Kind::Clear, false)), false),
    ("weather", Some((Kind::Partly, true)), false),
    ("weather", Some((Kind::Partly, false)), false),
    ("weather", Some((Kind::Cloudy, true)), false),
    ("weather", Some((Kind::Fog, true)), false),
    ("weather", Some((Kind::Rain, true)), false),
    ("weather", Some((Kind::Snow, true)), false),
    ("weather", Some((Kind::Storm, true)), false),
];
const GAP: f32 = 8.0;

/// Tła jedno pod drugim, po `across` w wierszu.
struct Strips {
    lives: Vec<Life>,
    size: Size,
    across: usize,
}

impl Strips {
    fn new(open: bool, cases: &[Case], size: Size, across: usize) -> Self {
        let lives = cases.iter().map(|&(name, sky, playing)| {
            let mut life = Life::new(open);
            life.style(name);
            life.accent(rgb(0x4fb0fe), true);
            life.show(true);
            life.play(playing);
            life.sky(sky);
            life
        });
        Strips { lives: lives.collect(), size, across }
    }
    fn whole(&self) -> Size {
        let rows = self.lives.len().div_ceil(self.across) as f32;
        Size { w: self.across as f32 * (self.size.w + GAP) - GAP, h: rows * (self.size.h + GAP) - GAP }
    }
}

impl View for Strips {
    type Msg = ();
    fn view(&mut self, cx: &mut Cx) -> Node<()> {
        let (Size { w, h }, across) = (self.size, self.across);
        // Ciemne tło, bo kolory pogody są jasne i na białym nic nie byłoby widać.
        stack(self.lives.iter_mut().enumerate().map(|(i, life)| life.node(cx, ("life", i), w, h, (0.0, w)).at((i % across) as f32 * (w + GAP), (i / across) as f32 * (h + GAP)))).full().fill(rgb(0x10141c))
    }
    fn update(&mut self, _: (), _: &mut Cx) {}
}

fn main() {
    let desk = Desk::open();
    desk.style("dockyard");
    if std::env::var("LIFE_BENCH").is_ok() {
        bench(&desk);
        return;
    }
    for (name, open, size, across) in [("bar", false, Size { w: 640.0, h: 40.0 }, 1), ("popup", true, Size { w: 360.0, h: 220.0 }, 4)] {
        let view = Strips::new(open, &CASES, size, across);
        let whole = view.whole();
        let mut stage = desk.stage(view, whole, 1.0);
        let mut now = 1000.0_f64;
        stage.frame(now);
        // Drugi moment trafia w błysk burzy.
        for since in [3000.0, if open { 7200.0 } else { 13_000.0 }] {
            while let Some(due) = stage.due().filter(|due| *due <= 1000.0 + since) {
                now = due.max(now);
                stage.frame(now);
            }
            desk.save(&format!("life-{name}-{since}"), &stage);
        }
    }
}

/// Ile malowania na sekundę ruchu: kolejne klatki, jak wyznacza je widok (`due`), przez 10 sekund.
fn bench(desk: &Desk) {
    let size = Size { w: 640.0, h: 40.0 };
    for case in [CASES[0], CASES[2], CASES[3], CASES[10], CASES[11]] {
        let mut stage = desk.stage(Strips::new(false, &[case], size, 1), size, 1.0);
        let (mut now, end) = (1000.0_f64, 11_000.0_f64);
        let (mut frames, mut paint_ms) = (0_u32, 0.0_f64);
        stage.frame(now);
        while let Some(due) = stage.due() {
            now = due.max(now);
            if now > end {
                break;
            }
            stage.frame(now);
            let started = Instant::now();
            let _ = stage.shot();
            paint_ms += started.elapsed().as_secs_f64() * 1000.0;
            frames += 1;
        }
        println!("{} {:?}: {frames} klatek w 10 s, {:.1} ms malowania na sekundę", case.0, case.1, paint_ms / 10.0);
    }
}
