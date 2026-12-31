//! OpenBot na innym komputerze, w dziale Widgety: adres i klucz wkleja się raz, a potem widać tylko, z czym jest połączenie.
//! Klucz zna wyłącznie src/openbot.rs: stąd wychodzi w prośbie i od razu znika z pola.

use super::{Act, Ask};
use crate::center::{
    bits::{self, line, Sure, Tone},
    desk::Desk,
    follow::Secret,
    pages::small,
    Act as Order,
};
use canvas::{
    field::{Field, Input, Told},
    geom::Edges,
    node::{column, row, Id, Node},
    stage::Cx,
};
use words::{pick, say};

const LINK: &str = r#"<rect x="3" y="3.500" width="14" height="5.500" rx="1.800"/><rect x="3" y="11" width="14" height="5.500" rx="1.800"/><path d="M6 6.250h.1M6 13.750h.1M9 6.250h5M9 13.750h5"/>"#;
/// Tyle miejsca trzeba, żeby oba pola i guzik stały w jednym wierszu.
const LINED: f32 = 470.0;

#[derive(Clone, PartialEq, Debug)]
pub enum Msg {
    Address(Input),
    Key(Input),
    Join,
    Leave,
    Away,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Busy {
    Join,
    Leave,
}

pub struct Server {
    /// `None`: jeszcze nie wiadomo, czy jest połączenie.
    host: Option<Option<String>>,
    /// Czy połączenie pozwala na rozmowy.
    allowed: Option<bool>,
    turn: u32,
    busy: Option<Busy>,
    /// Program już odpowiedział na prośbę, a my czekamy, aż powie, co z niej wyszło.
    done: Option<bool>,
    sure: Sure,
    address: Field,
    key: Field,
    /// Dokąd ma trafić klawiatura, gdy strona się przerysuje.
    owed: bool,
}

impl Default for Server {
    fn default() -> Self {
        Server {
            host: None, allowed: None, turn: 0, busy: None, done: None, sure: Sure::default(), address: Field::new().named("adres serwera").most(500), key: Field::new().secret().named("klucz serwera").most(500), owed: false,
        }
    }
}

fn leave() -> Id {
    "rozłącz serwer".into()
}

impl Server {
    pub fn joined(&self) -> bool {
        matches!(self.host, Some(Some(_)))
    }
    pub fn spot(&self) -> Id {
        "serwer".into()
    }

    pub fn ask(&mut self, desk: &mut Desk) {
        self.turn += 1;
        desk.tell(Order::Widgets(Act::Ask(Ask::Server, self.turn)));
    }
    /// Nikt już nie patrzy, więc klucz nie zostaje w polu.
    pub fn stop(&mut self) {
        self.key.set("");
        self.sure.away();
    }

    pub fn known(&mut self, turn: u32, answer: Result<Option<String>, String>, desk: &mut Desk) {
        if turn != self.turn {
            return;
        }
        if let Ok(host) = answer {
            if self.host.as_ref() != Some(&host) {
                self.allowed = None;
            }
            // Połączenie jest już widoczne i nie czeka na tę odpowiedź. Gdy program jeszcze jej nie zna, przyśle ją zdarzeniem.
            if host.is_some() {
                desk.tell(Order::Widgets(Act::Ask(Ask::Chats, turn)));
            }
            self.host = Some(host);
        }
        if self.done.take().is_some() {
            (self.busy, self.owed) = (None, true);
        }
    }
    /// Zero w `turn` to zdarzenie `openbot-chats`.
    pub fn chats(&mut self, turn: u32, allowed: Option<bool>) {
        if turn == 0 || turn == self.turn && self.allowed.is_none() {
            self.allowed = allowed;
        }
    }
    /// Prośba doszła albo program odmówił; powód stoi już w dopisku.
    pub fn answered(&mut self, good: bool, desk: &mut Desk) {
        if good {
            self.address.set("");
        }
        self.done = Some(good);
        self.ask(desk);
    }

    pub fn away(&mut self, id: Option<Id>) {
        if id != Some(leave()) {
            self.sure.away();
        }
    }

    pub fn update(&mut self, message: Msg, desk: &mut Desk, cx: &mut Cx) {
        // Dopóki trwa sprawdzanie, pól nie da się zmienić, ale klawiatura w nich zostaje.
        let still = |input: &Input| matches!(input, Input::Focus { .. } | Input::Blur);
        match message {
            Msg::Address(input) => {
                if (self.busy.is_none() || still(&input)) && self.address.take(input, cx) == Told::Enter {
                    self.join(desk, cx);
                }
            }
            Msg::Key(input) => {
                if (self.busy.is_none() || still(&input)) && self.key.take(input, cx) == Told::Enter {
                    self.join(desk, cx);
                }
            }
            Msg::Join => self.join(desk, cx),
            Msg::Leave => {
                if self.busy.is_none() && self.sure.press(cx.now) {
                    self.sure.away();
                    self.busy = Some(Busy::Leave);
                    desk.note.clear();
                    desk.tell(Order::Widgets(Act::Disconnect));
                }
            }
            Msg::Away => self.sure.away(),
        }
    }

    fn join(&mut self, desk: &mut Desk, cx: &mut Cx) {
        if self.busy.is_some() {
            return;
        }
        if let Some(empty) = [&self.address, &self.key].into_iter().find(|field| field.text().trim().is_empty()) {
            return empty.focus(cx);
        }
        self.busy = Some(Busy::Join);
        desk.note.clear();
        desk.tell(Order::Widgets(Act::Connect { address: self.address.text().into(), key: Secret(self.key.text().into()) }));
        self.key.set("");
    }

    pub fn node(&mut self, cx: &mut Cx, room: f32, called: bool) -> Node<Msg> {
        let host = self.host.clone();
        let (joined, open) = (self.joined(), host == Some(None));
        if std::mem::take(&mut self.owed) {
            // Guzik, który miał klawiaturę, właśnie zniknął.
            if joined { cx.focus(leave()) } else if self.address.is_empty() { self.address.focus(cx) } else { self.key.focus(cx) }
        }
        let about = match (self.busy, host) {
            (Some(Busy::Leave), _) => pick("Rozłączam…", "Disconnecting…").into(),
            (Some(Busy::Join), _) => pick("Sprawdzam połączenie…", "Checking the connection…").into(),
            (_, None) => String::new(),
            _ if self.sure.asks() => pick("Rozmowy z agentami znikną z Dockyard, a w OpenBocie zostaną. Kliknij jeszcze raz", "The talks with agents leave Dockyard and stay in OpenBot. Click again").into(),
            (_, Some(Some(host))) => say!("Połączono: {host}", "Connected: {host}"),
            (_, Some(None)) => pick("Pokaż na pasku agentów z innego komputera albo z chmury", "Show agents from another computer or the cloud on the bar").into(),
        };
        let faint = if self.busy.is_some() { 0.55 } else { 1.0 };
        let mut head = line(self.spot(), LINK, pick("OpenBot na serwerze", "OpenBot on a server"), about).called(called);
        if joined {
            let words = if self.sure.asks() { pick("Na pewno?", "Are you sure?") } else { pick("Rozłącz", "Disconnect") };
            head = head.control(bits::button(cx, leave(), words, Tone::Quiet, Some(Msg::Leave)).leave(Msg::Away).opacity(faint));
        }
        let (tall, pad) = if bits::mac() { (52.0, Edges::sides(7.0, 14.0)) } else { (64.0, Edges::sides(9.0, 14.0)) };
        let bend = if bits::mac() { 12.0 } else { 16.0 };
        let low = if open { 0.0 } else { bend };
        let head = head.loose(cx, [bend, bend, low, low], tall, pad);
        let form = open.then(|| {
            let (inner, pale) = (room - 59.0, if self.busy.is_some() { 0.6 } else { 1.0 });
            let join = bits::button(cx, "połącz z serwerem", pick("Połącz", "Connect"), Tone::Quiet, Some(Msg::Join)).opacity(faint);
            let lined = inner >= LINED;
            let wide = if lined { 190.0 } else { (inner - 7.0) / 2.0 };
            let address = bits::field(cx, &mut self.address, wide, pick("Adres (URL)", "Address (URL)"), Msg::Address).opacity(pale);
            let key = bits::field(cx, &mut self.key, wide, pick("Klucz (API key)", "API key"), Msg::Key).opacity(pale);
            let form = if lined { row([address.grow(1.0), key.grow(1.0), join]).gap(7.0) } else { column([row([address, key]).gap(7.0), row([join])]).gap(7.0) };
            form.pad(Edges::css(2.0, 14.0, 13.0, 45.0))
        });
        let panel = bits::sheet(vec![column([head]).kids(form)]);
        let mut all = column([panel]).gap(8.0);
        if joined && self.allowed == Some(false) {
            all = all.kid(small(less(), 0.0));
        }
        if open {
            all = all.kid(small(how(), 0.0)).kid(small(risk(), 0.0));
        }
        all
    }
}

fn how() -> &'static str {
    pick(
        "W OpenBocie otwórz ustawienia serwera, dział „MCP access”, i wybierz „New connection”. Zaznacz agentów i uprawnienie „Tasks”. Żeby widzieć tu całe rozmowy, rozwiń „Channels, routines and more” i zaznacz też „Chats”. To, co napiszesz, trafi wtedy do rozmowy z agentem, a że czeka on na Twoją zgodę, zobaczysz tylko w OpenBocie. W „Gdzie działa aplikacja” wybierz „Na innym komputerze lub w chmurze”. Skopiuj adres i klucz, bo klucz widać tylko raz, i wklej je tutaj. Potrzebny jest OpenBot 0.96.6 lub nowszy.",
        "In OpenBot open Server Settings, go to MCP access and select New connection. Select the agents and the Tasks permission. To see whole chats here, open Channels, routines and more and select Chats as well. What you write then goes to the chat with the agent, and only OpenBot shows that the agent waits for your consent. In Where the app runs choose On another computer or in the cloud. Copy the URL and the API key, which is shown only once, and paste them here. It needs OpenBot 0.96.6 or newer.",
    )
}

fn risk() -> &'static str {
    pick(
        "Dockyard pyta nim o listę agentów, a z uprawnieniem „Chats” także o rozmowy z nimi, i wysyła im tylko to, co wpiszesz w okienku. Pobrane rozmowy są tylko w pamięci, nigdy na dysku. Klucz pozwala każdemu zlecać im zadania, a z „Chats” także czytać rozmowy, więc nikomu go nie pokazuj. Leży w Menedżerze poświadczeń Windows, a nie w ustawieniach Dockyard. Pytania i odpowiedzi idą przez serwery OpenBota. Każde pytanie, zwykle jedno na minutę, a przy otwartym okienku i oczekiwaniu na odpowiedź agenta częściej, trafia tam na listę „Recent activity”, a mieści się na niej 200 wpisów.",
        "Dockyard asks for the list of agents with it, and with the Chats permission also for the chats with them, and sends them only what you write in the pop-up. The chats it fetches are only in memory, never on the disk. The key lets anybody give them tasks, and with Chats also read the chats, so show it to nobody. It is kept in Windows Credential Manager, not in the Dockyard settings. Questions and answers pass through OpenBot's servers. Each question, usually one a minute and more often while the pop-up is open or an agent works on your message, is put on the Recent activity list there, which holds 200 entries.",
    )
}

/// Uprawnień połączenia nie da się w OpenBocie zmienić, więc trzeba utworzyć nowe.
fn less() -> &'static str {
    pick(
        "Rozmów z OpenBota nie widać, bo to połączenie nie ma uprawnienia „Chats”. Uprawnień nie da się dodać później, więc utwórz w OpenBocie nowe połączenie: ustawienia serwera, „MCP access”, „New connection”. Zaznacz agentów, „Tasks” i „Chats” (jest pod „Channels, routines and more”), a w „Gdzie działa aplikacja” wybierz „Na innym komputerze lub w chmurze”. Potem kliknij tutaj „Rozłącz” i wklej nowy adres i klucz. Stare połączenie możesz w OpenBocie unieważnić.",
        "The chats from OpenBot are not shown, because this connection does not have the Chats permission. Permissions cannot be added later, so make a new connection in OpenBot: Server Settings, MCP access, New connection. Select the agents, Tasks and Chats (it is under Channels, routines and more), and in Where the app runs choose On another computer or in the cloud. Then click Disconnect here and paste the new URL and key. You can revoke the old connection in OpenBot.",
    )
}
