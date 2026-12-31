//! Wymiary paska, wspólne wszystkim jego częściom. Liczą się z wysokości, którą podaje styl.

use crate::look::{Bar, Edge, Glass};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rail {
    pub height: f32,
    /// Wysokość przycisku (`--cell`).
    pub cell: f32,
    /// Wysokość wyspy albo pasa (`--high`).
    pub high: f32,
    /// Bok zwykłej ikony (`--sign`).
    pub sign: f32,
    /// Bok obrazka w widgecie (`--picture`).
    pub picture: f32,
    /// Na niskim pasku wszystko stoi w jednym wierszu.
    pub low: bool,
    pub strip: bool,
    /// Pasek jest pigułką.
    pub island: bool,
    pub edge: Edge,
}

/// Na niższym pasku tekst ma jeden wiersz zamiast dwóch.
pub const LOW: f32 = 42.0;

impl Rail {
    pub fn new(bar: &Bar) -> Self {
        let strip = bar.look == Glass::Strip;
        let cell = (bar.height - if strip { 6.0 } else { 10.0 }).min(34.0);
        Rail {
            height: bar.height,
            cell,
            high: if strip { bar.height } else { bar.height - 6.0 },
            sign: ((cell * 0.72 / 2.0).round() * 2.0).min(20.0),
            picture: cell - 2.0,
            low: bar.height < LOW,
            strip,
            island: bar.island,
            edge: bar.edge,
        }
    }

    /// Wysokość widgetu: wyspa ze szkła albo pole, które rozjaśnia się na pasie.
    pub fn widget(&self) -> f32 {
        if self.strip { (self.height - 6.0).min(42.0) } else { self.high }
    }
}

/// Co widget mówi o swojej szerokości: tyle, ile zajmuje w kolejnych, coraz węższych postaciach.
pub type Widths = Vec<f32>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_follow_the_height() {
        let usual = Rail::new(&Bar::default());
        assert_eq!((usual.cell, usual.high, usual.sign, usual.picture, usual.low, usual.widget()), (34.0, 42.0, 20.0, 32.0, false, 42.0));
        let thin = Rail::new(&Bar { height: 28.0, look: Glass::Strip, ..Bar::default() });
        assert_eq!((thin.cell, thin.high, thin.sign, thin.picture, thin.low, thin.widget()), (22.0, 28.0, 16.0, 20.0, true, 22.0));
    }
}
