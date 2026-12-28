//! Rozmowa na żywo z modelem głosowym OpenAI przez zainstalowany program Codex, na koncie
//! ChatGPT użytkownika i bez klucza API.
//!
//! Dźwięk płynie wprost między stroną (WebRTC) a OpenAI; tędy idzie zestawianie połączenia, treść
//! rozmowy i zadania, które Codex wykonuje narzędziami Dockyard.

mod account;
pub mod limits;
mod live;
mod login;
mod process;
mod prompts;
mod protocol;
mod session;
mod settings;
mod trouble;

pub use account::{account, Account};
pub use live::Live;
pub use login::{sign_in, sign_out, Page};
pub use process::find_codex;
pub use prompts::PLAY;
use serde_json::Value;
use std::path::PathBuf;

pub struct Setup {
    /// `None` = poszukaj samodzielnie, patrz [`find_codex`].
    pub codex: Option<PathBuf>,
    /// Program z serwerem MCP i jego argumenty, zwykle `Dockyard.exe --mcp`.
    pub exe: PathBuf,
    pub mcp_args: Vec<String>,
    /// Trafia do serwera MCP jako `DOCKYARD_AGENT_KEY`; nie widać go w wierszu poleceń.
    pub key: String,
    /// Pusty katalog roboczy.
    pub dir: PathBuf,
    /// Pusty oznacza domyślny.
    pub voice: String,
    /// Zadania, które Dockyard wykonuje sam, patrz [`Own`].
    pub own: Own,
}

/// Dostaje prośbę człowieka, a gdy pomocnik odmówił, nie próbując, albo oddał ją słowem [`PLAY`], także jego
/// odpowiedź. `None` oddaje całość pomocnikowi.
pub type Own = Box<dyn Fn(&str, Option<&str>) -> Option<Claim> + Send + Sync>;

/// Co z prośby Dockyard bierze na siebie, a co zostaje dla pomocnika.
#[derive(Clone, Debug, PartialEq)]
pub struct Claim {
    pub task: String,
    pub rest: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Odpowiedź na ofertę z [`Live::connect`], dla strony.
    Answer { sdp: String },
    /// Słowa człowieka: cała wypowiedź do tej pory; `done`, gdy skończona.
    Heard { text: String, done: bool },
    /// Słowa asystenta, tak samo.
    Said { text: String, done: bool },
    /// Codex wykonuje zlecone zadanie albo właśnie skończył.
    Working(bool),
    /// Nazwa bez przedrostka serwera.
    Tool { name: String, input: Value },
    /// Zadanie, które Dockyard ma wykonać sam, z [`Claim::task`]. O wyniku mówi głosowi [`Live::hint`].
    Own(String),
    /// Koniec rozmowy z powodu kłopotu, opisany dla użytkownika w jego języku. `Closed` już po nim nie przyjdzie.
    Error { message: String, login: bool },
    /// Koniec rozmowy bez kłopotu.
    Closed,
}

type Listener = Box<dyn Fn(Event) + Send + Sync>;
