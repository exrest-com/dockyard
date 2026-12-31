//! Powiększanie w doku: ikony dążą do swojego powiększenia, a sąsiednie odsuwają się, żeby się nie nakładały.

const SPREAD: f32 = 2.0; // od ilu odstępów ikon w bok powiększenie gaśnie
const CAP: f32 = 170.0; // najwięcej, o ile półka urośnie łącznie; po połowie z każdej strony mieści się w marginesie okna
const STEP: f32 = 0.35; // taką część brakującej drogi ikona pokonuje w jednym kroku
/// Czas jednego kroku. Strona robiła go z każdym odświeżeniem ekranu, więc na szybkim monitorze dok był kilka razy żwawszy niż na
/// zwykłym. Ten czas leży pośrodku i na każdym monitorze jest taki sam.
const BEAT: f64 = 8.0;

/// Miejsce ikony w spoczynku, wzdłuż krawędzi i od początku listy.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Spot {
    pub start: f32,
    pub long: f32,
}

/// Dokąd ikony mają urosnąć, gdy wskaźnik jest w tym miejscu listy.
pub fn goals(rest: &[Spot], cursor: Option<f32>, zoom: f32) -> Vec<f32> {
    let Some(cursor) = cursor else { return vec![1.0; rest.len()] };
    let mut goals: Vec<f32> = rest.iter().map(|spot| {
        let far = ((spot.start + spot.long / 2.0 - cursor).abs() / (spot.long + 2.0)).min(SPREAD);
        1.0 + (zoom - 1.0) * (1.0 + (std::f32::consts::PI * far / SPREAD).cos()) / 2.0
    }).collect();
    let wanted: f32 = goals.iter().zip(rest).map(|(size, spot)| spot.long * (size - 1.0)).sum();
    if wanted > CAP {
        goals.iter_mut().for_each(|size| *size = 1.0 + (*size - 1.0) * CAP / wanted);
    }
    goals
}

/// O ile zbliżyć się do celu po takim czasie. Pierwsza klatka to jeden krok.
pub fn pull(since: Option<f64>) -> f32 {
    since.map_or(STEP, |ms| 1.0 - (1.0 - STEP).powf((ms / BEAT) as f32))
}

/// Nowa wielkość; blisko celu od razu staje na miejscu, żeby ruch miał koniec.
pub fn near(now: f32, goal: f32, pull: f32) -> f32 {
    let next = now + (goal - now) * pull;
    if (goal - next).abs() < 0.002 { goal } else { next }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Row {
    /// O ile rząd jest dłuższy niż w spoczynku.
    pub grown: f32,
    /// Przesunięcie środka każdej ikony.
    pub shift: Vec<f32>,
    /// O ile odsuwa się to, co stoi tuż przed ikoną; ostatnia wartość jest dla tego, co stoi za wszystkimi.
    pub push: Vec<f32>,
}

pub fn part(rest: &[Spot], sizes: &[f32]) -> Row {
    let grown = rest.iter().zip(sizes).map(|(spot, size)| spot.long * (size - 1.0)).sum::<f32>();
    let Some(first) = rest.first() else { return Row { push: vec![0.0], ..Row::default() } };
    let mut row = Row { grown, ..Row::default() };
    let mut at = first.start - grown / 2.0; // początek widocznego rzędu
    for (i, (spot, size)) in rest.iter().zip(sizes).enumerate() {
        if i > 0 {
            at += spot.start - (rest[i - 1].start + rest[i - 1].long); // odstępy nie rosną
        }
        let long = spot.long * size;
        row.push.push(at - spot.start);
        row.shift.push(at + long / 2.0 - (spot.start + spot.long / 2.0));
        at += long;
    }
    let last = rest[rest.len() - 1];
    row.push.push(at - (last.start + last.long));
    row
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rest(count: usize) -> Vec<Spot> {
        (0..count).map(|i| Spot { start: i as f32 * 60.0, long: 58.0 }).collect()
    }

    #[test]
    fn the_icon_under_the_pointer_grows_the_most_and_far_ones_not_at_all() {
        let goals = goals(&rest(7), Some(3.0 * 60.0 + 29.0), 1.5);
        assert_eq!(goals[3], 1.5);
        assert!(goals[2] > 1.2 && (goals[2] - goals[4]).abs() < 1e-4, "{goals:?}");
        assert!(goals[1] < 1.0001 && goals[0] == goals[1], "{goals:?}");
        assert_eq!(super::goals(&rest(3), None, 1.5), [1.0; 3]);
    }

    #[test]
    fn the_shelf_never_grows_past_its_window() {
        let (rest, zoom) = ([Spot { start: 0.0, long: 78.0 }, Spot { start: 80.0, long: 78.0 }, Spot { start: 160.0, long: 78.0 }], 3.0);
        let row = part(&rest, &goals(&rest, Some(119.0), zoom));
        assert!((row.grown - CAP).abs() < 0.01, "{}", row.grown);
    }

    #[test]
    fn grown_icons_keep_their_gaps() {
        let rest = rest(5);
        let sizes = [1.0, 1.2, 1.5, 1.1, 1.0];
        let row = part(&rest, &sizes);
        let ends: Vec<(f32, f32)> = rest.iter().zip(&row.shift).zip(sizes).map(|((spot, shift), size)| {
            let (middle, half) = (spot.start + spot.long / 2.0 + shift, spot.long * size / 2.0);
            (middle - half, middle + half)
        }).collect();
        assert!(ends.windows(2).all(|pair| (pair[1].0 - pair[0].1 - 2.0).abs() < 1e-3), "{ends:?}");
        assert!((ends[0].0 + row.grown / 2.0).abs() < 1e-3 && (row.push[0] + row.grown / 2.0).abs() < 1e-3);
        assert!((row.push[5] - row.grown / 2.0).abs() < 1e-3, "koniec idzie za ostatnią ikoną");
        assert_eq!(part(&[], &[]).push, [0.0]);
    }

    #[test]
    fn the_same_speed_on_every_monitor() {
        let (mut slow, mut fast) = (1.0f32, 1.0f32);
        (0..6).for_each(|_| slow = near(slow, 1.5, pull(Some(16.0))));
        (0..24).for_each(|_| fast = near(fast, 1.5, pull(Some(4.0))));
        assert!((slow - fast).abs() < 0.003, "{slow} {fast}");
        assert_eq!(near(1.4995, 1.5, STEP), 1.5);
    }
}
