//! Wygląd agentów OpenBota w dziale Widgety. OpenBot go nie podaje, więc człowiek wskazuje folder z
//! obrazkami dla wszystkich, a pojedynczemu agentowi wkleja zrzut ekranu albo wybiera plik.

use super::{Act, Ask};
use crate::{
    center::{
        bits::{self, line, Tone},
        desk::Desk,
        follow::Follow,
        pages::small,
        Act as Order,
    },
    cutout, keys,
    openbot::{
        life::{Crew, Who},
        words::{named, order},
        Agent,
    },
    theme,
};
use canvas::{
    curve::{over, PLAIN},
    geom::Edges,
    gfx::Picture,
    node::{column, row, text, Id, Node, Ring, Role, Side},
    stage::{Cx, Key},
};
use serde::Deserialize;
use words::{pick, say};

const FOLDER: &str = r#"<path d="M3 6.200a1.700 1.700 0 0 1 1.700-1.700h3l1.700 2h5.900A1.700 1.700 0 0 1 17 8.200v5.600a1.700 1.700 0 0 1-1.700 1.700H4.700A1.700 1.700 0 0 1 3 13.800Z"/><path d="M8 10.600v.8M12 10.600v.8"/>"#;
const FACE: f32 = 44.0;

/// Folder z obrazkami (`openbot_folder`).
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Folder {
    pub name: String,
    pub path: String,
    pub count: usize,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Select(String),
    Pick,
    Back,
    Choose,
    Drop,
}

#[derive(Default)]
pub struct Faces {
    agents: Vec<Agent>,
    chosen: Option<String>,
    /// `None`: jeszcze nie wiadomo.
    folder: Option<Option<Folder>>,
    /// Kto ma obrazek wybrany przez człowieka.
    own: Vec<String>,
    follow: Follow,
    /// Okno wyboru jest otwarte.
    asking: bool,
    crew: Crew,
    /// Klawiatura ma wrócić na wybraną twarz.
    owed: bool,
}

fn face(id: &str) -> Id {
    Id::from("twarz").of(id)
}

/// Postać z pliku, jeszcze nie na wątku okien.
pub fn read(bytes: &[u8]) -> Result<Picture, String> {
    cutout::read(bytes).ok_or_else(|| pick("Nie udało się odczytać tego obrazka.", "This picture could not be read.").into())
}

impl Faces {
    pub fn ask(&mut self, desk: &mut Desk) {
        desk.tell(Order::Widgets(Act::Ask(Ask::Faces, 0)));
        self.learn(desk);
    }
    /// Folder albo czyjś obrazek mógł się zmienić.
    pub fn learn(&mut self, desk: &mut Desk) {
        if let Some(turn) = self.follow.ask() {
            desk.tell(Order::Widgets(Act::Ask(Ask::Folder, turn)));
        }
    }
    pub fn stop(&mut self) {
        self.crew.sleep();
    }

    pub fn agents(&mut self, agents: &[Agent]) {
        self.agents = agents.to_vec();
        self.agents.sort_by_cached_key(|agent| order(&named(agent.name.as_deref())));
        if !self.agents.iter().any(|agent| Some(&agent.id) == self.chosen.as_ref()) {
            self.chosen = self.agents.first().map(|agent| agent.id.clone());
        }
    }
    pub fn folder(&mut self, turn: u32, answer: Option<(Option<Folder>, Vec<String>)>) {
        if self.follow.takes(turn) {
            // Bez odpowiedzi zostaje to, co było.
            let (folder, own) = answer.unwrap_or_else(|| (self.folder.take().flatten(), std::mem::take(&mut self.own)));
            (self.folder, self.own) = (Some(folder), own);
        }
    }
    /// Okno wyboru folderu się zamknęło.
    pub fn settled(&mut self, desk: &mut Desk) {
        self.asking = false;
        self.learn(desk);
    }

    /// Czy jest o czym mówić. Folder da się zmienić także wtedy, gdy OpenBot jest wyłączony i nikogo nie widać.
    pub fn some(&self) -> bool {
        !self.agents.is_empty() || matches!(self.folder, Some(Some(_)))
    }

    /// Plik wybrany w oknie. `None`: człowiek zrezygnował albo program zapisał żywą postać sam.
    pub fn picked(&mut self, id: String, answer: Result<Option<Picture>, String>, desk: &mut Desk) {
        self.asking = false;
        match answer {
            Ok(Some(picture)) => Self::send(id, Some(&picture), desk),
            Ok(None) => {}
            Err(reason) => desk.note = reason,
        }
    }
    /// Obrazek ze schowka.
    pub fn pasted(&mut self, id: String, picture: Option<Picture>, desk: &mut Desk) {
        match picture {
            Some(picture) => Self::send(id, Some(&cutout::cut(&picture)), desk),
            None => desk.note = pick("W schowku nie ma obrazka.", "There is no picture in the clipboard.").into(),
        }
    }
    fn send(id: String, picture: Option<&Picture>, desk: &mut Desk) {
        desk.note.clear();
        desk.tell(Order::Widgets(Act::Face { id, image: picture.map(cutout::address) }));
    }

    pub fn update(&mut self, message: Msg, desk: &mut Desk, cx: &mut Cx) {
        if self.asking && matches!(message, Msg::Pick | Msg::Choose | Msg::Drop) {
            return; // okno wyboru jest już otwarte
        }
        let act = match message {
            Msg::Select(id) => {
                cx.focus(face(&id));
                self.chosen = Some(id);
                return;
            }
            Msg::Back => {
                if let Some(id) = self.chosen.clone() {
                    self.owed = true;
                    Self::send(id, None, desk);
                }
                return;
            }
            Msg::Pick => match self.chosen.clone() {
                Some(id) => Act::FacePick(id),
                None => return,
            },
            Msg::Choose => Act::FolderPick,
            Msg::Drop => Act::FolderDrop,
        };
        self.asking = true;
        desk.note.clear();
        desk.tell(Order::Widgets(act));
    }

    /// Strzałki chodzą po twarzach, a Ctrl+V wkleja obrazek wybranemu.
    pub fn key(&mut self, key: &Key, desk: &mut Desk, cx: &mut Cx) -> bool {
        let Key::Down(code, mods) = key else { return false };
        let Some(at) = self.agents.iter().position(|agent| Some(&agent.id) == self.chosen.as_ref()) else { return false };
        if mods.ctrl && !mods.alt && *code == b'V' as u16 && !cx.typing() {
            desk.tell(Order::Widgets(Act::Paste(self.agents[at].id.clone())));
            return true;
        }
        let count = self.agents.len();
        let next = match *code {
            keys::RIGHT | keys::DOWN => (at + 1) % count,
            keys::LEFT | keys::UP => (at + count - 1) % count,
            _ => return false,
        };
        if mods.ctrl || mods.alt || !cx.focused(face(&self.agents[at].id)) {
            return false;
        }
        let id = self.agents[next].id.clone();
        self.update(Msg::Select(id), desk, cx);
        true
    }

    pub fn node(&mut self, cx: &mut Cx, desk: &Desk, room: f32) -> Node<Msg> {
        let theme = theme::now();
        let faint = if self.asking { 0.55 } else { 1.0 };
        let mut all = Vec::new();
        self.crew.begin(cx, true);
        if std::mem::take(&mut self.owed) {
            if let Some(id) = &self.chosen {
                cx.focus(face(id));
            }
        }
        if !self.agents.is_empty() {
            let tiles = self.agents.iter().map(|agent| {
                let (id, name, on) = (face(&agent.id), named(agent.name.as_deref()), Some(&agent.id) == self.chosen.as_ref());
                let near = cx.hovered(id) || cx.ringed(id);
                let fill = cx.tint(id.of("fill"), if near { theme.raised } else { theme.shade }, over(140.0, PLAIN));
                let seen = desk.open && cx.visible(id).is_some();
                let picture = self.crew.face(cx, id.of("obrazek"), &Who { id: &agent.id, status: None, dot: false, hop: 0.0 }, FACE, seen);
                let edge = if cx.ringed(id) { Some(theme.focus) } else { on.then_some(theme.accent) };
                column([picture, text(&*name).font(12.0, 400).line(16.0)]).align(Side::Center).gap(8.0).pad(Edges::css(13.0, 8.0, 10.0, 8.0)).round(16.0).fill(fill).with(edge, |node, color| node.edge(2.0, color))
                    .id(id).ring(Ring::Off).click(Msg::Select(agent.id.clone())).when(!on, Node::skip).tip(&*name).role(Role::Item(on), &*name)
            }).collect();
            all.push(bits::grid(room, 92.0, 8.0, false, false, tiles).role(Role::None, "Agent"));
            let mut acts = row([bits::button(cx, "wybierz plik", pick("Wybierz plik", "Choose a file"), Tone::Quiet, Some(Msg::Pick)).opacity(faint)]).gap(8.0);
            if self.chosen.as_ref().is_some_and(|id| self.own.contains(id)) {
                acts = acts.kid(bits::button(cx, "usuń obrazek", pick("Usuń ten obrazek", "Remove this picture"), Tone::Quiet, Some(Msg::Back)));
            }
            all.push(acts);
        }
        if let Some(folder) = &self.folder {
            let about = match folder {
                None => pick("Każdy agent dostanie z niego swój, także nowy", "Every agent gets its own from it, new ones too").into(),
                Some(Folder { name, count: 0, .. }) => say!("{name}: nie ma tam teraz obrazków PNG", "{name}: there are no PNG pictures there now"),
                Some(Folder { name, count: 1, .. }) => say!("{name}, obrazki: 1", "{name}, 1 picture"),
                Some(Folder { name, count, .. }) => say!("{name}, obrazki: {count}", "{name}, {count} pictures"),
            };
            let mut both = row([]).gap(8.0);
            if folder.is_some() {
                both = both.kid(bits::button(cx, "bez folderu", pick("Nie używaj", "Stop using"), Tone::Quiet, Some(Msg::Drop)));
            } else if cx.focused("bez folderu") {
                cx.focus("wybierz folder");
            }
            let words = if folder.is_some() { pick("Zmień", "Change") } else { pick("Wybierz folder", "Choose a folder") };
            both = both.kid(bits::button(cx, "wybierz folder", words, Tone::Quiet, Some(Msg::Choose)).opacity(faint));
            let panel = bits::panel(cx, vec![line("obrazki z folderu", FOLDER, pick("Obrazki z folderu", "Pictures from a folder"), about).control(both)]);
            all.push(panel.with(folder.as_ref(), |node, folder| node.tip(&*folder.path)));
        }
        all.push(small(pick(
            "OpenBot nie podaje, jak wyglądają jego agenci. Folder da obrazek każdemu, także nowym: plik nazwany jak agent trafi do niego, a pozostali dostaną po jednym, zawsze tym samym. Jednego agenta zmienisz tutaj: zrób zrzut postaci w OpenBocie (Win+Shift+S), wybierz agenta i naciśnij Ctrl+V. Jednolite tło zniknie samo.",
            "OpenBot does not say what its agents look like. A folder gives everyone a picture, new agents too: a file named after an agent goes to that agent, and each of the others gets one that stays the same. To change a single agent, take a screenshot of the character in OpenBot (Win+Shift+S), select the agent here and press Ctrl+V. A plain background goes away by itself.",
        ), 0.0));
        column(all).gap(10.0)
    }
}
