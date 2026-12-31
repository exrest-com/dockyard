//! Jak rzeczy odpowiadają na kursor: ikona podskakuje sprężyście, przycisk się rozjaśnia, a szkło dostaje jaśniejszą krawędź.

use crate::{rail::Rail, theme};
use canvas::{
    color::CLEAR,
    curve::{over, Curve, Move, SPRING, TOUCH},
    geom::{Edges, Mat},
    motion::Motion,
    node::{row, Id, Len, Node},
    stage::Cx,
};

/// Ułożenie ikony: przesunięcie, obrót w stopniach i skala.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pose {
    pub x: f32,
    pub y: f32,
    pub turn: f32,
    pub size: f32,
}

pub const REST: Pose = Pose { x: 0.0, y: 0.0, turn: 0.0, size: 1.0 };

pub const fn grown(size: f32) -> Pose {
    Pose { size, ..REST }
}

/// Wciśnięta ikona rusza się szybciej, bo ma odpowiadać od razu.
const PRESS: Move = Move { ms: 100.0, ..SPRING };

/// Ikona zmierza do ułożenia: `over` pod kursorem, `down` wciśnięta.
pub fn pose(motion: &mut Motion, key: impl Into<Id>, hovered: bool, pressed: bool, over: Pose, down: Pose) -> Mat {
    let to = if pressed { down } else if hovered { over } else { REST };
    let [x, y, turn, size] = motion.pose(key, [to.x, to.y, to.turn, to.size], if pressed { PRESS } else { SPRING });
    Mat::scale(size, size).then(&Mat::turn(turn)).then(&Mat::shift(x, y))
}

/// Tło przycisku, które rozjaśnia się pod kursorem.
pub fn lit<M>(cx: &mut Cx, node: Node<M>, id: Id, on: bool) -> Node<M> {
    let raised = theme::now().raised;
    let part = cx.on(id.of("lit"), on, TOUCH);
    if part > 0.0 { node.fill(raised.fade(part)) } else { node }
}

/// Widget na pasku: wyspa ze szkła albo pole na pasie. Pod kursorem jaśnieje krawędź wyspy albo całe pole, a `loud` to nowość.
/// Krawędź zajmuje piksel także na pasie, gdzie jej nie widać. Dlatego treść jest w środku osobno i ma wszystkie odstępy jak na stronie.
pub fn isle<M>(cx: &mut Cx, rail: &Rail, inside: Node<M>, id: Id, loud: bool, ms: f32) -> Node<M> {
    let theme = theme::now();
    let over = cx.hovered(id);
    let node = row([inside.h(Len::Part(1.0))]).pad(Edges::all(1.0)).id(id.of("field")).h(rail.widget());
    if rail.strip {
        let part = cx.on(id.of("lit"), over || loud, TOUCH);
        // Szerokość daje pasek, a za długi napis ma się w niej uciąć, a nie rozepchnąć pole.
        return reach(rail, node.w(Len::Part(1.0)).round(theme.small).fill(if part > 0.0 { theme.raised.fade(part) } else { CLEAR }), id);
    }
    let node = node.id(id);
    let edge = cx.tint(id.of("edge"), if loud { theme.accent } else if over { theme.shine } else { theme.edge }, over_plain(ms));
    node.glass(theme.tint, theme.solid).shine(theme.shine).edge(1.0, edge).round(theme.radius)
}

/// Na pasie mysz dosunięta do samej krawędzi ekranu też trafia, więc pole odpowiada na całej wysokości paska.
/// To, co widać, nazywa się `field`, i od niego liczy się miejsce okienka.
pub fn reach<M>(rail: &Rail, field: Node<M>, id: Id) -> Node<M> {
    if rail.strip { row([field.grow(1.0)]).h(rail.height).id(id) } else { field.id(id) }
}

/// Miejsce tego, co widać.
pub fn field(cx: &Cx, id: Id) -> Option<canvas::geom::Rect> {
    cx.place(id.of("field")).or_else(|| cx.place(id))
}

fn over_plain(ms: f32) -> Move {
    over(ms, Curve::Bezier(0.25, 0.1, 0.25, 1.0))
}
