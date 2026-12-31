//! Rysunki ikon. Zapis jest ten sam co w plikach SVG, ale tylko tyle, ile jest w naszych ikonach: ścieżki, koła, prostokąty,
//! linie i grupy z klasami. Czyta wyłącznie rysunki wpisane w program, więc pomija to, czego nie zna.

use crate::{
    color::Color,
    geom::{pt, rect, Mat, Point, Rect},
};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Seg {
    Move(Point),
    Line(Point),
    Curve(Point, Point, Point),
    Close,
}

/// Gotowa ścieżka. `id` rozpoznaje ją bez porównywania punktów.
#[derive(Debug, Default)]
pub struct Path {
    pub id: u64,
    pub segs: Vec<Seg>,
    pub bounds: Rect,
    /// Części, które leżą na sobie, wycinają się nawzajem.
    pub even: bool,
}

impl PartialEq for Path {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Path {
    pub fn new(segs: Vec<Seg>) -> Self {
        let mut id = 0xcbf29ce484222325u64;
        let mut mix = |bits: u32| id = (id ^ bits as u64).wrapping_mul(0x100000001b3);
        let (mut low, mut high) = (pt(f32::MAX, f32::MAX), pt(f32::MIN, f32::MIN));
        let mut take = |p: &Point| {
            mix(p.x.to_bits());
            mix(p.y.to_bits());
            low = pt(low.x.min(p.x), low.y.min(p.y));
            high = pt(high.x.max(p.x), high.y.max(p.y));
        };
        for seg in &segs {
            match seg {
                Seg::Move(p) | Seg::Line(p) => take(p),
                Seg::Curve(a, b, c) => [a, b, c].into_iter().for_each(&mut take),
                Seg::Close => {}
            }
        }
        for seg in &segs {
            id = (id ^ (std::mem::discriminant(seg) == std::mem::discriminant(&Seg::Move(pt(0.0, 0.0)))) as u64 ^ ((*seg == Seg::Close) as u64) << 1).wrapping_mul(0x100000001b3);
        }
        let bounds = if low.x <= high.x { rect(low.x, low.y, high.x - low.x, high.y - low.y) } else { Rect::default() };
        Path { id, segs, bounds, even: false }
    }
    /// Początek ścieżki, tak długi jak podana część całości: linia, która się rysuje.
    pub fn head(&self, part: f32) -> Self {
        if part >= 1.0 {
            return Path { id: self.id, segs: self.segs.clone(), ..*self };
        }
        let mix = |a: Point, b: Point, t: f32| pt(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
        let far = |a: Point, b: Point| (b.x - a.x).hypot(b.y - a.y);
        let curve = |p: Point, a: Point, b: Point, c: Point, t: f32| {
            let (q, r, s) = (mix(p, a, t), mix(a, b, t), mix(b, c, t));
            let (u, v) = (mix(q, r, t), mix(r, s, t));
            (q, u, mix(u, v, t))
        };
        const STEPS: usize = 12;
        let (mut at, mut start) = (pt(0.0, 0.0), pt(0.0, 0.0));
        let mut lengths = Vec::with_capacity(self.segs.len());
        for seg in &self.segs {
            lengths.push(match seg {
                Seg::Move(p) => {
                    (at, start) = (*p, *p);
                    0.0
                }
                Seg::Line(p) => far(std::mem::replace(&mut at, *p), *p),
                Seg::Close => far(std::mem::replace(&mut at, start), start),
                Seg::Curve(a, b, c) => {
                    let from = std::mem::replace(&mut at, *c);
                    let dots: Vec<Point> = (0..=STEPS).map(|i| curve(from, *a, *b, *c, i as f32 / STEPS as f32).2).collect();
                    dots.windows(2).map(|w| far(w[0], w[1])).sum()
                }
            });
        }
        let mut left = lengths.iter().sum::<f32>() * part.max(0.0);
        let mut segs = Vec::new();
        (at, start) = (pt(0.0, 0.0), pt(0.0, 0.0));
        for (seg, long) in self.segs.iter().zip(lengths) {
            if let Seg::Move(p) = seg {
                (at, start) = (*p, *p);
                segs.push(*seg);
                continue;
            }
            if left <= 0.0 {
                break;
            }
            let t = if long > 0.0 { (left / long).min(1.0) } else { 1.0 };
            left -= long;
            match seg {
                Seg::Line(p) => segs.push(Seg::Line(mix(at, *p, t))),
                Seg::Close if t >= 1.0 => segs.push(Seg::Close),
                Seg::Close => segs.push(Seg::Line(mix(at, start, t))),
                Seg::Curve(a, b, c) => {
                    let (q, u, end) = curve(at, *a, *b, *c, t);
                    segs.push(Seg::Curve(q, u, end));
                }
                Seg::Move(_) => {}
            }
            at = match seg {
                Seg::Line(p) | Seg::Curve(.., p) => *p,
                _ => start,
            };
        }
        Path::new(segs)
    }
    /// Najmniejszy prostokąt wokół samej linii, jak `fill-box` w CSS. `bounds` obejmuje też uchwyty krzywych, więc bywa większy.
    pub fn tight(&self) -> Rect {
        let (mut low, mut high, mut at) = (pt(f32::MAX, f32::MAX), pt(f32::MIN, f32::MIN), pt(0.0, 0.0));
        let mut take = |p: Point| (low, high) = (pt(low.x.min(p.x), low.y.min(p.y)), pt(high.x.max(p.x), high.y.max(p.y)));
        for seg in &self.segs {
            match *seg {
                Seg::Move(p) | Seg::Line(p) => at = p,
                Seg::Curve(a, b, c) => {
                    let on = |p: f32, a: f32, b: f32, c: f32, t: f32| {
                        let r = 1.0 - t;
                        r * r * r * p + 3.0 * r * r * t * a + 3.0 * r * t * t * b + t * t * t * c
                    };
                    // Skrajne punkty są tam, gdzie krzywa zawraca.
                    let turns = |p: f32, a: f32, b: f32, c: f32| {
                        let (k, l, m) = (c - 3.0 * b + 3.0 * a - p, 2.0 * (b - 2.0 * a + p), a - p);
                        let root = (l * l - 4.0 * k * m).max(0.0).sqrt();
                        if k.abs() < 1e-5 { [-m / l, -1.0] } else { [(-l + root) / (2.0 * k), (-l - root) / (2.0 * k)] }
                    };
                    for t in turns(at.x, a.x, b.x, c.x).into_iter().chain(turns(at.y, a.y, b.y, c.y)).filter(|t| *t > 0.0 && *t < 1.0) {
                        take(pt(on(at.x, a.x, b.x, c.x, t), on(at.y, a.y, b.y, c.y, t)));
                    }
                    at = c;
                }
                Seg::Close => continue,
            }
            take(at);
        }
        if low.x <= high.x { rect(low.x, low.y, high.x - low.x, high.y - low.y) } else { Rect::default() }
    }
    /// Druga ścieżka wycięta z pierwszej.
    pub fn without(self, hole: Path) -> Self {
        let mut segs = self.segs;
        segs.extend(hole.segs);
        let whole = Path::new(segs);
        Path { id: whole.id ^ 1, even: true, ..whole }
    }
    pub fn read(text: &str) -> Self {
        Path::new(read_path(text))
    }
    pub fn oval(r: Rect) -> Self {
        const K: f32 = 0.552_284_8;
        let (c, rx, ry) = (r.center(), r.w / 2.0, r.h / 2.0);
        let at = |x: f32, y: f32| pt(c.x + x * rx, c.y + y * ry);
        Path::new(vec![
            Seg::Move(at(1.0, 0.0)),
            Seg::Curve(at(1.0, K), at(K, 1.0), at(0.0, 1.0)),
            Seg::Curve(at(-K, 1.0), at(-1.0, K), at(-1.0, 0.0)),
            Seg::Curve(at(-1.0, -K), at(-K, -1.0), at(0.0, -1.0)),
            Seg::Curve(at(K, -1.0), at(1.0, -K), at(1.0, 0.0)),
            Seg::Close,
        ])
    }
    /// Łuk koła od `from` o `sweep` stopni, zero jest u góry i dalej zgodnie z zegarem.
    pub fn arc(c: Point, radius: f32, from: f32, sweep: f32) -> Self {
        let sweep = sweep.clamp(-360.0, 360.0);
        let steps = (sweep.abs() / 90.0).ceil().max(1.0) as usize;
        let step = (sweep / steps as f32).to_radians();
        let k = 4.0 / 3.0 * (step / 4.0).tan() * radius;
        let at = |a: f32| (pt(c.x + radius * a.cos(), c.y + radius * a.sin()), pt(-a.sin(), a.cos()));
        let mut a = (from - 90.0).to_radians();
        let mut segs = vec![Seg::Move(at(a).0)];
        for _ in 0..steps {
            let ((p, d), (q, e)) = (at(a), at(a + step));
            segs.push(Seg::Curve(pt(p.x + d.x * k, p.y + d.y * k), pt(q.x - e.x * k, q.y - e.y * k), q));
            a += step;
        }
        Path::new(segs)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ink {
    /// Kolor napisu, jak `currentColor`.
    Current,
    Color(Color),
    None,
}

#[derive(Debug)]
pub struct Drawn {
    /// Klasy elementu i grup, w których leży; po nich porusza się części ikony.
    pub class: Vec<String>,
    pub path: Rc<Path>,
    pub mat: Mat,
    pub fill: Option<Ink>,
    pub line: Option<Ink>,
    pub width: Option<f32>,
    pub opacity: f32,
    pub square: bool,
}

#[derive(Debug, Default)]
pub struct Icon {
    pub id: u64,
    pub view: Rect,
    pub parts: Vec<Drawn>,
}

impl PartialEq for Icon {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

thread_local! {
    static KNOWN: RefCell<HashMap<u64, Rc<Icon>>> = RefCell::default();
}

/// Czyta rysunek i pamięta go, bo ikony wracają w każdej klatce.
pub fn icon(text: &str) -> Rc<Icon> {
    let id = crate::hash(text.as_bytes());
    KNOWN.with_borrow_mut(|known| known.entry(id).or_insert_with(|| Rc::new(Icon { id, ..read(text) })).clone())
}

#[derive(Clone, Default)]
struct Group {
    tag: String,
    class: Vec<String>,
    mat: Mat,
    fill: Option<Ink>,
    line: Option<Ink>,
    width: Option<f32>,
    opacity: f32,
    square: bool,
}

fn read(text: &str) -> Icon {
    let mut icon = Icon { view: rect(0.0, 0.0, 20.0, 20.0), ..Icon::default() };
    let mut open = vec![Group { opacity: 1.0, ..Group::default() }];
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        rest = &rest[start + 1..];
        let end = rest.find('>').unwrap_or(rest.len());
        let (tag, tail) = (&rest[..end], &rest[(end + 1).min(rest.len())..]);
        rest = tail;
        if let Some(name) = tag.strip_prefix('/') {
            if open.len() > 1 && open.last().is_some_and(|g| g.tag == name.trim()) {
                open.pop();
            }
            continue;
        }
        let closed = tag.ends_with('/');
        let (name, given) = attributes(tag.trim_end_matches('/'));
        let get = |key: &str| given.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
        let num = |key: &str| get(key).and_then(|v| v.trim().parse::<f32>().ok()).unwrap_or(0.0);
        let mut now = open.last().unwrap().clone();
        now.tag = name.to_owned();
        now.class.extend(get("class").unwrap_or("").split_whitespace().map(str::to_owned));
        if let Some(ink) = get("fill").and_then(ink) {
            now.fill = Some(ink);
        }
        if let Some(ink) = get("stroke").and_then(ink) {
            now.line = Some(ink);
        }
        if let Some(width) = get("stroke-width").and_then(|v| v.parse().ok()) {
            now.width = Some(width);
        }
        if let Some(part) = get("opacity").and_then(|v| v.parse::<f32>().ok()) {
            now.opacity *= part;
        }
        now.square |= get("stroke-linecap") == Some("butt");
        if let Some(mat) = get("transform") {
            now.mat = transform(mat).then(&now.mat);
        }
        let path = match name {
            "svg" => {
                let v = numbers(get("viewBox").unwrap_or(""));
                if let [x, y, w, h] = v[..] {
                    icon.view = rect(x, y, w, h);
                }
                None
            }
            "path" => get("d").map(Path::read),
            "circle" => Some(Path::oval(rect(num("cx") - num("r"), num("cy") - num("r"), 2.0 * num("r"), 2.0 * num("r")))),
            "ellipse" => Some(Path::oval(rect(num("cx") - num("rx"), num("cy") - num("ry"), 2.0 * num("rx"), 2.0 * num("ry")))),
            "line" => Some(Path::new(vec![Seg::Move(pt(num("x1"), num("y1"))), Seg::Line(pt(num("x2"), num("y2")))])),
            "rect" => {
                let round = get("rx").or(get("ry")).and_then(|v| v.parse().ok()).unwrap_or(0.0);
                Some(rounded(rect(num("x"), num("y"), num("width"), num("height")), round))
            }
            "polyline" | "polygon" => {
                let v = numbers(get("points").unwrap_or(""));
                let mut segs: Vec<Seg> = v.chunks_exact(2).enumerate().map(|(i, p)| if i == 0 { Seg::Move(pt(p[0], p[1])) } else { Seg::Line(pt(p[0], p[1])) }).collect();
                if name == "polygon" {
                    segs.push(Seg::Close);
                }
                Some(Path::new(segs))
            }
            _ => None,
        };
        if let Some(path) = path {
            let Group { class, mat, fill, line, width, opacity, square, .. } = now.clone();
            icon.parts.push(Drawn { class, path: Rc::new(path), mat, fill, line, width, opacity, square });
        }
        if !closed {
            open.push(now);
        }
    }
    icon
}

/// Prostokąt o zaokrąglonych rogach jako ścieżka.
pub fn rounded(r: Rect, radius: f32) -> Path {
    let q = radius.min(r.w / 2.0).min(r.h / 2.0);
    if q <= 0.0 {
        return Path::new(vec![Seg::Move(pt(r.x, r.y)), Seg::Line(pt(r.right(), r.y)), Seg::Line(pt(r.right(), r.bottom())), Seg::Line(pt(r.x, r.bottom())), Seg::Close]);
    }
    let k = q * (1.0 - 0.552_284_8);
    let (x, y, right, bottom) = (r.x, r.y, r.right(), r.bottom());
    Path::new(vec![
        Seg::Move(pt(x + q, y)),
        Seg::Line(pt(right - q, y)),
        Seg::Curve(pt(right - k, y), pt(right, y + k), pt(right, y + q)),
        Seg::Line(pt(right, bottom - q)),
        Seg::Curve(pt(right, bottom - k), pt(right - k, bottom), pt(right - q, bottom)),
        Seg::Line(pt(x + q, bottom)),
        Seg::Curve(pt(x + k, bottom), pt(x, bottom - k), pt(x, bottom - q)),
        Seg::Line(pt(x, y + q)),
        Seg::Curve(pt(x, y + k), pt(x + k, y), pt(x + q, y)),
        Seg::Close,
    ])
}

fn attributes(tag: &str) -> (&str, Vec<(&str, &str)>) {
    let tag = tag.trim();
    let (name, mut rest) = tag.split_once(char::is_whitespace).unwrap_or((tag, ""));
    let mut list = Vec::new();
    while let Some((key, tail)) = rest.split_once('=') {
        let tail = tail.trim_start();
        let Some(quote) = tail.chars().next().filter(|c| matches!(c, '"' | '\'')) else { break };
        let Some(end) = tail[1..].find(quote) else { break };
        let key = key.split_whitespace().last().unwrap_or("");
        list.push((key, &tail[1..1 + end]));
        rest = &tail[end + 2..];
    }
    (name, list)
}

fn ink(text: &str) -> Option<Ink> {
    match text {
        "none" => Some(Ink::None),
        "currentColor" => Some(Ink::Current),
        other => Color::parse(other).map(Ink::Color),
    }
}

/// `rotate(a x y)`, `translate(x y)` i `scale(x y)`, także po kilka.
fn transform(text: &str) -> Mat {
    let mut all = Mat::ID;
    for part in text.split(')') {
        let Some((name, given)) = part.split_once('(') else { continue };
        let v = numbers(given);
        let get = |i: usize| v.get(i).copied();
        let one = match name.trim().trim_start_matches(',').trim() {
            "rotate" => Mat::turn(get(0).unwrap_or(0.0)).around(pt(get(1).unwrap_or(0.0), get(2).unwrap_or(0.0))),
            "translate" => Mat::shift(get(0).unwrap_or(0.0), get(1).unwrap_or(0.0)),
            "scale" => Mat::scale(get(0).unwrap_or(1.0), get(1).or(get(0)).unwrap_or(1.0)),
            _ => Mat::ID,
        };
        all = one.then(&all);
    }
    all
}

fn numbers(text: &str) -> Vec<f32> {
    let mut read = Numbers { text: text.as_bytes(), at: 0 };
    std::iter::from_fn(|| read.next()).collect()
}

struct Numbers<'a> {
    text: &'a [u8],
    at: usize,
}

impl Numbers<'_> {
    fn skip(&mut self) {
        while self.text.get(self.at).is_some_and(|c| c.is_ascii_whitespace() || *c == b',') {
            self.at += 1;
        }
    }
    fn letter(&mut self) -> Option<u8> {
        self.skip();
        let c = *self.text.get(self.at)?;
        c.is_ascii_alphabetic().then(|| {
            self.at += 1;
            c
        })
    }
    /// Znacznik łuku to jedna cyfra, a po niej może od razu stać następna liczba.
    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let c = *self.text.get(self.at)?;
        self.at += 1;
        Some(c == b'1')
    }
    fn next(&mut self) -> Option<f32> {
        self.skip();
        let start = self.at;
        let (mut dot, mut power) = (false, false);
        while let Some(&c) = self.text.get(self.at) {
            let first = self.at == start || matches!(self.text[self.at - 1], b'e' | b'E');
            match c {
                b'0'..=b'9' => {}
                b'-' | b'+' if first => {}
                b'.' if !dot && !power => dot = true,
                b'e' | b'E' if !power && self.at > start => power = true,
                _ => break,
            }
            self.at += 1;
        }
        std::str::from_utf8(&self.text[start..self.at]).ok()?.parse().ok()
    }
}

fn read_path(text: &str) -> Vec<Seg> {
    let mut read = Numbers { text: text.as_bytes(), at: 0 };
    let mut segs = Vec::new();
    let (mut at, mut start, mut hand) = (pt(0.0, 0.0), pt(0.0, 0.0), None::<(Point, bool)>);
    let mut order = 0u8;
    loop {
        match read.letter() {
            Some(c) => order = c,
            None if read.at >= read.text.len() => break,
            None => {}
        }
        let near = order.is_ascii_lowercase();
        let base = if near { at } else { pt(0.0, 0.0) };
        let point = |read: &mut Numbers| Some(pt(base.x + read.next()?, base.y + read.next()?));
        let here = at;
        let mirror = |cubic: bool| match hand {
            Some((h, kind)) if kind == cubic => pt(2.0 * here.x - h.x, 2.0 * here.y - h.y),
            _ => here,
        };
        let mut held = None;
        let done = (|| {
            match order.to_ascii_uppercase() {
                b'M' => {
                    at = point(&mut read)?;
                    start = at;
                    segs.push(Seg::Move(at));
                    order = if near { b'l' } else { b'L' }; // dalsze pary to już linie
                }
                b'L' => {
                    at = point(&mut read)?;
                    segs.push(Seg::Line(at));
                }
                b'H' => {
                    at.x = base.x + read.next()?;
                    segs.push(Seg::Line(at));
                }
                b'V' => {
                    at.y = base.y + read.next()?;
                    segs.push(Seg::Line(at));
                }
                b'C' | b'S' => {
                    let a = if order.eq_ignore_ascii_case(&b'C') { point(&mut read)? } else { mirror(true) };
                    let (b, to) = (point(&mut read)?, point(&mut read)?);
                    segs.push(Seg::Curve(a, b, to));
                    (at, held) = (to, Some((b, true)));
                }
                b'Q' | b'T' => {
                    let q = if order.eq_ignore_ascii_case(&b'Q') { point(&mut read)? } else { mirror(false) };
                    let to = point(&mut read)?;
                    let third = |p: Point| pt(p.x + (q.x - p.x) * 2.0 / 3.0, p.y + (q.y - p.y) * 2.0 / 3.0);
                    segs.push(Seg::Curve(third(at), third(to), to));
                    (at, held) = (to, Some((q, false)));
                }
                b'A' => {
                    let (rx, ry, tilt) = (read.next()?, read.next()?, read.next()?);
                    let (large, sweep) = (read.flag()?, read.flag()?);
                    let to = point(&mut read)?;
                    arc(&mut segs, at, rx, ry, tilt, large, sweep, to);
                    at = to;
                }
                b'Z' => {
                    segs.push(Seg::Close);
                    at = start;
                    order = 0;
                }
                _ => return None,
            }
            Some(())
        })();
        if done.is_none() {
            break;
        }
        hand = held;
    }
    segs
}

/// Łuk elipsy między dwoma punktami, zamieniony na krzywe (wzory z dodatku do specyfikacji SVG).
#[allow(clippy::too_many_arguments)]
fn arc(segs: &mut Vec<Seg>, from: Point, rx: f32, ry: f32, tilt: f32, large: bool, sweep: bool, to: Point) {
    let (mut rx, mut ry) = (rx.abs() as f64, ry.abs() as f64);
    if rx == 0.0 || ry == 0.0 || from == to {
        return segs.push(Seg::Line(to));
    }
    let (sin, cos) = (tilt as f64).to_radians().sin_cos();
    let (dx, dy) = ((from.x - to.x) as f64 / 2.0, (from.y - to.y) as f64 / 2.0);
    let (x, y) = (cos * dx + sin * dy, -sin * dx + cos * dy);
    let over = (x * x) / (rx * rx) + (y * y) / (ry * ry);
    if over > 1.0 {
        rx *= over.sqrt();
        ry *= over.sqrt();
    }
    let (a, b) = (rx * rx * ry * ry - rx * rx * y * y - ry * ry * x * x, rx * rx * y * y + ry * ry * x * x);
    let k = (a / b).max(0.0).sqrt() * if large == sweep { -1.0 } else { 1.0 };
    let (cx, cy) = (k * rx * y / ry, -k * ry * x / rx);
    let mid = ((from.x + to.x) as f64 / 2.0, (from.y + to.y) as f64 / 2.0);
    let angle = |ux: f64, uy: f64| uy.atan2(ux);
    let first = angle((x - cx) / rx, (y - cy) / ry);
    let mut span = angle((-x - cx) / rx, (-y - cy) / ry) - first;
    let whole = std::f64::consts::TAU;
    if sweep && span < 0.0 {
        span += whole;
    } else if !sweep && span > 0.0 {
        span -= whole;
    }
    let steps = (span.abs() / (whole / 4.0) - 1e-6).ceil().max(1.0) as usize;
    let step = span / steps as f64;
    let k = 4.0 / 3.0 * (step / 4.0).tan();
    let at = |x: f64, y: f64| {
        let (x, y) = (x * rx + cx, y * ry + cy);
        pt((cos * x - sin * y + mid.0) as f32, (sin * x + cos * y + mid.1) as f32)
    };
    for i in 0..steps {
        let ((s0, c0), (s1, c1)) = ((first + step * i as f64).sin_cos(), (first + step * (i + 1) as f64).sin_cos());
        let end = if i + 1 == steps { to } else { at(c1, s1) };
        segs.push(Seg::Curve(at(c0 - k * s0, s0 + k * c0), at(c1 + k * s1, s1 - k * c1), end));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_read_like_a_browser_reads_them() {
        assert_eq!(read_path("M3 8v4h2.8L9.5 15"), [Seg::Move(pt(3.0, 8.0)), Seg::Line(pt(3.0, 12.0)), Seg::Line(pt(5.8, 12.0)), Seg::Line(pt(9.5, 15.0))]);
        // Liczby bez odstępów, powtórzone polecenie i powrót do początku.
        assert_eq!(read_path("m1-1.5.5.5z l1 0"), [Seg::Move(pt(1.0, -1.5)), Seg::Line(pt(1.5, -1.0)), Seg::Close, Seg::Line(pt(2.0, -1.5))]);
        assert_eq!(read_path("m5.5 12 4.5-4.5 4.5 4.5").len(), 3);
        assert_eq!(read_path("M0 0 oops"), [Seg::Move(pt(0.0, 0.0))]);
        assert!(read_path("").is_empty());
    }

    #[test]
    fn an_arc_ends_exactly_where_told_and_stays_on_its_circle() {
        for text in ["M2.8 8.2a10.4 10.4 0 0 1 14.4 0", "M12.2 7.8a3.2 3.2 0 0 1 0 4.4", "M10 0A10 10 0 1 1 0 10", "M4 4a1 1 0 01 9 0"] {
            let segs = read_path(text);
            assert!(segs.len() >= 2, "{text}");
            assert!(matches!(segs.last(), Some(Seg::Curve(..))), "{text}");
        }
        let Some(Seg::Curve(.., end)) = read_path("M2.8 8.2a10.4 10.4 0 0 1 14.4 0").last().copied() else { panic!() };
        assert!((end.x - 17.2).abs() < 1e-4 && (end.y - 8.2).abs() < 1e-4);
        // Większy łuk koła o środku (0, 0) przechodzi przez jego brzegi.
        let bounds = Path::read("M10 0A10 10 0 1 1 0-10").bounds;
        assert!(bounds.x < -9.9 && bounds.bottom() > 9.9);
    }

    #[test]
    fn a_tight_box_leaves_the_handles_out() {
        let near = |a: Rect, b: Rect| (a.x - b.x).abs() < 1e-3 && (a.y - b.y).abs() < 1e-3 && (a.w - b.w).abs() < 1e-3 && (a.h - b.h).abs() < 1e-3;
        let hill = Path::read("M0 10C0-10 20-10 20 10z");
        assert!(near(hill.tight(), rect(0.0, -5.0, 20.0, 15.0)), "{:?}", hill.tight());
        assert!(near(Path::oval(rect(1.0, 2.0, 6.0, 4.0)).tight(), rect(1.0, 2.0, 6.0, 4.0)));
        assert!(near(Path::read("M4 8.3v3.4").tight(), rect(4.0, 8.3, 0.0, 3.4)));
        assert_eq!(Path::new(Vec::new()).tight(), Rect::default());
    }

    #[test]
    fn a_ring_starts_at_the_top() {
        let quarter = Path::arc(pt(0.0, 0.0), 10.0, 0.0, 90.0);
        let (Some(Seg::Move(a)), Some(Seg::Curve(.., b))) = (quarter.segs.first(), quarter.segs.last()) else { panic!() };
        assert!((a.x).abs() < 1e-3 && (a.y + 10.0).abs() < 1e-3 && (b.x - 10.0).abs() < 1e-3 && (b.y).abs() < 1e-3);
    }

    #[test]
    fn a_line_can_be_drawn_in_part() {
        let corner = Path::read("M0 0h10v10");
        assert_eq!(corner.head(0.75).segs, [Seg::Move(pt(0.0, 0.0)), Seg::Line(pt(10.0, 0.0)), Seg::Line(pt(10.0, 5.0))]);
        assert_eq!(corner.head(0.0).segs, [Seg::Move(pt(0.0, 0.0))]);
        assert_eq!(corner.head(1.0), corner);
        let half = Path::arc(pt(0.0, 0.0), 10.0, 0.0, 180.0).head(0.5);
        let Some(Seg::Curve(.., end)) = half.segs.last() else { panic!() };
        assert!((end.x - 10.0).abs() < 0.05 && end.y.abs() < 0.05, "{end:?}");
    }

    #[test]
    fn groups_hand_down_what_they_have() {
        let icon = icon(r##"<svg viewBox="0 0 24 24"><g class="bell" fill="none" opacity=".5"><path d="M1 1h2"/><circle class="dot" cx="4" cy="4" r="2" fill="#fff"/></g><rect x="1" y="2" width="3" height="4" rx="1" transform="rotate(90 1 2)"/></svg>"##);
        assert_eq!(icon.view, rect(0.0, 0.0, 24.0, 24.0));
        let [line, dot, plate] = &icon.parts[..] else { panic!("{icon:?}") };
        assert_eq!((line.class.join(" "), line.fill, line.opacity), ("bell".into(), Some(Ink::None), 0.5));
        assert_eq!((dot.class.join(" "), dot.fill, dot.path.bounds), ("bell dot".into(), Some(Ink::Color(crate::color::rgb(0xffffff))), rect(2.0, 2.0, 4.0, 4.0)));
        assert!(plate.class.is_empty() && plate.fill.is_none() && plate.opacity == 1.0);
        let turned = plate.mat.apply(pt(4.0, 2.0));
        assert!((turned.x - 1.0).abs() < 1e-4 && (turned.y - 5.0).abs() < 1e-4);
    }
}
