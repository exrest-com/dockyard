//! Pytanie przed czymś, czego nie da się cofnąć. Klawiatura zaczyna na „Anuluj”, a Escape i klik obok znaczą „nie”.

use super::{
    rows::{plain_button, primary},
    Msg, Window,
};
use crate::{keys, theme::Theme};
use canvas::{
    color::black,
    curve::{over, EASE},
    geom::{Edges, Mat},
    node::{column, row, stack, text, Id, Node, Pack, Role},
    stage::{Cx, Key},
};
use words::pick;

/// Tyle trzeba na przeczytanie. Pytanie otwiera się pod wskaźnikiem, więc drugi klik dwukliku w menu trafiłby od razu w „tak”.
const READ: f64 = 700.0;
const NO: &str = "sure-no";
const YES: &str = "sure-yes";

pub(super) struct Ask {
    title: String,
    text: String,
    yes: &'static str,
    /// Co usunąć: ścieżki z chwili pytania.
    paths: Vec<String>,
    since: f64,
    from: Option<Id>,
}

impl Window {
    pub(super) fn is_asking(&self) -> bool {
        self.ask.is_some()
    }
    pub(super) fn ask(&mut self, title: String, text: String, yes: &'static str, paths: Vec<String>, cx: &mut Cx) {
        let from = self.ask.take().map_or(cx.focus_id(), |old| old.from);
        self.ask = Some(Ask { title, text, yes, paths, since: cx.now, from });
        cx.focus(NO);
    }
    pub(super) fn give_up(&mut self, cx: &mut Cx) {
        if let Some(ask) = self.ask.take() {
            match ask.from {
                Some(from) => cx.focus(from),
                None => cx.blur(),
            }
        }
    }
    /// `true` to przycisk „tak”, `false` klik obok.
    pub(super) fn answer(&mut self, yes: bool, cx: &mut Cx) {
        if self.ask.as_ref().is_none_or(|ask| cx.now - ask.since <= READ) {
            return;
        }
        let paths = self.ask.as_mut().map(|ask| std::mem::take(&mut ask.paths)).unwrap_or_default();
        self.give_up(cx);
        if yes {
            self.erase(paths, cx);
        }
    }
    /// Lista pod spodem ma swoje skróty, więc pytanie przepuszcza tylko to, co samo rozumie.
    pub(super) fn ask_key(&mut self, key: &Key, cx: &mut Cx) -> bool {
        match key {
            Key::Down(keys::TAB, _) => return false,
            Key::Down(keys::ENTER | keys::SPACE, _) => return cx.again,
            Key::Down(keys::ESCAPE, _) => self.give_up(cx),
            _ => {}
        }
        true
    }

    pub(super) fn ask_node(&self, theme: &Theme, cx: &mut Cx) -> Option<Node<Msg>> {
        let ask = self.ask.as_ref()?;
        let left = READ - (cx.now - ask.since);
        if left >= 0.0 {
            cx.later(left + 1.0);
        }
        let come = cx.enter(("sure", ask.title.as_str()), 0.0, 1.0, over(200.0, EASE));
        let ready = cx.ease("sure-ready", if left < 0.0 { 1.0 } else { 0.45 }, over(200.0, EASE));
        let no = plain_button(cx, NO.into(), pick("Anuluj", "Cancel"), 36.0, 11.0, theme).pad(Edges::sides(0.0, 16.0)).click(Msg::No);
        let yes = primary(cx, YES.into(), ask.yes, 36.0, theme, ready).pad(Edges::sides(0.0, 16.0)).click(Msg::Yes(true)).double(Msg::Nothing);
        let scale = 0.96 + 0.04 * come;
        let wide = (cx.size.w - 40.0).min(400.0);
        let card = column([
            text(ask.title.as_str()).font(16.0, 600).lines(0).role(Role::Heading, ask.title.as_str()),
            text(ask.text.as_str()).lines(0).ink(theme.muted).margin(Edges::css(6.0, 0.0, 0.0, 0.0)).role(Role::Text, ask.text.as_str()),
            row([no, yes]).gap(8.0).pack(Pack::End).margin(Edges::css(20.0, 0.0, 0.0, 0.0)),
        ]).w(wide).pad(Edges::all(22.0)).round(theme.large).glass(theme.tint, theme.solid).shine(theme.shine).shadow(0.0, 12.0, 34.0, black(0.34)).solid().layer().mat(Mat::scale(scale, scale));
        Some(stack([card]).id("sure").over().fill(black(0.38)).click(Msg::Yes(false)).layer())
    }
}
