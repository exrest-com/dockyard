//! Zmiany w repozytoriach z GitHuba. Pytamy przez `gh`, na koncie, na którym jest zalogowane:
//! klucz do konta nigdy nie trafia do nas. Tylko czytamy, niczego na GitHubie nie zmieniamy.

mod browse;
mod data;
mod gh;
mod release;
mod time;
mod watch;

pub use browse::{look, Found, Look, State};
pub use data::{Account, Change, Ci, Kind, Pull, Repo, RepoView};
pub use gh::{Ask, Bounds, Gh, Trouble};
pub use release::{latest, File, Release};
pub use time::now;
pub use watch::{view, Snapshot, Watch};
