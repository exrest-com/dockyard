//! Wygląd okien Dockyard. Każdy moduł to jedno okno albo jego część: stan, który daje program, funkcja układająca z niego elementy
//! i lista rzeczy, o które człowiek może poprosić (`Act`). Nic tu nie zna programu ani systemu, więc wszystko da się obejrzeć na
//! obrazkach (`examples/gallery.rs`) i sprawdzić bez uruchamiania Dockyard.
//!
//! Dane mają te same nazwy pól co dotychczasowe zdarzenia, dlatego większość typów czyta się wprost z JSON-a.

pub mod album;
pub mod assistant;
pub mod bell;
pub mod calendar;
pub mod center;
pub mod choice;
pub mod cutout;
pub mod dock;
pub mod files;
pub mod find;
pub mod format;
pub mod frame;
pub mod github;
pub mod install;
pub mod keys;
pub mod launchpad;
pub mod level;
pub mod life;
pub mod limits;
pub mod look;
pub mod meters;
pub mod music;
pub mod news;
pub mod notices;
pub mod openbot;
pub mod panel;
pub mod picker;
pub mod popup;
pub mod preview;
pub mod quick;
pub mod rail;
pub mod reel;
pub mod search;
pub mod select;
pub mod sign;
pub mod sky;
pub mod start;
pub mod theme;
pub mod time;
pub mod tip;
pub mod touch;
pub mod tray;
pub mod weather;
pub mod wheel;

/// Dokąd widok wysyła prośby. Program podaje funkcję, która je wykonuje, a próby zwykłą listę.
pub type Tell<A> = std::rc::Rc<dyn Fn(A)>;
