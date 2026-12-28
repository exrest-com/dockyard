//! Kalendarz spod adresu iCal: pobranie pliku ([`Link::fetch`]), jego odczytanie ([`Calendar::read`]) i wydarzenia
//! z wybranych dni ([`Calendar::between`]). Tylko do odczytu, bo taki adres niczego więcej nie pozwala.
//!
//! Plik pisze ktoś z zewnątrz, więc nic w nim nie może zatrzymać programu: czego nie rozumiemy, to pomijamy,
//! a liczenie powtórzeń ma z góry ograniczony wysiłek.

mod date;
mod event;
mod file;
mod line;
mod link;
mod rule;
pub mod secret;
mod zone;

pub use event::{Calendar, Occurrence};
pub use file::is_meeting;
pub use link::{Link, Trouble};
