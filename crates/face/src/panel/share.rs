//! Podział miejsca na pasku. Same liczby: nic tu nie rysuje i nic nie pyta o czas,
//! więc każdy układ da się sprawdzić w teście. Wszystkie szerokości są całe, żeby napisy nie stały między pikselami.

use crate::look::Piece;

/// Odstęp od brzegu ekranu.
pub const EDGE: f32 = 8.0;
/// Między środkiem a bokami.
pub const APART: f32 = 12.0;
/// Węższa muzyka i GitHub pokazywałyby strzępki tekstu, więc zostaje sam obrazek.
pub const TIGHT: f32 = 150.0;
/// Tyle zajmuje nowość z GitHuba, o ile jest miejsce.
pub const LOUD: f32 = 420.0;

/// Kto pierwszy dostaje miejsce. Gdy brakuje go nawet na najmniejsze widgety, znikają od końca.
const ORDER: [Piece; 7] = [Piece::Title, Piece::Weather, Piece::Music, Piece::Github, Piece::Limits, Piece::Openbot, Piece::Meters];

/// Ile widget weźmie z danego miejsca.
#[derive(Clone, PartialEq, Debug)]
pub enum Fit {
    /// Najszersza postać, która się mieści, ale nie szersza niż `most`.
    Shapes { list: Vec<f32>, most: f32 },
    /// Muzyka i GitHub: tyle, ile chcą, a poniżej granicy sam obrazek.
    Card { want: f32, small: f32, least: f32 },
    /// Napis, który da się uciąć, dopóki zostaje z niego coś do czytania.
    Words { want: f32, min: f32, legible: f32 },
    /// Zanim przyjdzie treść, trzymamy miejsce z poprzedniego uruchomienia.
    Kept(f32, Box<Fit>),
}

impl Fit {
    pub fn of(&self, room: f32) -> f32 {
        match self {
            Fit::Shapes { list, most } => list.iter().copied().find(|width| *width <= most.min(room)).unwrap_or(list.last().copied().unwrap_or(0.0)),
            Fit::Card { want, small, least } => if want.min(room) < *least { *small } else { want.min(room) },
            Fit::Words { want, min, legible } => if room < *want && room < *legible { *min } else { want.min(room) },
            Fit::Kept(kept, usual) => if *kept <= room { *kept } else { usual.of(room) },
        }
    }
}

/// Coś, co stoi na pasku: widget, który może schudnąć, albo wyspa o stałej szerokości.
#[derive(Clone, PartialEq, Debug)]
pub struct Item {
    /// Pierwszy element; po nim wyspę poznaje reszta programu.
    pub piece: Piece,
    pub fit: Option<Fit>,
    pub min: f32,
    /// Wyraźnie lepsza od najmniejszej postać, ważniejsza od szerokiego sąsiada.
    pub fair: Option<f32>,
    pub width: f32,
    /// Ile naprawdę było dla niego miejsca.
    pub room: f32,
    /// Lewy brzeg, od lewej krawędzi okna (a w pigułce od początku części).
    pub x: f32,
}

impl Item {
    pub fn firm(piece: Piece, width: f32) -> Self {
        Item { piece, fit: None, min: width, fair: None, width: width.ceil(), room: width, x: 0.0 }
    }
    pub fn widget(piece: Piece, fit: Fit, min: f32, fair: Option<f32>) -> Self {
        Item { piece, fit: Some(fit), min, fair, width: 0.0, room: 0.0, x: 0.0 }
    }
    pub fn seen(&self) -> bool {
        self.width > 0.0
    }
}

pub type Rows = [Vec<Item>; 3];

/// Dzieli miejsce między widgety: ważniejszy bierze, ile chce, byle dla reszty zostało chociaż najmniej. Zwraca resztę.
fn allot(mut queue: Vec<&mut Item>, mut room: f32, gap: f32) -> f32 {
    queue.sort_by_key(|item| ORDER.iter().position(|piece| *piece == item.piece));
    let mut least: f32 = queue.iter().map(|item| item.min + gap).sum();
    while least > room {
        let Some(out) = queue.pop() else { break };
        least -= out.min + gap;
        out.width = 0.0;
    }
    // Oba limity są ważniejsze od szerokiego sąsiada, ale nie od samej jego obecności.
    let mut mins: Vec<f32> = queue.iter().map(|item| item.min).collect();
    for (item, min) in queue.iter().zip(&mut mins) {
        let more = item.fair.unwrap_or(item.min) - item.min;
        if least + more <= room {
            *min += more;
            least += more;
        }
    }
    for (item, min) in queue.into_iter().zip(mins) {
        least -= min + gap;
        item.room = room - least - gap;
        item.width = item.fit.as_ref().map_or(item.width, |fit| fit.of(item.room)).floor();
        room -= item.width + gap;
    }
    room
}

fn span(load: f32, gap: f32) -> f32 {
    (load - gap).max(0.0) // bez odstępu za ostatnią wyspą
}
/// Wyspy, które nie chudną, każda z odstępem.
fn load(row: &[Item], gap: f32) -> f32 {
    row.iter().filter(|item| item.fit.is_none()).map(|item| item.width + gap).sum()
}
fn least(row: &[Item], gap: f32) -> f32 {
    row.iter().map(|item| if item.fit.is_none() { item.width } else { item.min } + gap).sum()
}
fn total(row: &[Item], gap: f32) -> f32 {
    row.iter().filter(|item| item.seen()).map(|item| item.width + gap).sum()
}
fn widgets(row: &mut [Item]) -> Vec<&mut Item> {
    row.iter_mut().filter(|item| item.fit.is_some()).collect()
}

/// Kafelki otwartych programów: ile ich jest i jak szeroki jest każdy.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tiles {
    pub count: usize,
    pub wide: f32,
}

/// Zabiera całe kafelki, nie połówki, z tej wyspy, w której stoją.
fn lose(rows: &mut Rows, tiles: Tiles, over: f32, home: Option<Piece>) -> usize {
    let Some(item) = rows.iter_mut().flatten().find(|item| item.fit.is_none() && Some(item.piece) == home) else { return tiles.count };
    let lost = tiles.count.min((over / tiles.wide).ceil() as usize);
    item.width -= lost as f32 * tiles.wide;
    tiles.count - lost
}

/// Rozdziela szerokość paska. Najpierw chudną i znikają widgety, a dopiero potem ubywa widocznych programów. `home` to pierwszy
/// element wyspy z programami. Zwraca, ile programów widać. Nowość z GitHuba (`loud`) rozsuwa się tylko na wolne miejsce.
pub fn lay(rows: &mut Rows, whole: f32, gap: f32, tiles: Tiles, home: Option<Piece>, loud: bool) -> usize {
    let inner = whole - 2.0 * (EDGE + APART);
    let mut shown = tiles.count;
    let over = rows.iter().map(|row| span(load(row, gap), gap)).sum::<f32>() - inner;
    if over > 0.0 && tiles.count > 0 {
        shown = lose(rows, tiles, over, home);
    }
    let [left, center, right] = rows;
    let loads = [load(left, gap), load(center, gap), load(right, gap)];
    let free;
    let start;
    if center.is_empty() {
        // Pusty środek: boki dzielą się całym paskiem.
        let rest = allot(widgets(left).into_iter().chain(widgets(right)).collect(), inner + 2.0 * gap - loads[0] - loads[2], gap);
        free = [rest; 3];
        start = 0.0;
        widen(left, free[0], loud);
        widen(right, free[2], loud);
    } else {
        let kept = inner + gap - 2.0 * span(least(left, gap).max(least(right, gap)), gap) - loads[1];
        let most = inner + gap - span(loads[0], gap) - span(loads[2], gap) - loads[1];
        let small = least(center, gap) - loads[1];
        allot(widgets(center), most.min(kept.max(small)), gap);
        let middle = span(total(center, gap), gap);
        // Środek stoi na środku ekranu, dopóki któryś bok nie potrzebuje więcej niż połowę reszty.
        let share = ((inner - middle) / 2.0).max(span(loads[0], gap)).min(inner - middle - span(loads[2], gap));
        let l = allot(widgets(left), share.round() + gap - loads[0], gap);
        let r = allot(widgets(right), (inner - middle - share).round() + gap - loads[2], gap);
        free = [l, 2.0 * l.min(r).max(0.0), r];
        for (row, free) in [&mut *left, &mut *center, &mut *right].into_iter().zip(free) {
            widen(row, free, loud);
        }
        let grown = span(total(center, gap), gap) - middle;
        start = (EDGE + share + APART - grown / 2.0).round();
    }
    line(left, EDGE, gap);
    line(center, start, gap);
    let long = span(total(right, gap), gap);
    line(right, whole - EDGE - long, gap);
    shown
}

fn widen(row: &mut [Item], free: f32, loud: bool) {
    if let Some(item) = row.iter_mut().find(|item| loud && item.piece == Piece::Github && item.width >= TIGHT) {
        item.width = item.width.max(LOUD.min(item.width + free.max(0.0))).floor();
    }
}

fn line(row: &mut [Item], mut at: f32, gap: f32) {
    for item in row.iter_mut().filter(|item| item.seen()) {
        item.x = at;
        at += item.width + gap;
    }
}

/// W pigułce wszystko stoi obok siebie, więc jest jedna wspólna reszta miejsca, a pustych miejsc nie ma. Położenie każdej rzeczy
/// liczy się od początku jej części.
pub fn lay_pill(rows: &mut Rows, room: f32, gap: f32, tiles: Tiles, home: Option<Piece>) -> usize {
    let mut shown = tiles.count;
    let all: f32 = rows.iter().map(|row| load(row, gap)).sum();
    let small: f32 = rows.iter().map(|row| least(row, gap)).sum::<f32>() - all;
    let mut room = room + gap - all;
    if room < small && tiles.count > 0 {
        shown = lose(rows, tiles, small - room, home);
        room += (tiles.count - shown) as f32 * tiles.wide;
    }
    allot(rows.iter_mut().flat_map(|row| widgets(row)).collect(), room, gap);
    for row in rows {
        line(row, 0.0, gap);
    }
    shown
}

/// Długość części pigułki.
pub fn long(row: &[Item], gap: f32) -> f32 {
    span(total(row, gap), gap)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Tiles = Tiles { count: 0, wide: 40.0 };

    fn card(piece: Piece, want: f32) -> Item {
        Item::widget(piece, Fit::Card { want, small: 42.0, least: TIGHT }, 42.0, None)
    }
    fn weather() -> Item {
        Item::widget(Piece::Weather, Fit::Words { want: 220.0, min: 64.0, legible: 110.0 }, 64.0, None)
    }
    fn limits() -> Item {
        Item::widget(Piece::Limits, Fit::Shapes { list: vec![380.0, 300.0, 240.0, 100.0, 50.0], most: 380.0 }, 50.0, Some(100.0))
    }

    /// Nic na siebie nie wchodzi i nic nie wystaje.
    fn neat(rows: &Rows, whole: f32, gap: f32) {
        let mut at = EDGE;
        for item in rows.iter().flatten().filter(|item| item.seen()) {
            assert!(item.x >= at - 0.01, "{:?} wchodzi na sąsiada: {} < {at}\n{rows:#?}", item.piece, item.x);
            assert_eq!(item.x.fract(), 0.0);
            assert_eq!(item.width.fract(), 0.0);
            at = item.x + item.width + gap;
        }
        assert!(at - gap <= whole - EDGE + 0.01, "wystaje poza ekran");
    }

    #[test]
    fn the_middle_stands_in_the_middle_until_a_side_needs_more() {
        let mut rows = [vec![weather(), card(Piece::Music, 232.0)], vec![Item::firm(Piece::Start, 400.0)], vec![Item::firm(Piece::Tray, 300.0)]];
        lay(&mut rows, 1920.0, 8.0, NONE, None, false);
        neat(&rows, 1920.0, 8.0);
        assert_eq!((rows[1][0].x, rows[0][0].width, rows[0][1].width), (760.0, 220.0, 232.0));
        assert_eq!(rows[2][0].x + 300.0, 1912.0);
        // Prawy bok zajmuje więcej niż połowę reszty, więc środek się odsuwa.
        let mut rows = [vec![], vec![Item::firm(Piece::Start, 400.0)], vec![Item::firm(Piece::Tray, 900.0)]];
        lay(&mut rows, 1920.0, 8.0, NONE, None, false);
        neat(&rows, 1920.0, 8.0);
        assert_eq!(rows[1][0].x, 1920.0 - 8.0 - 900.0 - 12.0 - 400.0);
    }

    #[test]
    fn widgets_shrink_and_leave_from_the_end_before_programs_do() {
        for whole in (420..2600).step_by(7) {
            for (gap, tiles) in [(8.0, 5), (4.0, 40)] {
                let tiles = Tiles { count: tiles, wide: 40.0 };
                let isle = 10.0 + 120.0 + tiles.count as f32 * tiles.wide;
                let mut rows = [vec![weather(), card(Piece::Music, 232.0), card(Piece::Github, 300.0)], vec![Item::firm(Piece::Start, isle)], vec![limits(), Item::widget(Piece::Meters, Fit::Shapes { list: vec![330.0, 180.0, 110.0], most: f32::INFINITY }, 110.0, None), Item::firm(Piece::Tray, 250.0)]];
                let shown = lay(&mut rows, whole as f32, gap, tiles, Some(Piece::Start), false);
                neat(&rows, whole as f32, gap);
                if shown < tiles.count {
                    assert!(rows.iter().flatten().all(|item| item.fit.is_none() || !item.seen()), "najpierw znikają widgety");
                }
            }
        }
    }

    #[test]
    fn a_loud_change_takes_only_free_room() {
        let make = || [vec![card(Piece::Github, 300.0)], vec![Item::firm(Piece::Start, 300.0)], vec![Item::firm(Piece::Tray, 200.0)]];
        let mut wide = make();
        lay(&mut wide, 1920.0, 8.0, NONE, None, true);
        assert_eq!(wide[0][0].width, LOUD);
        let mut narrow = make();
        lay(&mut narrow, 1040.0, 8.0, NONE, None, true);
        neat(&narrow, 1040.0, 8.0);
        assert!(narrow[0][0].width < LOUD);
    }

    #[test]
    fn numbers_of_the_limits_matter_more_than_a_wide_neighbour() {
        let mut rows = [vec![card(Piece::Music, 232.0), limits()], vec![], vec![]];
        lay(&mut rows, 40.0 + 232.0 + 8.0 + 70.0, 8.0, NONE, None, false);
        assert_eq!((rows[0][0].width, rows[0][1].width), (210.0, 100.0));
    }

    #[test]
    fn kept_width_gives_way_when_there_is_no_room() {
        let fit = Fit::Kept(260.0, Box::new(Fit::Words { want: 120.0, min: 64.0, legible: 90.0 }));
        assert_eq!((fit.of(300.0), fit.of(200.0), fit.of(80.0)), (260.0, 120.0, 64.0));
    }

    #[test]
    fn the_pill_loses_programs_only_when_everything_is_smallest() {
        let tiles = Tiles { count: 30, wide: 40.0 };
        let mut rows = [vec![Item::firm(Piece::Start, 1200.0), weather()], vec![Item::firm(Piece::Clock, 80.0)], vec![card(Piece::Music, 232.0)]];
        let shown = lay_pill(&mut rows, 1300.0, 4.0, tiles, Some(Piece::Start));
        assert!(shown < 30);
        assert!(rows.iter().map(|row| long(row, 4.0)).sum::<f32>() + 8.0 <= 1300.0);
        assert_eq!((rows[0][1].width, rows[2][0].width), (64.0, 42.0));
    }
}
