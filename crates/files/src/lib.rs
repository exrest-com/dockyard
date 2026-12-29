//! Pliki i foldery dla okna „Pliki”. Wszystko, co zmienia dysk, robi za nas Windows (`IFileOperation`), więc pytania
//! o zamianę pliku, postęp i brak uprawnień wyglądają tak, jak człowiek je zna. Usunięcie to zawsze
//! Kosz, a gdy dysk go nie ma, odmawiamy. Na stałe znika tylko to, co już leży w Koszu, i tylko przez `Acts::erase`.
//!
//! Skrzynka nic nie wie o oknach programu. Uchwyt okna (HWND) przychodzi jako `isize` i służy tylko do tego, żeby
//! okienka Windows stanęły nad właściwym oknem.

mod act;
mod bin;
mod clip;
mod com;
mod drag;
mod find;
mod info;
mod judge;
mod list;
mod ops;
mod path;
mod places;
mod shell;
#[cfg(test)]
mod temp;
mod watch;

pub use act::{check_name, Act, Acts, Done, Erased};
pub use clip::{clipboard, copy, Clip};
pub use drag::{drag, Effect};
pub use find::find;
pub use info::{info, text, Info, Text};
pub use judge::{clash, Homes, Is, Refusal, Spot};
pub use list::{list, Crumb, Entry, Listing};
pub use ops::progress;
pub use places::{on_drive, places, Drive, DriveKind, Place, Places};
pub use shell::{follow, folder_of, open_with, properties};
pub use watch::Watch;

/// Miejsca, które nie są folderami na dysku.
pub const RECENT: &str = "recent:";
pub const BIN: &str = "bin:";
pub const COMPUTER: &str = "computer:";

/// Zdanie dla człowieka w języku programu, bez kodów błędów.
pub type Reply<T> = Result<T, String>;
