//! Krawędź ekranu, przy której stoi półka. Kolejność ikon biegnie wzdłuż niej: na dole w prawo, a z boku w dół. Reszta modułu liczy
//! wzdłuż i w głąb ekranu, a na zwykłe współrzędne zamienia to dopiero tutaj, więc każdy ruch jest opisany raz.

use crate::look::Side;
use canvas::geom::{pt, rect, Point, Rect};

impl Side {
    pub fn upright(self) -> bool {
        self != Side::Bottom
    }
    /// Kierunek w głąb ekranu.
    pub fn inward(self) -> (f32, f32) {
        match self {
            Side::Bottom => (0.0, -1.0),
            Side::Left => (1.0, 0.0),
            Side::Right => (-1.0, 0.0),
        }
    }
    /// Przesunięcie o tyle pikseli w głąb ekranu.
    pub fn deep(self, px: f32) -> (f32, f32) {
        let (x, y) = self.inward();
        (x * px, y * px)
    }
    /// Punkt przy krawędzi, od którego coś rośnie, w częściach pudełka.
    pub fn root(self) -> (f32, f32) {
        match self {
            Side::Bottom => (0.5, 1.0),
            Side::Left => (0.0, 0.5),
            Side::Right => (1.0, 0.5),
        }
    }
    /// Położenie wzdłuż krawędzi.
    pub fn along(self, p: Point) -> f32 {
        if self.upright() { p.y } else { p.x }
    }
    /// Początek i długość pudełka wzdłuż krawędzi.
    pub fn span(self, r: &Rect) -> (f32, f32) {
        if self.upright() { (r.y, r.h) } else { (r.x, r.w) }
    }
    /// Pudełko z położenia i rozmiaru wzdłuż krawędzi oraz w poprzek.
    pub fn lay(self, (start, long): (f32, f32), (cross, thick): (f32, f32)) -> Rect {
        if self.upright() { rect(cross, start, thick, long) } else { rect(start, cross, long, thick) }
    }
    /// Przesunięcie wzdłuż krawędzi.
    pub fn slide(self, px: f32) -> (f32, f32) {
        if self.upright() { (0.0, px) } else { (px, 0.0) }
    }
    /// Jak daleko w głąb ekranu od pudełka jest punkt; ujemne nad nim.
    pub fn far(self, r: &Rect, p: Point) -> f32 {
        match self {
            Side::Bottom => r.y - p.y,
            Side::Left => p.x - r.right(),
            Side::Right => r.x - p.x,
        }
    }
    /// Punkt cofnięty nad pudełko, gdy wyszedł z niego w głąb ekranu.
    pub fn onto(self, r: &Rect, p: Point) -> Point {
        match self {
            Side::Bottom => pt(p.x, p.y.max(r.y)),
            Side::Left => pt(p.x.min(r.right()), p.y),
            Side::Right => pt(p.x.max(r.x), p.y),
        }
    }
}
