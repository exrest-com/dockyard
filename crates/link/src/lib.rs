//! Wystawia narzędzia agenta przez MCP i podłącza je do Claude.
//!
//! Silnik działa w głównym programie. Klient MCP uruchamia `Dockyard.exe --mcp`, czyli pośrednika
//! (`proxy`), który przekazuje komunikaty nazwanym potokiem (`pipe`) do serwera (`server`).

pub mod connect;
mod pipe;
mod protocol;
mod proxy;
mod server;

pub use protocol::Client;
pub use proxy::{run_proxy, run_proxy_to};
pub use server::{serve, Server};

/// Nazwa potoku, pod którą pośrednik szuka działającego Dockyard.
pub const PIPE: &str = "dockyard-agent";
/// Tą zmienną środowiskową własne okno rozmowy przekazuje pośrednikowi `Server::key`.
pub const KEY_VAR: &str = "DOCKYARD_AGENT_KEY";
