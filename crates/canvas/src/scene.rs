//! Z ułożonego drzewa robi warstwy z poleceniami i listę miejsc, które na coś odpowiadają.

use crate::{
    color::Color,
    geom::{rect, Mat, Point, Rect, Size},
    gfx::{Cmd, Paint, Pen, Shape},
    node::{Id, Kind, Node, On, Part, Placed, Ring, Role},
    svg::{Icon, Ink},
};
use std::rc::Rc;

/// Warstwa: własny obraz, położenie i dzieci, które leżą nad nim. Współrzędne liczą się od rogu jej elementu.
#[derive(Clone, PartialEq, Debug)]
pub struct Sheet {
    pub id: Id,
    /// Do współrzędnych rodzica.
    pub mat: Mat,
    pub opacity: f32,
    /// Przycięcie we współrzędnych rodzica.
    pub clip: Option<(Rect, f32)>,
    pub sharp: f32,
    pub cmds: Vec<Cmd>,
    pub kids: Vec<Sheet>,
}

impl Sheet {
    fn new(id: Id) -> Self {
        Sheet { id, mat: Mat::ID, opacity: 1.0, clip: None, sharp: 1.0, cmds: Vec::new(), kids: Vec::new() }
    }
    /// Wszystkie warstwy jako jeden rysunek.
    pub fn flat(&self) -> Vec<Cmd> {
        let mut all = Vec::new();
        self.pour(&mut all);
        all
    }
    fn pour(&self, all: &mut Vec<Cmd>) {
        if self.opacity <= 0.0 {
            return;
        }
        if let Some(clip) = self.clip {
            all.push(Cmd::Push { mat: Mat::ID, clip: Some(clip), opacity: 1.0, mask: None });
        }
        all.push(Cmd::Push { mat: self.mat, clip: None, opacity: self.opacity, mask: None });
        all.extend(self.cmds.iter().cloned());
        self.kids.iter().for_each(|kid| kid.pour(all));
        all.push(Cmd::Pop);
        if self.clip.is_some() {
            all.push(Cmd::Pop);
        }
    }
    pub fn count(&self) -> usize {
        1 + self.kids.iter().map(Sheet::count).sum::<usize>()
    }
}

/// Miejsce, które odpowiada na wskaźnik albo ma nazwę.
pub struct Hit<M> {
    pub id: Option<Id>,
    pub rect: Rect,
    /// Z jego współrzędnych do okna.
    pub mat: Mat,
    pub clip: Option<Rect>,
    /// Najbliższe takie miejsce wyżej w drzewie.
    pub up: Option<usize>,
    pub on: On<M>,
}

impl<M> Hit<M> {
    pub fn holds(&self, p: Point) -> bool {
        self.clip.is_none_or(|clip| clip.contains(p)) && self.mat.back().is_some_and(|back| self.rect.contains(back.apply(p)))
    }
    /// Prostokąt w oknie.
    pub fn bounds(&self) -> Rect {
        self.mat.bounds(&self.rect)
    }
}

pub struct Scene<M> {
    pub root: Sheet,
    pub hits: Vec<Hit<M>>,
    /// Rozmiary zawartości przewijanych miejsc: widoczny i cały.
    pub rolls: Vec<(Id, Size, Size)>,
    /// Napisy z ekranu, do prób i dla czytnika.
    pub said: Vec<(String, Rect)>,
    /// Kursor pola, które ma klawiaturę, w oknie.
    pub caret: Option<Rect>,
}

/// Element z klawiaturą i to, jak go pokazać.
#[derive(Clone, Copy, Debug)]
pub struct Focus {
    pub id: Id,
    /// Obwódka także na przyciskach, a nie tylko na polach.
    pub keys: bool,
    /// Okno ma klawiaturę.
    pub active: bool,
    pub ring: Color,
}

#[derive(Clone)]
struct Now {
    /// Róg warstwy we współrzędnych układu.
    origin: Point,
    /// Przekształcenia od początku warstwy.
    mat: Mat,
    opacity: f32,
    clip: Option<(Rect, f32)>,
    /// To samo w oknie, dla wskaźnika.
    window: Mat,
    seen: Option<Rect>,
    ink: Color,
    up: Option<usize>,
    off: bool,
}

struct Maker<M> {
    focus: Option<Focus>,
    caret: Option<Rect>,
    scale: f32,
    /// Położenie okna na monitorze, dla szkła.
    at: Point,
    hits: Vec<Hit<M>>,
    rolls: Vec<(Id, Size, Size)>,
    said: Vec<(String, Rect)>,
    count: usize,
}

pub fn build<M>(tree: Node<M>, placed: Placed, ink: Color, scale: f32, at: Point) -> Scene<M> {
    build_for(tree, placed, ink, scale, at, None)
}

/// To samo, gdy któryś element ma klawiaturę.
pub fn build_for<M>(tree: Node<M>, placed: Placed, ink: Color, scale: f32, at: Point, focus: Option<Focus>) -> Scene<M> {
    let mut maker = Maker { focus, caret: None, scale, at, hits: Vec::new(), rolls: Vec::new(), said: Vec::new(), count: 0 };
    let mut root = Sheet::new(Id(0));
    let now = Now { origin: Point::default(), mat: Mat::ID, opacity: 1.0, clip: None, window: Mat::ID, seen: None, ink, up: None, off: false };
    maker.node(tree, placed, &mut root, now);
    Scene { root, hits: maker.hits, rolls: maker.rolls, said: maker.said, caret: maker.caret }
}


fn cut(old: Option<(Rect, f32)>, r: Rect, round: f32) -> (Rect, f32) {
    match old {
        Some((clip, was)) => {
            let both = clip.cut(&r);
            (both, if both == r { round } else if both == clip { was } else { 0.0 })
        }
        None => (r, round),
    }
}

/// Wszystko, co jest napisane w elemencie, po kolei.
fn written<M>(kind: &Kind, kids: &[Node<M>]) -> String {
    let own = if let Kind::Text(text) = kind { text.words.clone() } else { String::new() };
    std::iter::once(own).chain(kids.iter().map(|kid| written(&kid.kind, &kid.kids))).filter(|words| !words.is_empty()).collect::<Vec<_>>().join(" ")
}

impl<M> Maker<M> {
    fn node(&mut self, n: Node<M>, p: Placed, sheet: &mut Sheet, mut now: Now) {
        self.count += 1;
        let Node { id, kind, look, on, kids, lay, .. } = n;
        if look.opacity <= 0.0 {
            return;
        }
        now.ink = look.ink.unwrap_or(now.ink);
        now.off |= on.off;
        let here = p.rect.shift(-now.origin.x, -now.origin.y);
        let turned = look.mat != Mat::ID;
        let own = if turned { look.mat.around(Point { x: here.x + here.w * look.pivot.0, y: here.y + here.h * look.pivot.1 }) } else { Mat::ID };

        // Własna warstwa: liczy od rogu elementu, a w rodzicu zostaje tylko jej położenie.
        if let Some(layer) = look.layer {
            let spot = here.snap(self.scale);
            let mut own_sheet = Sheet::new(id.unwrap_or(Id(crate::mix(&[0x1a7e4, self.count as u64]))));
            own_sheet.mat = Mat::shift(spot.x, spot.y).then(&own).then(&now.mat);
            own_sheet.opacity = look.opacity * now.opacity;
            own_sheet.clip = now.clip;
            own_sheet.sharp = layer.sharp;
            let window = Mat::shift(spot.x, spot.y).then(&own).then(&now.window);
            let within = Now { origin: Point { x: p.rect.x, y: p.rect.y }, mat: Mat::ID, opacity: 1.0, clip: None, window, ..now };
            let look = crate::node::Look { layer: None, opacity: 1.0, mat: Mat::ID, ..look };
            self.node(Node { id, kind, look, on, kids, lay, memo: Default::default() }, p, &mut own_sheet, within);
            sheet.kids.push(own_sheet);
            return;
        }

        let r = here.snap(self.scale);
        let simple = !matches!(kind, Kind::Box | Kind::Draw(_) | Kind::Own(_)) && kids.is_empty() && look.fill.is_none() && look.mask.is_none() && !look.clip;
        // Części z własnym kolorem nie widzą krycia całej ikony, więc razem blakną tylko jako grupa.
        let simple = simple && !matches!(&kind, Kind::Icon { parts, .. } if parts.iter().any(|part| part.ink.is_some()));
        let group = turned || look.mask.is_some() || (look.opacity < 1.0 && !simple);
        if group {
            sheet.cmds.push(Cmd::Push { mat: own, clip: None, opacity: look.opacity, mask: look.mask.clone().map(|mask| lay_paint(mask, r)) });
            now.mat = own.then(&now.mat);
            now.window = own.then(&now.window);
            now.opacity *= look.opacity;
        }
        let fade = if simple { look.opacity } else { 1.0 };

        let ring = self.focus.filter(|focus| id == Some(focus.id) && focus.active && (focus.keys || on.typing.is_some())).and_then(|focus| match look.ring {
            Ring::Usual => Some((focus.ring, 1.0)),
            Ring::Outside(color) => Some((color, 1.0)),
            Ring::Inside(color) => Some((color, -1.0)),
            Ring::Off => None,
        });
        if !now.off && (id.is_some() || !on.is_empty()) {
            let mut on = on;
            if !matches!(on.role, Role::None | Role::Input) && on.name.as_ref().is_none_or(String::is_empty) {
                on.name = Some(written(&kind, &kids));
            }
            self.hits.push(Hit { id, rect: r, mat: now.window, clip: now.seen, up: now.up, on });
            now.up = Some(self.hits.len() - 1);
        }

        for shadow in &look.shadow {
            sheet.cmds.push(Cmd::Shadow { rect: r.shift(shadow.x, shadow.y), round: look.round[0], blur: shadow.blur, color: shadow.color });
        }
        if let Some(fill) = look.fill {
            let fill = match fill {
                Paint::Glass { tint, solid, .. } => Paint::Glass { at: Point { x: self.at.x + now.origin.x, y: self.at.y + now.origin.y }, tint, solid },
                other => lay_paint(other, r),
            };
            sheet.cmds.push(Cmd::Fill(Shape::Box(r, look.round), fill));
        }
        match &kind {
            Kind::Text(text) => {
                if let Some(block) = p.block {
                    let spot = Point { x: here.x + lay.pad.l, y: here.y + lay.pad.t };
                    self.said.push((text.words.clone(), now.window.bounds(&here)));
                    // W tak wąskim miejscu nie mieści się nawet wielokropek i napis wyszedłby na sąsiada.
                    let tight = here.w - lay.pad.across() < text.look.size * 2.0 && here.w < block.size.w + 0.5 && block.lines == 1;
                    if tight {
                        sheet.cmds.push(Cmd::Push { mat: Mat::ID, clip: Some((rect(here.x, here.y - text.look.size, here.w, here.h + text.look.size * 2.0), 0.0)), opacity: 1.0, mask: None });
                    }
                    sheet.cmds.push(Cmd::Text(block, spot, now.ink.fade(fade)));
                    if tight {
                        sheet.cmds.push(Cmd::Pop);
                    }
                }
            }
            Kind::Icon { icon, width, filled, parts } => draw_icon(&mut sheet.cmds, icon, here.inset(lay.pad), *width, *filled, parts, now.ink.fade(fade)),
            Kind::Picture { picture, cover } => sheet.cmds.push(Cmd::Picture { picture: picture.clone(), to: r.inset(lay.pad), round: look.round[0], opacity: fade, cover: *cover }),
            Kind::Draw(paint) => sheet.cmds.extend(paint(r.inset(lay.pad), now.ink)),
            Kind::Own(own) => {
                let area = here.inset(lay.pad);
                let window = now.window.bounds(&area);
                sheet.cmds.extend(own.paint(area, window, now.ink));
                self.said.extend(own.said().map(|said| (said, window)));
                self.caret = own.caret().or(self.caret);
            }
            Kind::Box => {}
        }
        if let Some(color) = look.shine {
            let line = 1.0 / self.scale.round().max(1.0);
            let q = look.round[0];
            // Kreska idzie po krawędzi i gaśnie na zaokrągleniu, jak cień wewnętrzny.
            sheet.cmds.push(Cmd::Push { mat: Mat::ID, clip: Some((rect(r.x, r.y, r.w, q.max(2.0)), 0.0)), opacity: 1.0, mask: None });
            sheet.cmds.push(Cmd::Line(Shape::Box(rect(r.x + line / 2.0, r.y + line / 2.0, r.w - line, r.h + q), [(q - line / 2.0).max(0.0); 4]), Paint::Linear {
                from: Point { x: r.x, y: r.y + line },
                to: Point { x: r.x, y: r.y + line + (q * 0.4).max(0.01) },
                stops: vec![(0.0, color), (1.0, color.alpha(0.0))],
            }, Pen { width: line, square: true, dash: None }));
            sheet.cmds.push(Cmd::Pop);
        }

        let rolls = lay.scroll.is_some();
        let clips = (look.clip || rolls) && !kids.is_empty();
        let mut within = now.clone();
        if clips {
            sheet.cmds.push(Cmd::Push { mat: Mat::ID, clip: Some((r, look.round[0])), opacity: 1.0, mask: None });
            within.clip = Some(cut(now.clip, now.mat.bounds(&r), look.round[0]));
            let bounds = now.window.bounds(&r);
            within.seen = Some(now.seen.map_or(bounds, |old| old.cut(&bounds)));
        }
        if let (true, Some(id)) = (rolls, id) {
            self.rolls.push((id, Size { w: r.w, h: r.h }, p.inner));
        }
        for (kid, place) in kids.into_iter().zip(p.kids) {
            // Tego, co wyjechało z przewijanej listy, nie trzeba malować.
            let away = clips && kid.look.mat == Mat::ID && place.rect.shift(-now.origin.x, -now.origin.y).grow(40.0).cut(&r).is_empty() && !place.rect.is_empty();
            if !away {
                self.node(kid, place, sheet, within.clone());
            } else if self.focus.is_some() {
                // Klawiatura dochodzi też tam, gdzie nie widać: Tab idzie dalej po liście, a element, który ją ma, wciąż dostaje klawisze.
                let (said, count) = (self.said.len(), self.count);
                self.node(kid, place, &mut Sheet::new(Id(0)), within.clone());
                self.said.truncate(said);
                self.count = count;
            }
        }
        if clips {
            sheet.cmds.push(Cmd::Pop);
        }
        if let Some((width, color)) = look.edge {
            let half = width / 2.0;
            sheet.cmds.push(Cmd::Line(Shape::Box(r.inset(crate::geom::Edges::all(half)), look.round.map(|q| (q - half).max(0.0))), color.into(), Pen { width, square: true, dash: None }));
        }
        if let Some((color, side)) = ring {
            // Dwa piksele tuż za krawędzią albo tuż pod nią, jak `box-shadow: 0 0 0 2px`.
            let round = look.round.map(|q| if q > 0.0 { (q + side).max(0.0) } else { 0.0 });
            sheet.cmds.push(Cmd::Line(Shape::Box(r.grow(side), round), color.into(), Pen { width: 2.0, square: true, dash: None }));
        }
        if group {
            sheet.cmds.push(Cmd::Pop);
        }
    }
}

/// Przejścia kolorów podaje się w częściach elementu, od zera do jednego.
fn lay_paint(paint: Paint, r: Rect) -> Paint {
    let at = |p: Point| Point { x: r.x + p.x * r.w, y: r.y + p.y * r.h };
    match paint {
        Paint::Linear { from, to, stops } => Paint::Linear { from: at(from), to: at(to), stops },
        Paint::Radial { at: c, r: size, stops } => Paint::Radial { at: at(c), r: Size { w: size.w * r.w, h: size.h * r.h }, stops },
        other => other,
    }
}

/// Rysuje ikonę w prostokącie. Kolor części: z ruchu, z rysunku albo z napisu.
pub fn draw_icon(cmds: &mut Vec<Cmd>, icon: &Icon, to: Rect, width: f32, filled: bool, parts: &[Part], ink: Color) {
    let k = (to.w / icon.view.w).min(to.h / icon.view.h);
    let (dx, dy) = (to.x + (to.w - icon.view.w * k) / 2.0 - icon.view.x * k, to.y + (to.h - icon.view.h * k) / 2.0 - icon.view.y * k);
    let place = Mat::scale(k, k).then(&Mat::shift(dx, dy));
    for drawn in &icon.parts {
        let (mut mat, mut opacity, mut own, mut head) = (drawn.mat, drawn.opacity, None, 1.0f32);
        for part in parts.iter().filter(|part| part.class.is_empty() || drawn.class.iter().any(|class| class == part.class)) {
            mat = mat.then(&part.mat);
            opacity *= part.opacity;
            own = part.ink.or(own);
            head = head.min(part.drawn);
        }
        if opacity <= 0.0 || head <= 0.0 {
            continue;
        }
        let base = own.unwrap_or(ink);
        let color = |kind: Ink| match kind {
            Ink::Current => Some(base.fade(opacity)),
            Ink::Color(color) => Some(own.unwrap_or(color.fade(ink.a)).fade(opacity)),
            Ink::None => None,
        };
        let path = if head < 1.0 { Rc::new(drawn.path.head(head)) } else { drawn.path.clone() };
        let shape = Shape::Path(path, mat.then(&place));
        if let Some(color) = drawn.fill.or(filled.then_some(Ink::Current)).and_then(color) {
            cmds.push(Cmd::Fill(shape.clone(), color.into()));
        }
        if let Some(color) = drawn.line.or((!filled).then_some(Ink::Current)).and_then(color) {
            let pen = Pen { width: drawn.width.unwrap_or(width) * k, square: drawn.square, dash: None };
            // Rozciągnięta część rozciąga też grubość kreski, jak w SVG. Ołówek ma jedną szerokość, więc rozciąga się całe płótno.
            let stretched = (mat.a.hypot(mat.b) - 1.0).abs() > 1e-4 || (mat.c.hypot(mat.d) - 1.0).abs() > 1e-4;
            match (stretched.then(|| place.back()).flatten(), shape) {
                (Some(back), Shape::Path(path, _)) => cmds.extend([
                    Cmd::Push { mat: back.then(&mat).then(&place), clip: None, opacity: 1.0, mask: None },
                    Cmd::Line(Shape::Path(path, place), color.into(), pen),
                    Cmd::Pop,
                ]),
                (_, shape) => cmds.push(Cmd::Line(shape, color.into(), pen)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        color::{rgb, white},
        node::{icon, part},
        stage::{Cx, Stage, View},
    };

    /// Pionowa kreska gruba na 4, przez środek kwadratu 20 na 20.
    const STROKE: &str = r#"<svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="4"><path class="bar" d="M10 4v12"/></svg>"#;

    struct Lone(fn() -> Node<()>);

    impl View for Lone {
        type Msg = ();
        fn view(&mut self, _: &mut Cx) -> Node<()> {
            (self.0)()
        }
        fn update(&mut self, _: (), _: &mut Cx) {}
    }

    /// Krycie w punkcie obrazka 20 na 20.
    fn seen(view: fn() -> Node<()>) -> impl Fn(usize, usize) -> u8 {
        let mut stage = Stage::new(Lone(view), Cx::new(Rc::new(crate::gfx::Gfx::new().unwrap()), Size { w: 20.0, h: 20.0 }, 1.0));
        stage.frame(0.0);
        let shot = stage.shot();
        move |x, y| shot.data[(y * 20 + x) * 4 + 3]
    }

    #[test]
    fn a_stretched_part_stretches_its_stroke_like_svg() {
        let flat = seen(|| icon(STROKE, 20.0).ink(white(1.0)).part(part("bar").mat(Mat::scale(1.0, 0.25).around(Point { x: 10.0, y: 10.0 }))));
        assert_eq!((flat(8, 10), flat(11, 10)), (255, 255), "szerokość zostaje");
        assert_eq!((flat(7, 10), flat(12, 10), flat(9, 6), flat(9, 13)), (0, 0, 0, 0), "nic nie wystaje na boki, w górę ani w dół");
    }

    #[test]
    fn a_part_with_its_own_colour_fades_with_the_icon() {
        let half = seen(|| icon(STROKE, 20.0).ink(white(1.0)).part(part("bar").ink(rgb(0xff0000))).opacity(0.5));
        assert!((127..=128).contains(&half(10, 10)));
    }
}
