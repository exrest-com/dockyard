//! Siatka Launchpada w dziale Nakładki: te same kontrolki co w samym Launchpadzie i mały obraz ekranu, który z nich wyjdzie. Dział trzyma
//! `Pad` jako publiczne pole, bo odpowiedzi programu idą wprost do niego.

use super::{bits, desk::Desk, parts::Part, style::Launcher, Act, Ask};
use crate::launchpad::{
    grid::{arrange, Free, Grid},
    mesh::{self, Mesh},
};
use canvas::{
    color::{rgb, white, Color},
    curve::{over, EASE},
    geom::{rect, Edges, Mat, Rect, Size},
    gfx::{Cmd, Shape},
    node::{column, draw, row, Id, Node, Pack},
    stage::{Cx, Key},
};
use serde::Deserialize;
use words::pick;

pub use mesh::Msg;

/// Odpowiedź `launchpad_grid_kept`: siatka i miejsce, które zajmują pasek i dok.
#[derive(Clone, Copy, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub grid: Grid,
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
}

const WIDE: f32 = 264.0;
const GAP: f32 = 22.0;

pub struct Pad {
    mesh: Mesh,
    free: Free,
    screen: Size,
}

impl Default for Pad {
    fn default() -> Self {
        let mut mesh = Mesh::default();
        mesh.plain = true;
        Pad { mesh, free: Free::default(), screen: Size { w: 1920.0, h: 1080.0 } }
    }
}

impl Pad {
    /* ---- to, co mówi program ---- */

    /// Odpowiedź na `Ask::Grid`; bez niej zostaje to, co było. `screen` to miejsce na Launchpad: cały ekran, a bez naszego paska u góry bez
    /// pasa, który zajmuje pasek na dole.
    pub fn kept(&mut self, kept: Option<Kept>, screen: Size) {
        if let Some(Kept { grid, top, bottom, left, right }) = kept {
            self.free = Free { top, bottom, left, right };
            self.screen = screen;
            self.mesh.state(grid);
        }
    }
    /// Siatkę zmieniono gdzie indziej (`launchpad-grid`).
    pub fn told(&mut self, grid: Grid) {
        self.mesh.told(grid);
    }
    /// Odpowiedź na `Act::Grid`. Po odmowie wraca to, co jest zapisane; dopisek stawia `Window::answered`.
    pub fn saved(&mut self, saved: Option<Grid>, now: f64) {
        self.mesh.answered(saved, now);
    }

    /* ---- to, co woła dział ---- */

    /// Pyta o stan: na początku patrzenia i po zmianie układu (`landed`, `look`).
    pub fn ask(&mut self, desk: &mut Desk) {
        self.mesh.ask();
        desk.tell(Act::Ask(Ask::Grid));
    }
    /// Wysyła to, co czeka na zapis.
    pub fn flush(&mut self, desk: &mut Desk) {
        if let Some(grid) = self.mesh.push() {
            desk.tell(Act::Grid(grid));
        }
    }
    pub fn update(&mut self, message: Msg, cx: &mut Cx) {
        self.mesh.update(message, cx);
    }
    pub fn key(&mut self, key: &Key, cx: &mut Cx) -> bool {
        let Key::Down(code, mods) = key else { return false };
        let shape = arrange(self.screen, self.free, self.mesh.grid);
        !mods.ctrl && !mods.alt && self.mesh.key(*code, &shape, cx).is_some()
    }

    /// Dlaczego nie ma czego ustawiać.
    pub fn why(desk: &Desk) -> Option<&'static str> {
        if !desk.on(Part::Launchpad) {
            Some(pick("Launchpad jest wyłączony.", "Launchpad is off."))
        } else if !desk.on(Part::Bar) {
            Some(pick("Launchpad działa tylko z paskiem Dockyard.", "Launchpad only works with the Dockyard bar."))
        } else if desk.style().launcher != Some(Launcher::Launchpad) {
            Some(pick("W tym stylu programy otwiera Start. Launchpad wybierzesz w dziale Wygląd.", "In this style, Start opens programs. Choose Launchpad in the Look section."))
        } else {
            None
        }
    }

    /// Wnętrze panelu szerokiego na `room`; panel robi z niego `bits::sheet`.
    pub fn node(&mut self, cx: &mut Cx, desk: &mut Desk, room: f32) -> Node<Msg> {
        if let Some(grid) = self.mesh.tick(cx) {
            desk.tell(Act::Grid(grid));
        }
        let pad = Edges::css(14.0, 18.0, 14.0, 14.0);
        if let Some(why) = Pad::why(desk) {
            return column([bits::aside(why).margin(Edges::default())]).pad(pad);
        }
        let inside = room - pad.across();
        let shape = arrange(self.screen, self.free, self.mesh.grid);
        let beside = inside - WIDE - GAP;
        let picture = self.picture(cx);
        if beside >= 330.0 {
            let mesh = self.mesh.node(cx, beside, &shape);
            return row([picture, mesh]).gap(GAP).pad(pad);
        }
        let mesh = self.mesh.node(cx, inside, &shape);
        column([row([picture]).pack(Pack::Center), mesh]).gap(12.0).pad(pad)
    }

    /// Ekran w miniaturze: pole szukania, ikony, kropki stron i dok.
    fn picture(&self, cx: &mut Cx) -> Node<Msg> {
        let (screen, free) = (self.screen, self.free);
        let k = WIDE / screen.w;
        let high = (screen.h * k).round();
        let shape = arrange(screen, free, self.mesh.grid);
        let id = Id::from("ekran z Launchpadem");
        let slow = over(300.0, EASE);
        let [x, y, w, h] = cx.pose(id.of("siatka"), [shape.left * k, shape.top * k, shape.cols as f32 * shape.cell.w * k, shape.rows as f32 * shape.cell.h * k], slow);
        let icon = cx.ease(id.of("ikona"), shape.icon * k, slow);
        let wall = cx.wall.clone();
        let (cols, rows) = (shape.cols, shape.rows);
        draw(WIDE, high, move |r: Rect, _| {
            let ink = |part: f32| white(0.82 * part);
            let block = |x: f32, y: f32, w: f32, h: f32, round: f32, color: Color| Cmd::Fill(Shape::Box(rect(r.x + x, r.y + y, w, h), [round; 4]), color.into());
            let mut all = vec![Cmd::Push { mat: Mat::ID, clip: Some((r, 10.0)), opacity: 1.0, mask: None }, block(0.0, 0.0, r.w, r.h, 0.0, rgb(0x23242b))];
            if let Some(wall) = &wall {
                let (pw, ph) = (wall.picture.w as f32, wall.picture.h as f32);
                let k = (r.w / pw).max(r.h / ph);
                all.push(Cmd::Picture { picture: wall.picture.clone(), to: rect(r.x + (r.w - pw * k) / 2.0, r.y + (r.h - ph * k) / 2.0, pw * k, ph * k), round: 0.0, opacity: 1.0, cover: true });
            }
            all.push(block(0.0, 0.0, r.w, r.h, 0.0, rgb(0x0c0b14).fade(0.42)));
            let middle = (screen.w + free.left - free.right) / 2.0 * k;
            all.push(block(middle - 0.06 * r.w, 0.04 * r.h, 0.12 * r.w, 0.034 * r.h, 3.0, ink(0.4)));
            for at in 0..cols * rows {
                let (cw, ch) = (w / cols as f32, h / rows as f32);
                let (cx, cy) = (x + ((at % cols) as f32 + 0.5) * cw, y + ((at / cols) as f32 + 0.5) * ch);
                all.push(block(cx - icon / 2.0, cy - icon / 2.0, icon, icon, icon * 0.24, ink(1.0)));
            }
            for at in 0..3 {
                all.push(block(middle - 6.75 + 5.5 * at as f32, r.h - free.bottom * k - 0.025 * r.h - 2.5, 2.5, 2.5, 1.25, ink(if at == 0 { 1.0 } else { 0.45 })));
            }
            let side = free.left.max(free.right) * k;
            if side > 0.0 {
                let wide = side - 0.014 * r.w;
                let left = if free.left > 0.0 { 0.0085 * r.w } else { r.w - 0.0085 * r.w - wide };
                all.push(block(left, 0.2 * r.h, wide, 0.6 * r.h, 4.0, ink(0.3)));
            } else if free.bottom > 0.0 {
                let tall = free.bottom * k - 0.025 * r.h;
                all.push(block(0.33 * r.w, r.h - 0.015 * r.h - tall, 0.34 * r.w, tall, 4.0, ink(0.3)));
            }
            all.push(Cmd::Pop);
            all
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys;
    use canvas::{
        gfx::Gfx,
        node::Drag,
        stage::{Mods, Stage, View},
    };
    use std::rc::Rc;

    #[derive(Default)]
    struct Box {
        pad: Pad,
        desk: Desk,
    }
    impl View for Box {
        type Msg = Msg;
        fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
            self.pad.node(cx, &mut self.desk, cx.size.w)
        }
        fn update(&mut self, message: Msg, cx: &mut Cx) {
            self.pad.update(message, cx);
        }
        fn key(&mut self, key: Key, cx: &mut Cx) -> bool {
            self.pad.key(&key, cx)
        }
    }

    fn open(w: f32) -> Stage<Box> {
        let mut view = Box::default();
        view.desk.talk.style = super::super::style::tests::built_in("macos");
        view.pad.kept(Some(Kept { top: 32.0, bottom: 76.0, ..Kept::default() }), Size { w: 2560.0, h: 1440.0 });
        let mut stage = Stage::new(view, Cx::new(Rc::new(Gfx::new().unwrap()), Size { w, h: 500.0 }, 1.0));
        stage.focus(true, 0.0);
        stage.frame(0.0);
        stage
    }
    fn sent(stage: &mut Stage<Box>) -> Vec<Grid> {
        stage.view.desk.take().into_iter().filter_map(|act| if let Act::Grid(grid) = act { Some(grid) } else { None }).collect()
    }

    #[test]
    fn many_moves_make_a_few_saves_and_the_last_one_is_kept() {
        let mut stage = open(800.0);
        let (mut now, mut all) = (0.0, Vec::new());
        for step in 0..40 {
            now += 25.0;
            let drag = Drag::Move { x: 10.0 + 5.0 * step as f32, y: 0.0, w: 300.0, h: 22.0, dx: 0.0, dy: 0.0 };
            stage.view.pad.update(Msg::Pull(drag), &mut stage.cx);
            stage.frame(now);
            for grid in sent(&mut stage) {
                all.push(grid);
                stage.view.pad.saved(Some(grid), now);
            }
        }
        stage.frame(now + 400.0);
        all.extend(sent(&mut stage));
        assert!(all.len() < 8 && all.last() == Some(&stage.view.pad.mesh.grid) && all.last().unwrap().icon.is_some(), "{all:?}");
    }

    #[test]
    fn a_refused_grid_goes_back_and_a_waiting_one_goes_out_at_once() {
        let mut stage = open(800.0);
        stage.view.pad.update(Msg::Cols(Some(5)), &mut stage.cx);
        let Box { pad, desk } = &mut stage.view;
        pad.flush(desk);
        assert_eq!(sent(&mut stage), [Grid { cols: Some(5), ..Grid::default() }]);
        stage.view.pad.saved(None, 10.0);
        assert_eq!(stage.view.pad.mesh.grid, Grid::default());
    }

    #[test]
    fn without_a_launchpad_it_says_why() {
        let mut stage = open(800.0);
        assert!(Pad::why(&stage.view.desk).is_none());
        stage.view.desk.talk.style.launcher = Some(Launcher::Menu);
        stage.frame(100.0);
        assert!(stage.place_of("W tym stylu programy otwiera Start. Launchpad wybierzesz w dziale Wygląd.").is_some() && stage.place_of("Kolumny").is_none());
        stage.view.desk.parts.set(Part::Launchpad, false);
        assert_eq!(Pad::why(&stage.view.desk), Some("Launchpad jest wyłączony."));
    }

    #[test]
    fn a_narrow_window_puts_the_screen_above_the_grid_and_the_keys_still_work() {
        for (w, beside) in [(900.0, true), (520.0, false)] {
            let mut stage = open(w);
            assert_eq!(stage.place_of("Kolumny").unwrap().x > 270.0, beside);
            stage.view.pad.mesh.focus(&mut stage.cx);
            stage.key(Key::Down(keys::RIGHT, Mods::default()), 10.0);
            assert!(stage.view.pad.mesh.grid.icon.is_some());
        }
    }
}
