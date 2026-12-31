//! Konto Claude, na którym pracuje asystent. Program pyta o każde z osobna, a logowanie idzie w przeglądarce człowieka.

use super::{Act, Ask};
use crate::{
    center::{
        bits::{self, line, Line, Tone},
        desk::Desk,
        follow::{Follow, Secret},
    },
    theme,
};
use canvas::{
    geom::Edges,
    node::{column, row, text, Id, Node, Pack, Role},
    stage::Cx,
};
use serde::Deserialize;
use words::{pick, say};

const PERSON: &str = r#"<circle cx="10" cy="7" r="3"/><path d="M4.5 16.5a5.5 5.5 0 0 1 11 0"/>"#;

/// Jedno konto (`agent_accounts`). Bez nazwy to, którego używa Claude Code.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Account {
    pub name: String,
    pub email: Option<String>,
    pub organization: Option<String>,
    pub plan: Option<String>,
    pub logged_in: bool,
    pub current: bool,
}

/// Trwające logowanie (`agent_login`). Kto ma odnośnik, ten może się zalogować, więc nie wolno go pokazać.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Login {
    pub on: bool,
    pub link: Option<Secret>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Use(String),
    Forget(String),
    Add(bool),
    Cancel,
    Copy,
}

#[derive(Default)]
pub struct Accounts {
    list: Option<Vec<Account>>,
    follow: Follow,
    login: Login,
    logging: Follow,
    copied: bool,
    /// Ile naszych zmian trwa; po każdej i tak pytamy o konta.
    changing: u32,
}

fn tile(name: &str) -> Id {
    Id::from("konto asystenta").of(name)
}

fn plan(name: &str) -> &str {
    match name {
        "free" => "Free",
        "pro" => "Pro",
        "max" => "Max",
        "team" => "Team",
        "enterprise" => "Enterprise",
        other => other,
    }
}

impl Account {
    fn title(&self) -> String {
        match &self.email {
            Some(email) => email.clone(),
            None if self.name.is_empty() => pick("Konto z Claude Code", "Account from Claude Code").into(),
            None => say!("Konto {}", "Account {}", self.name),
        }
    }
    fn about(&self) -> String {
        if !self.logged_in {
            return if self.name.is_empty() { pick("Claude Code nie jest zalogowane", "Claude Code is not signed in") } else { pick("Wylogowane", "Signed out") }.into();
        }
        let paid = self.plan.as_deref().filter(|name| !name.is_empty()).map_or(pick("Console, płatne za użycie", "Console, pay as you go"), plan);
        let same = if self.name.is_empty() { pick("to samo co w Claude Code", "the same as in Claude Code") } else { "" };
        [paid, self.organization.as_deref().unwrap_or_default(), same].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · ")
    }
}

impl Accounts {
    pub fn ask(&mut self, desk: &mut Desk) {
        if let Some(turn) = self.follow.ask() {
            super::tell(desk, Act::Ask(Ask::Accounts, turn));
        }
    }
    pub fn ask_login(&mut self, desk: &mut Desk) {
        if let Some(turn) = self.logging.ask() {
            super::tell(desk, Act::Ask(Ask::Login, turn));
        }
    }

    pub fn hear(&mut self, turn: u32, answer: Result<Vec<Account>, String>, cx: &mut Cx) -> Result<(), String> {
        if !self.follow.takes(turn) {
            return answer.map(|_| ());
        }
        let list = answer?;
        // Konto, na którym stała klawiatura, mogło właśnie zniknąć.
        let lost = self.list.iter().flatten().filter(|one| !list.iter().any(|other| other.name == one.name)).any(|one| cx.focused(tile(&one.name)) || cx.focused(tile(&one.name).of("usuń")));
        if let Some(now) = list.iter().find(|one| one.current).filter(|_| lost) {
            cx.focus(tile(&now.name));
        }
        self.list = Some(list);
        Ok(())
    }
    pub fn login(&mut self, turn: u32, login: Login, desk: &mut Desk) {
        if !self.logging.takes(turn) {
            return;
        }
        let over = !login.on;
        self.show(login);
        if turn == 0 && over && self.changing == 0 {
            self.ask(desk);
        }
    }
    fn show(&mut self, login: Login) {
        if login.link != self.login.link || !login.on {
            self.copied = false;
        }
        self.login = login;
    }

    /// Adres konta, którego używa Claude Code.
    pub fn shared(&self) -> Option<&str> {
        self.list.as_ref()?.first()?.email.as_deref()
    }

    pub fn answered(&mut self, act: &Act, looking: bool, desk: &mut Desk) {
        self.changing = self.changing.saturating_sub(1);
        let turn = if matches!(act, Act::Add { .. }) {
            self.ask_login(desk);
            self.follow.ask()
        } else {
            self.follow.done()
        };
        if let Some(turn) = turn.filter(|_| looking) {
            super::tell(desk, Act::Ask(Ask::Accounts, turn));
        }
    }

    pub fn update(&mut self, message: Msg, cx: &mut Cx) -> Option<Act> {
        let act = match message {
            Msg::Use(name) => {
                let list = self.list.as_mut()?;
                if list.iter().any(|one| one.current && one.name == name) {
                    return None;
                }
                list.iter_mut().for_each(|one| one.current = one.name == name);
                self.follow.change();
                Act::Use(name)
            }
            Msg::Forget(name) => {
                self.follow.change();
                Act::Forget(name)
            }
            Msg::Add(console) => {
                let _ = self.logging.ask(); // odpowiedź sprzed kliknięcia schowałaby to, co zaraz pokażemy
                self.show(Login { on: true, link: None });
                Act::Add { console }
            }
            Msg::Cancel => return Some(Act::CancelLogin),
            Msg::Copy => {
                let Secret(link) = self.login.link.as_ref()?;
                cx.clip.write(link);
                self.copied = true;
                return None;
            }
        };
        self.changing += 1;
        Some(act)
    }

    /// Konta, które da się wybrać.
    pub fn choices(&self) -> Vec<(Id, Msg)> {
        self.list.iter().flatten().filter(|one| one.logged_in).map(|one| (tile(&one.name), Msg::Use(one.name.clone()))).collect()
    }

    pub fn node(&self, cx: &mut Cx) -> Node<Msg> {
        let theme = theme::now();
        let all = self.list.as_deref().unwrap_or_default();
        let stops = all.iter().any(|one| one.current && one.logged_in);
        let mut lines: Vec<Line<Msg>> = all.iter().map(|one| {
            let id = tile(&one.name);
            let row = line(id, "", one.title(), one.about()).choose(cx, one.current, one.current || !stops, one.logged_in.then(|| Msg::Use(one.name.clone())));
            if one.name.is_empty() {
                return row;
            }
            let words = pick("Usuń", "Remove");
            let who = one.email.clone().unwrap_or_else(|| say!("konto {}", "account {}", one.name));
            row.control(bits::button(cx, id.of("usuń"), words, Tone::Quiet, Some(Msg::Forget(one.name.clone()))).tip(pick("Wyloguj i usuń z Dockyard", "Sign out and remove from Dockyard")).role(Role::Button, format!("{words} {who}")))
        }).collect();
        let mut end = None;
        if self.login.on {
            let ready = self.login.link.as_ref().is_some_and(|link| !link.0.is_empty());
            let copy = if self.copied { pick("Skopiowano", "Copied") } else { pick("Kopiuj link", "Copy link") };
            let both = [
                bits::button(cx, "przerwij logowanie asystenta", pick("Anuluj", "Cancel"), Tone::Quiet, Some(Msg::Cancel)),
                bits::button(cx, "odnośnik do logowania asystenta", copy, Tone::Quiet, ready.then_some(Msg::Copy)),
            ];
            let about = pick("Jeśli otworzyło się nie to konto, przełącz je na tamtej stronie albo skopiuj link i otwórz go w innej przeglądarce.", "If the wrong account opened, switch it on that page, or copy the link and open it in another browser.");
            lines.push(line("logowanie asystenta", PERSON, pick("Dokończ logowanie w przeglądarce", "Finish signing in in the browser"), about).foot(row(both).gap(8.0).pad(Edges::css(2.0, 0.0, 0.0, 0.0))));
        } else {
            let (least, high) = if bits::mac() { (51.0, 7.0) } else { (63.0, 9.0) };
            end = Some(column([row([
                bits::button(cx, "zaloguj konto asystenta", pick("Zaloguj inne konto", "Sign in to another account"), Tone::Quiet, Some(Msg::Add(false))),
                bits::button(cx, "zaloguj konto Console", pick("Konto Console (płatne za użycie)", "Console account (pay as you go)"), Tone::Quiet, Some(Msg::Add(true))).tip(pick("Konto Claude Console, rozliczane za użycie", "Claude Console account, billed by use")),
            ]).gap(8.0).wrap()]).pack(Pack::Center).min_h(least).pad(Edges::css(high, 14.0, high, 14.0)));
        }
        let wait = self.list.is_none().then(|| text(pick("Sprawdzam konta…", "Checking accounts…")).ink(theme.muted).pad(Edges::css(22.0, 14.0, 22.0, 14.0)).role(Role::Text, ""));
        bits::group(pick("Konto Claude asystenta", "Assistant's Claude account"), bits::mixed(cx, wait, lines, end))
    }
}
