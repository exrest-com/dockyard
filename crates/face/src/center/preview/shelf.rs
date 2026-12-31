//! Półka na podglądzie: skróty, separatory i Kosz, a gdy jest dokiem, także otwarte programy.

use super::*;
use crate::{dock::stands, look::Side};
use canvas::{
    geom::Mat,
    node::{column, Cursor, Ring, Side as Along},
};

pub const ID: &str = "półka podglądu";
const GAP: &str = "dockyard:gap:";

enum Thing {
    Icon { target: String, name: String, runs: bool },
    Line,
    Bin,
}

impl Preview {
    /// Półka i miejsce, które zajmuje w skali 1.
    pub(super) fn shelf(&mut self, cx: &mut Cx, desk: &mut Desk, geo: &Geo, skin: &Theme, size: Size) -> (Node<Msg>, Rect) {
        let (theme, z) = (theme::now(), geo.z);
        let (docked, side, on) = (desk.docked(), desk.side(), desk.on(Part::Shelf));
        let bin = desk.on(Part::Trash);

        let mut things: Vec<Thing> = self.items.iter().take(9).map(|item| {
            if item.target.starts_with(GAP) {
                return Thing::Line;
            }
            let runs = docked && self.groups.iter().any(|group| stands(item, group));
            Thing::Icon { target: item.target.clone(), name: item.name.clone(), runs }
        }).collect();
        let loose: Vec<_> = if docked { self.groups.iter().filter(|group| !self.items.iter().any(|item| stands(item, group))).take(4).cloned().collect() } else { Vec::new() };
        let empty = things.is_empty() && !docked;
        if bin {
            things.extend([Thing::Line, Thing::Bin]);
        }

        // Dok z boku ma na podglądzie mniej miejsca niż na ekranie, więc jego ikony maleją tak, żeby zmieściły się wszystkie.
        let under = if geo.up { geo.top } else { 0.0 } + geo.h;
        let icons = things.iter().filter(|thing| !matches!(thing, Thing::Line)).count() + loose.len();
        let lines = things.iter().filter(|thing| matches!(thing, Thing::Line)).count();
        let icon = if side.is_some() { geo.icon.min((geo.tall - under - 34.0 - 9.0 * lines as f32) / icons.max(1) as f32 - 5.0).max(4.0) } else { geo.icon };
        let gap = if side.is_some() { 5.0 } else { 6.0 };

        // Ikona pod kursorem rośnie, a sąsiednie mniej. Tak samo podczas przesuwania suwaka z powiększeniem.
        let zoom = desk.style().dock.zoom as f32;
        let id = Id::from(ID);
        let of_icon = |at: usize| id.of("ikona").of(at);
        let hot = (0..things.len()).find(|at| cx.hovered(of_icon(*at)));
        let shown = desk.zooming.is_some_and(|until| cx.now < until);
        let hot = if shown { things.iter().enumerate().filter(|(_, thing)| !matches!(thing, Thing::Line)).nth(2).map(|(at, _)| at).or(hot) } else { hot };

        let upright = side.is_some();
        let root = match side { Some(Side::Left) => (0.0, 0.5), Some(_) => (1.0, 0.5), None => (0.5, 1.0) };
        let faint = if on { 1.0 } else { 0.3 };
        let mut long = 0.0;
        let mut all: Vec<Node<Msg>> = Vec::new();
        let bin_at = things.iter().position(|thing| matches!(thing, Thing::Bin)).map_or(things.len(), |at| at - 1);
        let mut loose_row = self.loose(cx, desk, geo, &loose, icon, gap, upright);
        for (at, thing) in things.iter().enumerate() {
            if at == bin_at {
                all.extend(loose_row.take().map(|(node, wide)| { long += wide + gap; node }));
            }
            match thing {
                Thing::Line => {
                    long += 1.0 + gap;
                    let across = (if upright { icon + 12.0 } else { icon + 14.0 } - 2.0) * 0.6 * z;
                    all.push(if upright { blank().size(across, 1.0) } else { blank().size(1.0, across) }.fill(theme.edge));
                }
                Thing::Icon { .. } | Thing::Bin => {
                    let one = of_icon(at);
                    let lift = match hot { Some(hot) if hot == at => 1.0, Some(hot) if hot.abs_diff(at) == 1 => 0.4, _ => 0.0 };
                    let lift = cx.ease(one.of("skala"), lift * (zoom - 1.0), over(200.0, EASE));
                    // Najechana odsuwa sąsiednie o połowę swojego przyrostu.
                    let aside = icon * lift * 0.5;
                    long += icon + 2.0 * aside + gap;
                    let picture = match thing {
                        Thing::Icon { target, name, .. } => self.picture(target, name, icon * z, 12.0 * z, !on).opacity(faint),
                        _ => {
                            let full = cx.on("papiery w Koszu", self.full, over(400.0, EASE));
                            self.bin.node(icon * z, 1.0, &theme, full, full).opacity(faint)
                        }
                    };
                    let runs = matches!(thing, Thing::Icon { runs: true, .. });
                    all.push(stack([picture.pivot(root.0, root.1).mat(Mat::scale(1.0 + lift, 1.0 + lift))]).id(one).size(icon * z, icon * z)
                        .margin(if upright { Edges::css(aside * z, 0.0, aside * z, 0.0) } else { Edges::css(0.0, aside * z, 0.0, aside * z) })
                        .when(runs, |node| node.kid(dot(side, icon, z, theme.text))));
                }
            }
        }
        all.extend(loose_row.take().map(|(node, wide)| { long += wide + gap; node }));
        let thick = if upright { icon + 12.0 } else { icon + 14.0 };
        if empty {
            let words = pick("Pusta półka", "Empty shelf");
            let wide = cx.words().width(words, Type { size: 13.0 * z, ..Type::default() }) / z + 1.0;
            long += wide + gap;
            all.insert(0, text(words).font(13.0 * z, 400));
        }
        let long = (long - gap).max(0.0) + 12.0 + if upright { 0.0 } else { 2.0 };

        let hidden = desk.hot == Some(Part::Always) && !desk.on(Part::Always) && on;
        let slid = cx.on(id.of("schowana"), hidden, over(400.0, EASE));
        let gone = cx.on(id.of("znika"), hidden && !upright, over(250.0, PLAIN));
        let moving = self.held.as_ref().is_some_and(|held| held.moved && held.side == 0);
        let dim = cx.ease(id.of("przygasa"), if moving { 0.3 } else { 1.0 }, over(250.0, PLAIN));
        let low = cx.ease(id.of("dół"), geo.low, over(500.0, EASE));
        let beside = (under + geo.tall) / 2.0;
        let place = match side {
            Some(Side::Left) => rect(8.0 - 40.0 * slid, beside - long / 2.0, thick, long),
            Some(_) => rect(self.room - 8.0 - thick + 40.0 * slid, beside - long / 2.0, thick, long),
            None => rect((self.room - long) / 2.0, geo.tall - low - thick + 30.0 * slid, long, thick),
        };
        let r = geo.r(place.x, place.y, place.w, place.h);
        let round = (geo.round * 1.1).min(thick / 2.0) * z;
        let lit = cx.hovered(id) || desk.hot == Some(Part::Shelf);
        let glow = cx.on(id.of("obwódka"), lit, over(150.0, PLAIN));
        let glass = if on {
            self.pane(r, round, skin.tint, Some(theme.edge), size).at(0.0, 0.0)
        } else {
            blank().over().round(round).edge(1.0, theme.muted)
        };
        let accent = skin.accent.fade(glow);
        let halo = blank().round(round + 2.0 * z).edge(2.0 * z, accent).place(Place { l: Some(-2.0 * z), t: Some(-2.0 * z), r: Some(-2.0 * z), b: Some(-2.0 * z) }).off();
        let line = if upright { column(all).align(Along::Center) } else { row(all) }.gap(gap * z).pack(canvas::node::Pack::Center).size(r.w, r.h);
        let node = stack([glass, line]).id(ID).at(r.x, r.y).size(r.w, r.h).ring(Ring::Off).opacity(dim * (1.0 - gone)).when(glow > 0.0, |node| node.kid(halo))
            .enter(Msg::Over).leave(Msg::Out).click(Msg::Shelf).cursor(Cursor::Hand).layer();
        (node, place)
    }

    /// Po kresce stoją programy otwarte, ale nieprzypięte. To ten sam element, co „Otwarte programy” na pasku.
    #[allow(clippy::too_many_arguments)]
    fn loose(&mut self, cx: &mut Cx, desk: &Desk, geo: &Geo, groups: &[Group], icon: f32, gap: f32, upright: bool) -> Option<(Node<Msg>, f32)> {
        if groups.is_empty() {
            return None;
        }
        let (theme, z, id) = (theme::now(), geo.z, bit(Piece::Apps));
        let on = desk.on(Part::Preview);
        let all: Vec<_> = groups.iter().map(|group| {
            let picture = self.picture(&group.target, &group.name, icon * z, 12.0 * z, !on);
            stack([picture]).size(icon * z, icon * z).kid(dot(desk.side(), icon, z, theme.text))
        }).collect();
        let count = all.len() as f32;
        let long = count * icon + (count - 1.0) * gap + if upright { 5.0 } else { 7.0 };
        let hot = cx.hovered(id) || desk.hot == Some(Part::Preview);
        let glow = cx.on(id.of("obwódka doku"), hot, over(150.0, PLAIN));
        let halo = blank().round(8.5 * z).edge(1.5 * z, theme.accent.fade(glow)).place(Place { l: Some(-1.5 * z), t: Some(-1.5 * z), r: Some(-1.5 * z), b: Some(-1.5 * z) }).off();
        let thick = if upright { icon + 10.0 } else { icon + 12.0 };
        let node = if upright {
            column(all).align(Along::Center).pad(Edges::css(5.0 * z, 0.0, 0.0, 0.0)).size(thick * z, long * z).kid(blank().at(thick * 0.2 * z, 0.0).size(thick * 0.6 * z, 1.0).fill(theme.edge))
        } else {
            row(all).pad(Edges::css(0.0, 0.0, 0.0, 7.0 * z)).size(long * z, thick * z).kid(blank().at(0.0, thick * 0.2 * z).size(1.0, thick * 0.6 * z).fill(theme.edge))
        };
        let node = node.gap(gap * z).round(7.0 * z).id(id).ring(Ring::Off).when(glow > 0.0, |node| node.fill(theme.raised.fade(if cx.hovered(id) { glow } else { 0.0 })).kid(halo));
        Some((node.enter(Msg::Enter(Piece::Apps)).leave(Msg::Leave(Piece::Apps)).click(Msg::Press(Piece::Apps)).cursor(Cursor::Hand), long))
    }
}

/// Kropka przy otwartym programie, od strony krawędzi ekranu.
fn dot<M>(side: Option<Side>, icon: f32, z: f32, color: Color) -> Node<M> {
    let (x, y) = match side {
        Some(Side::Left) => (-4.5, icon / 2.0 - 1.5),
        Some(_) => (icon + 1.5, icon / 2.0 - 1.5),
        None => (icon / 2.0 - 1.5, icon + 2.0),
    };
    blank().at(x * z, y * z).size(3.0 * z, 3.0 * z).round(1.5 * z).fill(color)
}
