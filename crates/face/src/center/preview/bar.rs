//! Pasek na podglądzie: szkło, żywe tło, elementy z brzegami do ciągnięcia i to, co pokazuje się, gdy coś się przestawia.

use super::*;
use super::super::start;
use crate::{
    limits::{rings, Source, Windows},
    meters::circle,
    look,
    sign::{start_sign_in, AgentMark, Orb, StartMark},
};
use canvas::{
    curve::Move,
    geom::Mat,
    node::{icon, picture, Cursor, Pack, Ring, Role, Side},
};

/// Zmiana rozmieszczenia: elementy i szkło pod nimi jadą razem.
const SLIDE: Move = over(320.0, EASE);
const AT_ONCE: Move = over(0.0, PLAIN);

/// Obwódka na zewnątrz elementu.
fn halo<M>(round: f32, width: f32, color: Color) -> Node<M> {
    blank().round(round + width).edge(width, color).place(Place { l: Some(-width), t: Some(-width), r: Some(-width), b: Some(-width) }).off()
}

impl Preview {
    pub(super) fn bar(&mut self, cx: &mut Cx, desk: &Desk, geo: &Geo, skin: &Theme, size: Size, off: &[Piece], keys: bool) -> Vec<Node<Msg>> {
        let on = desk.on(Part::Bar);
        let away = cx.on("bez paska", !on, over(450.0, EASE));
        let faint = 1.0 - cx.on("pasek gaśnie", !on, over(300.0, PLAIN));
        let sizing = self.held.as_ref().is_some_and(|held| held.moved && held.side != 0);
        let moving = self.held.as_ref().is_some_and(|held| held.moved && held.side == 0);
        let top = cx.ease("góra paska", geo.top, over(500.0, EASE)) + if geo.up { -56.0 } else { 56.0 } * away;
        let h = cx.ease("wysokość paska", geo.h, over(300.0, EASE));
        let mut all = self.zones(cx, geo, skin, moving);
        if faint <= 0.0 {
            return all;
        }
        let first = all.len();
        let how = if sizing { AT_ONCE } else { SLIDE };

        let runs = self.layout.runs.clone();
        for (at, run) in runs.iter().enumerate() {
            let id = Id::from("szkło paska").of(at);
            let [x, w, ..] = cx.pose(id.of("miejsce"), [run.x, run.w, 0.0, 0.0], how);
            // Pas od brzegu do brzegu ma rogi podglądu, a te przycina już sam podgląd.
            let round = if geo.island { h / 2.0 } else if geo.islands { geo.round.min(h / 2.0) } else { 0.0 };
            let edge = (geo.island || geo.islands).then_some(theme::now().edge);
            all.push(self.pane(geo.r(x, top, w, h), round * geo.z, skin.tint, edge, size).opacity(if run.faint { 0.5 } else { 1.0 }).layer().id(id));
        }
        all.extend(self.alive(cx, desk, geo, skin, (top, h), keys));

        let spots = self.layout.at.clone();
        if moving {
            all.extend(self.landing(cx, geo, (top, h)));
        }
        // Trzymany i ten pod kursorem leżą nad sąsiadami, bo brzegi zachodzą na siebie.
        let above = |piece: Piece| if self.held.as_ref().is_some_and(|held| held.piece == piece) { 2 } else { (self.pointed == Some(piece)) as usize };
        let mut order: Vec<_> = spots.iter().map(|spot| (above(spot.piece), *spot)).collect();
        order.sort_by_key(|one| one.0);
        for (_, spot) in order {
            all.push(self.bit(cx, desk, geo, skin, size, spot, off.contains(&spot.piece), (top, h), how, keys && on));
        }
        for node in all.iter_mut().skip(first) {
            let old = std::mem::replace(node, blank());
            let seen = old.look.opacity * faint;
            *node = old.opacity(seen).when(!on, Node::off);
        }
        all
    }

    /// Trzy części paska z podpisami, gdy coś się przeciąga.
    fn zones(&mut self, cx: &mut Cx, geo: &Geo, skin: &Theme, moving: bool) -> Vec<Node<Msg>> {
        let seen = cx.on("części paska", moving, over(160.0, PLAIN));
        let Some(held) = self.held.as_ref().filter(|_| seen > 0.0 && moving) else { return Vec::new() };
        let theme = theme::now();
        let [from, to] = held.borders;
        let z = geo.z;
        let names = [pick("Z lewej", "Left"), pick("Na środku", "Middle"), pick("Z prawej", "Right")];
        [(0.0, from), (from, to), (to, self.room)].into_iter().zip(names).enumerate().map(|(at, ((left, right), name))| {
            let over_it = held.over == at;
            let id = Id::from("część paska").of(at);
            let accent = skin.accent;
            let fill = cx.tint(id.of("tło"), if over_it { accent.mix(skin.tint.alpha(1.0), 0.66).alpha(0.34 + 0.66 * skin.tint.a) } else { skin.tint.fade(0.55) }, over(160.0, PLAIN));
            let y = if geo.up { geo.top - 5.0 } else { geo.top - 27.0 };
            let label = row([text(name).font(11.5 * z, 600).line(17.0 * z)]).pad(Edges::css(1.0 * z, 9.0 * z, 1.0 * z, 9.0 * z)).round(9.0 * z).fill(if over_it { accent } else { skin.tint }).ink(if over_it { skin.on_accent } else { theme.text });
            row([label]).align(if geo.up { Side::End } else { Side::Start }).pack(Pack::Center).pad(Edges::all(4.0 * z)).at((left + 5.0) * z, y * z).size((right - left - 10.0) * z, (geo.h + 32.0) * z).round(14.0 * z).fill(fill).opacity(seen * if over_it { 1.0 } else { 0.8 }).off().layer().id(id)
        }).collect()
    }

    /// Obrys tam, gdzie element stanie.
    fn landing(&self, cx: &mut Cx, geo: &Geo, (top, h): (f32, f32)) -> Option<Node<Msg>> {
        let held = self.held.as_ref()?;
        let spot = self.layout.get(held.piece)?;
        let x = cx.ease("miejsce lądowania", spot.x, over(180.0, EASE));
        let accent = theme::now().accent;
        let (z, round) = (geo.z, geo.round * 0.85 * geo.z);
        let r = geo.r(x, top + 3.0, spot.w, h - 6.0);
        Some(draw(r.w, r.h, move |r: Rect, _| {
            vec![Cmd::Fill(Shape::Box(r, [round; 4]), accent.fade(0.2).into()), Cmd::Line(Shape::Box(r.grow(-0.75), [(round - 0.75).max(0.0); 4]), accent.into(), dashed(1.5, 4.0 * z.max(0.8)))]
        }).at(r.x, r.y).off().layer().id("lądowanie"))
    }

    /// Żywe tło na pasie albo w pigułce. Rusza się tylko wtedy, gdy ktoś ma je przed oczami.
    fn alive(&mut self, cx: &mut Cx, desk: &Desk, geo: &Geo, skin: &Theme, (top, h): (f32, f32), keys: bool) -> Option<Node<Msg>> {
        let life = desk.style().life;
        self.life.style(super::super::style::living(life));
        self.life.accent(skin.accent, !skin.light);
        self.life.sky(self.weather.as_ref().map(|weather| weather.data.as_ref().map_or(sky_of(2, true), |data| sky_of(data.current.weather_code, data.current.is_day != 0))));
        self.life.show(desk.open && cx.active() && keys && !geo.islands);
        let run = self.layout.runs.last().filter(|_| !geo.islands && life != look::Life::None)?;
        let [x, w, ..] = cx.pose("żywe tło: miejsce", [run.x, run.w, 0.0, 0.0], SLIDE); // bez tłumaczenia
        let r = geo.r(x, top, w, h);
        let scene = self.life.node(cx, "żywe tło", r.w, r.h, (0.0, r.w));
        Some(stack([scene]).at(r.x, r.y).size(r.w, r.h).round(if geo.island { r.h / 2.0 } else { 0.0 }).clip().off().layer())
    }

    #[allow(clippy::too_many_arguments)]
    fn bit(&mut self, cx: &mut Cx, desk: &Desk, geo: &Geo, skin: &Theme, size: Size, spot: Spot, ghost: bool, (top, h): (f32, f32), how: Move, keys: bool) -> Node<Msg> {
        let theme = theme::now();
        let (piece, id, z) = (spot.piece, bit(spot.piece), geo.z);
        let part = Part::of(piece);
        let lit = part.is_none_or(|part| desk.on(part));
        let lone = plan::lone(piece) && geo.islands && piece != Piece::Desktop;
        let held = self.held.as_ref().filter(|held| held.piece == piece);
        let carried = held.filter(|held| held.moved && held.side == 0).map(|held| (held.at, held.start.w));
        let held = held.is_some();
        let (goal, how) = match carried {
            Some(((x, y), w)) => ([x, w, y, 0.0], AT_ONCE),
            None => ([spot.x, spot.w, 0.0, 0.0], how),
        };
        let [x, w, y, _] = cx.pose(id.of("miejsce"), goal, how);
        let moving = self.held.as_ref().is_some_and(|held| held.moved);
        let bare = ghost || !lit && !matches!(piece, Piece::Start | Piece::Search | Piece::Status | Piece::Clock | Piece::Apps);
        let high = if lone { h } else { h - 8.0 };
        let round = if lone { geo.round } else { geo.round * 0.7 }.min(high / 2.0);
        if piece == Piece::Desktop {
            return self.sliver(cx, geo, (x, top + y, h), keys, carried.is_some());
        }
        let r = geo.r(x, top + y + (h - high) / 2.0, w, high);

        let (hot, focused) = (cx.hovered(id) && !moving, cx.ringed(id));
        let halo_wide = if focused || desk.picked == Some(piece) { 2.5 } else if hot || carried.is_some() { 1.5 } else if !moving && part.is_some() && part == desk.hot { 2.0 } else { 0.0 };
        let glow = cx.on(id.of("obwódka"), halo_wide > 0.0, over(150.0, PLAIN));
        let halo_wide = if halo_wide > 0.0 { halo_wide } else { 1.5 };
        let grow = 1.0 + 0.06 * cx.on(id.of("w ręce"), carried.is_some(), over(200.0, EASE));
        let faint = cx.ease(id.of("przygaszony"), if bare { 0.5 } else { 1.0 }, over(250.0, PLAIN));

        let inside = if ghost { row([icon(desk::sign(piece), 17.0 * z).stroke(1.5)]).pack(Pack::Center) } else { self.inside(cx, desk, geo, skin, size, spot, lit, lone && !bare && carried.is_none(), r) };
        let mut node = stack([]).id(id).at(r.x, r.y).size(r.w, r.h).round(round * z).ring(Ring::Off).opacity(faint);
        let apart = piece == Piece::Limits && self.apart && lone && !ghost && spot.w >= 66.0;
        if carried.is_some() {
            node = node.fill(theme.solid).shadow(0.0, 10.0 * z, 24.0 * z, canvas::color::black(0.38));
        } else if lone && !bare && !apart {
            node = node.kid(self.pane(rect(r.x, r.y, r.w, r.h), round * z, skin.tint, Some(theme.edge), size).at(0.0, 0.0));
        } else {
            let fill = cx.tint(id.of("tło"), if hot { theme.raised } else { theme.raised.alpha(0.0) }, over(150.0, PLAIN));
            node = node.fill(fill);
        }
        let inside = inside.size(r.w, r.h).ink(theme.text);
        node = node.kid(inside).when(glow > 0.0, |node| node.kid(halo(round * z, halo_wide * z, skin.accent.fade(glow))));
        // Brzegi do ciągnięcia: pod kursorem, z klawiatury i w ręce.
        if edges(piece).is_some() && !ghost && carried.is_none() && !(moving && !held) && (hot || cx.focused(id) || held) {
            node = node.kids([-1, 1].map(|side| self.brim(cx, geo, skin, piece, side, r)));
        }
        let node = node.enter(Msg::Enter(piece)).leave(Msg::Leave(piece)).drag(move |drag| Msg::Pull(piece, 0, drag)).cursor(if carried.is_some() { Cursor::Move } else { Cursor::Hand }).mat(Mat::scale(grow, grow)).layer();
        let node = if part.is_some() { node.click(Msg::Press(piece)) } else { node };
        // W innych działach te same części mają pod podglądem swoje karty, więc klawiatura tu nie zagląda.
        if keys { node.role(Role::Button, desk::name(piece)) } else { node }
    }

    /// Cienki brzeg pulpitu trudno złapać, więc łapie się też miejsce obok.
    fn sliver(&mut self, cx: &mut Cx, geo: &Geo, (x, y, h): (f32, f32, f32), keys: bool, carried: bool) -> Node<Msg> {
        let (id, theme, z) = (bit(Piece::Desktop), theme::now(), geo.z);
        let high = (h - 8.0) * 0.6;
        let hot = cx.hovered(id) || cx.ringed(id) || carried;
        let glow = cx.on(id.of("obwódka"), hot, over(150.0, PLAIN));
        let line = blank().size(3.0 * z, high * z).round(2.0 * z).fill(if hot { theme.raised } else { theme.edge }).when(glow > 0.0, |node| node.kid(halo(2.0 * z, 1.5 * z, theme.accent.fade(glow)))).at(6.0 * z, 12.0 * z);
        let node = stack([line]).id(id).at((x + 5.0 - 6.0) * z, (y + (h - high) / 2.0 - 12.0) * z).size(15.0 * z, (high + 24.0) * z).ring(Ring::Off).cursor(if carried { Cursor::Move } else { Cursor::Hand })
            .enter(Msg::Enter(Piece::Desktop)).leave(Msg::Leave(Piece::Desktop)).drag(|drag| Msg::Pull(Piece::Desktop, 0, drag)).layer();
        if keys { node.role(Role::Button, desk::name(Piece::Desktop)) } else { node }
    }

    fn brim(&self, cx: &mut Cx, geo: &Geo, skin: &Theme, piece: Piece, side: i8, r: Rect) -> Node<Msg> {
        let (id, z) = (bit(piece).of("brzeg").of((side + 1) as usize), geo.z);
        let hot = cx.hovered(id);
        let high = cx.ease(id.of("wysokość"), if hot { (r.h * 0.86).min(26.0 * z) } else { (r.h * 0.62).min(18.0 * z) }, over(200.0, EASE));
        let bar = blank().at(4.5 * z, (r.h - high) / 2.0).size(4.0 * z, high).round(2.0 * z).fill(skin.accent);
        let x = if side < 0 { -7.0 * z } else { r.w - 6.0 * z };
        stack([bar]).id(id).at(x, 0.0).size(13.0 * z, r.h).cursor(Cursor::Across).drag(move |drag| Msg::Pull(piece, side, drag)).double(Msg::Fit(piece)).click(Msg::Nothing).solid()
    }

    /// Zawartość włączonego elementu.
    #[allow(clippy::too_many_arguments)]
    fn inside(&mut self, cx: &mut Cx, desk: &Desk, geo: &Geo, skin: &Theme, size: Size, spot: Spot, lit: bool, panes: bool, r: Rect) -> Node<Msg> {
        let theme = theme::now();
        let (piece, id, z) = (spot.piece, bit(spot.piece), geo.z);
        let narrow = edges(piece).is_some() && spot.w < if piece == Piece::Weather { 46.0 } else { 66.0 };
        let side = if narrow { 0.0 } else if plan::lone(piece) && geo.islands && piece != Piece::Music { 8.0 } else { 5.0 };
        let plain = |svg: &str| icon(svg, 18.0 * z).stroke(1.5);
        let words = |text_: String, weight: u16| text(text_).font(12.0 * z, weight).flex();
        let (mut all, mut middle, mut gap) = (Vec::new(), true, if narrow { 2.0 } else { 6.0 });
        match piece {
            Piece::Weather => {
                let now = self.weather.as_ref().and_then(|weather| weather.data.as_ref()).map(|data| data.current.clone());
                let roomy = spot.w > 92.0;
                let (code, day) = now.as_ref().map_or((2, true), |now| (now.weather_code, now.is_day != 0));
                let moving = desk.open && cx.active();
                all.push(stack([sky::sky(cx, id.of("niebo"), code, day, 18.0 * z, moving).at(0.0, 0.0)]).size(24.0 * z, 24.0 * z));
                if let (Some(now), Some(weather)) = (now, &self.weather) {
                    all.push(text(sky::degrees(now.temperature_2m, weather.options.unit == sky::Unit::Fahrenheit)).font(if narrow { 11.5 } else { 13.0 } * z, 600).tabular());
                }
                if roomy {
                    all.push(words(self.weather.as_ref().map_or(pick("Pogoda", "Weather").into(), outside), 400));
                }
                middle = !roomy;
            }
            Piece::Music => {
                let side = (geo.h - 6.0).min(24.0) * z;
                let cover = self.track.as_ref().and_then(|(_, cover)| album::find(&Key::Cover(cover.clone()?)).picture());
                let cover = match cover {
                    Some(cover) => picture(cover, side, side).cover().round((geo.round * 0.6 * z).min(side / 2.0)),
                    None => row([icon(crate::music::NOTE, 15.0 * z).stroke(1.5)]).pack(Pack::Center).size(side, side).round((geo.round * 0.6 * z).min(side / 2.0)).fill(theme.raised),
                };
                all.push(cover);
                if !narrow {
                    all.push(words(self.track.as_ref().map_or_else(|| pick("Muzyka", "Music").into(), |(title, _)| title.clone()), 400));
                }
                middle = narrow;
            }
            Piece::Github => {
                all.push(icon(crate::news::GITHUB, 18.0 * z).filled());
                if !narrow {
                    all.push(words(self.repo.clone().unwrap_or_else(|| "GitHub".into()), 400));
                }
                middle = narrow;
            }
            Piece::Openbot => {
                all.push(plain(crate::openbot::words::SIGN));
                if !narrow {
                    all.push(words("OpenBot".into(), 400));
                }
                middle = narrow;
            }
            Piece::Limits => {
                let kinds = [(Maker::Claude, 44.0, 62.0), (Maker::Codex, 26.0, 48.0)];
                let count = if narrow { 1 } else { 2 };
                let ring = |kind, session, week| rings(24.0 * z, &source(kind), Windows::Both, false, [Some(session), Some(week)], [session as f32, week as f32]);
                if self.apart && panes && !narrow {
                    // Konta osobno: każde ma na podglądzie własne szkło.
                    let wide = (r.w - 6.0 * z) / 2.0;
                    return stack(kinds.into_iter().enumerate().map(|(at, (kind, session, week))| {
                        let x = at as f32 * (wide + 6.0 * z);
                        let glass = self.pane(rect(r.x + x, r.y, wide, r.h), geo.round * z, skin.tint, Some(theme.edge), size).at(0.0, 0.0);
                        stack([glass, ring(kind, session, week).at((wide - 24.0 * z) / 2.0, (r.h - 24.0 * z) / 2.0)]).at(x, 0.0).size(wide, r.h)
                    }));
                }
                all.extend(kinds.into_iter().take(count).map(|(kind, session, week)| ring(kind, session, week)));
                gap = 5.0;
            }
            Piece::Start => {
                let (mark, own) = start::mark(desk.style().bar.look);
                let sign = start_sign_in(cx, id, mark, 18.0 * z, own);
                all.push(if lit || mark == StartMark::Own { sign } else { sign.ink(theme.text) });
            }
            Piece::Search => all.push(plain(Part::Search.icon())),
            Piece::Assistant => {
                let look = theme::look();
                let name = look.agent.as_str().unwrap_or_default();
                let mark = AgentMark::ALL.into_iter().find(|mark| mark.name() == name).unwrap_or(AgentMark::Buddy);
                let mut orb = Orb::new(mark, 18.0 * z, theme.text, theme.accent, theme.solid);
                if matches!(mark, AgentMark::Own | AgentMark::App) {
                    let stamp = look.agent_picture.get("stamp").map(|stamp| stamp.to_string()).unwrap_or_default();
                    orb.picture = album::find(&Key::Own(format!("agent {name} {stamp}"))).picture();
                }
                all.push(orb.node_in(cx, id));
            }
            Piece::Apps => {
                let running: Vec<_> = self.groups.iter().take(3).cloned().collect();
                if running.is_empty() {
                    all.extend((0..3).map(|_| blank().size(18.0 * z, 18.0 * z).round(5.0 * z).fill(theme.edge)));
                }
                for group in running {
                    all.push(self.picture(&group.target, &group.name, 18.0 * z, 11.0 * z, !lit));
                }
            }
            Piece::Title => {
                all.push(text(self.title().to_owned()).font(12.0 * z, 600).flex());
                middle = false;
            }
            Piece::Meters => {
                let shown = self.gauges;
                all.extend([34.0, 62.0, 48.0].into_iter().zip(shown).filter(|(_, shown)| *shown).map(|(part, _)| gauge(22.0 * z, part, theme.raised, skin.accent)));
                gap = 5.0;
            }
            Piece::Tray => all.push(plain(desk::sign(Piece::Tray)).when(geo.up, |node| node.mat(Mat::turn(180.0)))),
            Piece::Status => {
                all.push(plain(r#"<path d="M2.8 8.2a10.4 10.4 0 0 1 14.4 0M5.4 11a6.6 6.6 0 0 1 9.2 0"/><circle fill="currentColor" stroke="none" cx="10" cy="14.4" r="1.4"/>"#));
                all.push(plain(r#"<path d="M3 8v4h2.8L9.5 15V5L5.8 8ZM12.2 7.8a3.2 3.2 0 0 1 0 4.4"/>"#));
            }
            Piece::Notices => all.push(plain(crate::bell::DRAWING)),
            Piece::Clock => all.push(text(self.time.clone()).font(13.0 * z, 600).tabular()),
            Piece::Desktop => {}
        }
        row(all).gap(gap * z).pack(if middle { Pack::Center } else { Pack::Start }).pad(Edges::css(0.0, side * z, 0.0, if piece == Piece::Music && !narrow { 5.0 } else { side } * z))
    }
}

/// Konto na niby.
fn source(kind: Maker) -> Source {
    Source { id: String::new(), kind, on: true, chosen: false, who: None, usage: None, trouble: None, seen: None, busy: false }
}

/// Jeden pierścień obciążenia, od góry w prawo.
fn gauge<M>(side: f32, part: f32, track: Color, ink: Color) -> Node<M> {
    draw(side, side, move |r: Rect, _| circle(r.center(), side * 0.4, side * 0.1, track, part, ink))
}

fn dashed(width: f32, dash: f32) -> canvas::gfx::Pen {
    canvas::gfx::Pen { dash: Some((dash, dash)), ..pen(width) }
}
