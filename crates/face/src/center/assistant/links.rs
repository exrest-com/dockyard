//! Aplikacje, które przez MCP mogą sterować komputerem: Claude Code i aplikacja Claude.

use super::{Act, Ask, Msg as Whole};
use crate::{
    center::{
        bits::{self, line, Line, Tone},
        desk::Desk,
        follow::Follow,
        widgets,
    },
    install::{terms, Install, Offer},
};
use canvas::{
    node::{column, Id, Node, Role},
    stage::Cx,
};
use serde::Deserialize;
use std::collections::HashSet;
use words::pick;

const CODE: &str = r#"<path d="m7 6.5-3.5 3.5L7 13.5M13 6.5l3.5 3.5-3.5 3.5"/>"#;
const DESKTOP: &str = r#"<rect x="3" y="4" width="14" height="12" rx="2.2"/><path d="M3 7.5h14"/>"#;

/// Jedna aplikacja (`agent_connections`).
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Link {
    /// `code` albo `desktop`.
    pub app: String,
    pub name: String,
    pub installed: bool,
    pub connected: bool,
    pub detail: String,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Flip(String, bool),
    Install,
}

#[derive(Default)]
pub struct Links {
    all: Vec<Link>,
    follow: Follow,
    /// Te właśnie się podłączają albo odłączają.
    busy: HashSet<String>,
}

fn tile(app: &str) -> Id {
    Id::from("aplikacja MCP").of(app)
}

impl Links {
    pub fn ask(&mut self, desk: &mut Desk) {
        if let Some(turn) = self.follow.ask() {
            super::tell(desk, Act::Ask(Ask::Links, turn));
        }
    }
    pub fn hear(&mut self, turn: u32, answer: Result<Vec<Link>, String>) -> Result<(), String> {
        if self.follow.takes(turn) {
            self.busy.clear();
            self.all = answer?;
            return Ok(());
        }
        answer.map(|_| ())
    }
    /// Claude Code można zainstalować stąd; gdy się pojawi, wiersz sam zmieni się w „Połącz”.
    pub fn moved(&mut self, install: &Install, desk: &mut Desk) {
        if self.all.iter().any(|one| one.app == "code" && !one.installed) && install.step("claude", false) != Some(Offer::Install) {
            self.ask(desk);
        }
    }

    pub fn update(&mut self, message: Msg) -> Option<Act> {
        match message {
            Msg::Flip(app, on) => self.busy.insert(app.clone()).then_some(Act::Connect { app, on }),
            Msg::Install => Some(Act::Install),
        }
    }

    /// `allow`: wiersz z ogólną zgodą. `shared`: konto, na którym działa Claude Code.
    pub fn node(&self, cx: &mut Cx, allow: Line<Whole>, shared: Option<&str>, install: &mut Install, wide: f32) -> Node<Whole> {
        let (mut lines, mut agreed) = (vec![allow], false);
        for one in &self.all {
            let (id, code) = (tile(&one.app), one.app == "code");
            let name = match shared.filter(|_| code) {
                Some(who) => format!("{} ({who})", one.name),
                None => one.name.clone(),
            };
            let state = if !one.installed { pick("Nie ma na tym komputerze", "Not on this computer") } else if one.connected { pick("Połączono", "Connected") } else { pick("Nie połączono", "Not connected") };
            let mut row = line(id, if code { CODE } else { DESKTOP }, name, if one.detail.is_empty() { state } else { &*one.detail });
            if one.installed {
                let words = if one.connected { pick("Rozłącz", "Disconnect") } else { pick("Połącz", "Connect") };
                let click = (!self.busy.contains(&one.app)).then(|| Whole::Links(Msg::Flip(one.app.clone(), !one.connected)));
                row = row.control(bits::button(cx, id.of("połącz"), words, Tone::Quiet, click).role(Role::Button, format!("{words} {}", one.name)));
            } else if code && install.step("claude", false) == Some(Offer::Install) {
                if let Some(get) = widgets::get(cx, install, id.of("zainstaluj"), "claude", false, |_| Whole::Links(Msg::Install)) {
                    agreed = true;
                    row = row.control(get);
                }
            }
            // Po udanej instalacji wiadomość o niej zostaje przy „Połącz”.
            if let Some(going) = install.progress(cx, "claude", wide - 59.0, 0.0, false).filter(|_| code) {
                row = row.foot(going);
            }
            lines.push(row);
        }
        let tip = pick("To nie jest logowanie. Podłączona aplikacja działa na swoim koncie i dostaje tylko narzędzia do klikania na tym komputerze.", "This is not sign-in. A connected app works on its own account and gets only the tools to click on this computer.");
        column([bits::group(pick("Sterowanie z innych aplikacji (MCP)", "Control from other apps (MCP)"), bits::panel(cx, lines)), bits::tip(tip)]).when(agreed, |node| node.kid(bits::tip(terms())))
    }
}
