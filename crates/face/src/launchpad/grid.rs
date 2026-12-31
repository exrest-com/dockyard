//! Rachunek, z którego powstaje siatka.

use canvas::geom::{pt, Point, Size};
use serde::{Deserialize, Serialize};

/// Ustawienia siatki. `None` znaczy „automatycznie”. Granic pilnuje też program (src/launchpad.rs).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Grid {
    pub icon: Option<u16>,
    pub cols: Option<u8>,
    pub rows: Option<u8>,
}

/// Miejsce zajęte przy krawędziach ekranu: pasek i dok.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Free {
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
}

pub const ICON: (u16, u16) = (48, 128);
pub const COLS: (u8, u8) = (3, 12);
pub const ROWS: (u8, u8) = (2, 8);
/// Największa ikona, jaką siatka dobiera sama.
const LARGEST: f32 = 88.0;
/// Do tylu maleje ikona, żeby się zmieścić.
const SMALLEST: f32 = 40.0;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Shape {
    pub cols: usize,
    pub rows: usize,
    /// Tyle mieści strona.
    pub per: usize,
    pub icon: f32,
    pub cell: Size,
    pub left: f32,
    pub top: f32,
    /// Szerokość miejsca na nazwę.
    pub slot: f32,
}

/// Układa siatkę na ekranie. Wybrana wielkość ikon zostaje, dopóki się mieszczą.
pub fn arrange(size: Size, free: Free, grid: Grid) -> Shape {
    let (head, foot) = (free.top + 92.0, free.bottom + 54.0); // pole szukania i kropki stron
    let wide = size.w - free.left - free.right;
    let (usable, height) = (wide * 0.86, size.h - head - foot);
    let wish = grid.icon.map(f32::from);
    // Duże ikony potrzebują miejsca, więc siatka dobierana sama ma ich wtedy mniej.
    let count = |given: Option<u8>, room: f32, step: f32, most: f32, least: f32| {
        let given = given.map_or_else(|| (room / step).floor().clamp(1.0, most), f32::from);
        given.clamp(1.0, (room / least).floor().max(1.0))
    };
    let across = count(grid.cols, usable, (wish.unwrap_or(0.0) + 56.0).max(140.0), 7.0, SMALLEST + 22.0);
    let down = count(grid.rows, height, (wish.unwrap_or(0.0) + 52.0).max(122.0), 5.0, SMALLEST + 44.0);
    let (w, h) = (usable / across, height / down);
    let usual = (h * 0.52).min(w * 0.5).min(LARGEST);
    let icon = 2.0 * (wish.unwrap_or(usual).min(h - 44.0).min(w - 22.0).max(SMALLEST) / 2.0).floor();
    // Odstępy rosną z ikoną i z ekranem, ale w granicach: nie ma ani zbitej kupki na środku, ani rozsypanych ikon.
    let cell = Size { w: (w * 0.72).max(icon * 1.4 + 90.0).min(icon * 1.6 + 130.0).min(w), h: (h * 0.76).max(icon * 1.3 + 62.0).min(icon * 1.3 + 92.0).min(h) };
    Shape {
        cols: across as usize, rows: down as usize, per: (across * down) as usize, icon, cell,
        left: free.left + (wide - across * cell.w) / 2.0,
        top: head + (height - down * cell.h) / 2.0,
        slot: (cell.w - 12.0).min(icon + 76.0),
    }
}

impl Shape {
    /// Gdzie na swojej stronie stoi pozycja o tym numerze: środek ikony.
    pub fn center(&self, index: usize) -> Point {
        let at = index % self.per.max(1);
        pt(
            self.left + ((at % self.cols) as f32 + 0.5) * self.cell.w,
            self.top + (at / self.cols) as f32 * self.cell.h + (self.cell.h - self.icon - 28.0) / 2.0 + self.icon / 2.0,
        )
    }
    /// Wielkość pisma nazw.
    pub fn font(&self) -> f32 {
        (self.icon * 0.15).clamp(13.0, 15.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOCK: Free = Free { top: 32.0, bottom: 76.0, left: 0.0, right: 0.0 };
    fn shape(w: f32, h: f32, icon: Option<u16>, cols: Option<u8>, rows: Option<u8>) -> Shape {
        arrange(Size { w, h }, DOCK, Grid { icon, cols, rows })
    }

    #[test]
    fn the_grid_fits_every_screen() {
        for (w, h, cols, rows) in [(2560.0, 1440.0, 7, 5), (1920.0, 1080.0, 7, 5), (1100.0, 700.0, 6, 3)] {
            let shape = shape(w, h, None, None, None);
            assert_eq!((shape.cols, shape.rows, shape.per), (cols, rows, cols * rows));
            let low = shape.center(shape.per - 1).y + shape.icon / 2.0 + 9.0 + shape.font() * 1.3;
            assert!(low < h - 76.0 - 48.0 && shape.center(0).y - shape.icon / 2.0 > 32.0 + 76.0, "{shape:?}");
        }
        // To samo co strona na ekranie 1280 na 800.
        let small = shape(1280.0, 800.0, None, None, None);
        assert!(small.icon == 70.0 && (small.slot - 145.257).abs() < 0.001);
        assert!((small.center(0).x - 168.228).abs() < 0.01 && (small.center(0).y - 178.25).abs() < 0.01, "{:?}", small.center(0));
    }

    #[test]
    fn what_was_chosen_stays_until_it_does_not_fit() {
        let chosen = shape(1920.0, 1080.0, Some(64), Some(5), Some(3));
        assert_eq!((chosen.icon, chosen.cols, chosen.rows), (64.0, 5, 3));
        let tight = shape(1920.0, 1080.0, Some(110), Some(12), Some(8));
        assert!(tight.cols == 12 && tight.icon < 110.0 && tight.icon >= 40.0, "{tight:?}");
        assert!(tight.icon + 9.0 + tight.font() * 1.3 < tight.cell.h && tight.slot < tight.cell.w);
        let side = arrange(Size { w: 1280.0, h: 800.0 }, Free { left: 86.0, ..Free::default() }, Grid { icon: None, cols: Some(12), rows: Some(3) });
        assert!(side.left >= 86.0 && ((side.left + side.cols as f32 * side.cell.w / 2.0) - 683.0).abs() < 0.01);
    }
}
