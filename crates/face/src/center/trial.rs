//! Okno na niby do sprawdzania działów: klika po nazwach, które słyszy czytnik ekranu, i spisuje prośby.

use super::{Act, Chapter, Said, Window};
use canvas::{
    geom::Size,
    gfx::Gfx,
    node::{Id, Role},
    stage::{Cx, Key, Mods, Pointer, Stage},
};
use std::{cell::RefCell, rc::Rc};

pub struct Trial {
    pub stage: Stage<Window>,
    said: Rc<RefCell<Vec<Act>>>,
    pub now: f64,
}

impl Trial {
    /// Otwarte okno w tym dziale; prośby z samego otwarcia oddaje `said`.
    pub fn open(chapter: Chapter) -> Self {
        let said = Rc::new(RefCell::new(Vec::new()));
        let kept = said.clone();
        let window = Window::new(Rc::new(move |act| kept.borrow_mut().push(act)), || (1_767_000_000_000, 60));
        let mut stage = Stage::new(window, Cx::new(Rc::new(Gfx::new().unwrap()), Size { w: 1180.0, h: 2600.0 }, 1.0));
        stage.focus(true, 0.0);
        stage.view.wake(&mut stage.cx);
        let mut trial = Trial { stage, said, now: 0.0 };
        trial.wait(1000.0);
        trial.said();
        assert!(trial.stage.press(chapter.button(), trial.now) || trial.stage.view.chapter() == chapter);
        trial.wait(1000.0);
        trial
    }
    pub fn wait(&mut self, ms: f64) {
        for _ in 0..4 {
            self.now += ms / 4.0;
            self.stage.frame(self.now);
        }
    }
    /// Prośby od ostatniego pytania.
    pub fn said(&mut self) -> Vec<Act> {
        self.said.take()
    }
    /// Program odpowiada albo mówi coś sam.
    pub fn hear(&mut self, said: Said) {
        self.stage.view.hear(said, &mut self.stage.cx);
        self.wait(300.0);
    }
    /// Prośba doszła albo program odmówił. Oddaje to, o co dział wtedy pyta.
    pub fn answer(&mut self, act: Act, answer: Result<(), &str>) -> Vec<Act> {
        self.said();
        self.stage.view.answered(&act, answer.map_err(str::to_string));
        self.stage.cx.redraw();
        self.wait(300.0);
        self.said()
    }
    /// To, co czytnik ekranu słyszy jako wartość.
    pub fn value(&self, name: &str) -> String {
        self.stage.roles().find(|(_, _, said, ..)| *said == name).and_then(|(_, _, _, value, ..)| value).unwrap_or_default().to_owned()
    }
    /// Nazwa tego, co ma klawiaturę.
    pub fn focus(&self) -> String {
        let focus = self.stage.cx.focus_id();
        self.stage.roles().find(|(id, ..)| id.is_some() && *id == focus).map_or(String::new(), |(_, _, said, ..)| said.to_owned())
    }
    /// Czy na ekranie stoi taki napis albo jego kawałek.
    pub fn reads(&self, words: &str) -> bool {
        self.stage.said().any(|text| text.contains(words))
    }
    fn find(&self, name: &str) -> Vec<Id> {
        self.stage.roles().filter(|(_, role, said, ..)| *said == name && !matches!(role, Role::Text)).filter_map(|(id, ..)| id).collect()
    }
    pub fn has(&self, name: &str) -> bool {
        self.stage.roles().any(|(_, _, said, ..)| said == name)
    }
    pub fn role(&self, name: &str) -> Option<Role> {
        self.stage.roles().find(|(_, role, said, ..)| *said == name && !matches!(role, Role::Text)).map(|(_, role, ..)| role)
    }
    /// Klika przycisk o tej nazwie, a gdy jest ich więcej, ten o numerze `at`.
    pub fn press_at(&mut self, name: &str, at: usize) -> Vec<Act> {
        self.said();
        let id = *self.find(name).get(at).unwrap_or_else(|| panic!("nie ma „{name}” nr {at}"));
        self.stage.cx.focus(id);
        assert!(self.stage.press(id, self.now), "„{name}” nie da się kliknąć");
        self.wait(600.0);
        self.said()
    }
    pub fn press(&mut self, name: &str) -> Vec<Act> {
        self.press_at(name, 0)
    }
    pub fn key(&mut self, code: u16) {
        self.stage.key(Key::Down(code, Mods::default()), self.now);
        self.wait(400.0);
    }
    pub fn typed(&mut self, words: &str) {
        self.stage.key(Key::Typed(words.into()), self.now);
        self.wait(100.0);
    }
    pub fn point(&mut self, name: &str) {
        let id = self.find(name)[0];
        let place = self.stage.cx.place(id).expect("miejsce");
        self.stage.pointer(Pointer::Move(place.center()), self.now);
        self.wait(600.0);
    }
    /// Ile klatek chce sekunda, gdy wskaźnik jest poza oknem i minęła chwila spokoju.
    pub fn frames(&mut self) -> usize {
        self.stage.pointer(Pointer::Leave, self.now);
        self.wait(4000.0);
        let (end, mut count) = (self.now + 1000.0, 0);
        while let Some(due) = self.stage.due().filter(|due| *due < end) {
            self.now = self.now.max(due) + 1.0;
            self.stage.frame(self.now);
            count += 1;
        }
        count
    }
    /// Nic nie ma się już ruszać; pojedyncza klatka to na przykład pora na pytanie do programu.
    pub fn rests(&mut self) {
        let count = self.frames();
        assert!(count < 3, "coś się rusza: {count} klatek na sekundę");
    }
}
