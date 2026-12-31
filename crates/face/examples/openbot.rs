//! Obrazki OpenBota na pasku: `cargo run -p face --example openbot -- <folder> [nazwa…]`. Do oglądania i do porównania z poprzednią wersją. Na końcu mówi, ile kosztuje życie dziewięciu agentów. Niczego nie pokazuje na ekranie.

mod desk;

use canvas::{
    color::rgb,
    geom::{pt, rect, Edges, Size},
    gfx::{Cmd, Picture, Shape},
    node::*,
    scene::Sheet,
    stage::{Cx, Pointer, View},
};
use desk::Desk;
use face::{
    openbot::{faces, life::{Crew, Who}, Agent, Bot, Msg, Status, Trouble, Widget},
    rail::Rail,
    theme,
};
use std::time::Instant;

struct Panel {
    widget: Widget,
    room: f32,
}

impl View for Panel {
    type Msg = Msg;
    fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
        let bar = theme::look().style.bar.clone();
        let rail = Rail::new(&bar);
        let width = self.widget.fit(cx, &rail, self.room);
        let widget = self.widget.node(cx, &rail, width);
        let line = row([widget]).pad(Edges::sides(0.0, 12.0)).full();
        if rail.strip { theme::Dress::glassy(line, &theme::now()) } else { line }
    }
    fn update(&mut self, _: Msg, _: &mut Cx) {}
}

/// Twarze w siatce, na której widać kształty, stany i obrazki.
struct Grid {
    crew: Crew,
    who: Vec<(String, Option<Status>, bool)>,
    size: f32,
}

impl View for Grid {
    type Msg = ();
    fn view(&mut self, cx: &mut Cx) -> Node<()> {
        self.crew.begin(cx, false);
        let faces: Vec<Node<()>> = self.who.iter().map(|(id, status, dot)| self.crew.face(cx, id, &Who { id, status: *status, dot: *dot, hop: 0.0 }, self.size, true)).collect();
        row(faces).gap(12.0).pad(Edges::all(12.0)).full().fill(rgb(0x2c2430))
    }
    fn update(&mut self, _: (), _: &mut Cx) {}
}

fn crew(states: &[Option<Status>], more: Bot) -> Bot {
    let names = ["Ada", "Bruno", "Celina", "Darek", "Ewa", "Filip", "Gosia", "Henryk", "Iga"];
    let agents = names.iter().zip(states).map(|(name, status)| Agent { id: format!("id-{name}"), name: Some(name.to_string()), status: *status, ..Agent::default() }).collect();
    Bot { server: true, agents: Some(agents), ..more }
}

/// Postać z warstwami, taka jak w podglądzie: kolorowy kwadrat i białe oczy.
fn album(desk: &Desk) -> faces::Album {
    let draw = |cmds: Vec<Cmd>| -> Picture { desk.gfx.picture(Size { w: 32.0, h: 32.0 }, 4.0, &cmds, None).unwrap() };
    let fill = |r, round: f32, color| Cmd::Fill(Shape::Box(r, [round; 4]), rgb(color).into());
    let eyes = |high: f32| draw([9.0, 19.0].map(|x| fill(rect(x, 16.0 - high / 2.0, 4.0, high), 2.0, 0xffffff)).to_vec());
    let body = |color| draw(vec![fill(rect(2.0, 2.0, 28.0, 28.0), 10.0, color)]);
    let uri = |picture: Picture| format!("data:image/png;base64,{}", pack(&picture.png()));
    let from = serde_json::json!({
        "id-Ada": { "body": uri(body(0xd0607a)), "eyes": { "usual": uri(eyes(6.0)) }, "at": [50, 50] },
        "id-Bruno": { "body": uri(body(0xd9a23c)), "eyes": { "usual": uri(eyes(6.0)), "working": uri(eyes(9.0)), "happy": uri(eyes(9.0)) }, "at": [50, 50] },
        "id-Celina": { "body": uri(body(0x7a58d6)), "eyes": { "usual": uri(eyes(6.0)), "waiting": uri(eyes(9.0)) }, "at": [50, 50] },
        "id-Darek": uri(draw(vec![Cmd::Fill(Shape::Oval(rect(2.0, 2.0, 28.0, 28.0)), rgb(0x5fb3a3).into())])),
    });
    faces::Album::default().read(&from)
}

fn pack(bytes: &[u8]) -> String {
    let letters: Vec<char> = ('A'..='Z').chain('a'..='z').chain('0'..='9').chain(['+', '/']).collect();
    bytes.chunks(3).flat_map(|three| {
        let bits = three.iter().enumerate().fold(0u32, |sum, (i, byte)| sum | (*byte as u32) << (16 - 8 * i));
        (0..4).map(|i| if i <= three.len() { letters[(bits >> (18 - 6 * i) & 63) as usize] } else { '=' }).collect::<Vec<_>>()
    }).collect()
}

/// Ile trwa malowanie warstw, które się zmieniły.
fn repaint(desk: &Desk, before: &Sheet, now: &Sheet, count: &mut usize) -> f64 {
    let mut ms = 0.0;
    if before.cmds != now.cmds && !now.cmds.is_empty() {
        let start = Instant::now();
        desk.gfx.picture(Size { w: 300.0, h: 48.0 }, 1.0, &now.cmds, None).unwrap();
        (ms, *count) = (start.elapsed().as_secs_f64() * 1000.0, *count + 1);
    }
    ms + before.kids.iter().zip(&now.kids).map(|(a, b)| repaint(desk, a, b, count)).sum::<f64>()
}

fn cost(desk: &Desk) {
    const SECONDS: f64 = 120.0;
    let states = [Status::Working, Status::Working, Status::NeedsPerson, Status::Ready, Status::Working, Status::Ready, Status::Queued, Status::Working, Status::Ready].map(Some);
    let mut widget = Widget::default();
    widget.set(Some(crew(&states, Bot::default())));
    let mut stage = desk.stage(Panel { widget, room: f32::INFINITY }, Size { w: 340.0, h: 48.0 }, 1.0);
    stage.frame(0.0);
    let (mut now, mut frames, mut thinking, mut painting, mut painted) = (0.0, 0, 0.0, 0.0, 0);
    while now < SECONDS * 1000.0 {
        let before = stage.root.clone();
        let start = Instant::now();
        stage.frame(now);
        thinking += start.elapsed().as_secs_f64() * 1000.0;
        painting += repaint(desk, &before, &stage.root, &mut painted);
        frames += 1;
        now = stage.due().expect("agenci żyją").max(now + 1.0);
    }
    println!(
        "dziewięciu agentów: {:.1} klatek na sekundę, układanie {:.2} ms na sekundę, malowanie {:.2} ms na sekundę ({painted} obrazów w {SECONDS} s)",
        frames as f64 / SECONDS, thinking / SECONDS, painting / SECONDS
    );
}

fn main() {
    use Status::*;
    let desk = Desk::open();
    let still = |widget: Widget, room: f32, name: String| {
        let high = theme::look().style.bar.height;
        let mut stage = desk.stage(Panel { widget, room }, Size { w: 220.0, h: high }, 2.0);
        stage.cx.motion.still = true;
        stage.frame(0.0);
        desk.save(&name, &stage);
    };
    let five = [Some(Ready), Some(Working), Some(NeedsPerson), Some(Ready), Some(Queued)];
    for style in ["dockyard", "macos", "island"] {
        desk.style(style);
        let make = |bot: Bot, unread: &[&str]| {
            let mut widget = Widget::default();
            widget.set(Some(bot));
            widget.unread(unread.iter().map(|id| id.to_string()).collect());
            widget
        };
        faces::show(faces::Album::default());
        still(make(crew(&five, Bot::default()), &["id-Ada"]), f32::INFINITY, format!("{style}-faces"));
        still(make(crew(&five, Bot::default()), &["id-Ada"]), 110.0, format!("{style}-few"));
        still(make(crew(&five, Bot::default()), &[]), 60.0, format!("{style}-one"));
        still(make(crew(&[None; 5], Bot { trouble: Some(Trouble::Away), ..Bot::default() }), &["id-Ada"]), f32::INFINITY, format!("{style}-away"));
        still(make(Bot { installed: true, running: true, ..Bot::default() }, &[]), f32::INFINITY, format!("{style}-running"));
        still(make(Bot { installed: true, ..Bot::default() }, &[]), f32::INFINITY, format!("{style}-closed"));
        still(make(Bot { installed: true, running: true, ..Bot::default() }, &[]), 60.0, format!("{style}-sign"));
        faces::show(album(&desk));
        still(make(crew(&five, Bot::default()), &[]), f32::INFINITY, format!("{style}-pictures"));
        faces::show(faces::Album::default());

        // Kursor wchodzi na widget: twarze podskakują po kolei, a bez agentów znak mruga.
        for (name, bot) in [("hop", crew(&five, Bot::default())), ("wave", Bot { installed: true, running: true, ..Bot::default() })] {
            let mut stage = desk.stage(Panel { widget: make(bot, &[]), room: f32::INFINITY }, Size { w: 220.0, h: theme::look().style.bar.height }, 2.0);
            stage.frame(0.0);
            stage.pointer(Pointer::Move(pt(16.0, 6.0)), 1.0);
            stage.frame(1.0);
            for at in [120.0, 200.0, 280.0, 400.0] {
                stage.frame(1.0 + at);
                desk.save(&format!("{style}-{name}-{at}"), &stage);
            }
        }
    }

    desk.style("dockyard");
    let line = |who: Vec<(String, Option<Status>, bool)>, size: f32, name: &str, moments: &[f64]| {
        let area = Size { w: who.len() as f32 * (size + 12.0) + 12.0, h: size + 24.0 };
        let mut stage = desk.stage(Grid { crew: Crew::seeded(5), who, size }, area, 2.0);
        let mut now = 0.0;
        for (i, moment) in moments.iter().enumerate() {
            while now < *moment {
                stage.frame(now);
                now = stage.due().unwrap_or(*moment).clamp(now + 1.0, *moment);
            }
            stage.frame(now);
            desk.save(&format!("{name}-{i}"), &stage);
        }
    };
    let many = |status: Option<Status>| (0..12).map(|i| (format!("agent-{i}"), status, false)).collect::<Vec<_>>();
    line(many(None), 44.0, "shapes", &[0.0]);
    line(many(Some(Working)), 44.0, "working", &[400.0, 900.0, 1500.0]);
    line(many(Some(NeedsPerson)), 44.0, "waiting", &[1000.0, 2000.0]);
    line(many(Some(Finished)), 44.0, "glad", &[800.0, 1700.0, 1900.0]);
    cost(&desk);
}

