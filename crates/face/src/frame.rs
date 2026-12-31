//! Rama dużego okna: tło ze szkła i trzy przyciski, które w zwykłej belce ma Windows. Samą belkę robi `.grip()` na nagłówku.

use crate::theme::{self, Theme};
use canvas::{
    color::{black, rgb, white, Color},
    curve::{keys, over, EASE, PLAIN, SPRING},
    geom::{Mat, Point},
    node::{blank, icon, part, row, Id, Node, Ring, Role},
    stage::{Cx, Order},
};
use words::pick;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Minimize,
    /// Na cały ekran, a powiększone z powrotem.
    Maximize,
    Close,
}

/// Zamienia kliknięty przycisk na prośbę do okna.
pub fn obey(act: Act, cx: &mut Cx) {
    cx.orders.push(match act {
        Act::Minimize => Order::Minimize,
        Act::Maximize => Order::Maximize,
        Act::Close => Order::Close,
    });
}

/// Tapeta za szkłem pod całym oknem. Cień i zaokrąglenie dodaje Windows, a obwódki nie ma.
pub fn back<M>(theme: &Theme) -> Node<M> {
    blank().over().glass(theme.tint, theme.solid)
}

/// Środek rysunku ikony.
const MIDDLE: Point = Point { x: 10.0, y: 10.0 };
const MINIMIZE: &str = r#"<svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"><path class="sink" d="M5 10.5h10"/></svg>"#;
const MAXIMIZE: &str = r#"<svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"><rect class="grow" x="5" y="5" width="10" height="10" rx="2.2"/></svg>"#;
const RESTORE: &str = r#"<svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path class="up" d="M8 5.5V5.2A1.7 1.7 0 0 1 9.7 3.5h5.1a1.7 1.7 0 0 1 1.7 1.7v5.1a1.7 1.7 0 0 1-1.7 1.7h-.3"/><rect class="down" x="3.5" y="7.5" width="9" height="9" rx="1.9"/></svg>"#;
const CLOSE: &str = r#"<svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"><path class="turn" d="m5.5 5.5 9 9m0-9-9 9"/></svg>"#;

const CLOSE_SIGN: &str = r#"<svg viewBox="0 0 6 6" fill="currentColor" stroke="none"><path d="M.72 0 3 2.28 5.28 0 6 .72 3.72 3 6 5.28 5.28 6 3 3.72.72 6 0 5.28 2.28 3 0 .72Z"/></svg>"#;
const MINIMIZE_SIGN: &str = r#"<svg viewBox="0 0 6 6" fill="currentColor" stroke="none"><rect x="0" y="2.28" width="6" height="1.44" rx=".72"/></svg>"#;
const MAXIMIZE_SIGN: &str = r#"<svg viewBox="0 0 6 6" fill="currentColor" stroke="none"><path d="M0 0H4.56L0 4.56ZM6 6H1.44L6 1.44Z"/></svg>"#;
const RESTORE_SIGN: &str = r#"<svg viewBox="0 0 6 6" fill="currentColor" stroke="none"><path d="M1.56 0H2.76V2.76H0V1.56ZM4.44 6H3.24V3.24H6V4.44Z"/></svg>"#;

fn name(act: Act, full: bool) -> &'static str {
    match act {
        Act::Minimize => pick("Minimalizuj", "Minimise"),
        Act::Maximize if full => pick("Przywróć rozmiar", "Restore size"),
        Act::Maximize => pick("Powiększ na cały ekran", "Maximise to the full screen"),
        Act::Close => pick("Zamknij", "Close"),
    }
}

/// Przyciski okna. W stylu macOS (`mac`) to kolorowe kółka i stoją po lewej, a poza nim okrągłe przyciski o boku `size` i promieniu
/// `round`. `from` to początek ich nazw w tym oknie.
pub fn buttons<M: Clone + 'static>(cx: &mut Cx, from: impl Into<Id>, mac: bool, (size, round): (f32, f32), tell: impl Fn(Act) -> M) -> Node<M> {
    let (from, theme, full) = (from.into(), theme::now(), cx.full);
    if mac {
        return lights(cx, from, &theme, full, tell);
    }
    row([Act::Minimize, Act::Maximize, Act::Close].map(|act| {
        let id = from.of(act as usize);
        let (hot, held) = (cx.hovered(id) || cx.ringed(id), cx.pressed(id));
        let near = cx.on(id.of("near"), hot, over(150.0, PLAIN));
        let small = 1.0 - 0.14 * cx.on(id.of("held"), held, over(180.0, EASE));
        // Ikona rusza się raz, gdy wskaźnik na nią wejdzie.
        let far = cx.play(id.of("move"), hot as usize, 600.0).filter(|_| hot && !cx.still).map_or(0.0, |t| keys(t, &[(0.4, 1.0)], EASE, 0.0));
        let sign = match act {
            Act::Minimize => icon(MINIMIZE, 18.0).part(part("sink").mat(Mat::shift(0.0, 4.0 * far))),
            Act::Maximize if full => icon(RESTORE, 18.0).part(part("up").mat(Mat::shift(2.2 * far, -2.2 * far))).part(part("down").mat(Mat::shift(-2.2 * far, 2.2 * far))),
            Act::Maximize => icon(MAXIMIZE, 18.0).part(part("grow").mat(Mat::scale(1.0 - 0.34 * far, 1.0 - 0.34 * far).around(MIDDLE))),
            Act::Close => icon(CLOSE, 18.0).part(part("turn").mat(Mat::turn(90.0 * cx.on(id.of("turn"), hot, SPRING)).around(MIDDLE))),
        };
        let place = (size - 18.0) / 2.0;
        blank().id(id).size(size, size).round(round).fill(theme.raised.fade(near)).ring(Ring::Usual)
            .kid(sign.at(place, place).mat(Mat::scale(small, small)).layer())
            .click(tell(act)).tip(name(act, full)).role(Role::Button, name(act, full))
    })).gap(2.0)
}

/// Czerwone zamyka, żółte minimalizuje, zielone powiększa. Znaki widać dopiero po najechaniu na którekolwiek, a w oknie, którego nikt
/// nie używa, kółka szarzeją.
fn lights<M: Clone + 'static>(cx: &mut Cx, from: Id, theme: &Theme, full: bool, tell: impl Fn(Act) -> M) -> Node<M> {
    let all = [(Act::Close, 0xff5f57, CLOSE_SIGN), (Act::Minimize, 0xfebc2e, MINIMIZE_SIGN), (Act::Maximize, 0x28c840, if full { RESTORE_SIGN } else { MAXIMIZE_SIGN })];
    let near = cx.hovered(from) || all.iter().any(|(act, ..)| cx.focused(from.of(*act as usize)) && cx.active());
    let grey: Color = if theme.light { black(0.16) } else { white(0.2) };
    let shown = cx.on(from.of("signs"), near, over(100.0, PLAIN));
    let lit = near || cx.active();
    row(all.map(|(act, color, sign)| {
        let id = from.of(act as usize);
        let held = cx.pressed(id);
        let dark = 0.2 * cx.on(id.of("held"), held, over(100.0, PLAIN));
        let color = cx.tint(id.of("color"), if lit { rgb(color) } else { grey }, over(150.0, PLAIN));
        let ball = blank().at(4.0, 5.0).size(12.0, 12.0).round(6.0).fill(color.mix(black(color.a), dark)).edge(0.5, black(0.22)).ring(if cx.ringed(id) { Ring::Outside(theme.focus) } else { Ring::Off });
        blank().id(id).size(20.0, 22.0).ring(Ring::Off).kid(ball).kid(icon(sign, 6.0).at(7.0, 8.0).ink(black(0.62).fade(shown)))
            .click(tell(act)).tip(name(act, full)).role(Role::Button, name(act, full))
    })).id(from).solid()
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas::{geom::{pt, Size}, gfx::Gfx, node::stack, stage::{Button, Pointer, Stage, View}};
    use std::rc::Rc;

    struct Window(bool);
    impl View for Window {
        type Msg = Act;
        fn view(&mut self, cx: &mut Cx) -> Node<Act> {
            let bar = row([buttons(cx, "frame", self.0, (34.0, 17.0), |act| act)]).at(0.0, 0.0).size(200.0, 50.0).grip();
            stack([back(&theme::now()), bar]).full()
        }
        fn update(&mut self, act: Act, cx: &mut Cx) {
            obey(act, cx);
        }
    }

    fn click(stage: &mut Stage<Window>, x: f32, now: f64) -> Vec<Order> {
        for what in [Pointer::Move(pt(x, 25.0)), Pointer::Down(Button::Left, pt(x, 25.0)), Pointer::Up(Button::Left, pt(x, 25.0))] {
            stage.pointer(what, now);
        }
        std::mem::take(&mut stage.cx.orders).into_iter().filter(|order| !matches!(order, Order::Tip(_))).collect()
    }

    #[test]
    fn buttons_stand_where_the_hand_looks_for_them_and_ask_the_window() {
        let gfx = Rc::new(Gfx::new().unwrap());
        for (mac, step, order) in [(false, 36.0, [Order::Minimize, Order::Maximize, Order::Close]), (true, 20.0, [Order::Close, Order::Minimize, Order::Maximize])] {
            let mut stage = Stage::new(Window(mac), Cx::new(gfx.clone(), Size { w: 200.0, h: 100.0 }, 1.0));
            stage.frame(0.0);
            for (at, order) in order.into_iter().enumerate() {
                let x = step * at as f32 + 10.0;
                assert_eq!(click(&mut stage, x, 10.0), [order]);
                assert!(!stage.gripped(pt(x, 25.0)));
            }
            assert!(stage.gripped(pt(150.0, 25.0)) && !stage.gripped(pt(150.0, 80.0)));
            let names: Vec<_> = stage.roles().map(|(_, _, name, ..)| name.to_owned()).collect();
            assert_eq!(names.len(), 3);
            stage.pointer(Pointer::Leave, 20.0);
            (1..90).for_each(|at| stage.frame(20.0 + 16.0 * at as f64));
            assert_eq!(stage.due(), None, "w spoczynku nie ma klatek");
        }
    }
}
