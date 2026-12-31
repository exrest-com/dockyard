//! Dział Asystent: ikona, konto, model, zgody, głos i aplikacje, które mogą sterować komputerem. Wszystko
//! pamięta program, a dział tylko pyta i zapisuje, więc logowanie i pobieranie trwają dalej za zamkniętym oknem i widać je znowu, gdy się
//! je otworzy.

pub mod accounts;
pub mod links;
pub mod marks;
pub mod mind;
pub mod voice;

use super::{bits, desk::Desk, parts::Part, Act as Order, Section};
use crate::{
    install::{Install, Program},
    keys,
    sign::AgentMark,
};
use canvas::{
    geom::Rect,
    gfx::Picture,
    node::{column, row, Id, Node, Side},
    stage::{Cx, Key},
};
use serde::Deserialize;
use words::pick;

/// O co dział pyta. Obok polecenia stoi to, w czym przychodzi odpowiedź, zawsze z numerem pytania.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Ask {
    /// `agent_apps`: `Said::Apps`.
    Apps,
    /// `agent_accounts`: `Said::Accounts`. Dla każdego konta rusza osobny program, więc to trwa.
    Accounts,
    /// `agent_login`: `Said::Login`.
    Login,
    /// `agent_state`, z niego `options`: `Said::Options`.
    Options,
    /// `agent_connections`: `Said::Links`.
    Links,
    /// `voice_state`: `Said::Speech`.
    Speech,
    /// `install_state`: `Said::Programs`; numer jest zawsze zerem.
    Programs,
    /// `left_note`: `Said::Left`; numer jest zawsze zerem.
    Left,
}

/// Prośby tylko tego działu. Bez dopisku kończą się w `Window::answered`, także te długie, dopiero gdy polecenie się skończy.
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    Ask(Ask, u32),
    /// Zostawia kłopot na powrót okna, a pustym napisem go zdejmuje (`leave_note`: `trouble` i `failure`; `None` się nie zmienia).
    Note { trouble: Option<String>, failure: Option<String> },
    /// Ikona asystenta (`agent_sign`, `mark` to `AgentMark::name`).
    Sign(AgentMark),
    /// Obrazek jako ikona (`agent_own`). `source` to program, z którego jest, a bez obrazka znika własny obrazek człowieka.
    Own { image: Option<String>, source: Option<String> },
    /// Okno wyboru pliku z obrazkiem. Odpowiedź: `Said::Picked`.
    Pick,
    /// Obrazek ze schowka. Odpowiedź: `Said::Pasted`.
    Paste,
    /// Przełącza konto (`agent_use_account`, `name`).
    Use(String),
    /// Loguje następne konto (`agent_add_account`, `console`). Kończy się dopiero razem z logowaniem.
    Add { console: bool },
    /// Przerywa logowanie (`agent_cancel_login`).
    CancelLogin,
    /// Wylogowuje i usuwa konto (`agent_forget_account`, `name`).
    Forget(String),
    /// Model i zgody, zawsze w całości (`agent_set`).
    Set(mind::Options),
    /// Podłącza albo odłącza aplikację (`agent_connect`; `app` to `code` albo `desktop`).
    Connect { app: String, on: bool },
    /// Instaluje Claude Code (`install_start`, `id` równe `claude`, `stale` nie).
    Install,
    /// Sprawdza, czy są nowsze wersje programów (`install_check`).
    Check,
    /// Ustawienia głosu, zawsze w całości (`voice_set`).
    Speech(voice::Options),
    /// Pobiera rozpoznawanie mowy (`voice_download`). Kończy się po instalacji albo przerwaniu.
    Download,
    /// Przerywa pobieranie (`voice_cancel`).
    CancelDownload,
    /// Usuwa pobrane pliki (`voice_remove`).
    Remove,
}

/// Co program mówi temu działowi. Zero w numerze to zdarzenie.
#[derive(Clone, PartialEq, Debug)]
pub enum Said {
    Apps(u32, Vec<marks::App>),
    Accounts(u32, Result<Vec<accounts::Account>, String>),
    /// Także zdarzenie `assistant` z `kind` równym `login`.
    Login(u32, accounts::Login),
    Options(u32, Option<mind::Options>),
    Links(u32, Result<Vec<links::Link>, String>),
    Speech(u32, Result<voice::Speech, String>),
    /// Także zdarzenie `install`.
    Programs(Vec<Program>),
    Left(Left),
    /// Zawartość wybranego pliku; `None`, gdy człowiek zrezygnował.
    Picked(Result<Option<Picture>, String>),
    /// Obrazek ze schowka, o ile jakiś w nim jest.
    Pasted(Option<Picture>),
    /// Zdarzenie `assistant` z `kind` równym `accounts`: konta się zmieniły.
    Moved,
    /// `trouble`: w notatce czeka kłopot.
    Trouble,
    /// `voice`: co jest nie tak z głosem.
    Problem(Option<String>),
    /// `voice-live`: czy Codex pozwala rozmawiać.
    Live(voice::Live),
    /// `voice-load`: postęp pobierania.
    Load(voice::Load),
    /// `voice-over`: pobieranie się skończyło albo głos zmienił się poza Centrum.
    Over,
}

/// To, co z notatki okna należy do tego działu (`left_note`).
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Left {
    /// Konta, zgody i połączenia; widać to nad działem.
    pub trouble: Option<String>,
    /// Głos; widać to przy głosie.
    pub failure: Option<String>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Flip,
    Point(bool),
    Marks(marks::Msg),
    Accounts(accounts::Msg),
    Mind(mind::Msg),
    Links(links::Msg),
    Voice(voice::Msg),
}

#[derive(Default)]
pub struct Page {
    /// Ktoś patrzy na ten dział.
    looking: bool,
    /// I o wszystko już zapytaliśmy.
    asked: bool,
    /// Zostaje też w notatce, bo człowiek często jest wtedy w przeglądarce, a okna może już nie być.
    trouble: String,
    install: Install,
    marks: marks::Marks,
    accounts: accounts::Accounts,
    mind: mind::Mind,
    links: links::Links,
    voice: voice::Voice,
}

fn tell(desk: &mut Desk, act: Act) {
    desk.tell(Order::Assistant(act));
}

/// Strzałki w grupie, z której obowiązuje jedna rzecz: klawiatura i wybór idą razem.
fn roam<M: Clone>(cx: &mut Cx, code: u16, all: &[(Id, M)]) -> Option<M> {
    let at = all.iter().position(|(id, _)| cx.focused(*id))?;
    let next = match code {
        keys::DOWN | keys::RIGHT => (at + 1) % all.len(),
        keys::UP | keys::LEFT => (at + all.len() - 1) % all.len(),
        _ => return None,
    };
    cx.focus(all[next].0);
    Some(all[next].1.clone())
}

impl Page {
    /// Pusty napis zdejmuje kłopot.
    fn complain(&mut self, reason: &str, desk: &mut Desk) {
        if self.trouble != reason {
            tell(desk, Act::Note { trouble: Some(reason.into()), failure: None });
        }
        self.trouble = reason.into();
        if self.looking {
            desk.note.clone_from(&self.trouble);
        }
    }

    fn ask(&mut self, desk: &mut Desk) {
        self.marks.ask(desk);
        self.accounts.ask_login(desk);
        self.mind.ask(desk);
        self.voice.ask(desk);
        tell(desk, Act::Ask(Ask::Left, 0));
        tell(desk, Act::Ask(Ask::Programs, 0));
        tell(desk, Act::Check);
        self.accounts.ask(desk);
        self.links.ask(desk);
    }

    pub fn hear(&mut self, said: Said, desk: &mut Desk, cx: &mut Cx) {
        let event = matches!(said, Said::Login(0, _) | Said::Moved | Said::Trouble | Said::Problem(_) | Said::Live(_) | Said::Load(_) | Said::Over);
        if event && !(self.looking && self.asked) {
            return; // przy otwarciu i tak zapytamy o wszystko
        }
        let done = match said {
            Said::Apps(turn, apps) => {
                self.marks.apps(turn, apps, cx);
                Ok(())
            }
            Said::Accounts(turn, answer) => self.accounts.hear(turn, answer, cx),
            Said::Login(turn, login) => {
                self.accounts.login(turn, login, desk);
                Ok(())
            }
            Said::Options(turn, options) => {
                self.mind.hear(turn, options);
                Ok(())
            }
            Said::Links(turn, answer) => self.links.hear(turn, answer),
            Said::Speech(turn, answer) => {
                self.voice.hear(turn, answer, desk);
                Ok(())
            }
            Said::Programs(all) => {
                self.install.set(all, cx.now);
                self.links.moved(&self.install, desk);
                Ok(())
            }
            Said::Left(left) => {
                if self.looking {
                    self.trouble = left.trouble.unwrap_or_default();
                    if !self.trouble.is_empty() {
                        desk.note.clone_from(&self.trouble);
                    }
                    self.voice.failure = left.failure.unwrap_or_default();
                }
                Ok(())
            }
            Said::Picked(answer) => self.own(|marks, desk| marks.picked(answer, desk, cx), desk),
            Said::Pasted(picture) => self.own(|marks, desk| marks.pasted(picture, desk, cx), desk),
            Said::Moved => {
                self.accounts.ask(desk);
                self.links.ask(desk);
                Ok(())
            }
            Said::Trouble => {
                tell(desk, Act::Ask(Ask::Left, 0));
                Ok(())
            }
            Said::Problem(problem) => {
                self.voice.problem(problem);
                Ok(())
            }
            Said::Live(live) => {
                self.voice.live(live);
                Ok(())
            }
            Said::Load(load) => {
                self.voice.load(load);
                Ok(())
            }
            Said::Over => {
                self.voice.ask(desk);
                Ok(())
            }
        };
        if let Err(reason) = done {
            self.complain(&reason, desk);
        }
    }

    /// Nowy obrazek zdejmuje poprzedni kłopot, zanim pójdzie do programu.
    fn own(&mut self, work: impl FnOnce(&mut marks::Marks, &mut Desk) -> Result<Option<Act>, String>, desk: &mut Desk) -> Result<(), String> {
        if let Some(act) = work(&mut self.marks, desk)? {
            self.complain("", desk);
            tell(desk, act);
        }
        Ok(())
    }
}

impl Section for Page {
    type Msg = Msg;

    fn start(&mut self, _: &mut Desk, _: &mut Cx) {
        self.looking = true; // pyta dopiero `node`, gdy wiadomo, że asystent jest włączony
    }
    fn stop(&mut self, desk: &mut Desk, _: &mut Cx) {
        (self.looking, self.asked) = (false, false);
        self.voice.rest(desk);
    }
    fn flush(&mut self, desk: &mut Desk, _: f64) {
        self.voice.save_phrase(desk);
    }
    /// Kto poszedł do innego działu, ten już przeczytał, co się nie udało.
    fn leave(&mut self, desk: &mut Desk, _: &mut Cx) {
        if !self.trouble.is_empty() || !self.voice.failure.is_empty() {
            tell(desk, Act::Note { trouble: Some(String::new()), failure: Some(String::new()) });
        }
        self.trouble.clear();
        self.voice.forgive();
    }

    fn answered(&mut self, act: &Order, _: bool, desk: &mut Desk) {
        let Order::Assistant(act) = act else { return };
        let reason = Some(std::mem::take(&mut desk.note)).filter(|reason| !reason.is_empty());
        match act {
            Act::Ask(..) | Act::Note { .. } | Act::CancelLogin | Act::CancelDownload | Act::Check => {}
            Act::Speech(_) | Act::Download | Act::Remove => self.voice.answered(act, reason, desk),
            Act::Install => {
                if let Some(reason) = reason {
                    self.install.refused("claude", reason);
                }
            }
            _ => {
                match act {
                    Act::Use(_) | Act::Add { .. } | Act::Forget(_) => self.accounts.answered(act, self.looking, desk),
                    Act::Set(options) => self.mind.answered(options, reason.is_none(), desk),
                    Act::Connect { .. } => {
                        if reason.is_none() {
                            self.mind.ask(desk); // podłączenie włącza też zgodę na sterowanie
                        }
                        self.links.ask(desk);
                    }
                    _ => {}
                }
                self.complain(&reason.unwrap_or_default(), desk);
            }
        }
        if self.looking {
            desk.note.clone_from(&self.trouble);
        }
    }

    fn update(&mut self, message: Msg, desk: &mut Desk, cx: &mut Cx) -> Option<Order> {
        let act = match message {
            Msg::Flip => {
                desk.toggle(Part::Assistant);
                None
            }
            Msg::Point(inside) => {
                desk.point(Part::Assistant, inside);
                None
            }
            Msg::Marks(message) => self.marks.update(message, cx),
            Msg::Accounts(message) => self.accounts.update(message, cx),
            Msg::Mind(message) => self.mind.update(message),
            Msg::Links(message) => self.links.update(message),
            Msg::Voice(message) => {
                self.voice.update(message, desk, cx);
                None
            }
        };
        if let Some(act) = act {
            if !matches!(act, Act::Ask(..) | Act::CancelLogin | Act::Pick | Act::Install) {
                self.complain("", desk);
            }
            tell(desk, act);
        }
        None
    }

    fn key(&mut self, key: &Key, desk: &mut Desk, cx: &mut Cx) -> bool {
        if self.voice.key(key, desk, cx) {
            return true;
        }
        let Key::Down(code, mods) = key else { return false };
        if mods.ctrl && !mods.alt && *code == b'V' as u16 && !cx.typing() && desk.on(Part::Assistant) {
            tell(desk, Act::Paste);
            return true;
        }
        if mods.ctrl || mods.alt {
            return false;
        }
        let message = roam(cx, *code, &self.accounts.choices()).map(Msg::Accounts)
            .or_else(|| mind::GROUPS.iter().find_map(|all| roam(cx, *code, &mind::choices(all))).map(Msg::Mind))
            .or_else(|| roam(cx, *code, &self.voice.choices()).map(Msg::Voice));
        let Some(message) = message else { return false };
        self.update(message, desk, cx);
        true
    }

    fn lead(&mut self, at: &str, _: &mut Desk, _: &mut Cx) -> Option<Id> {
        (at == "voice").then(|| self.voice.lead())
    }

    fn over(&mut self, cx: &mut Cx, _: &mut Desk, room: Rect) -> Option<Node<Msg>> {
        self.voice.over(cx, room).map(|node| node.map(Msg::Voice))
    }

    fn node(&mut self, cx: &mut Cx, desk: &mut Desk, room: f32) -> Node<Msg> {
        let on = desk.on(Part::Assistant);
        if !on {
            self.asked = false; // wyłączony nie ma czego ustawiać, a o konta i głos nikt wtedy nie pyta
        } else if self.looking && !self.asked && desk.parts.get(Part::Assistant).is_some() {
            self.asked = true;
            self.ask(desk);
        }
        const GAP: f32 = 8.0;
        let two = room >= 2.0 * 350.0 + GAP;
        let wide = if two { (room - GAP) / 2.0 } else { room };

        let card = desk.card(cx, Part::Assistant, Msg::Flip, Msg::Point(true), Msg::Point(false));
        let about = if on {
            pick("Treść okien, na których pracuje asystent, trafia do Claude. Zamknij te, których nie chcesz pokazywać.", "What is in the windows the assistant works in goes to Claude. Close the ones you do not want to show.")
        } else {
            pick("Po włączeniu wybierzesz tu jego konto, model i głos.", "Once it is on, you choose its account, model and voice here.")
        };
        let running = column([bits::group(pick("Działanie", "Running"), bits::cards(cx, room, 250.0, vec![card])), bits::tip(about)]);
        if !on {
            return running;
        }

        self.install.tick(cx);
        let mut left = vec![self.marks.node(cx, wide).map(Msg::Marks), self.accounts.node(cx).map(Msg::Accounts)];
        left.extend(self.mind.node(cx).map(|node| node.map(Msg::Mind)));
        let allowed = self.mind.allow(cx);
        let right = vec![self.voice.node(cx).map(Msg::Voice), self.links.node(cx, allowed, self.accounts.shared(), &mut self.install, wide)];
        let both = [column(left).w(wide), column(right).w(wide)];
        column([running, if two { row(both).align(Side::Start) } else { column(both) }.gap(GAP)])
    }
}

#[cfg(test)]
mod tests;
