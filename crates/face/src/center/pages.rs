//! Strony pod rzędem kafelków: która jest otwarta i jak chodzi się po nich strzałkami. Używają tego Nakładki, Widgety i Połączenia.

use super::bits::{come, tab_step, tabs, Tab};
use crate::theme;
use canvas::{
    curve::{over, PLAIN},
    geom::Edges,
    node::{column, text, Id, Node, Ring, Role},
    stage::{Cx, Key},
};

/// Odstęp nad panelem, który nie ma tytułu.
pub fn below() -> Edges {
    Edges::css(8.0, 0.0, 0.0, 0.0)
}

/// Szary dopisek z własnym odstępem u góry.
pub fn small<M>(words: &str, top: f32) -> Node<M> {
    text(words).font(11.5, 400).line(16.0).lines(0).ink(theme::now().muted).margin(Edges::css(top, 6.0, 0.0, 6.0)).role(Role::Text, "")
}

#[derive(Default)]
pub struct Pages {
    at: usize,
    count: usize,
    row: Id,
}

impl Pages {
    pub fn at(&self) -> usize {
        self.at
    }
    pub fn open(&mut self, at: usize) {
        self.at = at;
    }

    /// Rząd kafelków i pod nim otwarta strona. `inside` to jej części, jedna pod drugą; odstęp każda ma swój.
    pub fn node<M: Clone + 'static>(&mut self, cx: &mut Cx, row: &str, room: f32, all: &[Tab], inside: Vec<Node<M>>, pick: impl Fn(usize) -> M, hover: impl Fn(Option<usize>) -> M) -> Node<M> {
        (self.row, self.count) = (row.into(), all.len());
        let tiles = tabs(cx, self.row, room, all, self.at, pick, hover);
        column([tiles, come(cx, self.row, self.at, 220.0, column(inside))])
    }

    /// Strzałki, gdy klawiaturę ma otwarty kafelek.
    pub fn key(&mut self, key: &Key, cx: &mut Cx) -> bool {
        let Key::Down(code, mods) = key else { return false };
        if mods.ctrl || mods.alt || !cx.focused(self.row.of(self.at)) {
            return false;
        }
        let Some(next) = tab_step(*code, self.at, self.count) else { return false };
        self.at = next;
        cx.focus(self.row.of(next));
        true
    }
}

/// Kafelek z jedną z kilku możliwości: jaśnieje pod kursorem, a wybrany ma obwódkę. Bez `click` jest przygaszony i nie działa.
pub fn option<M: Clone + 'static>(cx: &mut Cx, id: impl Into<Id>, name: &str, on: bool, round: f32, click: Option<M>, inside: Node<M>) -> Node<M> {
    let (id, theme) = (id.into(), theme::now());
    let near = on || cx.hovered(id) && click.is_some();
    let fill = cx.tint(id.of("fill"), if near { theme.raised } else { theme.shade }, over(150.0, PLAIN));
    let (width, color) = if cx.ringed(id) { (2.0, theme.focus) } else if on { (2.0, theme.accent) } else { (1.0, theme.line) };
    let node = inside.id(id).round(round).fill(fill).edge(width, color).ring(Ring::Off).role(Role::Item(on), name);
    match click {
        Some(click) => node.click(click),
        None => node.opacity(0.5).off(),
    }
}
