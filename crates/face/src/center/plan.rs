//! Rozmieszczenie paska na podglądzie: gdzie stoi każdy element i szkło pod nimi. Miejsce dzieli się tak, jak na prawdziwym pasku.

use super::style::{Style, AREAS};
use crate::look::{Edge, Glass, Piece};

/// Podgląd w skali 1: szerokość i najmniejsza wysokość.
pub const ROOM: f32 = 844.0;
pub const TALL: f32 = 206.0;
/// Szerokość pogody, muzyki i reszty zwiniętych do samego obrazka.
pub const PICTURE: f64 = 42.0;
/// Ślad po wyłączonym elemencie.
pub const GHOST: f32 = 24.0;
/// Największa skala szerokości widgetów w każdej części.
pub const MOST: [f32; AREAS] = [0.42; AREAS];
/// Tyle co najmniej ma środek, gdy coś się przeciąga: w węższy trudno trafić.
pub const CORE: f32 = 170.0;
/// Obrazek, odstęp, brzeg wyspy, odstęp między częściami paska i brzeg pigułki.
const SQUARE: f32 = 36.0;
const GAP: f32 = 6.0;
const RIM: f32 = 3.0;
const APART: f32 = 10.0;
const PILL: f32 = 9.0;

/// Najwęższy i najszerszy widget; tyle pozwala `src/style.rs`.
pub fn edges(piece: Piece) -> Option<(f64, f64)> {
    Some(match piece {
        Piece::Weather => (64.0, 360.0),
        Piece::Music | Piece::Github => (150.0, 480.0),
        Piece::Limits => (130.0, 360.0),
        Piece::Openbot => (60.0, 900.0),
        _ => return None,
    })
}

/// Rodziny z paska: obok siebie dzielą wyspę. Pozostałe elementy mają własne.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kin {
    Nav,
    Aside,
}

fn kin(piece: Piece) -> Option<Kin> {
    match piece {
        Piece::Start | Piece::Search | Piece::Assistant | Piece::Apps => Some(Kin::Nav),
        Piece::Tray | Piece::Status | Piece::Notices | Piece::Clock | Piece::Desktop => Some(Kin::Aside),
        _ => None,
    }
}

/// Element ma na wyspach własne szkło.
pub fn lone(piece: Piece) -> bool {
    kin(piece).is_none()
}

/// Szerokości, gdy styl ich nie podaje. Pogodę i nazwę programu dopasowują prawdziwe napisy.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Auto {
    pub weather: f32,
    pub title: f32,
}

impl Default for Auto {
    fn default() -> Self {
        Auto { weather: 150.0, title: 88.0 }
    }
}

impl Auto {
    pub fn of(&self, piece: Piece) -> f32 {
        match piece {
            Piece::Weather => self.weather,
            Piece::Music => 232.0,
            Piece::Github => 300.0,
            Piece::Limits => 190.0,
            Piece::Openbot => 130.0,
            Piece::Title => self.title,
            Piece::Start | Piece::Search | Piece::Assistant => 30.0,
            Piece::Apps => 78.0,
            Piece::Meters => 92.0,
            Piece::Tray => 24.0,
            Piece::Status => 52.0,
            Piece::Notices => 28.0,
            Piece::Clock => 48.0,
            Piece::Desktop => 12.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Rules<'a> {
    pub room: f32,
    /// Tych na pasku nie ma w ogóle.
    pub gone: &'a [Piece],
    /// Wyłączone: zostaje po nich ślad.
    pub off: &'a [Piece],
    pub auto: Auto,
    pub most: [f32; AREAS],
    /// Najmniejszy środek.
    pub core: f32,
}

impl Default for Rules<'_> {
    fn default() -> Self {
        Rules { room: ROOM, gone: &[], off: &[], auto: Auto::default(), most: MOST, core: 0.0 }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Spot {
    pub piece: Piece,
    pub x: f32,
    pub w: f32,
    pub area: usize,
}

/// Szkło pod elementami. `faint` to boki pigułki, które w spoczynku są schowane.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Run {
    pub x: f32,
    pub w: f32,
    pub faint: bool,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Plan {
    pub at: Vec<Spot>,
    pub runs: Vec<Run>,
    /// Ile piksel widgetu ma na podglądzie w każdej części.
    pub k: [f32; AREAS],
    /// Od kiedy do kiedy jest środek.
    pub core: [f32; 2],
}

impl Plan {
    pub fn get(&self, piece: Piece) -> Option<Spot> {
        self.at.iter().find(|spot| spot.piece == piece).copied()
    }
}

#[derive(Default)]
struct Row {
    w: f32,
    at: Vec<(Piece, f32, f32)>,
    runs: Vec<(f32, f32)>,
}

/// Elementy jednej części paska po kolei, liczone od zera.
fn pack(names: &[Piece], islands: bool, width: impl Fn(Piece) -> f32) -> Row {
    let mut row = Row::default();
    let mut run: Option<(f32, Kin)> = None;
    for &name in names {
        let family = if islands { kin(name) } else { None };
        if let Some((from, _)) = run.take_if(|run| Some(run.1) != family) {
            row.w += RIM;
            row.runs.push((from, row.w - from));
        }
        if row.w > 0.0 && run.is_none() {
            row.w += GAP;
        }
        if let (Some(family), None) = (family, run) {
            run = Some((row.w, family));
            row.w += RIM;
        }
        row.at.push((name, row.w, width(name)));
        row.w += width(name);
    }
    if let Some((from, _)) = run {
        row.w += RIM;
        row.runs.push((from, row.w - from));
    }
    row
}

/// Środek stoi na środku ekranu, dopóki boki mają dość miejsca, a widgety maleją w każdej części osobno.
pub fn plan(style: &Style, rules: Rules) -> Plan {
    let Rules { room, gone, off, auto, most, core } = rules;
    let islands = style.bar.look == Glass::Islands;
    let pad = if islands { 10.0 } else { 8.0 };
    let areas: [Vec<Piece>; AREAS] = std::array::from_fn(|area| style.bar.area(area).iter().copied().filter(|name| !gone.contains(name)).collect());
    let grows = |name: Piece| if edges(name).is_some() && !off.contains(&name) { style.widths.get(name).map_or(auto.of(name), |width| width as f32) - PICTURE as f32 } else { 0.0 };
    let sum = |names: &[Piece]| names.iter().map(|name| grows(*name)).sum::<f32>();
    let row = |index: usize, k: f32| {
        pack(&areas[index], islands, |name| if off.contains(&name) { GHOST } else if edges(name).is_some() { SQUARE + grows(name) * k } else { auto.of(name) })
    };
    let [left, center, right] = [0, 1, 2].map(|index| row(index, 0.0).w); // bez tego, co może schudnąć
    let inner = room - 2.0 * (pad + APART);
    let scale = |all: f32, free: f32, index: usize| (free / if all == 0.0 { 1.0 } else { all }).clamp(0.0, most[index]);
    let whole = areas.iter().map(|names| sum(names)).sum::<f32>();
    if style.bar.island {
        return pill(&row, scale(whole, room - left - center - right - 2.0 * (GAP + PILL), 1), room, core);
    }
    let (mut share, mut middle) = (0.0, 0.0); // szerokość lewej strony i środka
    let k = if areas[1].is_empty() && core == 0.0 {
        [0, 1, 2].map(|index| scale(whole, inner - left - right, index)) // przy pustym środku boki dzielą się całym paskiem
    } else {
        let heart = scale(sum(&areas[1]), inner - 2.0 * left.max(right) - center, 1);
        middle = row(1, heart).w.max(core);
        share = ((inner - middle) / 2.0).max(left).min(inner - middle - right);
        [scale(sum(&areas[0]), share - left, 0), heart, scale(sum(&areas[2]), inner - middle - share - right, 2)]
    };
    let rows = [0, 1, 2].map(|index| row(index, k[index]));
    // Na środku ekranu stoi środek tego, co naprawdę widać; śladów po wyłączonych na pasku nie ma.
    let mut plain = rows[1].at.iter().filter(|(name, ..)| !off.contains(name));
    let heart = plain.next().map_or(rows[1].w / 2.0, |first| {
        let last = plain.last().unwrap_or(first);
        (first.1 + last.1 + last.2) / 2.0
    });
    let end = room - pad - rows[2].w;
    let from = pad + APART + share;
    let low = (pad + rows[0].w + APART).min(from);
    let high = (end - APART - rows[1].w).max(from);
    let starts = [pad, (from + middle / 2.0 - heart).max(low).min(high), end];
    let mut all = Plan { k, core: [from, from + middle], ..Plan::default() };
    for (area, (row, start)) in rows.iter().zip(starts).enumerate() {
        all.at.extend(row.at.iter().map(|&(piece, x, w)| Spot { piece, x: start + x, w, area }));
        all.runs.extend(row.runs.iter().map(|&(x, w)| Run { x: start + x, w, faint: false }));
    }
    if !islands {
        all.runs = vec![Run { x: 0.0, w: room, faint: false }];
    }
    all
}

/// Wszystko w jednym rzędzie na środku. W spoczynku na pulpicie stoi sama środkowa część, a boki wysuwają się pod kursorem.
fn pill(row: &dyn Fn(usize, f32) -> Row, k: f32, room: f32, core: f32) -> Plan {
    let rows = [0, 1, 2].map(|index| row(index, k));
    let middle = rows[1].w.max(core);
    let aside = |index: usize| if rows[index].w > 0.0 { rows[index].w + GAP } else { 0.0 };
    let whole = aside(0) + middle + aside(2);
    let from = (room - whole) / 2.0 + aside(0);
    let starts = [from - aside(0), from + (middle - rows[1].w) / 2.0, from + middle + GAP];
    let at = rows.iter().zip(starts).enumerate().flat_map(|(area, (row, start))| row.at.iter().map(move |&(piece, x, w)| Spot { piece, x: start + x, w, area })).collect();
    let runs = vec![Run { x: from - aside(0) - PILL, w: whole + 2.0 * PILL, faint: true }, Run { x: from - PILL, w: middle + 2.0 * PILL, faint: false }];
    Plan { at, runs, k: [k; AREAS], core: [from, from + middle] }
}

/// Wszystkie miejsca, w których element może stanąć, od lewej. `unseen` to te, których tam nie widać.
pub fn places(style: &Style, piece: Piece, unseen: &[Piece]) -> Vec<(usize, Style)> {
    (0..AREAS).flat_map(|area| {
        let nexts = style.bar.area(area).iter().copied().filter(move |other| *other != piece && !unseen.contains(other)).map(Some).chain([None]);
        nexts.map(move |next| (area, style.put(piece, area, next)))
    }).collect()
}

/// Szerokość, którą program przyjmie: między samym obrazkiem a najwęższym napisem nie ma nic.
pub fn fitting(piece: Piece, width: f64) -> f64 {
    let Some((low, high)) = edges(piece) else { return width };
    if piece != Piece::Weather && width < (PICTURE + low) / 2.0 { PICTURE } else { width.round().clamp(low, high) }
}

/// Dok zamiast zwykłej półki; czy naprawdę stoi, zależy jeszcze od przełączników.
pub fn docks(style: &Style) -> bool {
    style.dock.apps && style.bar.edge == Edge::Top
}

#[cfg(test)]
mod tests {
    use super::{super::style::tests::built_in, *};

    fn x(plan: &Plan, piece: Piece) -> f32 {
        plan.get(piece).unwrap().x
    }

    #[test]
    fn pieces_stand_from_left_to_right_and_stay_on_the_bar() {
        for name in ["dockyard", "macos", "island"] {
            let style = built_in(name);
            for room in [420.0, 844.0, 1300.0] {
                let plan = plan(&style, Rules { room, ..Rules::default() });
                assert_eq!(plan.at.iter().map(|spot| spot.piece).collect::<Vec<_>>(), style.bar.all().collect::<Vec<_>>());
                if room >= 844.0 {
                    assert!(plan.at.windows(2).all(|two| two[0].x + two[0].w <= two[1].x + 0.01), "{name} {room}: {plan:?}");
                    assert!(plan.at[0].x >= 0.0 && plan.at.last().is_some_and(|last| last.x + last.w <= room), "{name} {room}");
                }
            }
        }
    }

    #[test]
    fn the_middle_stands_in_the_middle_of_the_screen() {
        let mut mac = built_in("macos").without(Piece::Apps);
        mac = mac.put(Piece::Clock, 1, None);
        let clock = plan(&mac, Rules::default()).get(Piece::Clock).unwrap();
        assert!((clock.x + clock.w / 2.0 - ROOM / 2.0).abs() < 0.5, "{clock:?}");
        // Ślad po wyłączonym nie przesuwa tego, co widać.
        mac = mac.put(Piece::Weather, 1, None);
        let clock = plan(&mac, Rules { off: &[Piece::Weather], ..Rules::default() }).get(Piece::Clock).unwrap();
        assert!((clock.x + clock.w / 2.0 - ROOM / 2.0).abs() < 0.5, "{clock:?}");
    }

    #[test]
    fn neighbours_of_one_family_share_an_island() {
        let style = built_in("dockyard");
        let plan = plan(&style, Rules::default());
        assert_eq!(plan.runs.len(), 2, "{:?}", plan.runs);
        let (nav, start) = (plan.runs[0], x(&plan, Piece::Start));
        assert!((nav.x + 3.0 - start).abs() < 0.01);
        assert!(lone(Piece::Weather) && !lone(Piece::Clock));
    }

    #[test]
    fn the_pill_gathers_everything_around_its_middle() {
        let plan = plan(&built_in("island"), Rules::default());
        let [whole, core] = plan.runs[..] else { panic!() };
        assert!(whole.faint && !core.faint && whole.x < core.x && whole.w > core.w);
        assert!((whole.x + whole.w / 2.0 - ROOM / 2.0).abs() < 0.5);
        let clock = plan.get(Piece::Clock).unwrap();
        assert!(clock.x > core.x && clock.x < core.x + core.w);
    }

    #[test]
    fn a_width_is_a_picture_or_a_readable_strip() {
        assert_eq!([90.0, 100.0, 149.0, 700.0].map(|width| fitting(Piece::Music, width)), [42.0, 150.0, 150.0, 480.0]);
        assert_eq!([10.0, 80.4].map(|width| fitting(Piece::Weather, width)), [64.0, 80.0]);
        assert_eq!((fitting(Piece::Limits, 85.0), fitting(Piece::Limits, 87.0)), (42.0, 130.0));
    }

    #[test]
    fn every_place_is_offered_once() {
        let style = built_in("dockyard");
        let all = places(&style, Piece::Weather, &[]);
        assert_eq!(all.len(), style.bar.all().count() - 1 + 3);
        assert_eq!(all[1].1.bar.left[..2], [Piece::Music, Piece::Weather]);
        assert_eq!(places(&style, Piece::Weather, &[Piece::Music]).len(), all.len() - 1);
    }
}
