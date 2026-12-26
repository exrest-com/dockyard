//! Zmiany w repozytoriach z GitHuba. Pytamy przez `gh`, na koncie, na którym jest zalogowane:
//! klucz do konta nigdy nie trafia do nas. Tylko czytamy, niczego na GitHubie nie zmieniamy.

mod account;
mod browse;
mod data;
mod gh;
mod owner;
mod release;
mod time;
mod watch;

pub use account::Login;
pub use browse::{look, Found, Look, State};
pub use data::{Account, Change, Ci, Kind, Pull, Repo, RepoView};
pub use gh::{Ask, Bounds, Gh, Trouble};
pub use owner::{owner_in, pinned, same, visit, Pinned, Pins};
pub use release::{latest, releases, File, Release};
pub use time::now;
pub use watch::{view, Snapshot, Watch};
