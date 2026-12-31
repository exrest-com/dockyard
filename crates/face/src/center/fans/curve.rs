//! Krzywa wentylatora: wykres do przeciągania, te same punkty jako liczby do wpisania i jej mały obrazek na kafelek.

use super::{
    state::{speed_at, Points},
    Msg,
};
use crate::theme;
use canvas::{
    curve::{over, EASE, PLAIN},
    field::{Field, Input, Style as Pen, Told},
    geom::{pt, rect, Edges, Mat, Rect},
    gfx::{pen, Cmd, Paint, Pen as Stroke, Shape},
    node::{blank, column, draw, row, text, Cursor, Id, Node, Pack, Ring, Role},
    stage::{Cx, Key},
    svg::{Path, Seg},
    text::{Align, Text, Type},
};
use std::rc::Rc;
use words::{pick, say};

/// Tyle stopni zostaje między punktami, żeby dało się każdy złapać.
const GAP: u8 = 3;
/// Zakres stopni, ten sam w crates/fans/src/curve.rs.
const COOL: u8 = 20;
const HOT: u8 = 100;

/// Między ilu stopniami mieści się punkt. Gdy sąsiad stoi bliżej niż `GAP`, bo tak zapisano to w ustawieniach, nie da się już do niego zbliżyć.
pub fn room(points: &[(u8, u8)], index: usize) -> (u8, u8) {
    let own = points[index].0;
    let low = if index > 0 { points[index - 1].0.saturating_add(GAP) } else { COOL };
    (low.min(own), points.get(index + 1).map_or(HOT, |next| next.0.saturating_sub(GAP)).max(own))
}

/// Przesuwa punkt. Sąsiedzi nie dają się minąć, ale obroty podnosi i opuszcza razem z nimi: krzywa nigdy nie opada.
/// `least` i `most` to obroty, poza które punkt nie wyjdzie.
pub fn shift(points: &[(u8, u8)], index: usize, heat: f32, speed: f32, least: u8, most: u8) -> Points {
    let (low, high) = room(points, index);
    let to = speed.round().min(most as f32).max(least as f32) as u8;
    points.iter().enumerate().map(|(at, (was, speed))| match at {
        at if at == index => (heat.round().min(high as f32).max(low as f32) as u8, to),
        at if at < index => (*was, (*speed).min(to)),
        _ => (*was, (*speed).max(to)),
    }).collect()
}

/* ---- podpisy punktów ---- */

/// Podpis: obroty, a pod nimi stopnie.
const WIDE: f32 = 34.0;
const TALL: f32 = 27.0;

/// Miejsce podpisu względem punktu, od najlepszego. Krzywa rośnie, więc nad punktem i po lewej jest wolno, tak samo jak pod nim i po prawej.
fn spot(at: usize) -> (f32, f32) {
    let far = (at / 8) as f32;
    match at % 8 {
        0 => (0.0, -25.0 - far * 28.0),
        1 => (-27.0 - far * 12.0, -17.0 - far * 26.0),
        2 => (27.0 + far * 12.0, 17.0 + far * 26.0),
        3 => (0.0, 25.0 + far * 28.0),
        4 => (-33.0 - far * 34.0, 0.0),
        5 => (33.0 + far * 34.0, 0.0),
        6 => (27.0 + far * 12.0, -17.0 - far * 26.0),
        _ => (-27.0 - far * 12.0, 17.0 + far * 26.0),
    }
}
const SPOTS: usize = 32;

fn around(x: f32, y: f32, w: f32, h: f32) -> Rect {
    rect(x - w / 2.0, y - h / 2.0, w, h)
}
fn meets(a: &Rect, b: &Rect) -> bool {
    a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
}

/// Układa podpisy tak, żeby nie zasłaniały siebie, punktów ani `taken`. Zwraca numery miejsc; `last` to poprzednie, bo podpis nie ma
/// przeskakiwać bez potrzeby. `spots` to punkty na wykresie, a `frame` pole, z którego podpis nie wychodzi.
fn arrange(spots: &[(f32, f32)], frame: Rect, taken: &[Rect], last: &[usize]) -> Vec<usize> {
    let mut placed: Vec<Rect> = taken.iter().copied().chain(spots.iter().map(|(x, y)| around(*x, *y, 15.0, 15.0))).collect();
    spots.iter().enumerate().map(|(i, (x, y))| {
        let put = |at: usize| around(x + spot(at).0, y + spot(at).1, WIDE, TALL);
        let cost = |at: usize| {
            let place = put(at);
            let out = place.x < frame.x || place.right() > frame.right() || place.y < frame.y || place.bottom() > frame.bottom();
            // Kreski krzywej podpis może dotknąć, ale woli nie.
            let crossed = spots.windows(2).any(|pair| [0.2, 0.4, 0.6, 0.8].iter().any(|part| meets(&place, &around(pair[0].0 + (pair[1].0 - pair[0].0) * part, pair[0].1 + (pair[1].1 - pair[0].1) * part, 3.0, 3.0))));
            let met = placed.iter().filter(|other| meets(&place, other)).count() as i32;
            out as i32 * 1_000_000 + met * 1000 + crossed as i32 * 12 + at as i32 - 6 * (last.get(i) == Some(&at)) as i32
        };
        let best = (0..SPOTS).min_by_key(|at| cost(*at)).unwrap_or(0);
        placed.push(put(best));
        best
    }).collect()
}

/* ---- obrazek na kafelek ---- */

fn path(points: impl IntoIterator<Item = (f32, f32)>) -> Shape {
    let segs = points.into_iter().enumerate().map(|(at, (x, y))| if at == 0 { Seg::Move(pt(x, y)) } else { Seg::Line(pt(x, y)) }).collect();
    Shape::Path(Rc::new(Path::new(segs)), Mat::ID)
}
fn oval(x: f32, y: f32, r: f32) -> Shape {
    Shape::Oval(around(x, y, 2.0 * r, 2.0 * r))
}
/// Pędzel rozciągnięty w poziomie, w tych samych miejscach na każdym elemencie.
fn part(at: f32, from: f32, to: f32) -> f32 {
    from + (at - COOL as f32) / (HOT - COOL) as f32 * (to - from)
}

/// Jak wygląda obrazek na kafelku.
pub struct Look {
    pub wide: f32,
    /// Steruje Dockyard.
    pub ours: bool,
    /// Kursor jest nad kafelkiem, od zera do jednego.
    pub near: f32,
    pub faint: bool,
}

/// Krzywa bez podpisów i punkt, w którym wentylator jest teraz.
pub fn thumb<M>(points: &[(u8, u8)], heat: Option<f32>, look: Look) -> Node<M> {
    const W: f32 = 58.0;
    const H: f32 = 30.0;
    let (theme, k) = (theme::now(), look.wide / W);
    let (x, y) = (|heat: f32| part(heat.clamp(COOL as f32, HOT as f32), 3.0, W - 3.0), |speed: u8| H - 3.0 - speed as f32 / 100.0 * (H - 6.0));
    let (first, last) = (y(points[0].1), y(points[points.len() - 1].1));
    let line: Vec<_> = [(3.0, first)].into_iter().chain(points.iter().map(|(at, speed)| (x(*at as f32), y(*speed)))).chain([(W - 3.0, last)]).collect();
    let under: Vec<_> = line.iter().copied().chain([(W - 3.0, H), (3.0, H)]).collect();
    let dot = heat.map(|heat| (x(heat), y(speed_at(points, heat))));
    let (color, shown, below) = if look.ours { (theme.accent, 1.0, 0.16) } else { (theme.muted, 0.75 + 0.25 * look.near, 0.1) };
    let (ink, r) = (theme.text.fade(if look.faint { 0.6 } else { 1.0 }), 3.0 + 1.2 * look.near);
    draw(look.wide, (H * k).round(), move |place, _| {
        let mut all = vec![Cmd::Push { mat: Mat::scale(k, k).then(&Mat::shift(place.x, place.y)), clip: None, opacity: 1.0, mask: None }, Cmd::Fill(path(under.clone()), color.fade(below).into()), Cmd::Line(path(line.clone()), color.fade(shown).into(), pen(1.6))];
        all.extend(dot.map(|(x, y)| Cmd::Fill(oval(x, y, r), ink.into())));
        all.push(Cmd::Pop);
        all
    })
}

/* ---- wykres ---- */

/// Odstępy pola wykresu od brzegów; nad nim jest pasek z obecną temperaturą.
const LEFT: f32 = 44.0;
const TOP: f32 = 28.0;
const EDGE: f32 = 12.0;
const FOOT: f32 = 26.0;

pub const CHART: &str = "wykres krzywej";
pub fn grip(index: usize) -> Id {
    Id::from("punkt krzywej").of(index)
}

/// To, co teraz widać na wykresie.
pub struct Seen {
    /// Pokazane wentylatory.
    pub key: Vec<String>,
    pub points: Points,
    pub floor: u8,
    pub roof: u8,
    /// Poniżej tych obrotów krzywa nie rządzi.
    pub border: u8,
    pub heat: Option<f32>,
    /// Krzywa dopiero czeka na włączenie.
    pub idle: bool,
}

/// Stopnie i obroty w tym miejscu wykresu.
pub fn under(chart: Rect, x: f32, y: f32) -> (f32, f32) {
    let (right, bottom) = (chart.w - EDGE, chart.h - FOOT);
    (COOL as f32 + (x - chart.x - LEFT) / (right - LEFT) * (HOT - COOL) as f32, (bottom - (y - chart.y)) / (bottom - TOP) * 100.0)
}

/// Punkt świeci na wykresie i wśród liczb naraz.
fn lit(cx: &Cx, index: usize) -> bool {
    let (point, cell) = (grip(index), cell(index));
    cx.hovered(point) || cx.held(point) || cx.focused(point) || cx.hovered(cell) || [0, 1].iter().any(|part| cx.focused(entry(index, *part)))
}

fn words(words: &str, size: f32, weight: u16) -> Text {
    Text { words: words.into(), look: Type { size, weight, tabular: true, ..Type::default() }, ..Text::default() }
}

pub fn chart(cx: &mut Cx, seen: &Seen, wide: f32, high: f32, last: &mut Vec<usize>) -> Node<Msg> {
    let theme = theme::now();
    let (right, bottom) = (wide - EDGE, high - FOOT);
    let (x, y) = (move |heat: f32| part(heat, LEFT, right), move |speed: f32| bottom - speed / 100.0 * (bottom - TOP));
    let points: Vec<(f32, f32)> = seen.points.iter().map(|(at, speed)| (x(*at as f32), y(*speed as f32))).collect();
    let line: Vec<_> = [(LEFT, points[0].1)].into_iter().chain(points.iter().copied()).chain([(right, points[points.len() - 1].1)]).collect();
    let area: Vec<_> = line.iter().copied().chain([(right, bottom), (LEFT, bottom)]).collect();
    // Barwa mówi, jak jest gorąco: od chłodu po przegrzanie.
    let (cool, warm, hot) = (theme.accent, theme.sun, theme.danger);
    let warmth = move |k: f32| Paint::Linear { from: pt(LEFT, 0.0), to: pt(right, 0.0), stops: vec![(0.3, cool.fade(k)), (0.68, warm.fade(k)), (0.92, hot.fade(k))] };
    let (raised, muted, thin, ink) = (theme.raised, theme.muted, theme.line, theme.text);
    let (faint, below, border) = (if seen.idle { 0.5 } else { 1.0 }, if seen.idle { 0.04 } else { 0.11 }, y(seen.border as f32));
    let now = seen.heat.map(|heat| {
        let across = x(heat.clamp(COOL as f32, HOT as f32));
        (heat, across, y(speed_at(&seen.points, heat) as f32), across.clamp(LEFT + 38.0, right - 38.0))
    });

    let back = draw(wide, high, move |r: Rect, _| {
        let level = |from: f32, y: f32| path([(from, y), (right, y)]);
        let dots = |width: f32, dash: f32| Stroke { dash: Some((dash, 5.0)), ..pen(width) };
        let mut all = vec![Cmd::Push { mat: Mat::shift(r.x, r.y), clip: None, opacity: 1.0, mask: None }];
        all.push(Cmd::Fill(Shape::Box(rect(LEFT, border, right - LEFT, bottom - border), [0.0; 4]), raised.into()));
        all.push(Cmd::Line(level(LEFT, border), muted.into(), dots(1.0, 1.0)));
        all.extend([0.0, 25.0, 50.0, 75.0, 100.0].map(|speed| Cmd::Line(level(LEFT, y(speed)), thin.into(), pen(1.0))));
        all.push(Cmd::Fill(path(area.clone()), warmth(below)));
        all.push(Cmd::Line(path(line.clone()), warmth(faint), pen(3.0)));
        if let Some((_, across, speed, _)) = now {
            all.push(Cmd::Line(path([(across, 22.0), (across, bottom)]), ink.fade(0.7).into(), dots(1.2, 2.0)));
            all.push(Cmd::Fill(oval(across, speed, 4.5), ink.into()));
        }
        all.push(Cmd::Pop);
        all
    });
    let label = |words: String, x: f32, y: f32, w: f32, align: Align| text(words).font(11.5, 400).tabular().line(16.0).ink(theme.muted).w(w).text_align(align).at(x, y - 8.0).off();
    let mut all = vec![back.at(0.0, 0.0).off()];
    all.extend([0, 25, 50, 75, 100].map(|speed| label(format!("{speed}%"), 0.0, y(speed as f32), LEFT - 9.0, Align::End)));
    all.extend([20, 40, 60, 80].map(|at| label(format!("{at}°C"), x(at as f32) - 30.0, bottom + 14.0, 60.0, Align::Center)));
    all.push(label("100°C".into(), right - 60.0, bottom + 14.0, 60.0, Align::End));
    let why = match (seen.border, seen.floor) {
        (0, _) => None,
        (_, 0) => Some(pick("Karta decyduje sama", "The card decides").to_string()),
        (border, _) => Some(say!("Najmniej {border}%", "At least {border}%")),
    };
    let mut taken = Vec::new();
    if let Some((heat, _, _, middle)) = now {
        let pill = row([text(format!("{} {heat}°C", pick("teraz", "now"))).font(11.5, 600).tabular().line(16.0).ink(theme.solid.alpha(1.0))]).pack(Pack::Center).size(76.0, 19.0).round(9.5).fill(theme.text);
        all.push(pill.at(middle - 38.0, 3.0).off());
        taken.push(around(middle, 12.5, 80.0, 22.0));
    }
    if let Some(why) = why {
        let long = why.chars().count() as f32 * 6.4;
        taken.push(around(right - 12.0 - long / 2.0, bottom - 14.0, long + 8.0, 18.0));
        all.push(label(why, right - 252.0, bottom - 14.0, 240.0, Align::End));
    }

    let frame = rect(LEFT + 2.0, 1.0, wide - 1.0 - LEFT - 2.0, bottom - 2.0);
    *last = arrange(&points, frame, &taken, last);
    for (index, (((at, speed), (x, y)), place)) in seen.points.iter().zip(&points).zip(last.iter()).enumerate() {
        all.push(caption(cx, *at, *speed, spot(*place)).at(x - 100.0, y - 100.0));
        all.push(handle(cx, seen, index, faint).at(x - 17.0, y - 17.0));
    }
    column(all).size(wide, high).id(CHART).round(16.0).fill(theme.shade).edge(1.0, theme.line).layer()
}

/// Podpis punktu z obwódką w kolorze tła, żeby był czytelny także na krzywej. Dalszy łączy z punktem kreska.
fn caption(cx: &Cx, at: u8, speed: u8, (dx, dy): (f32, f32)) -> Node<Msg> {
    let theme = theme::now();
    let block = |words: Text| cx.words().block(&words, None);
    let lines = [(block(words(&format!("{speed}%"), 12.5, 600)), dy - 5.5, theme.text), (block(words(&format!("{at}°"), 11.0, 400)), dy + 7.0, theme.muted)];
    let (muted, solid) = (theme.muted, theme.solid.alpha(1.0));
    let far = dx.hypot(dy) > 40.0;
    draw(200.0, 200.0, move |r: Rect, _| {
        let (x, y) = (r.x + 100.0, r.y + 100.0);
        let mut all = Vec::new();
        if far {
            all.push(Cmd::Line(path([(x, y), (x + dx, y + dy)]), muted.fade(0.6).into(), pen(1.0)));
        }
        for turn in 0..8 {
            let (s, c) = (turn as f32 * 45.0).to_radians().sin_cos();
            all.extend(lines.iter().map(|(block, down, _)| Cmd::Text(block.clone(), pt(x + dx - block.size.w / 2.0 + 1.5 * c, y + down - block.size.h / 2.0 + 1.5 * s), solid)));
        }
        all.extend(lines.iter().map(|(block, down, ink)| Cmd::Text(block.clone(), pt(x + dx - block.size.w / 2.0, y + down - block.size.h / 2.0), *ink)));
        all
    }).off()
}

fn handle(cx: &mut Cx, seen: &Seen, index: usize, faint: f32) -> Node<Msg> {
    let (id, theme, (at, speed)) = (grip(index), theme::now(), seen.points[index]);
    let near = lit(cx, index);
    let r = cx.ease(id.of("r"), if near { 8.5 } else { 6.0 }, over(200.0, EASE));
    let ringed = cx.ringed(id);
    let (solid, ink, focus) = (theme.solid.alpha(1.0).fade(faint), theme.text.fade(faint), theme.focus);
    let ball = draw(34.0, 34.0, move |place: Rect, _| {
        let (x, y) = (place.x + 17.0, place.y + 17.0);
        let mut all = vec![Cmd::Fill(oval(x, y, r), solid.into()), Cmd::Line(oval(x, y, r), ink.into(), pen(2.0))];
        if ringed {
            all.push(Cmd::Line(oval(x, y, 17.0), focus.into(), pen(2.0)));
        }
        all
    });
    let auto = if speed < seen.border { pick(", karta decyduje sama", ", the card decides itself") } else { "" };
    blank().size(34.0, 34.0).round(17.0).kid(ball).id(id).ring(Ring::Off).cursor(Cursor::Hand).drag(move |drag| Msg::Pull(index, drag)).slide(move |to| Msg::Slide(index, to))
        .role(Role::Slider, say!("Punkt {}", "Point {}", index + 1)).value(say!("{at}°C: {speed}% obrotów{auto}", "{at}°C: {speed}% speed{auto}")).range(speed as f32, seen.floor as f32, seen.roof as f32).layer()
}

/* ---- te same punkty jako liczby ---- */

fn cell(index: usize) -> Id {
    Id::from("liczby punktu").of(index)
}
/// `part`: zero to stopnie, jeden to obroty.
pub fn entry(index: usize, part: usize) -> Id {
    Id::from("liczba punktu").of(index).of(part)
}

/// Pole z liczbą. Strzałki działają od razu, a wpisywana liczba dopiero po Enterze albo po wyjściu z pola: „7” na drodze do „75” to
/// jeszcze nie zmiana.
#[derive(Default)]
struct Entry {
    field: Field,
    typed: bool,
}

#[derive(Default)]
pub struct Numbers(Vec<Entry>);

/// Co zrobić po tym, co przyszło do pola.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Said {
    Nothing,
    /// Liczba jest gotowa.
    Done(usize, usize),
}

impl Numbers {
    /// Tyle pól, ile punktów, a w tych, w których nikt nie pisze, to, co jest na wykresie.
    fn tell(&mut self, points: &[(u8, u8)]) {
        if self.0.len() != points.len() * 2 {
            self.0 = (0..points.len() * 2).map(|at| Entry { field: Field::new().most(4).named(entry(at / 2, at % 2)), typed: false }).collect();
        }
        for (at, one) in self.0.iter_mut().enumerate() {
            let (heat, speed) = points[at / 2];
            let words = if at % 2 == 0 { heat } else { speed }.to_string();
            if !one.typed && one.field.text() != words {
                one.field.set(&words);
            }
        }
    }

    pub fn take(&mut self, index: usize, part: usize, input: Input, cx: &mut Cx) -> Said {
        let Some(one) = self.0.get_mut(index * 2 + part) else { return Said::Nothing };
        if matches!(&input, Input::Key(Key::Typed(words)) if !words.chars().all(|c| c.is_ascii_digit())) {
            return Said::Nothing;
        }
        match one.field.take(input, cx) {
            Told::Changed => {
                if !one.field.text().chars().all(|c| c.is_ascii_digit()) {
                    let digits: String = one.field.text().chars().filter(char::is_ascii_digit).collect(); // wklejone razem ze stopniami
                    one.field.set(&digits);
                }
                one.typed = true;
                Said::Nothing
            }
            Told::Enter | Told::Blurred => Said::Done(index, part),
            _ => Said::Nothing,
        }
    }
    /// Wpisana liczba, o ile jest inna niż ta na wykresie. Pole wraca potem do tego, co na wykresie.
    pub fn value(&mut self, index: usize, part: usize) -> Option<f32> {
        let one = self.0.get_mut(index * 2 + part)?;
        std::mem::take(&mut one.typed).then(|| one.field.text().parse().ok())?
    }
    /// Zaznacza całą liczbę, żeby następna ją zastąpiła.
    pub fn choose(&mut self, index: usize, part: usize) {
        if let Some(one) = self.0.get_mut(index * 2 + part) {
            one.field.choose_all();
        }
    }
    /// Pole, w którym stoi liczba, której nikt nie zatwierdził.
    pub fn typed(&self) -> Option<(usize, usize)> {
        self.0.iter().position(|one| one.typed).map(|at| (at / 2, at % 2))
    }
    /// Porzuca wpisywaną liczbę. Zwraca, czy było co porzucać.
    pub fn undo(&mut self) -> bool {
        self.0.iter_mut().fold(false, |was, one| was | std::mem::take(&mut one.typed))
    }
    /// Pole, które ma klawiaturę.
    pub fn at(&self, cx: &Cx) -> Option<(usize, usize)> {
        self.0.iter().position(|one| cx.focused(one.field.id())).map(|at| (at / 2, at % 2))
    }
    /// Liczba w polu, choćby jeszcze niezatwierdzona.
    pub fn now(&self, index: usize, part: usize) -> Option<f32> {
        self.0.get(index * 2 + part)?.field.text().parse().ok()
    }

    pub fn node(&mut self, cx: &mut Cx, seen: &Seen, wide: f32) -> Node<Msg> {
        self.tell(&seen.points);
        let count = seen.points.len();
        let each = (wide - 6.0 * (count - 1) as f32) / count as f32;
        let theme = theme::now();
        let cells: Vec<_> = (0..count).map(|index| {
            let (id, near) = (cell(index), lit(cx, index));
            let fill = cx.tint(id.of("fill"), if near { theme.raised } else { theme.shade }, over(150.0, PLAIN));
            let rows: Vec<_> = [0, 1].map(|part| self.entry(cx, index, part)).into();
            column(rows).gap(1.0).pad(Edges::all(3.0)).w(each).round(12.0).fill(fill).edge(1.0, theme.line).id(id).ring(Ring::Off)
        }).collect();
        row(cells).gap(6.0).role(Role::None, pick("Punkty krzywej", "Points of the curve"))
    }

    fn entry(&mut self, cx: &mut Cx, index: usize, part: usize) -> Node<Msg> {
        let (id, theme) = (entry(index, part), theme::now());
        let (name, unit) = if part == 0 { (pick("Temperatura", "Temperature"), "°C") } else { (pick("Obroty", "Speed"), "%") };
        let (whole, inside) = (id.of("całe"), cx.focused(id));
        let near = cx.hovered(whole) || inside;
        let shown = cx.on(whole.of("strzałki"), near, over(150.0, PLAIN));
        let look = Pen { look: Type { size: 13.0, weight: 600, tabular: true, align: Align::End, ..Type::default() }, ..Pen::default() };
        let named = say!("Punkt {}: {}", "Point {}: {}", index + 1, name.to_lowercase());
        let field = self.0[index * 2 + part].field.node(cx, &look, move |input| Msg::Entry(index, part, input)).flex().ring(Ring::Off).role(Role::Input, named);
        let ink = theme.text;
        let arrow = |up: bool| {
            let mark = draw(13.0, 9.5, move |r: Rect, _| {
                let (tip, base) = if up { (r.y + 2.2, r.y + 7.0) } else { (r.bottom() - 2.2, r.bottom() - 7.0) };
                vec![Cmd::Line(path([(r.x + 2.6, base), (r.x + 6.5, tip), (r.x + 10.4, base)]), ink.into(), Stroke { square: true, ..pen(2.2) })]
            });
            blank().size(13.0, 9.5).kid(mark).id(id.of(if up { "więcej" } else { "mniej" })).ring(Ring::Off).skip().click(Msg::Nudge(index, part, if up { 1 } else { -1 }))
        };
        let arrows = column([arrow(true), arrow(false)]).margin(Edges::css(0.0, 0.0, 0.0, 4.0)).opacity(0.45 + 0.45 * shown);
        row([field, arrows, text(unit).font(11.5, 400).ink(theme.muted).w(19.0).margin(Edges::css(0.0, 0.0, 0.0, 3.0))])
            .h(25.0).pad(Edges::css(0.0, 5.0, 0.0, 8.0)).round(9.0).id(whole).ring(Ring::Off).cursor(Cursor::Text).tip(name).when(near, |node| node.fill(theme.raised)).when(inside, |node| node.edge(1.5, theme.accent))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const USUAL: [(u8, u8); 6] = [(30, 20), (50, 30), (60, 46), (70, 68), (80, 92), (88, 100)];

    #[test]
    fn a_point_stops_before_its_neighbours_and_takes_them_up_and_down() {
        let lift = shift(&USUAL, 1, 55.0, 70.0, 0, 100);
        assert_eq!(lift, [(30, 20), (55, 70), (60, 70), (70, 70), (80, 92), (88, 100)]);
        let drop = shift(&USUAL, 4, 99.0, -40.0, 30, 100);
        assert_eq!(drop, [(30, 20), (50, 30), (60, 30), (70, 30), (85, 30), (88, 100)]);
        assert_eq!((shift(&USUAL, 0, 0.0, 20.0, 0, 100)[0].0, shift(&USUAL, 5, 300.0, 900.0, 0, 90)[5]), (20, (100, 90)));
        assert_eq!((room(&USUAL, 0), room(&USUAL, 2), room(&USUAL, 5)), ((20, 47), (53, 67), (83, 100)));
    }

    #[test]
    fn a_point_never_passes_a_neighbour_that_stands_too_close() {
        let tight = [(50, 30), (51, 40), (52, 50), (52, 60), (53, 70)];
        for index in 0..tight.len() {
            for heat in [0.0, 50.0, 51.0, 53.0, 100.0] {
                let made = shift(&tight, index, heat, 45.0, 0, 100);
                assert!(made.windows(2).all(|pair| pair[0].0 <= pair[1].0), "{index} {heat} {made:?}");
            }
        }
        assert_eq!((room(&tight, 0), room(&tight, 1), room(&tight, 4)), ((20, 50), (51, 51), (53, 100)), "odsunąć się wolno");
    }

    #[test]
    fn captions_do_not_lie_on_each_other_even_close_together() {
        for points in [USUAL.to_vec(), vec![(55, 88), (58, 89), (61, 90), (64, 91), (67, 92), (70, 93)]] {
            let (wide, high) = (918.0, 424.0);
            let spots: Vec<_> = points.iter().map(|(at, speed)| (part(*at as f32, LEFT, wide - EDGE), high - FOOT - *speed as f32 / 100.0 * (high - FOOT - TOP))).collect();
            let frame = rect(LEFT + 2.0, 1.0, wide - LEFT - 3.0, high - FOOT - 2.0);
            let pill = around(475.0, 12.5, 80.0, 22.0);
            let places = arrange(&spots, frame, &[pill], &[]);
            let boxes: Vec<_> = spots.iter().zip(&places).map(|((x, y), at)| around(x + spot(*at).0, y + spot(*at).1, WIDE, TALL)).chain([pill]).collect();
            for (at, one) in boxes.iter().enumerate() {
                assert!(boxes[at + 1..].iter().all(|other| !meets(one, other)), "{points:?}: {places:?}");
                assert!(one.x >= 0.0 && one.right() <= wide && one.y >= 0.0 && one.bottom() <= high);
            }
            assert_eq!(arrange(&spots, frame, &[pill], &places), places, "podpisy nie przeskakują bez potrzeby");
        }
    }

    #[test]
    fn a_place_on_the_chart_says_its_heat_and_speed() {
        let chart = rect(100.0, 50.0, 956.0, 354.0);
        let (heat, speed) = under(chart, 100.0 + part(60.0, LEFT, 944.0), 50.0 + 328.0 - 150.0);
        assert_eq!((heat.round(), speed.round()), (60.0, 50.0));
    }
}
