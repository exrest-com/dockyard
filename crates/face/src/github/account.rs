//! Konto: menu pod jego nazwą i logowanie kodem. Konta trzyma program `gh`, my znamy tylko ich nazwy.

use super::{
    data::{self, Login, Step, Trouble},
    kit::{away, play, swing, Kit},
    side, Act, Ask, GitHub, Msg, Wait,
};
use canvas::{
    color::black,
    curve::{over, EASE},
    geom::{Edges, Mat},
    node::{column, icon, row, stack, text, Id, Node, Pack, Place as At, Role, Side},
    stage::Cx,
    text::{Align, Face},
};
use serde_json::Value;
use words::{pick, say};

const DEVICE: &str = "https://github.com/login/device";
const ARROWS: &str = r#"<svg viewBox="0 0 20 20"><path class="up" d="m6.5 8 3.5-3.5L13.5 8"/><path class="down" d="m6.5 12 3.5 3.5 3.5-3.5"/></svg>"#;
const TICK: &str = r#"<svg viewBox="0 0 20 20"><path d="m5 10.5 3.5 3.5L15 7"/></svg>"#;

/// Kłopot jednym zdaniem; bez własnych słów programu mówi je rodzaj.
fn words_of(trouble: &Trouble) -> String {
    match (trouble.message.is_empty(), trouble.kind.as_str()) {
        (false, _) => trouble.message.clone(),
        (_, "offline") => pick("Brak połączenia z GitHubem.", "No connection to GitHub.").into(),
        (_, "missing") => pick("Nie ma programu GitHub CLI.", "GitHub CLI is not installed.").into(),
        _ => pick("Nie udało się. Spróbuj jeszcze raz.", "It did not work. Try again.").into(),
    }
}

#[derive(Default)]
pub struct Menu {
    pub open: bool,
    /// `None`, dopóki nie wiadomo, jakie konta są.
    logins: Option<Vec<Login>>,
    note: String,
    /// Konto, na które właśnie się przełączamy.
    going: Option<usize>,
    /// Odpowiedź, która przyszła po zamknięciu menu, nic już nie znaczy.
    asked: Option<u64>,
}

impl Menu {
    pub fn close(&mut self) {
        *self = Menu::default();
    }
    pub fn hear(&mut self, turn: u64, reply: Result<Value, Trouble>, cx: &mut Cx) {
        if self.asked != Some(turn) {
            return;
        }
        // Starsze `gh` nie umie wypisać kont. Wtedy zostaje samo dodawanie.
        match reply.and_then(data::read::<Option<Vec<Login>>>) {
            Ok(logins) => self.logins = Some(logins.unwrap_or_default()),
            Err(trouble) => (self.logins, self.note) = (Some(Vec::new()), words_of(&trouble)),
        }
        cx.focus(self.first());
    }
    fn first(&self) -> Id {
        if self.logins.as_ref().is_some_and(|logins| !logins.is_empty()) { Id::from("login").of(0) } else { "login-add".into() }
    }
    pub fn refuse(&mut self, trouble: &Trouble) {
        if self.open {
            (self.note, self.going) = (words_of(trouble), None);
        }
    }
}

#[derive(Default)]
pub struct Signing {
    step: Option<Step>,
    heard: u64,
}

impl Signing {
    /// Bez logowania i bez kłopotu karta znika. Starsze wieści mogą dojść po nowszych.
    pub fn show(&mut self, step: Option<Step>) {
        if let Some(turn) = step.as_ref().and_then(|step| step.turn) {
            if turn < self.heard {
                return;
            }
            self.heard = turn;
        }
        self.step = step.filter(|step| step.on || step.trouble.is_some());
    }
    pub fn shown(&self) -> bool {
        self.step.is_some()
    }
    fn code(&self) -> Option<&str> {
        self.step.as_ref().filter(|step| step.on)?.code.as_deref()
    }
}

impl GitHub {
    pub(super) fn open_accounts(&mut self) {
        let asked = self.ask(Ask::Accounts, Wait::Accounts);
        let note = pick("Zmiana konta działa w całym komputerze: także w gicie i w poleceniach gh.", "This changes the account on the whole computer: also in git and in gh commands.");
        self.account = Menu { open: true, asked: Some(asked), note: note.into(), ..Menu::default() };
    }

    pub(super) fn pick_account(&mut self, at: usize) {
        // Menu można w tym czasie zamknąć i otworzyć, więc liczy się samo pytanie, a dwa naraz ścigałyby się o konto.
        if self.waits.iter().any(|(_, wait)| matches!(wait, Wait::Switch)) {
            return;
        }
        let Some(login) = self.account.logins.as_ref().and_then(|logins| logins.get(at)).cloned() else { return };
        match (login.active, login.fine) {
            (true, true) => self.account.close(),
            (_, false) => self.sign_in(),
            _ => {
                self.account.going = Some(at);
                self.ask(Ask::Switch(login.login), Wait::Switch);
            }
        }
    }

    pub(super) fn sign_in(&mut self) {
        self.account.close();
        self.signing.show(Some(Step { on: true, ..Step::default() }));
        self.ask(Ask::SignIn, Wait::SignIn);
    }

    pub(super) fn sign_go(&mut self, cx: &mut Cx) {
        let Some(code) = self.signing.code().map(str::to_owned) else { return self.sign_in() };
        cx.clip.write(&code);
        self.act(Act::Open(DEVICE.into()));
    }

    /// Przycisk na dole, pod listą organizacji.
    pub(super) fn account_button(&self, cx: &mut Cx, kit: &Kit) -> Option<Node<Msg>> {
        let me = &self.data.now.as_ref()?.me;
        let id = Id::from("account");
        let far = swing(play(cx, id, 500.0), 1.8);
        let arrows = icon(ARROWS, 16.0).ink(kit.theme.muted).shrink(0.0).part(away("up", 0.0, -far)).part(away("down", 0.0, far));
        let name = say!("Konto {}", "Account {}", me.login);
        let on = cx.hovered(id);
        let face = side::face(cx, id, on, kit.face(&me.login, &me.avatar, 26.0, 8.0));
        let line = side::line(cx, kit, id, vec![face, text(&me.login).flex(), arrows]);
        Some(line.margin(if self.big { Edges::css(6.0, 12.0, 12.0, 12.0) } else { Edges::css(6.0, 10.0, 10.0, 10.0) }).click(Msg::Account).tip(&name).role(Role::Button, name))
    }

    pub(super) fn accounts_menu(&mut self, cx: &mut Cx, kit: &Kit) -> Option<Node<Msg>> {
        if !self.account.open {
            return None;
        }
        let theme = &kit.theme;
        let mut kids = Vec::new();
        if self.account.logins.is_none() {
            kids.push(kit.wait(cx, 40.0));
        }
        for (at, login) in self.account.logins.iter().flatten().enumerate() {
            let id = Id::from("login").of(at);
            let picture = format!("https://avatars.githubusercontent.com/{}?size=64", login.login);
            let mut name = vec![text(&login.login).line(16.25)];
            if !login.fine {
                name.push(kit.small(pick("Zaloguj się na nim ponownie", "Sign in to it again")).line(16.8));
            }
            let on = cx.hovered(id);
            let mut line = vec![side::face(cx, id, on, kit.face(&login.login, &picture, 26.0, 8.0)), column(name).flex()];
            if login.active {
                line.push(icon(TICK, 16.0).stroke(2.0).ink(theme.accent).shrink(0.0));
            }
            let going = self.account.going == Some(at);
            kids.push(side::line(cx, kit, id, line).click(Msg::Login(at)).role(Role::Item(login.active), &login.login).when(going, |line| line.opacity(0.5)));
        }
        let add = pick("Dodaj konto", "Add an account");
        kids.push(side::plus(cx, kit, "login-add".into(), add).click(Msg::SignIn).role(Role::Item(false), add));
        kids.push(kit.small(&self.account.note).lines(0).line(16.8).pad(Edges::css(6.0, 10.0, 2.0, 10.0)));
        let come = cx.enter("accounts-come", 0.0, 1.0, over(150.0, EASE));
        let mat = Mat::scale(0.97 + 0.03 * come, 0.97 + 0.03 * come).then(&Mat::shift(0.0, 6.0 * (1.0 - come)));
        // W okienku miejsca liczą się od krawędzi karty, a treść stoi piksel dalej.
        let edge = if self.big { 0.0 } else { 1.0 };
        Some(column(kids).id("accounts").w(272.0).pad(Edges::all(6.0)).place(At { l: Some(10.0 + edge), b: Some(58.0 + edge), t: None, r: None }).round(16.0).glass(theme.tint, theme.solid).shine(theme.shine)
            .shadow(0.0, 12.0, 34.0, black(0.34)).shadow(0.0, 2.0, 8.0, black(0.22)).mat(mat).pivot(0.2, 1.0).opacity(come.max(0.001)).layer().solid())
    }

    /// Logowanie zajmuje miejsce list. Nagłówek zostaje, bo w dużym oknie to za niego się je chwyta.
    pub(super) fn signing_card(&self, cx: &mut Cx, kit: &Kit) -> Node<Msg> {
        let theme = &kit.theme;
        let trouble = self.signing.step.as_ref().and_then(|step| step.trouble.as_ref());
        let code = self.signing.code();
        let waiting = code.is_none() && trouble.is_none();
        let about = trouble.map_or_else(|| pick(
            "Otwórz stronę GitHuba, przepisz tam ten kod i zaloguj się na konto, które chcesz dodać. Reszta zrobi się sama.",
            "Open the GitHub page, type this code there and sign in to the account you want to add. The rest happens by itself.",
        ).to_owned(), words_of);
        let mut kids = vec![
            text(pick("Logowanie do GitHuba", "Signing in to GitHub")).font(19.0, 600).face(Face::Display).line(24.7).role(Role::Heading, ""),
            text(about).lines(0).line(19.5).text_align(Align::Center).ink(theme.muted).max_w(400.0),
        ];
        if trouble.is_none() {
            let plate = stack([text(code.unwrap_or_default()).font(30.0, 600).face(Face::Code).line(30.0).spacing(2.0 / 30.0).shrink(0.0)]).min_w(250.0).h(68.0).pad(Edges::sides(0.0, 24.0)).round(18.0).fill(theme.raised);
            kids.push(if waiting { plate.opacity(kit.beat(cx)).layer() } else { plate });
        }
        let button = |id: &str, name: &'static str| text(name).pad(Edges::sides(9.0, 18.0)).round(18.0).id(id).role(Role::Button, name).shrink(0.0);
        let go = button("signing-go", if trouble.is_some() { pick("Spróbuj jeszcze raz", "Try again") } else { pick("Skopiuj kod i otwórz GitHuba", "Copy the code and open GitHub") }).ink(theme.on_primary).fill(theme.primary);
        kids.push(row([if waiting { go.opacity(0.5) } else { go.click(Msg::SignGo) }, button("signing-stop", pick("Anuluj", "Cancel")).fill(theme.raised).click(Msg::SignStop)]).gap(8.0));
        column(kids).align(Side::Center).pack(Pack::Center).gap(14.0).pad(Edges::css(0.0, 60.0, 60.0, 60.0)).flex()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_news_of_signing_do_not_replace_newer() {
        let step = |turn, code: &str| Some(Step { on: true, code: Some(code.into()), turn: Some(turn), ..Step::default() });
        let mut signing = Signing::default();
        signing.show(step(2, "AB12-CD34"));
        signing.show(step(1, "OLD1-OLD1"));
        assert_eq!(signing.code(), Some("AB12-CD34"));
        signing.show(Some(Step { turn: Some(3), ..Step::default() }));
        assert!(!signing.shown());
    }
}
