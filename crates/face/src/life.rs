//! Żywe tło pigułki, pasa i okienek: Fala, Zorza, Latarnia albo prawdziwa Pogoda.
//!
//! Rysuje w lokalnych współrzędnych prostokąta, pod treścią. Rusza się tylko wtedy, gdy ktoś to widzi i gdy coś się dzieje:
//! Fala tylko przy muzyce, bezchmurny dzień wcale. Fala nie słucha dźwięku, udaje rytm.
//! Liczby są podwójnej dokładności, bo „losowe” rozrzuty w `chance` wychodzą wtedy takie same jak w JavaScripcie.

use crate::sky::Kind;
use canvas::{
    color::Color,
    geom::{pt, rect, Mat, Point, Rect, Size},
    gfx::{pen, Cmd, Paint, Pen, Picture, Shape},
    node::{draw, Id, Node},
    stage::Cx,
    svg::{Path, Seg},
};
use std::{f64::consts::PI, rc::Rc};

/// Co ma tło: cztery malowania.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Painter {
    Wave,
    Aurora,
    Light,
    Weather,
}

impl Painter {
    /// Nazwa z ustawień stylu. Inne (także `none`) nie dają tła.
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "wave" => Painter::Wave,
            "aurora" => Painter::Aurora,
            "light" => Painter::Light,
            "weather" => Painter::Weather,
            _ => return None,
        })
    }
}

/// Niebo do Pogody z kodu Open-Meteo (`skyOf`).
pub fn sky_of(code: i64, day: bool) -> (Kind, bool) {
    let kind = match code {
        c if c >= 95 => Kind::Storm,
        71..=77 | 85 | 86 => Kind::Snow,
        c if c >= 51 => Kind::Rain,
        45 | 48 => Kind::Fog,
        c if c <= 1 => Kind::Clear,
        2 => Kind::Partly,
        _ => Kind::Cloudy,
    };
    (kind, day)
}

/// Odcień i nasycenie koloru akcentu. Fala jest w tym kolorze, a nie zawsze niebieska.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Accent {
    pub hue: f32,
    pub rich: f32,
}

impl Accent {
    /// Z koloru: szary to nasycenie zero, reszta odcień ze składowych.
    pub fn of(color: Color) -> Self {
        let (high, low) = (color.r.max(color.g).max(color.b), color.r.min(color.g).min(color.b));
        let far = high - low;
        if far <= 0.0 {
            return Accent { hue: 210.0, rich: 0.0 };
        }
        let hue = if high == color.r {
            (color.g - color.b) / far
        } else if high == color.g {
            2.0 + (color.b - color.r) / far
        } else {
            4.0 + (color.r - color.g) / far
        };
        Accent { hue: (hue * 60.0 + 360.0) % 360.0, rich: 1.0 }
    }
}

/// Kolor z odcienia (stopnie), nasycenia i jasności w procentach, jak `hsl()` w CSS.
pub fn hsl(hue: f32, sat: f32, light: f32, alpha: f32) -> Color {
    let (h, s, l) = (hue.rem_euclid(360.0) / 360.0, (sat / 100.0).clamp(0.0, 1.0), (light / 100.0).clamp(0.0, 1.0));
    let channel = |n: f32| {
        let k = (n + h * 12.0) % 12.0;
        let a = s * l.min(1.0 - l);
        l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    };
    Color { r: channel(0.0), g: channel(8.0), b: channel(4.0), a: alpha }
}

/// Te same „losowe” liczby za każdym razem, więc nic nie przeskakuje po zmianie rozmiaru.
fn chance(index: usize, salt: f64) -> f64 {
    let value = (index as f64 * 127.1 + salt * 311.7).sin() * 43758.5453;
    value - value.floor()
}

fn loop1(value: f64) -> f64 {
    value - value.floor()
}

/// Czego potrzeba do jednej klatki. Kopiowane do malowania, więc nic nie zależy od stanu programu w chwili rysowania.
#[derive(Clone)]
struct Frame {
    width: f64,
    height: f64,
    time: f64,
    power: f64,
    accent: Accent,
    dark: bool,
    sky: Option<(Kind, bool)>,
    from: f64,
    wide: f64,
    /// Policzona zorza; inne malowania jej nie mają.
    sheet: Option<Picture>,
}

/// Malowanie w lokalnych współrzędnych; nad prostokątem przesuwa je `Mat::shift`.
fn paint(painter: Painter, f: &Frame) -> Vec<Cmd> {
    match painter {
        Painter::Wave => wave(f),
        Painter::Aurora => aurora(f),
        Painter::Light => light(f),
        Painter::Weather => weather(f),
    }
}

fn at(x: f64, y: f64) -> Point {
    pt(x as f32, y as f32)
}

fn area(x: f64, y: f64, w: f64, h: f64) -> Rect {
    rect(x as f32, y as f32, w as f32, h as f32)
}

fn bare(r: Rect) -> Shape {
    Shape::Box(r, [0.0; 4])
}

fn disc(x: f64, y: f64, r: f64) -> Shape {
    Shape::Oval(area(x - r, y - r, 2.0 * r, 2.0 * r))
}

fn solid(shape: Shape, color: Color) -> Cmd {
    Cmd::Fill(shape, Paint::Solid(color))
}

fn poly(points: impl IntoIterator<Item = Point>) -> Shape {
    Shape::Path(Rc::new(Path::new(points.into_iter().enumerate().map(|(i, p)| if i == 0 { Seg::Move(p) } else { Seg::Line(p) }).collect())), Mat::ID)
}

fn rgb_a(r: u8, g: u8, b: u8, a: f64) -> Color {
    Color { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: a as f32 }
}

/// Kolor między dwoma, jak na płótnie w przeglądarce: każda składowa osobno, bez ważenia kryciem.
fn between(a: Color, b: Color, k: f32) -> Color {
    let one = |a: f32, b: f32| a + (b - a) * k;
    Color { r: one(a.r, b.r), g: one(a.g, b.g), b: one(a.b, b.b), a: one(a.a, b.a) }
}

/// Światło gasnące od środka do `round`.
fn radial(x: f64, y: f64, round: f64, stops: Vec<(f32, Color)>) -> Paint {
    Paint::Radial { at: at(x, y), r: Size { w: round as f32, h: round as f32 }, stops }
}

/* ---- Fala ---- */

/// Od najgłębszej: odcień, nasycenie, jasność, krycie, prędkość, długość i o ile niżej leży.
const LAYERS: [(f32, f32, f32, f64, f64, f64, f64); 3] = [(12.0, 62.0, 57.0, 0.3, 1.0, 210.0, 15.0), (-4.0, 80.0, 66.0, 0.3, -0.8, 150.0, 7.0), (-6.0, 100.0, 83.0, 0.24, 1.3, 110.0, 0.0)];

fn wave(f: &Frame) -> Vec<Cmd> {
    let (width, height) = (f.width, f.height);
    let size = (height / 110.0).min(1.0);
    let water = (26.0 + size * 8.0).min(height * if height < 60.0 { 0.3 } else { 0.2 });
    let mut out = Vec::new();
    for (index, &(turn, rich, light, alpha, speed, long, low)) in LAYERS.iter().enumerate() {
        let line = |x: f64| {
            let big = ((x / long) * PI * 1.2 + f.time * speed).sin() * (3.0 + 7.5 * f.power);
            let small = ((x / long) * PI * 2.6 - f.time * speed * 1.7 + index as f64).sin() * (1.5 + 5.0 * f.power);
            height - water + low * size + (big + small) * (0.14 + 0.86 * size)
        };
        let color = |part: f64| hsl(f.accent.hue + turn, rich * f.accent.rich, light, (part * alpha) as f32);
        let top: Vec<Point> = std::iter::once(0.0).chain((1..).map(|i| i as f64 * 6.0).take_while(|x| *x < width + 6.0)).map(|x| at(x, line(x))).collect();
        if index == LAYERS.len() - 1 {
            let ink = hsl(f.accent.hue - 4.0, 100.0 * f.accent.rich, 92.0, (0.5 + 0.3 * f.power) as f32);
            out.push(Cmd::Line(poly(top.iter().copied()), Paint::Solid(ink), Pen { square: true, ..pen(1.2) }));
        }
        let deep = Paint::Linear { from: at(0.0, height - water - 12.0 * size), to: at(0.0, height), stops: vec![(0.0, color(1.0)), (1.0, color(0.12))] };
        out.push(Cmd::Fill(poly(top.into_iter().chain([at(width + 6.0, height), at(0.0, height)])), deep));
    }
    out
}

/* ---- Zorza ---- */

const SHEET: (u32, u32) = (64, 20);

/// Mały obraz zorzy, który rozciągnięty sam się rozmywa. Zależy tylko od czasu i siły.
fn curtain(time: f64, power: f64) -> Picture {
    let (w, h) = SHEET;
    let mut data = vec![0; (w * h * 4) as usize];
    for x in 0..w as usize {
        let far = x as f64;
        let sum = (far * 0.16 + time * 0.5).sin() + (far * 0.07 - time * 0.33).sin() + 0.6 * (far * 0.37 + time * 0.9).sin();
        let part = (sum / 2.6 + 0.46).max(0.0);
        let low = 9.0 + 8.0 * (far * 0.11 + time * 0.4).sin();
        let hue = (172.0 + 88.0 * (0.5 + 0.5 * (far * 0.06 + time * 0.21).sin())) as f32;
        let (high, end) = (hsl(hue, 78.0, 66.0, (part * (0.52 + 0.3 * power)) as f32), hsl(hue + 26.0, 70.0, 56.0, 0.0));
        for y in 0..h as usize {
            let c = between(high, end, ((y as f64 + 0.5) / (low + 6.0)).min(1.0) as f32);
            data[(y * w as usize + x) * 4..][..4].copy_from_slice(&[c.b * c.a, c.g * c.a, c.r * c.a, c.a].map(|v| (v * 255.0 + 0.5) as u8));
        }
    }
    Picture::brief(w, h, data)
}

fn aurora(f: &Frame) -> Vec<Cmd> {
    let Some(picture) = f.sheet.clone() else { return Vec::new() };
    let (w, h) = (SHEET.0 as f32, SHEET.1 as f32);
    let stretch = Mat::scale((f.width as f32 + 16.0) / w, (f.height * 1.25).min(230.0) as f32 / h).then(&Mat::shift(-8.0, 0.0));
    vec![
        Cmd::Push { mat: stretch, clip: None, opacity: 1.0, mask: None },
        Cmd::Picture { picture, to: rect(0.0, 0.0, w, h), round: 0.0, opacity: 1.0, cover: false },
        Cmd::Pop,
    ]
}

/* ---- Latarnia ---- */

fn light(f: &Frame) -> Vec<Cmd> {
    let turn = f.time * 0.95;
    let (side, front) = (turn.cos(), turn.sin().max(0.0).powi(5));
    let low = f.height < 60.0;
    let (x, y) = (f.from - 14.0, if low { f.height / 2.0 } else { f.height - 10.0 });
    let mut out = Vec::new();
    if side > 0.02 {
        let far = f.wide * 1.1 * side;
        let (tilt, open) = (if low { 0.0 } else { -0.2 }, 0.07 + 0.16 * (1.0 - side));
        let alpha = ((0.35 + 0.65 * side) / 4.0) as f32;
        let (core, ring) = (rgb_a(255, 226, 176, 0.4), rgb_a(255, 214, 156, 0.2));
        // Barwa na płótnie zmienia się bez ważenia kryciem, a pędzel waży, więc droga jest rozpisana na kroki.
        let color = |k: f32| if k < 0.35 { between(core, ring, k / 0.35) } else { between(ring, ring.alpha(0.0), (k - 0.35) / 0.65) };
        // Cztery kliny leżą w sobie, więc brzeg snopa jest miękki. Tu każdy pas między ich brzegami maluje się raz, od razu z kryciem
        // tylu klinów, ile się w nim nakłada: cztery blade warstwy zaokrąglałyby się jedna po drugiej i snop miałby widoczne progi.
        const PARTS: [f64; 5] = [1.0, 0.8, 0.58, 0.34, 0.0];
        for (index, pair) in PARTS.windows(2).enumerate() {
            let stops = (0..=20).map(|i| i as f32 / 20.0).map(|k| (k, color(k))).map(|(k, c)| (k, c.alpha(1.0 - (1.0 - c.a * alpha).powi(index as i32 + 1)))).collect();
            let mut segs = Vec::new();
            for (from, to) in [(-pair[0], -pair[1]), (pair[1], pair[0])] {
                let (from, span) = ((tilt + open * from).to_degrees() + 90.0, (open * (to - from)).to_degrees());
                segs.push(Seg::Move(at(x, y)));
                segs.extend(Path::arc(at(x, y), far as f32, from as f32, span as f32).segs.into_iter().map(|seg| if let Seg::Move(p) = seg { Seg::Line(p) } else { seg }));
                segs.push(Seg::Close);
            }
            out.push(Cmd::Fill(Shape::Path(Rc::new(Path::new(segs)), Mat::ID), radial(x, y, far.max(1.0), stops)));
        }
    }
    let round = f.height.min(80.0) * (0.6 + front);
    let glow = rgb_a(255, 232, 190, 0.22 + 0.3 * front);
    out.push(Cmd::Fill(bare(area(x - round, y - round, 2.0 * round, 2.0 * round)), radial(x, y, round, vec![(0.0, glow), (1.0, glow.alpha(0.0))])));
    out
}

/* ---- Pogoda ---- */

/// Ile rzeczy narysuje pętla `index < count`, gdy `count` nie jest całkowite.
fn many(count: f64) -> usize {
    count.ceil() as usize
}

fn heaven(f: &Frame, day: bool) -> Vec<Cmd> {
    let (width, height) = (f.width, f.height);
    let small = height < 60.0;
    let (x, y, round) = (width - if small { 26.0 } else { 60.0 }, if small { height * 0.2 } else { 34.0 }, if small { 90.0 } else { 210.0 });
    let glow = if day { rgb_a(255, 214, 132, 0.34) } else { rgb_a(178, 200, 255, 0.2) };
    let mut out = vec![Cmd::Fill(bare(area(0.0, 0.0, width, height)), radial(x, y, round, vec![(0.0, glow), (1.0, glow.alpha(0.0))]))];
    if day {
        return out;
    }
    for index in 0..many((12.0 + width * height / 6000.0).min(60.0)) {
        let alpha = 0.16 + 0.4 * chance(index, 3.0) * (0.6 + 0.4 * (f.time * (0.5 + chance(index, 4.0)) + index as f64).sin());
        out.push(solid(disc(chance(index, 1.0) * width, chance(index, 2.0) * height, 0.5 + 0.6 * chance(index, 5.0)), rgb_a(230, 238, 255, alpha)));
    }
    out
}

/// Rozmyte pasma chmur albo mgły, które powoli płyną.
fn clouds(f: &Frame, count: usize, alpha: f64, low: f64) -> Vec<Cmd> {
    let (width, height) = (f.width, f.height);
    let small = height < 60.0;
    let ink = if f.dark { rgb_a(212, 224, 240, alpha) } else { rgb_a(120, 138, 164, alpha) };
    (0..count).map(|index| {
        let wide = (90.0 + 130.0 * chance(index, 5.0)) * if small { 0.7 } else { 1.2 };
        let tall = wide * if small { 0.16 } else { 0.26 };
        let span = width + 2.0 * wide;
        let x = loop1(chance(index, 1.0) + f.time * (2.0 + 3.0 * chance(index, 4.0)) / span) * span - wide;
        let y = height * low * (0.4 + chance(index, 2.0));
        let puff = Paint::Radial { at: at(x, y), r: Size { w: wide as f32, h: tall as f32 }, stops: vec![(0.0, ink), (1.0, ink.alpha(0.0))] };
        Cmd::Fill(bare(area(x - wide, y - tall, 2.0 * wide, 2.0 * tall)), puff)
    }).collect()
}

fn snow(f: &Frame) -> Vec<Cmd> {
    let (width, height) = (f.width, f.height);
    let mut out: Vec<Cmd> = (0..many((9.0 + width * height / 5600.0).min(90.0))).map(|index| {
        let round = 0.7 + chance(index, 3.0) * 1.4;
        let x = loop1(chance(index, 1.0) + ((f.time * 0.8 + index as f64).sin() * 7.0 + f.time * 3.0) / width) * width;
        let y = loop1(chance(index, 2.0) + f.time * (0.5 + chance(index, 4.0)) * 15.0 / height.max(70.0)) * (height + 6.0) - 3.0;
        solid(disc(x, y, round), rgb_a(232, 243, 255, 0.2 + 0.26 * (round / 1.4)))
    }).collect();
    let bank = if height < 60.0 { 3.0 } else { 7.0 };
    let edge = (0..).map(|i| i as f64 * 8.0).take_while(|x| *x <= width + 8.0).map(|x| at(x, height - bank * (0.6 + 0.4 * (x * 0.045).sin())));
    out.push(solid(poly(std::iter::once(at(0.0, height)).chain(edge).chain([at(width + 8.0, height)])), rgb_a(232, 243, 255, 0.66)));
    out
}

fn rain(f: &Frame, heavy: bool) -> Vec<Cmd> {
    let (width, height) = (f.width, f.height);
    let long = if height < 60.0 { 7.0 } else { 13.0 };
    (0..many((10.0 + width * height / if heavy { 3600.0 } else { 5200.0 }).min(80.0))).map(|index| {
        let y = loop1(chance(index, 2.0) + f.time * (110.0 + 60.0 * chance(index, 4.0)) / (height + 30.0)) * (height + 30.0) - 15.0;
        let x = chance(index, 1.0) * (width + 20.0) - y * 0.16;
        Cmd::Line(poly([at(x, y), at(x - long * 0.16, y + long)]), Paint::Solid(rgb_a(169, 205, 245, 0.14 + 0.24 * chance(index, 3.0))), pen(1.1))
    }).collect()
}

fn weather(f: &Frame) -> Vec<Cmd> {
    let (kind, day) = f.sky.unwrap_or((Kind::Clear, true));
    let mut out = match kind {
        Kind::Clear => return heaven(f, day),
        Kind::Fog => return clouds(f, 9, 0.2, 0.75),
        Kind::Partly => heaven(f, day),
        _ => Vec::new(),
    };
    out.extend(if kind == Kind::Partly { clouds(f, 4, 0.16, 0.2) } else { clouds(f, 7, 0.2, 0.2) });
    match kind {
        Kind::Snow => out.extend(snow(f)),
        Kind::Rain | Kind::Storm => out.extend(rain(f, kind == Kind::Storm)),
        _ => {}
    }
    // Co dziewięć sekund błysk: rozjaśnia całe tło na moment.
    let flash = if kind == Kind::Storm { (1.0 - loop1(f.time / 9.0) * 14.0).max(0.0) } else { 0.0 };
    if flash > 0.0 {
        out.push(solid(bare(area(0.0, 0.0, f.width, f.height)), rgb_a(223, 233, 255, 0.22 * flash)));
    }
    out
}

/// Stan tła między klatkami. Używa go i pasek, i okienka.
pub struct Life {
    painter: Option<Painter>,
    accent: Accent,
    dark: bool,
    sky: Option<(Kind, bool)>,
    playing: bool,
    shown: bool,
    open: bool,
    /// W sekundach; stoi razem z ruchem.
    time: f64,
    power: f64,
    from: f64,
    wide: f64,
    /// Kiedy był ostatni krok i co ile się idzie. Bez ruchu `None`.
    last: f64,
    pace: Option<f64>,
    /// Zorza z tej chwili, policzona raz: kto rysuje klatkę z innego powodu, dostaje tę samą.
    sheet: Option<(f64, f64, Picture)>,
}

/// Przerwy między klatkami w milisekundach: w otwartym okienku, na pasku i dla ruchu tak powolnego, że go prawie nie widać.
const SWIFT: f64 = 40.0;
const CALM: f64 = 120.0;
const LAZY: f64 = 240.0;

impl Life {
    /// `open`: okienko, na które ktoś patrzy, więc płynniej.
    pub fn new(open: bool) -> Self {
        Life { painter: None, accent: Accent { hue: 210.0, rich: 1.0 }, dark: true, sky: None, playing: false, shown: false, open, time: 20.0, power: 0.0, from: 0.0, wide: 0.0, last: 0.0, pace: None, sheet: None }
    }
    pub fn style(&mut self, name: &str) {
        self.painter = Painter::named(name);
    }
    pub fn accent(&mut self, color: Color, dark: bool) {
        self.accent = Accent::of(color);
        self.dark = dark;
    }
    pub fn show(&mut self, on: bool) {
        self.shown = on;
    }
    pub fn play(&mut self, on: bool) {
        self.playing = on;
    }
    pub fn sky(&mut self, sky: Option<(Kind, bool)>) {
        self.sky = sky;
    }
    pub fn painter(&self) -> Option<Painter> {
        self.painter
    }

    /// Fala stoi, gdy nic nie gra i jest cicho; pogoda, gdy niebo jest bezchmurnym dniem.
    fn still(&self) -> bool {
        match self.painter {
            Some(Painter::Wave) => !self.playing && self.power < 0.01,
            Some(Painter::Weather) => matches!(self.sky, None | Some((Kind::Clear, true))),
            _ => false,
        }
    }

    /// Jak często klatka: `None`, gdy nic się nie rusza.
    fn gap(&self) -> Option<f64> {
        let painter = self.painter?;
        if !self.shown || self.still() {
            return None;
        }
        Some(if self.open {
            SWIFT
        } else if painter == Painter::Aurora || (painter == Painter::Weather && !matches!(self.sky, Some((Kind::Rain | Kind::Storm | Kind::Snow, _)))) {
            LAZY
        } else {
            CALM
        })
    }

    /// Jeden krok ruchu.
    fn step(&mut self, now: f64) {
        let passed = ((now - self.last) / 1000.0).min(0.3);
        self.last = now;
        let goal = if self.playing { 0.45 + 0.33 * (now / 460.0).sin() + 0.22 * (now / 270.0 + 1.0).sin() } else { 0.0 };
        self.power += (goal - self.power) * (passed * if self.playing { 4.0 } else { 2.4 }).min(1.0);
        // W pigułce między klatkami mija więcej czasu, więc wszystko płynie wolniej: krok ma być niewidoczny.
        let speed = if self.painter == Some(Painter::Wave) { 0.35 + 0.65 * (self.power * 2.0).min(1.0) } else { 1.0 };
        self.time += passed * if self.open { 1.0 } else { 0.55 } * speed;
    }

    /// Węzeł tła o rozmiarze `w` na `h`. `span` to lewy brzeg i szerokość tego, co widać z płótna (dla latarni).
    /// Leży pod treścią, a zmienia się co kilkanaście setnych sekundy, więc treść nad nim powinna mieć własną warstwę.
    pub fn node<M: 'static>(&mut self, cx: &mut Cx, id: impl Into<Id>, w: f32, h: f32, span: (f32, f32)) -> Node<M> {
        let now = cx.now;
        let still = cx.still;
        let gap = self.gap().filter(|_| !still);
        let mut moved = self.wide == 0.0;
        if gap != self.pace {
            // Ruch zaczyna się od tej chwili, a nie od ostatniej klatki sprzed postoju.
            (self.pace, self.last) = (gap, now);
        } else if gap.is_some_and(|gap| now - self.last >= gap - 1.0) {
            // Klatki, o które prosi ktoś inny, niczego tu nie przyspieszają.
            self.step(now);
            self.pace = self.gap();
            moved = true;
        }
        if let Some(gap) = self.pace {
            cx.later((self.last + gap - now).max(0.0));
        }
        if moved {
            let (left, seen) = (span.0 as f64, span.1 as f64);
            (self.from, self.wide) = if self.wide > 0.0 { (self.from + (left - self.from) * 0.35, self.wide + (seen - self.wide) * 0.35) } else { (left, seen) };
        }
        let Some(painter) = self.painter else {
            return draw(w, h, |_, _| Vec::new()).id(id);
        };
        if painter != Painter::Aurora {
            self.sheet = None;
        } else if self.sheet.as_ref().is_none_or(|(time, power, _)| (*time, *power) != (self.time, self.power)) {
            self.sheet = Some((self.time, self.power, curtain(self.time, self.power)));
        }
        let frame = Frame {
            width: w as f64, height: h as f64, time: self.time, power: self.power, accent: self.accent, dark: self.dark, sky: self.sky, from: self.from, wide: self.wide,
            sheet: self.sheet.as_ref().map(|sheet| sheet.2.clone()),
        };
        draw(w, h, move |bounds: Rect, _| {
            let mut out = vec![Cmd::Push { mat: Mat::shift(bounds.x, bounds.y), clip: Some((rect(0.0, 0.0, bounds.w, bounds.h), 0.0)), opacity: 1.0, mask: None }];
            out.extend(paint(painter, &Frame { width: bounds.w as f64, height: bounds.h as f64, ..frame.clone() }));
            out.push(Cmd::Pop);
            out
        })
        .id(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas::{gfx::Gfx, stage::{Stage, View}};

    const CHANCES: [f64; 3] = [0.819311730145273, 0.7315787992702099, 0.832774414018786];

    #[test]
    fn a_style_names_its_painter_and_none_gives_nothing() {
        assert_eq!(Painter::named("wave"), Some(Painter::Wave));
        assert_eq!(Painter::named("weather"), Some(Painter::Weather));
        assert_eq!(Painter::named("none"), None);
    }

    #[test]
    fn the_weather_codes_pick_the_sky_like_skyof() {
        assert_eq!(sky_of(0, true), (Kind::Clear, true));
        assert_eq!(sky_of(2, false), (Kind::Partly, false));
        assert_eq!(sky_of(45, true).0, Kind::Fog);
        assert_eq!(sky_of(73, true).0, Kind::Snow);
        assert_eq!(sky_of(63, true).0, Kind::Rain);
        assert_eq!(sky_of(96, true).0, Kind::Storm);
        assert_eq!(sky_of(3, true).0, Kind::Cloudy);
    }

    #[test]
    fn the_accent_keeps_its_hue_and_greys_have_none() {
        let blue = Accent::of(Color { r: 0.55, g: 0.78, b: 1.0, a: 1.0 });
        assert!((blue.hue - 210.0).abs() < 2.0, "{blue:?}");
        assert_eq!(Accent::of(Color { r: 0.5, g: 0.5, b: 0.5, a: 1.0 }).rich, 0.0);
    }

    #[test]
    fn hsl_gives_the_usual_colours() {
        let red = hsl(0.0, 100.0, 50.0, 1.0);
        assert!((red.r - 1.0).abs() < 1e-3 && red.g.abs() < 1e-3 && red.b.abs() < 1e-3, "{red:?}");
        let grey = hsl(200.0, 0.0, 50.0, 1.0);
        assert!((grey.r - 0.5).abs() < 1e-3 && (grey.g - 0.5).abs() < 1e-3);
    }

    #[test]
    fn a_still_background_asks_for_no_frames() {
        let mut life = Life::new(false);
        life.style("weather");
        life.show(true);
        life.sky(Some((Kind::Clear, true)));
        assert_eq!(life.gap(), None);
        life.sky(Some((Kind::Rain, true)));
        assert_eq!(life.gap(), Some(CALM));
        life.style("wave");
        life.play(false);
        assert_eq!(life.gap(), None, "fala bez muzyki stoi");
        life.play(true);
        assert_eq!(life.gap(), Some(CALM));
        life.show(false);
        assert_eq!(life.gap(), None, "niewidoczne nic nie kosztuje");
    }

    #[test]
    fn an_open_window_moves_faster() {
        let mut life = Life::new(true);
        life.style("aurora");
        life.show(true);
        assert_eq!(life.gap(), Some(SWIFT));
    }

    fn frame(time: f64, sky: Kind, day: bool) -> Frame {
        Frame { width: 640.0, height: 40.0, time, power: 0.0, accent: Accent { hue: 210.0, rich: 1.0 }, dark: true, sky: Some((sky, day)), from: 0.0, wide: 640.0, sheet: None }
    }

    #[test]
    fn a_storm_blinks_once_in_nine_seconds() {
        assert!(weather(&frame(0.0, Kind::Storm, true)).len() > weather(&frame(4.0, Kind::Storm, true)).len());
    }

    #[test]
    fn chances_and_counts_are_those_of_javascript() {
        // Policzone tym samym wzorem w JavaScripcie.
        for (index, salt, value) in [(0, 1.0, CHANCES[0]), (7, 2.0, CHANCES[1]), (42, 5.0, CHANCES[2])] {
            assert!((chance(index, salt) - value).abs() < 1e-9, "{index} {salt}: {}", chance(index, salt));
        }
        // 12 + 640 · 40 / 6000 to 16,27, a pętla `index < 16,27` ma siedemnaście obiegów. Pierwsze polecenie to łuna księżyca.
        assert_eq!(heaven(&frame(20.0, Kind::Clear, false), false).len(), 1 + 17);
    }

    #[test]
    fn the_aurora_is_smooth_from_edge_to_edge() {
        let mut f = frame(23.0, Kind::Clear, true);
        f.sheet = Some(curtain(f.time, f.power));
        let shot = Gfx::new().unwrap().picture(Size { w: 640.0, h: 40.0 }, 1.0, &aurora(&f), None).unwrap();
        for y in [0, 12, 25] {
            let line: Vec<i32> = (0..640).map(|x| shot.data[(y * 640 + x) * 4 + 3] as i32).collect();
            assert!(line.iter().max() > line.iter().min(), "coś tu świeci");
            assert!(line.windows(3).all(|w| (w[2] - 2 * w[1] + w[0]).abs() <= 3), "bez szwów między kolumnami: {line:?}");
        }
    }

    struct Strip(Life);

    impl View for Strip {
        type Msg = ();
        fn view(&mut self, cx: &mut Cx) -> Node<()> {
            self.0.node(cx, "life", 640.0, 40.0, (0.0, 640.0))
        }
        fn update(&mut self, _: (), _: &mut Cx) {}
    }

    fn stage(name: &str, change: impl FnOnce(&mut Life)) -> Stage<Strip> {
        let mut life = Life::new(false);
        life.style(name);
        life.show(true);
        change(&mut life);
        Stage::new(Strip(life), Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 640.0, h: 40.0 }, 1.0))
    }

    #[test]
    fn the_wave_dies_away_after_the_music_and_then_sleeps() {
        let mut stage = stage("wave", |life| life.play(true));
        let mut now = 1000.0;
        stage.frame(now);
        while now < 4000.0 {
            now = stage.due().expect("gra, więc płynie");
            stage.frame(now);
        }
        assert!(stage.view.0.power > 0.1);
        stage.view.0.play(false);
        let mut frames = 0;
        while let Some(due) = stage.due() {
            now = due;
            stage.frame(now);
            frames += 1;
            assert!(frames < 60, "zamiera w kilka sekund");
        }
        assert!(stage.view.0.power < 0.01 && frames > 5);
        // Po długiej ciszy muzyka rusza od zwykłego kroku, a nie od skoku o całą przerwę.
        stage.view.0.play(true);
        let time = stage.view.0.time;
        stage.frame(now + 60_000.0);
        assert_eq!((stage.view.0.time, stage.due()), (time, Some(now + 60_120.0)));
    }

    #[test]
    fn a_clear_day_and_turned_off_animations_ask_for_nothing() {
        let mut day = stage("weather", |life| life.sky(Some((Kind::Clear, true))));
        day.frame(1000.0);
        assert_eq!(day.due(), None);
        let mut calm = stage("aurora", |_| {});
        calm.cx.motion.still = true;
        calm.frame(1000.0);
        assert_eq!(calm.due(), None);
        assert!(!calm.root.flat().is_empty(), "stoi, ale ją widać");
    }

    #[test]
    fn frames_of_others_do_not_repaint_the_background() {
        let mut stage = stage("aurora", |_| {});
        stage.frame(1000.0);
        stage.frame(1240.0);
        let before = stage.root.clone();
        stage.frame(1250.0);
        assert!(before == stage.root && stage.due() == Some(1480.0));
        stage.frame(1480.0);
        assert!(before != stage.root);
    }
}
