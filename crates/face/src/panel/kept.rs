//! Szerokości widgetów z poprzedniego uruchomienia. Liczby i napisy przychodzą po kilku sekundach, a bez tej
//! pamięci cały pasek przestawiałby się przy każdym starcie, także po aktualizacji.

use crate::look::{Piece, Style};
use std::collections::HashMap;

/// Dłużej nie trzymamy miejsca dla kogoś, kto nie odpowiada.
const PATIENCE: f64 = 20_000.0;
const NAMES: [(Piece, &str); 4] = [(Piece::Weather, "weather"), (Piece::Github, "github"), (Piece::Limits, "limits"), (Piece::Openbot, "openbot")];

fn name(piece: Piece) -> Option<&'static str> {
    NAMES.iter().find(|one| one.0 == piece).map(|one| one.1)
}

/// Dla jakiego paska jest ta szerokość.
fn shape(piece: Piece, style: &Style) -> String {
    let chosen = match piece {
        Piece::Weather => style.widths.weather,
        Piece::Github => style.widths.github,
        Piece::Limits => style.widths.limits,
        _ => style.widths.openbot,
    };
    format!("{:?},{},{}", style.bar.look, style.bar.height, chosen.map_or(String::new(), |width| width.to_string()))
}

pub struct Kept {
    known: HashMap<String, (f32, String)>,
    waiting: Vec<Piece>,
    since: Option<f64>,
    changed: bool,
}

impl Kept {
    /// `text` to zapis z poprzedniego razu; zepsuty zastąpi następny.
    pub fn read(text: &str) -> Self {
        Kept { known: serde_json::from_str(text).unwrap_or_default(), waiting: NAMES.iter().map(|one| one.0).collect(), since: None, changed: false }
    }

    /// Przyszła prawdziwa treść.
    pub fn settle(&mut self, piece: Piece) {
        self.waiting.retain(|one| *one != piece);
    }

    /// Zwraca, za ile milisekund skończy się cierpliwość.
    pub fn step(&mut self, now: f64) -> Option<f64> {
        let since = *self.since.get_or_insert(now);
        if self.waiting.is_empty() {
            return None;
        }
        let left = since + PATIENCE - now;
        if left <= 0.0 {
            self.waiting.clear();
        }
        (left > 0.0).then_some(left)
    }

    /// Ile miejsca trzymać, zanim przyjdzie prawdziwa treść. `None`: nie wiadomo albo już przyszła.
    pub fn width(&self, piece: Piece, style: &Style) -> Option<f32> {
        let (width, mine) = self.known.get(name(piece)?)?;
        (self.waiting.contains(&piece) && *width > 0.0 && *mine == shape(piece, style)).then_some(*width)
    }

    /// Zapamiętuje to, co stoi na pasku; `0`: widgetu nie ma.
    pub fn keep(&mut self, piece: Piece, width: f32, style: &Style) {
        let Some(name) = name(piece).filter(|_| !self.waiting.contains(&piece)) else { return };
        let next = (width, shape(piece, style));
        if self.known.get(name) != Some(&next) {
            self.known.insert(name.into(), next);
            self.changed = true;
        }
    }

    /// Nowy zapis, o ile coś się zmieniło od poprzedniego.
    pub fn text(&mut self) -> Option<String> {
        std::mem::take(&mut self.changed).then(|| serde_json::to_string(&self.known).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_width_is_held_until_the_content_comes() {
        let style = Style::default();
        let mut first = Kept::read("zepsute");
        first.keep(Piece::Weather, 200.0, &style);
        assert_eq!(first.text(), None, "zanim przyjdzie treść, nie ma czego zapisać");
        first.settle(Piece::Weather);
        first.keep(Piece::Weather, 200.0, &style);
        let text = first.text().expect("zapis");
        assert_eq!(first.text(), None);

        let mut next = Kept::read(&text);
        assert_eq!(next.step(0.0), Some(PATIENCE));
        assert_eq!((next.width(Piece::Weather, &style), next.width(Piece::Github, &style), next.width(Piece::Clock, &style)), (Some(200.0), None, None));
        let mut other = style.clone();
        other.widths.weather = Some(120.0);
        assert_eq!(next.width(Piece::Weather, &other), None, "inny pasek");
        assert_eq!(next.step(PATIENCE), None);
        assert_eq!(next.width(Piece::Weather, &style), None);
    }
}
