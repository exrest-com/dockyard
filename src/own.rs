//! Nasze duże okna, które zachowują się jak okna zwykłych programów: mają ikonę na pasku, nie chowają się same i pamiętają,
//! gdzie stały. Belkę tytułu i jej przyciski rysuje widok.

use crate::{
    center_window,
    config::{Config, Item, Store},
    faces, files, github_window, hide_popup, launchpad,
    win::{self, Frame, Screen},
    Reply,
};
use canvas::{
    geom::Size,
    host::Spec,
    stage::{Cx, Stage as Pane, View},
};
use std::sync::{
    atomic::{AtomicIsize, Ordering::SeqCst},
    Mutex,
};
use tauri::{AppHandle, Manager};
use windows::Win32::Foundation::HWND;
use words::say;

pub struct Own {
    pub label: &'static str,
    /// Tak okno nazywa się na pasku i na półce.
    pub target: &'static str,
    /// Nazwa po polsku i po angielsku.
    names: (&'static str, &'static str),
    icon: &'static [u8],
    size: (f64, f64),
    least: (f64, f64),
    /// Gdzie w ustawieniach jest jego ostatnie miejsce.
    frame: fn(&mut Config) -> &mut Option<Frame>,
    /// Okno (HWND) albo zero.
    window: AtomicIsize,
    /// Drugie szybkie kliknięcie nie może otworzyć drugiego okna.
    turn: Mutex<()>,
}

/// Wszystkie takie okna programu.
pub static ALL: [&Own; 3] = [&github_window::WINDOW, &files::WINDOW, &center_window::WINDOW];

/// Okno, które na pasku i na półce nazywa się `target`.
pub fn named(target: &str) -> Option<&'static Own> {
    ALL.into_iter().find(|own| own.target == target)
}

/// Nasze okno o tym uchwycie.
pub fn behind(hwnd: HWND) -> Option<&'static Own> {
    ALL.into_iter().find(|own| own.is_it(hwnd))
}

pub fn labeled(label: &str) -> Option<&'static Own> {
    ALL.into_iter().find(|own| own.label == label)
}

/// Raz, po pierwszym uruchomieniu wersji, która je ma, stawia ikony Pliki i Launchpad na początku półki.
pub fn put_on_shelf(app: &AppHandle) {
    let store = app.state::<Store>();
    if store.peek(|config| config.own_tiles) {
        return;
    }
    let _ = store.update(place_tiles).inspect_err(|e| eprintln!("półka: {e}"));
}

fn place_tiles(config: &mut Config) {
    let new = [files::WINDOW.item(), launchpad::item()].into_iter().filter(|new| config.items.iter().all(|item| item.target != new.target));
    config.items = new.collect::<Vec<_>>().into_iter().chain(std::mem::take(&mut config.items)).collect();
    config.own_tiles = true;
}

impl Own {
    #[allow(clippy::too_many_arguments)] // wołane tylko przy opisie okna, gdzie każda wartość jest podpisana
    pub const fn new(
        label: &'static str,
        target: &'static str,
        names: (&'static str, &'static str),
        icon: &'static [u8],
        size: (f64, f64),
        least: (f64, f64),
        frame: fn(&mut Config) -> &mut Option<Frame>,
    ) -> Self {
        Self { label, target, names, icon, size, least, frame, window: AtomicIsize::new(0), turn: Mutex::new(()) }
    }

    pub fn name(&self) -> &'static str {
        words::pick(self.names.0, self.names.1)
    }

    pub fn exists(&self) -> bool {
        self.window.load(SeqCst) != 0
    }

    pub fn hwnd(&self) -> HWND {
        HWND(self.window.load(SeqCst) as _)
    }

    fn is_it(&self, hwnd: HWND) -> bool {
        !hwnd.is_invalid() && hwnd == self.hwnd()
    }

    /// Jak okno przedstawia się na pasku.
    pub fn item(&self) -> Item {
        Item { name: self.name().into(), target: self.target.into() }
    }

    pub fn icon(&self) -> Vec<u8> {
        self.icon.to_vec()
    }

    /// Otwiera okno albo wyciąga na wierzch to, które już jest. `before` dowiaduje się, czy już było: pod tą samą blokadą,
    /// więc nic nie zmieni się po drodze. `ready` dostaje świeży widok, zanim ktokolwiek go zobaczy.
    pub fn open<V: View>(&'static self, app: &AppHandle, drops: bool, before: impl FnOnce(bool), view: impl FnOnce() -> V + Send + 'static, ready: impl FnOnce(&mut V, &mut Cx) + Send + 'static) -> Reply<()> {
        let _turn = self.turn.lock().unwrap();
        let screen = win::screen_of(win::front());
        before(self.exists());
        hide_popup(app);
        if self.exists() {
            win::activate(self.hwnd());
            return Ok(());
        }
        let hwnd = self.build(app, drops, screen, view).ok_or_else(|| say!("Nie udało się otworzyć okna {}.", "The {} window could not be opened.", self.name()))?;
        let full = self.kept(app).is_some_and(|frame| frame.maximized);
        self.say(app, ready);
        faces::ask(app, move |host| host.present(self.label, full));
        win::activate(hwnd);
        Ok(())
    }

    /// Okno ukryte, już na swoim miejscu.
    pub fn build<V: View>(&'static self, app: &AppHandle, drops: bool, screen: Option<Screen>, view: impl FnOnce() -> V + Send + 'static) -> Option<HWND> {
        let least = Size { w: self.least.0 as f32, h: self.least.1 as f32 };
        let spec = Spec { quiet: false, top: false, app: Some(least), drops, ..Spec::overlay(self.label, self.name(), win::AWAY) };
        // Zapamiętane jeszcze w wątku okien: widok pyta o dane od razu, a odpowiedź ma już zastać okno.
        let owner = app.clone();
        let hwnd = faces::ask(app, move |host| {
            let hwnd = faces::build(&owner, host, spec, view)?.0 as isize;
            self.window.store(hwnd, SeqCst);
            Some(hwnd)
        })??;
        let hwnd = HWND(hwnd as _);
        if let Some(frame) = self.kept(app).or(screen.map(|screen| self.middle(&screen))) {
            win::set_frame(hwnd, &frame);
        }
        win::set_icon(hwnd, self.icon);
        Some(hwnd)
    }

    /// Mówi coś widokowi otwartego okna.
    pub fn say<V: View>(&self, app: &AppHandle, job: impl FnOnce(&mut V, &mut Cx) + Send + 'static) {
        let label = self.label;
        faces::post(app, move |host| {
            host.with(label, |pane: &mut Pane<V>| job(&mut pane.view, &mut pane.cx));
        });
    }

    /// Zamknięte okno znika naprawdę, razem ze wszystkim, co pamiętało. Następne stanie w tym samym miejscu.
    pub fn close(&self, app: &AppHandle) {
        let _turn = self.turn.lock().unwrap();
        self.remember(app);
        self.window.store(0, SeqCst);
        faces::close(app, self.label);
    }

    fn kept(&self, app: &AppHandle) -> Option<Frame> {
        *(self.frame)(&mut app.state::<Store>().get())
    }

    /// Pierwszy raz okno staje na środku ekranu, na którym człowiek kliknął.
    fn middle(&self, screen: &Screen) -> Frame {
        let work = screen.work;
        let fit = |size: f64, room: i32| ((size * screen.scale).round() as i32).min(room * 94 / 100);
        let (width, height) = (fit(self.size.0, work.right - work.left), fit(self.size.1, work.bottom - work.top));
        let (left, top) = ((work.left + work.right - width) / 2, (work.top + work.bottom - height) / 2);
        Frame { left, top, right: left + width, bottom: top + height, maximized: false }
    }

    /// Następnym razem okno otworzy się tam, gdzie je zamknięto.
    pub fn remember(&self, app: &AppHandle) {
        if !self.exists() {
            return;
        }
        let Some(frame) = win::frame(self.hwnd()) else { return };
        if self.kept(app) != Some(frame) {
            let _ = app.state::<Store>().update(|config| *(self.frame)(config) = Some(frame)).inspect_err(|e| eprintln!("okno {}: {e}", self.label));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell;
    use windows::Win32::Foundation::RECT;

    #[test]
    fn first_window_fits_in_the_middle_of_the_screen() {
        let screen = |right, bottom, scale| Screen { monitor: RECT { left: 0, top: 0, right, bottom }, work: RECT { left: 0, top: 0, right, bottom: bottom - 48 }, scale };
        let frame = github_window::WINDOW.middle(&screen(2560, 1440, 1.0));
        assert_eq!((frame.left, frame.top, frame.right, frame.bottom), (640, 266, 1920, 1126));
        let frame = github_window::WINDOW.middle(&screen(1366, 768, 1.25));
        assert_eq!((frame.right - frame.left, frame.bottom - frame.top), (1284, 676));
        assert!(frame.left > 0 && frame.top > 0);
    }

    #[test]
    fn own_tiles_come_first_and_only_once() {
        let mut config = Config { items: vec![Item { name: "Gra".into(), target: "gra".into() }], ..Config::default() };
        place_tiles(&mut config);
        let targets = |config: &Config| config.items.iter().map(|item| item.target.clone()).collect::<Vec<_>>();
        assert_eq!(targets(&config), ["dockyard:files", launchpad::TARGET, "gra"]);
        place_tiles(&mut config);
        assert_eq!(config.items.len(), 3);
    }

    #[test]
    fn every_window_has_an_icon_and_its_own_names() {
        for (index, own) in ALL.into_iter().enumerate() {
            assert!(shell::window_icon(own.icon).is_some_and(|icon| icon.width() == 256), "{}", own.label);
            assert!(ALL[..index].iter().all(|other| other.label != own.label && other.target != own.target));
            assert_eq!(named(own.target).map(|own| own.label), Some(own.label));
        }
    }
}
