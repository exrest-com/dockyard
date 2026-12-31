//! Znaki Start (górny wiersz) i asystenta (dolny) w przyciskach jak na pasku: `cargo run -p face --example sign -- <folder> [nazwa…]`.
//! W nazwie jest stan i ile milisekund trwa, a `x4` to to samo cztery razy dokładniej. Niczego nie pokazuje na ekranie.

mod desk;

use canvas::{
    color::rgb,
    geom::{pt, rect, Mat, Size},
    gfx::{Cmd, Picture},
    node::{row, Node, Pack},
    stage::{Button, Cx, Pointer, View},
};
use desk::Desk;
use face::{
    sign::{start_sign_in, AgentMark, Orb, StartMark},
    theme,
};

const START: [StartMark; 6] = [StartMark::Dockyard, StartMark::Windows, StartMark::Apple, StartMark::Dots, StartMark::Rocket, StartMark::Own];
const AGENTS: [AgentMark; 14] = [
    AgentMark::Buddy,
    AgentMark::Smile,
    AgentMark::Voice,
    AgentMark::Spark,
    AgentMark::Comet,
    AgentMark::Bubble,
    AgentMark::Pointer,
    AgentMark::Robot,
    AgentMark::Fluff,
    AgentMark::Kitty,
    AgentMark::Antenna,
    AgentMark::Flicker,
    AgentMark::Ball,
    AgentMark::Own,
];
const CELL: f32 = 40.0;

#[derive(Clone, Copy, PartialEq)]
enum State {
    Rest,
    Hover,
    Press,
    Work,
    Voice,
    Calm,
}

#[derive(Clone, Copy)]
enum Mark {
    Start(StartMark),
    Agent(AgentMark),
}

/// Jeden przycisk; kursor jest jeden, więc każdy stoi na osobnej scenie.
struct Tile {
    mark: Mark,
    state: State,
    working: bool,
    image: Picture,
}

impl View for Tile {
    type Msg = ();
    fn view(&mut self, cx: &mut Cx) -> Node<()> {
        let sign = match self.mark {
            Mark::Start(mark) => start_sign_in(cx, "tile", mark, 20.0, Some(self.image.clone())),
            Mark::Agent(mark) => {
                let theme = theme::now();
                let mut orb = Orb::new(mark, 20.0, theme.text, theme.accent, theme.solid);
                orb.picture = Some(self.image.clone());
                orb.working = self.working;
                (orb.listening, orb.level) = (matches!(self.state, State::Voice | State::Calm), 0.6);
                orb.node_in(cx, "tile")
            }
        };
        row([sign]).size(CELL, CELL).pack(Pack::Center).fill(rgb(0x10141c)).ink(theme::now().text).click(()).id("tile")
    }
    fn update(&mut self, _: (), _: &mut Cx) {}
}

/// Obrazek na niby, szerszy niż wyższy, z czterema polami.
fn image() -> Picture {
    let field = |i: usize| match (i % 96 < 48, i / 96 < 32) {
        (true, true) => [230, 90, 80, 255],
        (false, true) => [90, 200, 120, 255],
        (true, false) => [80, 130, 240, 255],
        (false, false) => [240, 200, 90, 255],
    };
    Picture::from_rgba(96, 64, (0..96 * 64).flat_map(field).collect())
}

/// Zapis jak w `Desk::save`, tylko dla złożonego obrazka.
fn save(name: &str, picture: &Picture) {
    let given: Vec<String> = std::env::args().skip(1).collect();
    if given.len() == 1 || given[1..].iter().any(|only| name.starts_with(only.as_str())) {
        std::fs::write(std::path::Path::new(&given[0]).join(format!("{name}.png")), picture.png()).expect("zapis obrazka");
        println!("{name}");
    }
}

fn main() {
    let desk = Desk::open();
    desk.style("dockyard");
    let image = image();
    let states = [
        ("rest", State::Rest, 0.0),
        ("hover", State::Hover, 80.0),
        ("hover", State::Hover, 170.0),
        ("hover", State::Hover, 330.0),
        ("hover", State::Hover, 2000.0),
        ("press", State::Press, 40.0),
        ("press", State::Press, 200.0),
        ("work", State::Work, 150.0),
        ("work", State::Work, 700.0),
        ("work", State::Work, 1560.0),
        ("voice", State::Voice, 500.0),
        ("calm", State::Calm, 500.0),
    ];
    for (scale, more) in [(1.0, ""), (4.0, "-x4")] {
        for (name, state, since) in states {
            let marks = START.iter().enumerate().map(|(i, &mark)| (i, 0, Mark::Start(mark))).chain(AGENTS.iter().enumerate().map(|(i, &mark)| (i, 1, Mark::Agent(mark))));
            let mut cmds = vec![Cmd::Push { mat: Mat::scale(1.0 / scale, 1.0 / scale), clip: None, opacity: 1.0, mask: None }];
            for (column, line, mark) in marks {
                let mut stage = desk.stage(Tile { mark, state, working: false, image: image.clone() }, Size { w: CELL, h: CELL }, scale);
                stage.cx.motion.still = state == State::Calm;
                let mut now = 1000.0;
                stage.frame(now);
                if matches!(state, State::Hover | State::Press) {
                    stage.pointer(Pointer::Move(pt(20.0, 20.0)), now);
                    stage.frame(now);
                }
                if state == State::Press {
                    now += 3000.0;
                    stage.frame(now);
                    stage.pointer(Pointer::Down(Button::Left, pt(20.0, 20.0)), now);
                    stage.frame(now);
                }
                if state == State::Work {
                    stage.view.working = true;
                    stage.frame(now);
                }
                stage.frame(now + since);
                let side = CELL * scale;
                cmds.push(Cmd::Picture { picture: stage.shot(), to: rect(column as f32 * side, line as f32 * side, side, side), round: 0.0, opacity: 1.0, cover: false });
            }
            cmds.push(Cmd::Pop);
            let whole = desk.gfx.picture(Size { w: 14.0 * CELL, h: 2.0 * CELL }, scale, &cmds, None).expect("złożenie obrazka");
            save(&format!("sign-{name}-{since}{more}"), &whole);
        }
    }
}
