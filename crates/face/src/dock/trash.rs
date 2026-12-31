//! Kosz na końcu półki: własny rysunek z półprzezroczystego szkła, do którego wkłada się papiery. Ścianki na ciemnym świecą, a na
//! jasnym lekko przyciemniają.

use crate::theme::Theme;
use canvas::{
    color::{black, rgb, white, Color},
    geom::{pt, rect, Mat, Point, Rect},
    gfx::{pen, Cmd, Paint, Shape},
    node::{blank, draw, Node},
    svg::Path,
};
use std::rc::Rc;

/// Pole rysunku; papiery obracają się i rosną wokół punktu (24, 20).
const VIEW: Rect = rect(1.5, 0.5, 45.0, 45.0);
const PIVOT: Point = pt(24.0, 20.0);

pub struct Art {
    ground: Rc<Path>,
    back: Rc<Path>,
    rim: Rc<Path>,
    sheets: [Rc<Path>; 3],
    fold: Rc<Path>,
    wall: Rc<Path>,
    ribs: Rc<Path>,
    glint: Rc<Path>,
    lip: Rc<Path>,
}

impl Default for Art {
    fn default() -> Self {
        let read = |text: &str| Rc::new(Path::read(text));
        Art {
            ground: Rc::new(Path::oval(rect(11.5, 42.6, 25.0, 3.4))),
            back: read("M7.5 9.5a16.5 4 0 0 1 33 0L24 13.5z"),
            rim: read("M7.5 9.5a16.5 4 0 0 1 33 0"),
            sheets: [read("M10.5 11 9.8 5.2l4.7-3.7 7 1.3 2.5 13.2-10 .5z"), read("m37.3 11.5.9-5.7-4.4-4.3-7.6 1.6L22.5 16l11 .5z"), read("m15.5 17-1.7-9.3 5.6-6.2 8.4.7 6 5.6-2.3 9.2z")],
            fold: read("m13.8 7.7 6.4 1.5-.8-7.7M20.2 9.2l3.6 6.8M20.2 9.2l7.6-7M20.2 9.2l13.6-1.4M10 5.4l4.3 1M34 8l4-2"),
            wall: read("M7.5 9.5 11 40.3c.3 2.3 5.8 4 13 4s12.7-1.7 13-4l3.5-30.8c0 2.2-7.4 4-16.5 4s-16.5-1.8-16.5-4z"),
            ribs: read("m14.3 17.3 2 21.6M20.6 18.3l.8 22M27.4 18.3l-.8 22M33.7 17.3l-2 21.6"),
            glint: read("m10.3 14.5 2.6 23.5"),
            lip: read("M7.5 9.5a16.5 4 0 0 0 33 0"),
        }
    }
}

struct Tones {
    walls: [Color; 3],
    back: Color,
    ribs: Color,
    rim: Color,
    glint: Color,
    ground: Color,
    sheets: [Color; 2],
    fold: Color,
}

fn tones(light: bool) -> Tones {
    if light {
        Tones {
            walls: [rgb(0x708098).alpha(0.62), rgb(0xb0bed2).alpha(0.4), rgb(0x96a6be).alpha(0.34)], back: rgb(0x60708a).alpha(0.46), ribs: rgb(0x54647e).alpha(0.42), rim: rgb(0x5c6c86).alpha(0.88),
            glint: white(0.75), ground: black(0.16), sheets: [white(1.0), rgb(0xe6ebf3)], fold: rgb(0x46546c).alpha(0.62),
        }
    } else {
        Tones {
            walls: [white(0.46), white(0.2), white(0.12)], back: white(0.14), ribs: white(0.34), rim: white(0.82), glint: white(0.6), ground: black(0.28), sheets: [rgb(0xfdfdfe), rgb(0xcdd4df)],
            fold: rgb(0x46546c).alpha(0.45),
        }
    }
}

impl Art {
    /// Rysunek o boku `side`. `full` to 0, gdy kosz jest pusty, i 1, gdy papiery są na miejscu, a `seen` ich krycie. Papiery mają
    /// własną warstwę, więc wpadają bez malowania.
    pub fn node<M: 'static>(&self, side: f32, sharp: f32, theme: &Theme, full: f32, seen: f32) -> Node<M> {
        let tones = tones(theme.light);
        let k = side / VIEW.w;
        let place = move |r: Rect| Mat::scale(k, k).then(&Mat::shift(r.x - VIEW.x * k, r.y - VIEW.y * k));
        let line = move |path: &Rc<Path>, color: Color, width: f32, at: Mat| Cmd::Line(Shape::Path(path.clone(), at), color.into(), pen(width * k));
        let layer = |name: &str, cmds: Box<dyn Fn(Mat) -> Vec<Cmd>>| draw(side, side, move |r, _| cmds(place(r))).at(0.0, 0.0).sharp(sharp).id(name);

        let (ground, back, rim) = (self.ground.clone(), self.back.clone(), self.rim.clone());
        let behind = layer("tył Kosza", Box::new(move |at| vec![
            Cmd::Fill(Shape::Path(ground.clone(), at), tones.ground.into()), Cmd::Fill(Shape::Path(back.clone(), at), tones.back.into()), line(&rim, tones.rim, 2.0, at),
        ]));
        let (sheets, fold) = (self.sheets.clone(), self.fold.clone());
        let papers = layer("papiery", Box::new(move |at| {
            let mut cmds = Vec::new();
            for sheet in &sheets {
                let b = at.bounds(&sheet.bounds);
                cmds.push(Cmd::Fill(Shape::Path(sheet.clone(), at), Paint::Linear { from: pt(b.x, b.y), to: pt(b.x, b.bottom()), stops: vec![(0.0, tones.sheets[0]), (1.0, tones.sheets[1])] }));
                cmds.push(line(sheet, tones.fold, 0.8, at));
            }
            cmds.push(line(&fold, tones.fold, 0.8, at));
            cmds
        }));
        let papers = papers.pivot((PIVOT.x - VIEW.x) / VIEW.w, (PIVOT.y - VIEW.y) / VIEW.h).mat(Mat::scale(0.7 + 0.3 * full, 0.7 + 0.3 * full).then(&Mat::shift(0.0, 14.0 * k * (1.0 - full)))).opacity(seen);
        let (wall, ribs, glint, lip) = (self.wall.clone(), self.ribs.clone(), self.glint.clone(), self.lip.clone());
        let front = layer("przód Kosza", Box::new(move |at| {
            let [a, b, c] = tones.walls;
            let glass = Paint::Linear { from: at.apply(pt(7.5, 0.0)), to: at.apply(pt(40.5, 0.0)), stops: vec![(0.0, a), (0.28, b), (0.72, c), (1.0, a)] };
            vec![Cmd::Fill(Shape::Path(wall.clone(), at), glass), line(&ribs, tones.ribs, 1.3, at), line(&glint, tones.glint, 1.2, at), line(&lip, tones.rim, 2.0, at)]
        }));
        blank().size(side, side).kids([behind, papers, front])
    }
}
