//! Stół do obrazków: styl, tapeta na niby i zapis. Każdy przykład dołącza go przez `mod desk;`.
#![allow(dead_code)]

mod wall;
#[allow(unused_imports)] // nie każdy przykład ma tapetę
pub use wall::wallpaper;

use canvas::{
    geom::Size,
    gfx::Gfx,
    stage::{Cx, Stage, View},
    wall::Wall,
};
use face::{look::Look, theme};
use std::{path::PathBuf, rc::Rc};

pub struct Desk {
    folder: PathBuf,
    only: Vec<String>,
    pub gfx: Rc<Gfx>,
    wall: Rc<Wall>,
}

impl Desk {
    /// Folder i nazwy obrazków z wiersza poleceń. `PREVIEW_LANG=en` daje angielskie napisy.
    pub fn open() -> Self {
        if std::env::var("PREVIEW_LANG").is_ok_and(|code| code == "en") {
            words::set(words::Language::En);
        }
        let mut given = std::env::args().skip(1);
        let folder = PathBuf::from(given.next().expect("folder na obrazki"));
        std::fs::create_dir_all(&folder).expect("folder");
        Desk { folder, only: given.collect(), gfx: Rc::new(Gfx::new().expect("rysowanie")), wall: wall::wall() }
    }
    pub fn style(&self, name: &str) {
        let text = match name {
            "macos" => include_str!("../../../../styles/macos.json"),
            "island" => include_str!("../../../../styles/island.json"),
            _ => include_str!("../../../../styles/dockyard.json"),
        };
        theme::set(Look { style: serde_json::from_str(text).expect("styl"), docked: name != "dockyard", ..Look::default() }, false);
    }
    pub fn stage<V: View>(&self, view: V, size: Size, scale: f32) -> Stage<V> {
        let mut cx = Cx::new(self.gfx.clone(), size, scale);
        cx.wall = Some(self.wall.clone());
        Stage::new(view, cx)
    }
    pub fn wants(&self, name: &str) -> bool {
        self.only.is_empty() || self.only.iter().any(|only| name.starts_with(only.as_str()))
    }
    pub fn save<V: View>(&self, name: &str, stage: &Stage<V>) {
        if self.wants(name) {
            std::fs::write(self.folder.join(format!("{name}.png")), stage.shot().png()).expect("zapis obrazka");
            println!("{name}: {} warstw", stage.root.count());
        }
    }
}
