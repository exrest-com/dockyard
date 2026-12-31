//! Obrazki GitHuba, okienka i dużego okna: `cargo run -p face --example github -- <folder> [nazwy]`. Dane są zmyślone.

mod desk;

use canvas::{
    geom::{pt, Size},
    stage::{Pointer, Stage},
};
use desk::Desk;
use face::{
    github::{Act, Ask, GitHub},
    look::Look,
    popup::Popup,
    theme,
};
use serde_json::{json, Value};
use std::{cell::RefCell, rc::Rc};

const NOW: i64 = 1_798_193_107_000; // 25 grudnia 2026, 10:05:07 UTC

type Said = Rc<RefCell<Vec<Act>>>;

/// Program na niby: odpowiada od razu.
struct Fake {
    looks: Vec<Value>,
    state: Value,
    repos: Vec<Value>,
    changes: Vec<Value>,
    place: Value,
}

impl Fake {
    fn new() -> Self {
        let looks: Vec<Value> = serde_json::from_str(include_str!("desk/github.json")).expect("przykładowe odpowiedzi");
        let when = "2026-12-25T09:05:07.000Z";
        let who = json!({ "login": "someone", "name": "Someone", "avatar": "" });
        let repos: Vec<Value> = ["panel", "shop", "site"].iter().zip([json!("good"), json!("bad"), Value::Null]).enumerate().map(|(i, (name, ci))| json!({
            "name": format!("acme/{name}"), "owner": "acme", "about": "A sample repository", "url": format!("https://github.com/acme/{name}"), "private": true, "archived": false, "pushed": when, "open": i, "ci": ci,
        })).collect();
        let changes: Vec<Value> = (0..14).map(|i| json!({
            "id": format!("x:{i}"), "kind": (["merged", "opened", "commit"][i % 3]), "repo": (repos[i % 3]["name"]), "title": format!("Sample change number {}", i + 1), "number": if i % 3 == 2 { Value::Null } else { json!(40 + i) },
            "count": 1 + i % 4, "into": null, "who": "someone", "when": when, "url": "",
        })).collect();
        let state = json!({ "now": { "me": who, "owners": [who, { "login": "acme", "name": "Acme", "avatar": "" }], "repos": repos, "changes": changes }, "trouble": null, "unread": ["x:0"], "added": [] });
        Fake { looks, state, repos, changes, place: Value::Null }
    }

    fn answer(&self, ask: &Ask) -> Value {
        match ask {
            Ask::Repo(_) => json!({ "branch": "main", "ci": "good", "changes": (self.changes[..3]), "pulls": [{ "number": 41, "title": "Draw the panel twice as fast", "who": "ada", "when": "2026-12-25T09:05:07.000Z", "url": "", "draft": true, "ci": "good", "approved": true }] }),
            Ask::Look { look, .. } => {
                let look = serde_json::to_value(look).unwrap();
                let same = |one: &&Value| ["what", "path", "state", "number", "id"].iter().all(|key| one["look"][key].is_null() && look[key].is_null() || one["look"][key] == look[key]);
                self.looks.iter().find(same).map_or(Value::Null, |one| one["data"].clone())
            }
            Ask::Pinned => {
                let mut panel = self.repos[0].clone();
                panel["saved"] = panel["name"].clone();
                json!([["someone", []], ["acme", [panel]]])
            }
            Ask::Accounts => json!([{ "login": "someone", "active": true, "fine": true }, { "login": "work", "active": false, "fine": true }, { "login": "old", "active": false, "fine": false }]),
            _ => Value::Null,
        }
    }
}

struct Show {
    stage: Stage<GitHub>,
    said: Said,
    fake: Fake,
    now: f64,
}

impl Show {
    fn new(desk: &Desk, fake: Fake, big: bool, size: Size, scale: f32) -> Self {
        let said = Said::default();
        let list = said.clone();
        let tell = Rc::new(move |act| list.borrow_mut().push(act));
        let clock = || (NOW, 60);
        let mut stage = desk.stage(if big { GitHub::window(tell, clock) } else { GitHub::new(tell, clock) }, size, scale);
        stage.focus(true, 0.0);
        if !big {
            stage.view.frame().open(None, &mut stage.cx);
            stage.view.opened(&mut stage.cx);
        }
        let mut show = Show { stage, said, fake, now: 0.0 };
        show.run(900.0);
        show
    }

    fn hear(&mut self) {
        loop {
            let acts: Vec<Act> = self.said.borrow_mut().drain(..).collect();
            if acts.is_empty() {
                return;
            }
            self.stage.cx.motion.now = self.now;
            for act in acts {
                let (view, cx) = (&mut self.stage.view, &mut self.stage.cx);
                match act {
                    Act::State => view.set(serde_json::from_value(self.fake.state.clone()).unwrap(), cx),
                    Act::Place => view.place(serde_json::from_value(self.fake.place.clone()).unwrap(), cx),
                    Act::Ask(turn, ask) => view.answer(turn, Ok(self.fake.answer(&ask)), cx),
                    _ => {}
                }
            }
        }
    }

    fn run(&mut self, ms: f64) {
        let end = self.now + ms;
        while self.now < end {
            self.hear();
            self.stage.frame(self.now);
            self.now += 16.0;
        }
    }
    fn over(&mut self, x: f32, y: f32) {
        self.stage.pointer(Pointer::Move(pt(x, y)), self.now);
        self.run(800.0);
    }
    fn press(&mut self, x: f32, y: f32) {
        self.stage.pointer(Pointer::Down(canvas::stage::Button::Left, pt(x, y)), self.now);
    }
    fn click(&mut self, x: f32, y: f32) {
        self.over(x, y);
        self.press(x, y);
        self.stage.pointer(Pointer::Up(canvas::stage::Button::Left, pt(x, y)), self.now);
        self.run(800.0);
    }
}

fn main() {
    let desk = Desk::open();
    let place = |look: &Value, part: Option<&str>| json!({ "owner": "", "tab": "changes", "trail": [{ "look": look, "part": part }], "marks": ["x:0"], "wanted": "", "at": 0 });
    let name = |look: &Value| {
        let file = look["path"].as_str().filter(|path| !path.is_empty()).map(|path| format!("-{}", path.rsplit('/').next().unwrap_or("").split('.').next().unwrap_or("")));
        format!("{}{}", look["what"].as_str().unwrap(), file.unwrap_or_default())
    };
    let looks: Vec<Value> = Fake::new().looks.iter().map(|one| one["look"].clone()).collect();
    let pull = looks.iter().find(|look| look["what"] == "pull").unwrap().clone();
    let mut all: Vec<(String, Value, Option<&str>)> = looks.iter().map(|look| (name(look), look.clone(), None)).collect();
    all.extend([("pull-files", "files"), ("pull-commits", "commits"), ("pull-checks", "checks")].map(|(name, part)| (name.to_owned(), pull.clone(), Some(part))));
    all.push(("changes".into(), json!({ "what": "changes", "repo": "acme/panel" }), None));
    let large = Size { w: 1280.0, h: 1000.0 };
    desk.style("dockyard");
    for (name, look, part) in &all {
        let show = Show::new(&desk, Fake { place: place(look, *part), ..Fake::new() }, true, large, 1.0);
        desk.save(&format!("gh-{name}"), &show.stage);
    }
    for (style, light, mark) in [("dockyard", false, ""), ("dockyard", true, "-l"), ("macos", false, "-mac"), ("macos", true, "-mac-l"), ("island", false, "-island")] {
        desk.style(style);
        theme::set(Look { explorer: if style == "macos" { "columns" } else { "tiles" }.into(), ..(*theme::look()).clone() }, light);
        let (wide, small) = (Size { w: 1280.0, h: 700.0 }, Size { w: 1016.0, h: 720.0 });
        let save = |name: &str, show: &Show| desk.save(&format!("{name}{mark}"), &show.stage);
        save("g-window", &Show::new(&desk, Fake::new(), true, wide, 1.0));
        let file = looks.iter().find(|look| look["path"] == "src/panel.rs").unwrap();
        save("g-file", &Show::new(&desk, Fake { place: place(file, None), ..Fake::new() }, true, large, 1.0));
        // Po lewej: kolejność, przypięte, dodana organizacja i to, co trzyma ręka.
        let mut fake = Fake::new();
        let theirs: Vec<Value> = ["kit", "docs"].map(|name| json!({ "name": format!("other/{name}"), "owner": "other", "url": "", "about": "", "private": false, "archived": false, "pushed": "2026-12-25T09:05:07.000Z", "open": 0, "ci": "good" })).into();
        let saved = |repos: &[Value]| -> Vec<Value> { repos.iter().map(|repo| { let mut one = repo.clone(); one["saved"] = one["name"].clone(); one }).collect() };
        fake.state["added"] = json!([{ "login": "other", "name": "Other", "avatar": "" }]);
        fake.state["order"] = json!(["acme", "gone"]);
        fake.state["pins"] = json!({ "lists": [["someone", []], ["acme", saved(&fake.repos)], ["other", saved(&theirs)]], "age": 5 });
        let mut show = Show::new(&desk, fake, true, wide, 1.6);
        save("g-side", &show);
        let down = if style == "macos" { 38.0 } else { 0.0 };
        show.over(80.0, 263.0 + down);
        show.press(80.0, 263.0 + down);
        for step in 1..=6 {
            show.stage.pointer(Pointer::Move(pt(80.0, 263.0 + down - 181.0 * step as f32 / 6.0)), show.now);
            show.run(if step == 6 { 400.0 } else { 16.0 });
        }
        save("g-side-drag", &show);
        let mut show = Show::new(&desk, Fake::new(), true, wide, 1.6);
        show.click(100.0, 668.0);
        save("g-accounts", &show);
        let mut show = Show::new(&desk, Fake::new(), true, wide, 1.0);
        show.stage.view.signing(serde_json::from_value(json!({ "on": true, "code": "AB12-CD34", "trouble": null })).unwrap(), &mut show.stage.cx);
        show.run(600.0);
        save("g-code", &show);
        let mut show = Show::new(&desk, Fake::new(), false, small, 1.0);
        save("g-popup", &show);
        show.click(370.0, 100.0);
        save("g-popup-repos", &show);
    }
}
