//! Układ podobny do flexboxa z CSS, ale prostszy: element zmniejsza się tylko wtedy, gdy ma `shrink`, a napisy mają go same z siebie.

use crate::{
    geom::{rect, Rect, Size},
    node::{Dir, Kind, Len, Node, Pack, Place, Placed, Side},
    text::Words,
};

fn fixed(len: Len, room: Option<f32>) -> Option<f32> {
    match (len, room) {
        (Len::Px(px), _) => Some(px),
        (Len::Part(k), Some(room)) => Some(room * k),
        _ => None,
    }
}

/// Rozmiar z obramowaniem, bez marginesów. `room` to najwięcej, ile może zająć w poziomie.
pub fn measure<M>(n: &Node<M>, room: Option<f32>, words: &Words) -> Size {
    let key = room.unwrap_or(-1.0);
    let memo = n.memo.get();
    if let Some((_, size)) = memo.iter().flatten().find(|(at, _)| *at == key) {
        return *size;
    }
    let size = weigh(n, room, words);
    n.memo.set([Some((key, size)), memo[0]]);
    size
}

fn weigh<M>(n: &Node<M>, room: Option<f32>, words: &Words) -> Size {
    let l = &n.lay;
    let own_w = fixed(l.w, room);
    let most = [own_w, room, l.max.w.is_finite().then_some(l.max.w)].into_iter().flatten().fold(f32::INFINITY, f32::min);
    let inside = (most.is_finite()).then(|| (most - l.pad.across()).max(0.0));
    let own_h = fixed(l.h, None);
    let content = match (&n.kind, own_w, own_h) {
        (_, Some(_), Some(_)) => Size::default(),
        (Kind::Text(text), ..) => {
            let block = words.block(text, None);
            match inside {
                Some(room) if block.size.w > room + 0.3 => words.block(text, Some(room)).size,
                _ => block.size,
            }
        }
        (Kind::Own(own), ..) => own.size(inside, words),
        _ => flow(n, inside, words),
    };
    let w = own_w.unwrap_or(content.w + l.pad.across()).clamp(l.min.w, l.max.w.max(l.min.w));
    let h = own_h.unwrap_or(content.h + l.pad.down()).clamp(l.min.h, l.max.h.max(l.min.h));
    Size { w, h }
}

fn outer<M>(n: &Node<M>, size: Size) -> Size {
    Size { w: size.w + n.lay.margin.across(), h: size.h + n.lay.margin.down() }
}

/// Ile zajmują dzieci.
fn flow<M>(n: &Node<M>, room: Option<f32>, words: &Words) -> Size {
    let l = &n.lay;
    let kids: Vec<&Node<M>> = n.kids.iter().filter(|k| k.lay.at.is_none()).collect();
    let gaps = l.gap * kids.len().saturating_sub(1) as f32;
    // Przewijane w poziomie dziecko może być szersze niż miejsce.
    let give = |k: &Node<M>| room.map(|r| (r - k.lay.margin.across()).max(0.0));
    match l.dir {
        Dir::Stack => kids.iter().map(|k| outer(k, measure(k, give(k), words))).fold(Size::default(), |a, s| Size { w: a.w.max(s.w), h: a.h.max(s.h) }),
        Dir::Column => {
            let all = kids.iter().map(|k| outer(k, measure(k, give(k), words))).fold(Size::default(), |a, s| Size { w: a.w.max(s.w), h: a.h + s.h });
            Size { w: all.w, h: all.h + gaps }
        }
        Dir::Row if l.wrap => {
            let lines = lines(&kids, room.unwrap_or(f32::INFINITY), l.gap, words);
            let h = lines.iter().map(|line| line.1).sum::<f32>() + l.gap * lines.len().saturating_sub(1) as f32;
            let w = lines.iter().map(|line| line.2).fold(0.0, f32::max);
            Size { w, h }
        }
        Dir::Row => {
            let widths = spread(&kids, room, l.gap, false, words);
            // Kto urośnie na szerokość, na przykład pole tekstowe, może być wtedy niższy.
            let grown = kids.iter().any(|k| k.lay.grow > 0.0).then(|| spread(&kids, room, l.gap, true, words));
            let h = kids.iter().zip(grown.as_ref().unwrap_or(&widths)).map(|(k, w)| outer(k, measure(k, Some(*w), words)).h).fold(0.0, f32::max);
            Size { w: kids.iter().zip(&widths).map(|(k, w)| w + k.lay.margin.across()).sum::<f32>() + gaps, h }
        }
    }
}

/// Wiersze zawijanego rzędu: od którego dziecka, jak wysoki i jak szeroki.
fn lines<M>(kids: &[&Node<M>], room: f32, gap: f32, words: &Words) -> Vec<(usize, f32, f32)> {
    let mut lines: Vec<(usize, f32, f32)> = Vec::new();
    for (i, k) in kids.iter().enumerate() {
        let s = outer(k, measure(k, room.is_finite().then_some(room), words));
        match lines.last_mut() {
            Some(line) if line.2 + gap + s.w <= room + 0.01 => {
                line.1 = line.1.max(s.h);
                line.2 += gap + s.w;
            }
            _ => lines.push((i, s.h, s.w)),
        }
    }
    lines
}

/// Rozdziela miejsce między dzieci rzędu. Bez `fill` nikt nie rośnie.
fn spread<M>(kids: &[&Node<M>], room: Option<f32>, gap: f32, fill: bool, words: &Words) -> Vec<f32> {
    let mut sizes: Vec<f32> = kids.iter().map(|k| fixed(k.lay.w, room).unwrap_or_else(|| measure(k, None, words).w).clamp(k.lay.min.w, k.lay.max.w.max(k.lay.min.w))).collect();
    let Some(room) = room else { return sizes };
    let taken: f32 = kids.iter().map(|k| k.lay.margin.across()).sum::<f32>() + gap * kids.len().saturating_sub(1) as f32;
    share(&mut sizes, room - taken, fill, kids.iter().map(|k| (k.lay.grow, k.lay.shrink, k.lay.min.w, k.lay.max.w)).collect());
    sizes
}

/// Dokłada albo zabiera miejsce, aż się zgodzi albo nikt już nie może.
fn share(sizes: &mut [f32], room: f32, fill: bool, rules: Vec<(f32, f32, f32, f32)>) {
    let mut stuck = vec![false; sizes.len()];
    for _ in 0..sizes.len().max(1) {
        let free = room - sizes.iter().sum::<f32>();
        if free.abs() < 0.01 || (free > 0.0 && !fill) {
            return;
        }
        let weight = |i: usize| if stuck[i] { 0.0 } else if free > 0.0 { rules[i].0 } else { rules[i].1 * sizes[i] };
        let weights: Vec<f32> = (0..sizes.len()).map(weight).collect();
        let all: f32 = weights.iter().sum();
        if all <= 0.0 {
            return;
        }
        let mut again = false;
        for (i, w) in weights.iter().enumerate().filter(|(_, w)| **w > 0.0) {
            let want = sizes[i] + free * w / all;
            let got = want.clamp(rules[i].2, rules[i].3.max(rules[i].2)).max(0.0);
            if (got - want).abs() > 0.01 {
                stuck[i] = true;
                again = true;
            }
            sizes[i] = got;
        }
        if !again {
            return;
        }
    }
}

/// Układa drzewo w prostokącie.
pub fn arrange<M>(n: &Node<M>, r: Rect, words: &Words) -> Placed {
    let l = &n.lay;
    let inner = r.inset(l.pad);
    let block = match &n.kind {
        Kind::Text(text) => {
            let free = words.block(text, None);
            // Napis wyrównany do środka albo do końca musi znać swoje miejsce.
            // Zaokrąglenie przy dzieleniu miejsca nie jest powodem do wielokropka.
            let fits = free.size.w <= inner.w + 0.3;
            Some(if !fits { words.block(text, Some(inner.w)) } else if text.look.align != Default::default() { words.block(text, Some(inner.w.max(free.size.w + 0.1))) } else { free })
        }
        _ => None,
    };
    let kids: Vec<&Node<M>> = n.kids.iter().filter(|k| k.lay.at.is_none()).collect();
    let moved = l.scroll.unwrap_or_default();
    let origin = inner.shift(-moved.0, -moved.1);
    let mut placed = in_order(n, &kids, origin, l.scroll.is_some(), words).into_iter();
    let mut content = Rect::default();
    let all: Vec<Placed> = n.kids.iter().map(|k| {
        if let Some(place) = k.lay.at {
            return aside(k, place, r, words);
        }
        let kid = placed.next().expect("tyle samo dzieci");
        let m = k.lay.margin;
        content = content.union(&rect(kid.rect.x - origin.x - m.l, kid.rect.y - origin.y - m.t, kid.rect.w + m.across(), kid.rect.h + m.down()));
        kid
    }).collect();
    let inner = Size { w: content.right() + l.pad.across(), h: content.bottom() + l.pad.down() };
    Placed { rect: r, block, inner, kids: all }
}

fn aside<M>(k: &Node<M>, p: Place, r: Rect, words: &Words) -> Placed {
    let m = k.lay.margin;
    let (dx, dy) = (p.l.unwrap_or(0.0) + p.r.unwrap_or(0.0) + m.across(), p.t.unwrap_or(0.0) + p.b.unwrap_or(0.0) + m.down());
    let across = p.l.is_some() && p.r.is_some() && k.lay.w == Len::Auto;
    let down = p.t.is_some() && p.b.is_some() && k.lay.h == Len::Auto;
    let w = if across { Some((r.w - dx).max(0.0)) } else { fixed(k.lay.w, Some(r.w)) };
    let size = measure(k, Some(w.unwrap_or(r.w)), words);
    let w = w.unwrap_or(size.w).clamp(k.lay.min.w, k.lay.max.w.max(k.lay.min.w));
    let h = if down { (r.h - dy).max(0.0) } else { fixed(k.lay.h, Some(r.h)).unwrap_or(size.h) };
    let x = match (p.l, p.r) {
        (Some(l), _) => r.x + l + m.l,
        (None, Some(right)) => r.right() - right - m.r - w,
        _ => r.x + (r.w - w) / 2.0,
    };
    let y = match (p.t, p.b) {
        (Some(t), _) => r.y + t + m.t,
        (None, Some(b)) => r.bottom() - b - m.b - h,
        _ => r.y + (r.h - h) / 2.0,
    };
    arrange(k, rect(x, y, w, h), words)
}

/// Położenie w poprzek: początek i rozmiar.
fn cross(side: Side, start: f32, room: f32, size: f32) -> (f32, f32) {
    match side {
        Side::Start => (start, size),
        Side::Center => (start + (room - size) / 2.0, size),
        Side::End => (start + room - size, size),
        Side::Stretch => (start, room.max(0.0)),
    }
}

/// Od czego zacząć i jaki dać odstęp.
fn packing(pack: Pack, free: f32, count: usize, gap: f32) -> (f32, f32) {
    let free = free.max(0.0);
    match pack {
        Pack::Start => (0.0, gap),
        Pack::Center => (free / 2.0, gap),
        Pack::End => (free, gap),
        Pack::Between if count > 1 => (0.0, gap + free / (count - 1) as f32),
        Pack::Between => (0.0, gap),
        Pack::Around => {
            let one = free / count.max(1) as f32;
            (one / 2.0, gap + one)
        }
    }
}

fn in_order<M>(n: &Node<M>, kids: &[&Node<M>], r: Rect, rolls: bool, words: &Words) -> Vec<Placed> {
    let l = &n.lay;
    match l.dir {
        Dir::Stack => kids.iter().map(|k| {
            let m = k.lay.margin;
            let room = r.inset(m);
            let size = measure(k, Some(room.w), words);
            let side = k.lay.own.unwrap_or(l.align);
            let w = fixed(k.lay.w, Some(room.w)).unwrap_or(size.w);
            let h = fixed(k.lay.h, Some(room.h)).unwrap_or(size.h);
            let ((x, w), (y, h)) = (cross(side, room.x, room.w, w), cross(side, room.y, room.h, h));
            arrange(k, rect(x, y, w, h), words)
        }).collect(),
        Dir::Row if l.wrap => {
            let lines = lines(kids, r.w, l.gap, words);
            let mut placed = Vec::with_capacity(kids.len());
            let mut y = r.y;
            for (i, (first, h, w)) in lines.iter().enumerate() {
                let end = lines.get(i + 1).map_or(kids.len(), |next| next.0);
                let (start, gap) = packing(l.pack, r.w - w, end - first, l.gap);
                let mut x = r.x + start;
                for k in &kids[*first..end] {
                    let m = k.lay.margin;
                    let size = measure(k, Some(r.w), words);
                    let (top, tall) = cross(k.lay.own.unwrap_or(l.align), y + m.t, h - m.down(), size.h);
                    placed.push(arrange(k, rect(x + m.l, top, size.w, tall), words));
                    x += size.w + m.across() + gap;
                }
                y += h + l.gap;
            }
            placed
        }
        Dir::Row => {
            let widths = spread(kids, Some(r.w), l.gap, true, words);
            let taken: f32 = widths.iter().zip(kids).map(|(w, k)| w + k.lay.margin.across()).sum::<f32>() + l.gap * kids.len().saturating_sub(1) as f32;
            let (start, gap) = packing(l.pack, r.w - taken, kids.len(), l.gap);
            let mut x = r.x + start;
            kids.iter().zip(widths).map(|(k, w)| {
                let m = k.lay.margin;
                let room = (r.h - m.down()).max(0.0);
                let side = k.lay.own.unwrap_or(l.align);
                let h = fixed(k.lay.h, Some(room)).unwrap_or_else(|| measure(k, Some(w), words).h);
                let (y, h) = if side == Side::Stretch && k.lay.h != Len::Auto { (r.y + m.t, h) } else { cross(side, r.y + m.t, room, h) };
                let here = rect(x + m.l, y, w, h);
                x += w + m.across() + gap;
                arrange(k, here, words)
            }).collect()
        }
        Dir::Column => {
            let width = |k: &Node<M>| {
                let room = (r.w - k.lay.margin.across()).max(0.0);
                let side = k.lay.own.unwrap_or(l.align);
                let own = fixed(k.lay.w, Some(room));
                let w = own.unwrap_or_else(|| if side == Side::Stretch { room } else { measure(k, Some(room), words).w.min(room.max(k.lay.min.w)) });
                w.clamp(k.lay.min.w, k.lay.max.w.max(k.lay.min.w))
            };
            let widths: Vec<f32> = kids.iter().map(|k| width(k)).collect();
            let mut heights: Vec<f32> = kids.iter().zip(&widths).map(|(k, w)| fixed(k.lay.h, Some(r.h)).unwrap_or_else(|| measure(k, Some(*w), words).h)).collect();
            let taken: f32 = kids.iter().map(|k| k.lay.margin.down()).sum::<f32>() + l.gap * kids.len().saturating_sub(1) as f32;
            if !rolls {
                share(&mut heights, r.h - taken, true, kids.iter().map(|k| (k.lay.grow, if matches!(k.kind, Kind::Text(_)) { 0.0 } else { k.lay.shrink }, k.lay.min.h, k.lay.max.h)).collect());
            }
            let (start, gap) = packing(l.pack, r.h - taken - heights.iter().sum::<f32>(), kids.len(), l.gap);
            let mut y = r.y + start;
            kids.iter().zip(widths.iter().zip(heights)).map(|(k, (w, h))| {
                let m = k.lay.margin;
                let side = match k.lay.own.unwrap_or(l.align) {
                    Side::Stretch => Side::Start,
                    side => side,
                };
                let (x, w) = cross(side, r.x + m.l, r.w - m.across(), *w);
                let here = rect(x, y + m.t, w, h);
                y += h + m.down() + gap;
                arrange(k, here, words)
            }).collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{geom::Edges, node::*};

    fn at(n: &Node<()>, w: f32, h: f32) -> Vec<Rect> {
        arrange(n, rect(0.0, 0.0, w, h), &Words::new().unwrap()).kids.iter().map(|k| k.rect).collect()
    }
    fn plate(w: f32, h: f32) -> Node<()> {
        blank().size(w, h)
    }

    #[test]
    fn a_row_shares_what_is_left() {
        let n = row([plate(20.0, 10.0), plate(0.0, 10.0).grow(1.0), plate(30.0, 20.0)]).gap(5.0).pad(Edges::all(2.0));
        assert_eq!(at(&n, 100.0, 40.0), [rect(2.0, 15.0, 20.0, 10.0), rect(27.0, 15.0, 36.0, 10.0), rect(68.0, 10.0, 30.0, 20.0)]);
        let n = row([plate(20.0, 10.0), plate(30.0, 10.0)]).pack(Pack::Between).align(Side::Start);
        assert_eq!(at(&n, 100.0, 40.0), [rect(0.0, 0.0, 20.0, 10.0), rect(70.0, 0.0, 30.0, 10.0)]);
    }

    #[test]
    fn only_those_who_may_shrink() {
        let n = row([plate(60.0, 10.0).shrink(1.0).min_w(50.0), plate(60.0, 10.0).shrink(1.0), plate(20.0, 10.0)]);
        let widths: Vec<f32> = at(&n, 100.0, 10.0).iter().map(|r| r.w).collect();
        assert_eq!(widths, [50.0, 30.0, 20.0]);
    }

    #[test]
    fn a_long_title_gives_way_to_its_neighbour() {
        let n: Node<()> = row([text("Bardzo długa nazwa utworu, która się nie mieści"), plate(40.0, 10.0)]).gap(6.0);
        let r = at(&n, 160.0, 20.0);
        assert!((r[0].w - 114.0).abs() < 0.1 && r[1].x == 120.0, "{r:?}");
        let words = Words::new().unwrap();
        assert!((measure(&n, None, &words).h - 17.55).abs() < 0.01);
        let wide = measure(&n, None, &words).w;
        assert!(wide > 250.0 && measure(&n, Some(160.0), &words).w <= 160.01);
    }

    #[test]
    fn a_column_stretches_and_a_paragraph_makes_it_taller() {
        let n: Node<()> = column([plate(10.0, 10.0).w(Len::Auto), text("Kilka słów, które zajmą więcej niż jeden wiersz").lines(0)]).gap(4.0);
        let words = Words::new().unwrap();
        let s = measure(&n, Some(100.0), &words);
        assert!(s.h > 14.0 + 2.0 * 17.0, "{s:?}");
        let r = at(&n, 100.0, s.h);
        assert_eq!((r[0].w, r[1].y, r[1].w), (100.0, 14.0, 100.0));
    }

    #[test]
    fn things_put_aside_do_not_push_others() {
        let n = row([plate(20.0, 10.0), plate(6.0, 6.0).place(Place { r: Some(-2.0), t: Some(-2.0), ..Place::default() }), blank().over()]);
        assert_eq!(at(&n, 50.0, 30.0)[1..], [rect(46.0, -2.0, 6.0, 6.0), rect(0.0, 0.0, 50.0, 30.0)]);
        assert_eq!(measure(&n, None, &Words::new().unwrap()).w, 20.0);
    }

    #[test]
    fn a_row_is_as_tall_as_its_grown_child() {
        /// Sto punktów treści, rozlanej na tyle wierszy, ile trzeba; sama nie chce żadnej szerokości.
        struct Spill;
        impl Own for Spill {
            fn size(&self, room: Option<f32>, _: &Words) -> Size {
                Size { w: 0.0, h: (100.0 / room.unwrap_or(100.0).max(1.0)).ceil() * 10.0 }
            }
            fn paint(&self, _: Rect, _: Rect, _: crate::color::Color) -> Vec<crate::gfx::Cmd> {
                Vec::new()
            }
        }
        let n: Node<()> = row([own(std::rc::Rc::new(Spill)).grow(1.0), plate(20.0, 10.0)]);
        assert_eq!(measure(&n, Some(70.0), &Words::new().unwrap()), Size { w: 20.0, h: 20.0 });
        assert_eq!(at(&n, 70.0, 20.0)[0], rect(0.0, 0.0, 50.0, 20.0));
    }

    #[test]
    fn wrapping_and_scrolling() {
        let n = row((0..5).map(|_| plate(30.0, 10.0))).wrap().gap(5.0);
        let words = Words::new().unwrap();
        assert_eq!(measure(&n, Some(100.0), &words), Size { w: 100.0, h: 25.0 });
        assert_eq!(at(&n, 100.0, 25.0)[4], rect(35.0, 15.0, 30.0, 10.0));
        let n = column((0..10).map(|_| plate(30.0, 20.0))).scroll(0.0, 50.0);
        let placed = arrange(&n, rect(0.0, 0.0, 30.0, 60.0), &words);
        assert_eq!((placed.inner.h, placed.kids[3].rect.y), (200.0, 10.0));
    }
}
