//! Prostokąty, odstępy i przekształcenia. Wszystko w pikselach logicznych, takich jak w CSS.

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

pub const fn pt(x: f32, y: f32) -> Point {
    Point { x, y }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Size {
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub const fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

impl Rect {
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn center(&self) -> Point {
        pt(self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    /// Kwadrat o takim boku na środku.
    pub fn middle(&self, side: f32) -> Rect {
        let c = self.center();
        rect(c.x - side / 2.0, c.y - side / 2.0, side, side)
    }
    pub fn grow(&self, by: f32) -> Rect {
        self.inset(Edges::all(-by))
    }
    pub fn inset(&self, e: Edges) -> Rect {
        rect(self.x + e.l, self.y + e.t, (self.w - e.l - e.r).max(0.0), (self.h - e.t - e.b).max(0.0))
    }
    pub fn shift(&self, x: f32, y: f32) -> Rect {
        rect(self.x + x, self.y + y, self.w, self.h)
    }
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x && p.x < self.right() && p.y >= self.y && p.y < self.bottom()
    }
    pub fn is_empty(&self) -> bool {
        self.w <= 0.0 || self.h <= 0.0
    }
    pub fn union(&self, o: &Rect) -> Rect {
        if self.is_empty() {
            return *o;
        }
        if o.is_empty() {
            return *self;
        }
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        rect(x, y, self.right().max(o.right()) - x, self.bottom().max(o.bottom()) - y)
    }
    pub fn cut(&self, o: &Rect) -> Rect {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        rect(x, y, (self.right().min(o.right()) - x).max(0.0), (self.bottom().min(o.bottom()) - y).max(0.0))
    }
    /// Krawędzie na całych pikselach ekranu, jak w przeglądarce.
    pub fn snap(&self, scale: f32) -> Rect {
        let r = |v: f32| (v * scale).round() / scale;
        let (x, y) = (r(self.x), r(self.y));
        rect(x, y, r(self.right()) - x, r(self.bottom()) - y)
    }
}

/// Odstępy z czterech stron: lewa, góra, prawa, dół.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Edges {
    pub l: f32,
    pub t: f32,
    pub r: f32,
    pub b: f32,
}

impl Edges {
    pub const fn all(v: f32) -> Self {
        Edges { l: v, t: v, r: v, b: v }
    }
    /// Jak `padding: pion poziom`.
    pub const fn sides(v: f32, h: f32) -> Self {
        Edges { l: h, t: v, r: h, b: v }
    }
    /// Kolejność z CSS: góra, prawa, dół, lewa.
    pub const fn css(t: f32, r: f32, b: f32, l: f32) -> Self {
        Edges { l, t, r, b }
    }
    pub fn across(&self) -> f32 {
        self.l + self.r
    }
    pub fn down(&self) -> f32 {
        self.t + self.b
    }
}

/// Przekształcenie płaszczyzny; najpierw to, potem `then`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Mat {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub x: f32,
    pub y: f32,
}

impl Default for Mat {
    fn default() -> Self {
        Mat::ID
    }
}

impl Mat {
    pub const ID: Mat = Mat { a: 1.0, b: 0.0, c: 0.0, d: 1.0, x: 0.0, y: 0.0 };

    pub fn shift(x: f32, y: f32) -> Self {
        Mat { x, y, ..Mat::ID }
    }
    pub fn scale(x: f32, y: f32) -> Self {
        Mat { a: x, d: y, ..Mat::ID }
    }
    pub fn turn(degrees: f32) -> Self {
        let (s, c) = degrees.to_radians().sin_cos();
        Mat { a: c, b: s, c: -s, d: c, x: 0.0, y: 0.0 }
    }
    pub fn then(&self, o: &Mat) -> Mat {
        Mat {
            a: self.a * o.a + self.b * o.c,
            b: self.a * o.b + self.b * o.d,
            c: self.c * o.a + self.d * o.c,
            d: self.c * o.b + self.d * o.d,
            x: self.x * o.a + self.y * o.c + o.x,
            y: self.x * o.b + self.y * o.d + o.y,
        }
    }
    /// To samo wokół punktu.
    pub fn around(&self, p: Point) -> Mat {
        Mat::shift(-p.x, -p.y).then(self).then(&Mat::shift(p.x, p.y))
    }
    pub fn apply(&self, p: Point) -> Point {
        pt(p.x * self.a + p.y * self.c + self.x, p.x * self.b + p.y * self.d + self.y)
    }
    /// Przekształcenie, które skleja wszystko w kreskę, nie ma odwrotności.
    pub fn back(&self) -> Option<Mat> {
        let k = self.a * self.d - self.b * self.c;
        if k.abs() < 1e-6 {
            return None;
        }
        let (a, b, c, d) = (self.d / k, -self.b / k, -self.c / k, self.a / k);
        Some(Mat { a, b, c, d, x: -(self.x * a + self.y * c), y: -(self.x * b + self.y * d) })
    }
    /// Najmniejszy prostokąt, w którym mieści się przekształcony.
    pub fn bounds(&self, r: &Rect) -> Rect {
        let p = [pt(r.x, r.y), pt(r.right(), r.y), pt(r.x, r.bottom()), pt(r.right(), r.bottom())].map(|p| self.apply(p));
        let (x, y) = (p.iter().map(|p| p.x).fold(f32::MAX, f32::min), p.iter().map(|p| p.y).fold(f32::MAX, f32::min));
        let (right, bottom) = (p.iter().map(|p| p.x).fold(f32::MIN, f32::max), p.iter().map(|p| p.y).fold(f32::MIN, f32::max));
        rect(x, y, right - x, bottom - y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_can_be_taken_back() {
        let m = Mat::turn(30.0).then(&Mat::scale(1.2, 0.7)).around(pt(12.0, 5.0));
        let p = m.back().unwrap().apply(m.apply(pt(3.0, 9.0)));
        assert!((p.x - 3.0).abs() < 1e-3 && (p.y - 9.0).abs() < 1e-3);
        assert!(Mat::scale(0.0, 1.0).back().is_none());
        let fixed = Mat::scale(2.0, 2.0).around(pt(10.0, 10.0));
        assert_eq!(fixed.apply(pt(10.0, 10.0)), pt(10.0, 10.0));
    }

    #[test]
    fn edges_land_on_whole_pixels() {
        assert_eq!(rect(0.4, 1.6, 10.3, 5.0).snap(1.0), rect(0.0, 2.0, 11.0, 5.0));
        assert_eq!(rect(0.4, 0.0, 1.0, 1.0).snap(1.5), rect(2.0 / 3.0, 0.0, 2.0 / 3.0, 4.0 / 3.0));
    }
}
