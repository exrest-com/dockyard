//! Okna bez czytelnych elementów, czyli zwykle gry: jedna zgoda na całe okno i obraz zamiast tekstu.
//! Sterujemy nimi tylko zwykłym wejściem i widocznym obrazem; niczego przed nimi nie ukrywamy.

use super::{
    flatten, keyboard::still_waiting, lines, short_title, terminal::is_terminal, Engine,
};
use crate::{
    input::{self, Held},
    keys::{Chord, Key},
    link::{Apartment, Done, Halt, Link, Weight},
    risk,
    shot::{self, Frame},
    view::{is_control, Line},
    window,
};
use agent_api::Image;
use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::HWND,
    UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_DOWN, VK_LEFT, VK_MENU, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_UP},
};

/// Program, który dopiero się rysuje, wygląda jak gra, więc „tak” sprawdzamy po chwili od nowa.
const STILL_GAME: Duration = Duration::from_millis(500);
/// Dłuższy bok obrazu zwracanego po krokach. Mniejszy niż w `screenshot`, bo wraca w każdej rundzie.
const PICTURE_SIDE: i32 = 1024;
const BLACK: &str = "the window gave no picture. It is covered (bring it to the front with `windows`), still loading, \
    or in exclusive full screen, which cannot be captured: then ask the user to switch the game to a window";

impl Engine {
    /// Okno bez czytelnych elementów, które nie jest programem z osobnymi zasadami.
    pub(super) fn is_game(&self, hwnd: HWND) -> bool {
        let id = window::id(hwnd);
        // Okna, w którym model widział elementy, nie czytamy tylko po to, żeby to potwierdzić.
        if self.seen.window == id && !self.seen.items.is_empty() {
            return false;
        }
        let known = self.games.borrow().iter().find(|(window, _)| *window == id).map(|(_, since)| *since);
        match known {
            Some(None) => return false,
            Some(Some(since)) if since.elapsed() < STILL_GAME => return true,
            _ => {}
        }
        let ordinary = window::is_minimized(hwnd)
            || window::is_own(hwnd)
            || window::class_name(hwnd).starts_with("Chrome_WidgetWin")
            || is_terminal(hwnd)
            || risk::never_game(&window::program(hwnd), &window::title(hwnd));
        let blank = match ordinary {
            true => false,
            false => match self.is_blank(hwnd) {
                Some(blank) => blank,
                None => return false, // nie odpowiada; następnym razem spróbujemy znowu
            },
        };
        let mut games = self.games.borrow_mut();
        games.retain(|(window, _)| *window != id);
        games.push((id, blank.then(Instant::now)));
        blank
    }

    fn is_blank(&self, hwnd: HWND) -> Option<bool> {
        let tree = self.reader.window(hwnd, false).ok()?;
        let nodes = flatten(&tree);
        let empty = |l: &Line| l.label.is_empty() && !is_control(nodes[l.source].role);
        Some(lines(hwnd, &tree, None, false).iter().all(empty))
    }

    /// Czy sterujemy grą. Przy pierwszym kroku pyta człowieka, raz na okno, i pamięta aż do jego zamknięcia.
    pub(super) fn playing(&self, hwnd: HWND, link: &Link) -> Done<bool> {
        self.admit_remote(hwnd, link)?;
        if !self.is_game(hwnd) {
            return Ok(false);
        }
        // Numer okna Windows przydziela później innym, więc liczy się razem z procesem.
        let window = (window::id(hwnd), window::pid(hwnd));
        self.allowed.borrow_mut().retain(|(id, pid)| window::pid(window::hwnd(*id)) == *pid);
        if !self.allowed.borrow().contains(&window) {
            let title = Some(short_title(hwnd)).filter(|t| !t.is_empty()).unwrap_or_else(|| window::program(hwnd));
            link.confirm(words::say!("Pozwolić asystentowi sterować grą „{title}”?", "Let the assistant control the game “{title}”?"), Weight::Serious)?;
            self.allowed.borrow_mut().push(window);
        }
        Ok(true)
    }

    /// Trzyma klawisze wciśnięte. Puszcza je od razu, gdy człowiek przerwie albo przejdzie do innego okna.
    pub(super) fn hold(&mut self, keys: &[Key], time: Duration, link: &Link) -> Done<()> {
        let mut focus = self.take_focus()?;
        let game = self.playing(window::foreground().unwrap_or_default(), link)?;
        if game {
            focus = self.take_focus()?;
        }
        let chords = if game { Vec::new() } else { held_chords(keys, focus.is_text() || !is_control(focus.node.role))? };
        if !game {
            let letter = chords.first().is_some_and(|c| c.letter().is_some() && c.mods.is_empty());
            focus.unsure = still_waiting(self.pending.take(), letter, &focus)?;
        }
        let mut ribbon = false;
        for chord in &chords {
            if chord.writes() || risk::pastes(chord) {
                super::act::refuse_secret(&focus.node)?;
            }
            if chord.letter().is_some() && !chord.has_alt() {
                self.check_tips(&focus)?;
            }
            if self.ribbon_question(&[chord], 0, &focus, link)? > 0 {
                ribbon = true;
                focus = self.take_focus()?;
            }
            // Każdy skrót osobno, bo pytanie pokazało tylko jeden.
            self.approve_key(chord, &focus, "", 1, &mut Default::default(), link)?;
            self.record(&focus, |draft| draft.pressed(chord));
            self.track_tips(chord, focus.window);
            if let Some(element) = focus.element.as_ref().filter(|_| !focus.is_menu()) {
                self.opens_on(element, &focus.node);
            }
        }
        link.check()?;
        self.still_in_front()?;
        let held = Held::keys(keys, game)?;
        let end = Instant::now() + time;
        while Instant::now() < end {
            self.still_in_front()?;
            link.sleep(end.saturating_duration_since(Instant::now()).min(Duration::from_millis(10)))?;
        }
        drop(held);
        self.settle(link)?;
        if ribbon {
            if let Ok(now) = self.focus_now() {
                self.ribbon_done(&now);
            }
        }
        Ok(())
    }

    /// Zrzut okna: jego położenie i obraz.
    pub(super) fn capture(&self, hwnd: HWND, side: i32, link: &Link) -> Done<(Frame, Vec<u8>)> {
        // Zawieszony program nie odpowiada na tę prośbę, a my czekalibyśmy bez końca.
        if window::is_hung(hwnd) {
            return Err("the window does not respond, so it cannot be captured".into());
        }
        let (game, id) = (self.is_game(hwnd), window::id(hwnd));
        let work = move || {
            crate::use_real_pixels();
            shot::of_window(window::hwnd(id), side, game)
        };
        let taken = link.detached(Apartment::Multi, Duration::from_secs(4), work)?;
        let (frame, bytes) = taken.ok_or("the window does not respond, so it cannot be captured")??;
        Ok((frame, bytes.ok_or(BLACK)?))
    }

    /// Obraz po krokach zamiast widoku tekstowego. Kłopot ze zrzutem nie może ukryć, że kroki wykonano.
    pub(super) fn picture(&mut self, acted: bool, link: &Link) -> Done<(String, Option<Image>)> {
        let Some(hwnd) = self.working().or_else(window::current) else { return Ok(("(no open windows)".into(), None)) };
        // Gra pokazuje skutek dopiero po klatce lub dwóch.
        link.sleep(Duration::from_millis(50))?;
        let start = Instant::now();
        let (frame, bytes) = match self.capture(hwnd, PICTURE_SIDE, link) {
            Ok(taken) => taken,
            Err(Halt::Stopped) => return Err(Halt::Stopped),
            Err(Halt::Failed(why)) => return Ok((format!("(no picture: {why})"), None)),
        };
        let mut text = format!(
            "Picture of the window now, {}x{} px, taken in {} ms. Use its [x,y] in the next `act`.",
            frame.width,
            frame.height,
            start.elapsed().as_millis()
        );
        let same = self.last_picture.as_ref().is_some_and(|(id, old)| *id == window::id(hwnd) && *old == bytes);
        if acted && same {
            text += " Nothing changed since the last picture. If this repeats, the game ignores simulated input: \
                tell the user, and do not look for a way around it.";
        }
        self.shot = Some(frame);
        self.last_picture = Some((window::id(hwnd), bytes.clone()));
        Ok((text, Some(Image { mime: "image/jpeg", bytes })))
    }
}

/// Skróty, które powstają z trzymanych razem klawiszy, do sprawdzenia zgody poza grami. Liczą się klawisze,
/// które naprawdę zostaną wciśnięte, i to, co trzymają pozostałe, np. Shift potrzebny do `?`.
/// `typing` = spacja pisze albo steruje grą na stronie, zamiast naciskać przycisk.
fn held_chords(keys: &[Key], typing: bool) -> Result<Vec<Chord>, String> {
    let (mods, rest) = input::held_codes(keys)?;
    if rest.is_empty() {
        // Sam Alt otwiera menu albo podpowiedzi na wstążce, a inne modyfikatory nic nie robią.
        let alt = Chord { mods: Vec::new(), key: Key::Code(VK_MENU) };
        return Ok(if mods == [VK_MENU] { vec![alt] } else { Vec::new() });
    }
    // Pierwszy klawisz mógłby zmienić to, na co zadziała drugi, a sprawdzamy oba przed naciśnięciem.
    let arrow = |code: &VIRTUAL_KEY| [VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT].contains(code);
    let plain = |code: &VIRTUAL_KEY| arrow(code) || matches!(code.0, 0x30..=0x5a) || (*code == VK_SPACE && typing);
    let safe = mods.iter().all(|m| *m == VK_SHIFT) && rest.iter().all(plain);
    if rest.len() > 1 && !safe {
        return Err("outside games only letters and arrows can be held together; use `key` for one shortcut after another".into());
    }
    Ok(rest.into_iter().map(|code| Chord { mods: mods.clone(), key: Key::Code(code) }).collect())
}

/// Jak wciskać: w grach dłużej i kodami klawiszy, bo gra zagląda do klawiatury tylko co klatkę.
pub(super) fn tap(chord: &Chord, game: bool, link: &Link) -> Done<()> {
    if game { input::tap(chord, link) } else { Ok(input::press(chord)?) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys;
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_CONTROL;

    #[test]
    fn held_keys_are_checked_like_shortcuts() {
        let try_chords = |text: &str| held_chords(&keys::together(text).unwrap(), false);
        let chords = |text: &str| try_chords(text).unwrap();
        let one = |text: &str| keys::parse(text).unwrap().remove(0);
        for (held, meant) in [("w+shift", "shift+w"), ("u+ctrl", "ctrl+u"), ("alt", "alt"), ("alt+alt", "alt")] {
            assert_eq!(chords(held), [one(meant)], "{held}");
        }
        assert!(risk::sends(&chords("enter")[0]) && !risk::sends(&chords("enter+shift")[0]));
        assert_eq!(chords("w+a").len(), 2);
        // Kolejność klawiszy zmieniłaby skutek następnego.
        for text in ["apps+u", "tab+enter", "alt+f+u", "right+enter", "right+space"] {
            assert!(try_chords(text).is_err(), "{text}");
        }
        assert!(held_chords(&keys::together("right+space").unwrap(), true).is_ok());
        assert!(chords("shift").is_empty());
        assert!(risk::pastes(&chords("v+ctrl")[0]));
        // Podwojony modyfikator to ten sam skrót.
        let doubled = [Key::Code(VK_CONTROL); 2].into_iter().chain(keys::together("d").unwrap());
        assert!(risk::deletes(&held_chords(&doubled.collect::<Vec<_>>(), false).unwrap()[0]));
    }
}
