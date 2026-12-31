//! Obrazki muzyki i GitHuba na pasku: `cargo run -p face --example widgets -- <folder> [nazwa…]`.

mod desk;

use canvas::{
    geom::{pt, Edges, Size},
    gfx::Picture,
    node::{column, row, Id, Node},
    stage::{Cx, Pointer, Stage, View},
};
use desk::Desk;
use face::{
    album::{self, Key},
    look::Bar,
    music::{self, Music},
    news::{self, News},
    rail::Rail,
    theme,
    time::Local,
};

/// Każdy widget w swoim wierszu, z podaną szerokością.
#[derive(Default)]
struct Row {
    music: Vec<(Music, f32)>,
    news: Vec<(News, f32)>,
}

#[derive(Clone)]
enum Msg {
    Music(usize, music::Msg),
    News(news::Msg),
}

impl View for Row {
    type Msg = Msg;
    fn view(&mut self, cx: &mut Cx) -> Node<Msg> {
        cx.ink = theme::now().text;
        let rail = Rail::new(&theme::look().style.bar);
        let small = rail.cell + 8.0;
        let now = Local::new(1_798_200_000_000, 60);
        let music: Vec<_> = self.music.iter_mut().enumerate().map(|(i, (music, width))| {
            let width = if *width == 0.0 { small } else { *width };
            music.node(cx, &rail, Id::from("music").of(i), width, width == small).map(move |m| Msg::Music(i, m))
        }).collect();
        let news: Vec<_> = self.news.iter_mut().enumerate().map(|(i, (news, width))| {
            news.step(cx);
            let width = if *width == 0.0 { small } else { *width };
            news.node(cx, &rail, Id::from("news").of(i), width, width == small, now, 60).map(Msg::News)
        }).collect();
        column([row(music).gap(8.0), row(news).gap(8.0)]).gap(8.0).pad(Edges::all(8.0))
    }
    fn update(&mut self, message: Msg, cx: &mut Cx) {
        if let Msg::Music(i, message) = message {
            self.music[i].0.update(message, cx);
        }
    }
}

fn cover(name: &str, r: u8, g: u8, b: u8) {
    let side = 64u32;
    let data = (0..side * side).flat_map(|i| {
        let (x, y) = (i % side, i / side);
        let k = (x + y) as f32 / (2 * side) as f32;
        [(b as f32 * (1.0 - k * 0.5)) as u8, (g as f32 * (1.0 - k)) as u8, (r as f32 * (0.4 + k * 0.6)) as u8, 255]
    }).collect();
    album::put(Key::Cover(name.into()), Some(Picture::new(side, side, data)));
}

fn track(title: &str, playing: bool) -> music::Data {
    serde_json::from_value(serde_json::json!({ "starting": false, "track": {
        "id": "a", "title": title, "artist": "Zespół z Krakowa", "cover": "a", "playing": playing, "position": 60000, "duration": 180000, "rate": 1,
        "can": { "play": true, "pause": true, "next": true, "previous": false }
    }})).unwrap()
}

fn change(kind: &str) -> serde_json::Value {
    serde_json::json!({ "id": kind, "kind": kind, "repo": "firma/panel-klienta", "title": "Logowanie przez Google", "number": 41, "count": 3, "into": null, "when": "2026-12-25T10:00:00Z", "avatar": "" })
}

fn main() {
    let desk = Desk::open();
    cover("a", 240, 120, 60);
    for name in ["dockyard", "macos", "island", "low"] {
        desk.style(if name == "low" { "macos" } else { name });
        if name == "low" {
            let mut look = (*theme::look()).clone();
            look.style.bar = Bar { height: 32.0, ..look.style.bar };
            theme::set(look, false);
        }
        let mut row = Row::default();
        for (data, width) in [(track("Długa noc nad Wisłą i jeszcze dłuższy tytuł", true), 232.0), (track("Cisza", false), 232.0), (track("Cisza", true), 0.0), (music::Data::default(), 232.0), (music::Data { starting: true, ..Default::default() }, 160.0), (music::Data::default(), 0.0)] {
            let mut music = Music::default();
            music.set(data, 0.0);
            music.loudness(Some(music::Loudness { player: "a".into(), level: 40, muted: false }));
            row.music.push((music, width));
        }
        for (data, width) in [
            (serde_json::json!({ "on": true, "ready": true, "latest": change("merged"), "unread": 3 }), 300.0),
            (serde_json::json!({ "on": true, "ready": true, "latest": change("broken"), "unread": 120 }), 0.0),
            (serde_json::json!({ "on": true, "ready": true, "unread": 0 }), 300.0),
            (serde_json::json!({ "on": true, "trouble": { "kind": "signedOut" }, "unread": 0 }), 200.0),
        ] {
            let mut news = News::default();
            news.set(serde_json::from_value(data).unwrap());
            row.news.push((news, width));
        }
        let height = Rail::new(&theme::look().style.bar).widget();
        let mut stage: Stage<Row> = desk.stage(row, Size { w: 1200.0, h: height * 2.0 + 24.0 }, 2.0);
        stage.frame(0.0);
        stage.frame(1000.0);
        desk.save(&format!("w-{name}"), &stage);
        stage.pointer(Pointer::Move(pt(230.0, 8.0 + height / 2.0)), 1000.0);
        for step in 0..60 {
            stage.frame(1000.0 + step as f64 * 16.0);
        }
        desk.save(&format!("w-{name}-hover"), &stage);
        stage.pointer(Pointer::Wheel(1.0, pt(100.0, 8.0 + height / 2.0)), 2000.0);
        stage.view.news[0].0.set(serde_json::from_value(serde_json::json!({ "on": true, "ready": true, "latest": change("opened"), "unread": 4, "arrived": [change("opened")] })).unwrap());
        for at in [2000.0, 2100.0] {
            stage.frame(at);
        }
        desk.save(&format!("w-{name}-slide"), &stage);
        stage.frame(2700.0);
        desk.save(&format!("w-{name}-volume"), &stage);
    }
}
