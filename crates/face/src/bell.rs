//! Dzwonek z powiadomieniami na pasku. Zna same liczby: treści powiadomień pasek nie dostaje.

use crate::{meters::pick, rail::Rail, theme};
use canvas::{
    color::{black, CLEAR},
    curve::{keys, over, BOTH, PLAIN, SPRING, TOUCH},
    geom::{pt, Edges, Mat, Size},
    gfx::Paint,
    node::*,
    stage::Cx,
};
use serde::Deserialize;

/// Serce kołysze się po swojemu i trochę później niż dzwonek. Pochylenia w stopniach.
const BELL: &[(f32, f32)] = &[(0.15, 14.0), (0.35, -12.0), (0.55, 8.0), (0.75, -4.0)];
const CLAPPER: &[(f32, f32)] = &[(0.15, 5.0), (0.35, -22.0), (0.55, 16.0), (0.75, -8.0)];
const RINGING: f64 = 900.0;

pub(crate) const DRAWING: &str = r#"<svg viewBox="0 0 20 20"><path class="bell" d="M10 3a4.700 4.700 0 0 0-4.700 4.700c0 3.500-1.500 4.500-1.500 5.800h12.400c0-1.300-1.500-2.300-1.500-5.800A4.700 4.700 0 0 0 10 3Z"/><path class="clapper" d="M8.200 16.100a2.050 2.050 0 0 0 3.600 0"/></svg>"#;

/// Zgodne z `Sign` w `src/notices.rs`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Sign {
    pub fresh: usize,
    pub total: usize,
    /// Liczba zamiast kropki.
    pub number: bool,
}

/// Dymek dzwonka.
pub fn summary(Sign { fresh, total, .. }: Sign, en: bool) -> String {
    let title = pick("Powiadomienia", "Notifications", en);
    if fresh > 0 {
        let few = matches!(fresh % 10, 2..=4) && !matches!(fresh % 100, 12..=14);
        format!("{title}: {fresh} {}", pick(if fresh == 1 || few { "nowe" } else { "nowych" }, "new", en))
    } else if total > 0 {
        format!("{title}: {total}")
    } else {
        pick("Nie ma nowych powiadomień", "No new notifications", en).to_owned()
    }
}

/// Liczba na znaczku; dłuższa by się nie zmieściła.
pub fn short(count: usize) -> String {
    if count > 99 { "99+".into() } else { count.to_string() }
}

#[derive(Default)]
pub struct Bell {
    sign: Option<Sign>,
    /// Napis na znaczku. Gasnący znaczek nie zmienia się po drodze, więc zostaje na nim ostatnia liczba.
    mark: String,
    /// Przyszło coś nowego, a dzwonek jeszcze nie zadzwonił.
    news: bool,
    /// Od kiedy dzwoni i czy z powodu nowości. Zaczęte najechaniem milknie, gdy wskaźnik odejdzie.
    ringing: Option<(f64, bool)>,
    over: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Press,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// Okienko powiadomień; miejsce dzwonka podaje `cx.place(bell::ID)`.
    Open,
}

pub const ID: &str = "notices";

impl Bell {
    /// Pierwsza wiadomość po starcie nie dzwoni: to, co już było, nie jest nowe.
    pub fn set(&mut self, sign: Sign) {
        self.news |= self.sign.is_some_and(|old| sign.fresh > old.fresh);
        if sign.fresh > 0 {
            self.mark = if sign.number { short(sign.fresh) } else { String::new() };
        }
        self.sign = Some(sign);
    }

    pub fn width(&self, rail: &Rail) -> f32 {
        if self.sign.is_some_and(|sign| sign.number) { 38.0 } else if rail.low { 28.0 } else { 32.0 }
    }

    /// Miejsce w dzwonieniu od zera do jednego. Dzwoni raz, od najechania albo od nowości.
    fn swing(&mut self, cx: &mut Cx) -> Option<f32> {
        let over = cx.hovered(ID);
        if std::mem::take(&mut self.news) {
            self.ringing = Some((cx.now, true));
        } else if over && !self.over && self.ringing.is_none() {
            self.ringing = Some((cx.now, false));
        }
        self.over = over;
        self.ringing = self.ringing.filter(|&(since, news)| cx.now - since < RINGING && (news || over) && !cx.still);
        let (since, _) = self.ringing?;
        cx.soon();
        Some(((cx.now - since) / RINGING) as f32)
    }

    pub fn node(&mut self, cx: &mut Cx, rail: &Rail) -> Node<Msg> {
        let theme = theme::now();
        let sign = self.sign.unwrap_or_default();
        let (fresh, w, h, side) = (sign.fresh > 0, self.width(rail), rail.cell, rail.sign.min(18.0));
        let id = Id::from(ID);

        let at = self.swing(cx);
        let turn = |frames| Mat::turn(at.map_or(0.0, |t| keys(t, frames, BOTH, 0.0))).around(pt(10.0, 3.0));
        // Wciśnięty maleje, i to na środku, a poza tym ustępuje miejsca liczbie.
        let pressed = cx.pressed(ID);
        let how = if pressed { over(100.0, SPRING.curve) } else { SPRING };
        let small = cx.ease(id.of("small"), if pressed { 0.84 } else { 1.0 }, how);
        let aside = cx.ease(id.of("aside"), if !pressed && fresh && sign.number { -6.0 } else { 0.0 }, how);
        let drawing = row([icon(DRAWING, side).part(part("bell").mat(turn(BELL))).part(part("clapper").mat(turn(CLAPPER)))])
            .when(fresh && !sign.number, |drawing| {
                // Wycięte miejsce na kropkę: ta nie potrzebuje wtedy obwódki, która na szkle byłaby plamą.
                let spot = 5.5 / side;
                drawing.mask(Paint::Radial { at: pt(0.5 + spot, 0.5 - spot), r: Size { w: 1.0, h: 1.0 }, stops: vec![(0.0, CLEAR), (5.0 / side, CLEAR), (5.6 / side, black(1.0)), (1.0, black(1.0))] })
            })
            .mat(Mat::scale(small, small).then(&Mat::shift(aside, 0.0))).id(id.of("drawing")).layer();

        let (size, shown) = (cx.on(id.of("size"), fresh, SPRING), cx.on(id.of("shown"), fresh, over(150.0, PLAIN)));
        let mark = if sign.number {
            let rim = blank().place(Place { l: Some(-1.5), t: Some(-1.5), r: Some(-1.5), b: Some(-1.5) }).round(8.5).edge(1.5, theme.solid);
            row([text(self.mark.as_str()).font(9.5, 700).line(14.0).tabular().shrink(0.0), rim]).pack(Pack::Center).pad(Edges::sides(0.0, 3.0)).min_w(14.0).h(14.0).round(7.0)
                .place(Place { t: Some(h / 2.0 - 12.0), r: Some(2.0), ..Place::default() })
        } else {
            blank().size(7.0, 7.0).round(3.5).at(w / 2.0 + 2.0, h / 2.0 - 9.0)
        };
        let mark = mark.fill(theme.accent).ink(theme.on_accent).mat(Mat::scale(size, size)).opacity(shown).id(id.of("mark")).layer();

        let lit = cx.on(id.of("lit"), self.over, TOUCH);
        let hint = self.sign.map_or_else(|| words::pick("Powiadomienia", "Notifications").to_owned(), |sign| summary(sign, words::english()));
        stack([drawing, mark])
            // Mysz dosunięta do samej krawędzi ekranu też trafia.
            .when(rail.strip, |bell| bell.kid(blank().place(Place { l: Some(0.0), t: Some(-7.0), r: Some(0.0), b: Some(-7.0) }).solid()))
            .size(w, h).round(theme.small).when(lit > 0.0, |bell| bell.fill(theme.raised.fade(lit)))
            .id(id).tip(hint.as_str()).role(Role::Button, hint).click(Msg::Press)
    }

    pub fn update(&mut self, message: Msg, _: &mut Cx) -> Option<Act> {
        match message {
            Msg::Press => Some(Act::Open),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::{Bar, Glass};
    use canvas::{
        gfx::Gfx,
        stage::{Pointer, Stage, View},
    };
    use std::rc::Rc;

    struct Show(Bell, Rail, Vec<Act>);

    impl View for Show {
        type Msg = Msg;
        fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
            row([self.0.node(cx, &self.1)])
        }
        fn update(&mut self, message: Msg, cx: &mut Cx) {
            self.2.extend(self.0.update(message, cx));
        }
    }

    fn sign(fresh: usize, total: usize, number: bool) -> Sign {
        Sign { fresh, total, number }
    }

    fn stage(height: f32, look: Glass) -> Stage<Show> {
        let rail = Rail::new(&Bar { height, look, ..Bar::default() });
        let mut stage = Stage::new(Show(Bell::default(), rail, Vec::new()), Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 60.0, h: height }, 2.0));
        stage.frame(0.0);
        stage
    }

    /// Rysuje, dopóki coś się rusza, i mówi, jak długo to trwało.
    fn run(s: &mut Stage<Show>, from: f64) -> f64 {
        let mut at = from;
        s.frame(at);
        while s.due().is_some_and(|due| due <= at) {
            at += 10.0;
            s.frame(at);
        }
        at - from
    }

    #[test]
    fn the_hint_counts_what_is_new_in_both_languages() {
        let say = |fresh, total| [false, true].map(|en| summary(sign(fresh, total, false), en));
        assert_eq!(say(0, 0), ["Nie ma nowych powiadomień", "No new notifications"]);
        assert_eq!(say(0, 4), ["Powiadomienia: 4", "Notifications: 4"]);
        assert_eq!(say(1, 4), ["Powiadomienia: 1 nowe", "Notifications: 1 new"]);
        assert_eq!([3, 5, 12, 22, 112].map(|count| summary(sign(count, 200, false), false)), ["3 nowe", "5 nowych", "12 nowych", "22 nowe", "112 nowych"].map(|end| format!("Powiadomienia: {end}")));
        assert_eq!([7, 99, 100].map(short), ["7", "99", "99+"]);
    }

    #[test]
    fn a_number_needs_more_room_and_a_low_bar_gives_less() {
        for (height, look, usual) in [(48.0, Glass::Islands, 32.0), (40.0, Glass::Islands, 28.0), (32.0, Glass::Strip, 28.0), (28.0, Glass::Strip, 28.0)] {
            let mut s = stage(height, look);
            assert_eq!(s.view.0.width(&s.view.1), usual);
            for (number, width) in [(false, usual), (true, 38.0)] {
                s.view.0.set(sign(340, 400, number));
                run(&mut s, 1000.0);
                assert_eq!((s.view.0.width(&s.view.1), s.cx.place(ID).unwrap().w), (width, width));
            }
            let (bell, mark) = (s.cx.place(ID).unwrap(), s.place_of("99+").unwrap());
            assert!(mark.x >= bell.x && mark.right() <= bell.right(), "{height}: {mark:?} w {bell:?}");
        }
    }

    #[test]
    fn it_rings_once_under_the_pointer_and_stops_when_the_pointer_leaves() {
        let mut s = stage(48.0, Glass::Islands);
        let p = s.cx.place(ID).unwrap().center();
        s.pointer(Pointer::Move(p), 1000.0);
        let took = run(&mut s, 1000.0);
        assert!((890.0..=910.0).contains(&took), "{took}");
        s.pointer(Pointer::Leave, 3000.0);
        run(&mut s, 3000.0);
        s.pointer(Pointer::Move(p), 4000.0);
        s.frame(4000.0);
        s.frame(4200.0);
        s.pointer(Pointer::Leave, 4210.0);
        assert!(run(&mut s, 4210.0) < 200.0, "zostaje samo gaśnięcie tła");
    }

    #[test]
    fn it_rings_when_something_new_comes_but_not_at_the_start() {
        let mut s = stage(48.0, Glass::Islands);
        s.view.0.set(sign(3, 7, false));
        assert!(run(&mut s, 1000.0) < 600.0, "tylko kropka rośnie");
        s.view.0.set(sign(4, 8, false));
        assert!(run(&mut s, 3000.0) > 880.0);
        s.view.0.set(sign(0, 8, false));
        assert!(run(&mut s, 5000.0) < 600.0);
        assert_eq!(s.due(), None);
    }

    #[test]
    fn the_mark_fades_with_its_last_number() {
        let mut s = stage(48.0, Glass::Islands);
        s.view.0.set(sign(12, 12, true));
        run(&mut s, 1000.0);
        s.view.0.set(sign(0, 12, true));
        s.frame(3000.0);
        s.frame(3070.0);
        assert!(s.said().any(|text| text == "12"));
        run(&mut s, 3080.0);
        assert_eq!(s.said().count(), 0);
    }

    #[test]
    fn a_click_also_from_the_very_edge_opens_the_list() {
        let mut s = stage(32.0, Glass::Strip);
        for (kind, at) in [(Pointer::Down as fn(_, _) -> _, 10.0), (Pointer::Up, 20.0)] {
            s.pointer(kind(canvas::stage::Button::Left, pt(10.0, 0.5)), at);
        }
        assert_eq!(s.view.2, [Act::Open]);
    }
}
