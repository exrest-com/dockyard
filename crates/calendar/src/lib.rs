//! Kalendarz spod adresu iCal: pobranie pliku ([`Link::fetch`]), jego odczytanie ([`Calendar::read`]) i wydarzenia
//! z wybranych dni ([`Calendar::between`]). Drugą drogą jest logowanie do Google ([`google`]). Obie tylko do odczytu.
//!
//! Plik pisze ktoś z zewnątrz, więc nic w nim nie może zatrzymać programu: czego nie rozumiemy, to pomijamy,
//! a liczenie powtórzeń ma z góry ograniczony wysiłek.

mod date;
mod event;
mod file;
pub mod google;
mod line;
mod link;
mod rule;
pub mod secret;
mod web;
mod zone;

pub use date::here;
pub use event::{Calendar, Occurrence};
pub use file::is_meeting;
pub use link::{Kind, Link, Trouble};
