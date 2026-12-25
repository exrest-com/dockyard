//! Fokus, wypełnianie pól i klawisze. Przed każdym klawiszem sprawdzamy, dokąd naprawdę trafi.

use super::{
    act::{enabled, fill, framework, refuse_secret, Live, ACTION_LIMIT},
    effects::is_multiline,
    game::tap,
    guard::{Focus, Gesture, Granted},
    Engine, Front,
};
use crate::{
    input,
    keys::{parse, Chord},
    link::{Apartment, Done, Halt, Link, Shared, Weight},
    risk,
    steps::At,
    window,
};
use std::time::Duration;
use windows::Win32::UI::{
    Input::KeyboardAndMouse::{
        VK_APPS, VK_CONTROL, VK_DOWN, VK_END, VK_F10, VK_HOME, VK_LEFT, VK_LWIN, VK_MENU, VK_RETURN, VK_RIGHT, VK_SHIFT,
        VK_SPACE, VK_TAB, VK_UP,
    },
};

/// Tyle czekamy, aż Tab albo klawisz w menu przeniesie fokus. Zwykle dzieje się to od razu.
const FOCUS_LIMIT: Duration = Duration::from_millis(300);
const ROW_LIMIT: Duration = Duration::from_millis(100);
/// Kawałek tekstu wpisywany między sprawdzeniami, czy wolno pisać dalej.
const CHUNK: usize = 40;

impl Engine {
    /// `ready` = zgoda na kliknięcie tego elementu jest już sprawdzona.
    pub(super) fn focus(&self, live: &Live, ready: bool, link: &Link) -> Done<()> {
        self.to_front(window::hwnd(live.window))?;
        let element = Shared(live.element.clone());
        let _ = link.detached(Apartment::Multi, ACTION_LIMIT, move || unsafe { element.take().SetFocus() }.is_ok())?;
        let focused = || unsafe { live.element.CurrentHasKeyboardFocus() }.is_ok_and(|f| f.as_bool());
        if window::within(Duration::from_millis(300), focused) || self.focus_inside(live) {
            return Ok(());
        }
        self.mouse(&At::Element(live.number), Gesture::Click, ready, link)
    }

    /// Część edytorów oddaje fokus swojemu wnętrzu.
    fn focus_inside(&self, live: &Live) -> bool {
        self.reader.focused().is_some_and(|(focus, _)| self.reader.within(&focus, &live.element))
    }

    pub(super) fn set(&mut self, number: usize, text: &str, enter: bool, link: &Link) -> Done<()> {
        let live = self.live(number)?;
        enabled(&live)?;
        writable(&live)?;
        if !matches!(live.node.role, "edit" | "doc" | "combo" | "spinner" | "slider" | "row" | "group") {
            return Err(Halt::Failed(format!("{} is not a text field", live.name())));
        }
        let field = Focus::on(Some(live.element.clone()), live.node.clone(), window::hwnd(live.window));
        self.refuse_typing(&field, text)?;
        // Strona może nie zauważyć wartości ustawionej wprost i wysłać Enterem puste pole.
        let by_hand = enter && matches!(framework(&live.element).as_str(), "Chrome" | "Gecko");
        if !by_hand && self.fill(&live, text, link)? {
            // Kolejny Enter zatwierdzi właśnie ten tekst.
            self.record(&field, |draft| (draft.text, draft.sure) = (text.to_owned(), true));
            if !enter {
                return Ok(());
            }
            self.focus_field(&live, link)?;
            return self.write("\n", link);
        }
        // Pole nie przyjęło wartości wprost, więc wpisujemy ją jak człowiek.
        let text = if enter { format!("{text}\n") } else { text.to_owned() };
        self.write_over(&self.live(number)?, &text, link)
    }

    fn fill(&self, live: &Live, text: &str, link: &Link) -> Done<bool> {
        let field = Focus::on(Some(live.element.clone()), live.node.clone(), window::hwnd(live.window));
        if text.contains('\n') && self.in_terminal(&field) {
            link.confirm(self.terminal_question(&field, text, link)?, Weight::Serious)?;
        }
        link.touch(live.node.rect);
        // Klasyczne pole łamie wiersz dopiero na parze znaków.
        let classic = framework(&live.element) == "Win32";
        let value = if classic { text.replace('\n', "\r\n") } else { text.to_owned() };
        let element = Shared(live.element.clone());
        let work = move || unsafe { fill(&element.take(), &value) }.is_ok();
        let filled = link.detached(Apartment::Multi, ACTION_LIMIT, work)?;
        Ok(filled != Some(false) && self.holds(live.number, text))
    }

    fn holds(&self, number: usize, text: &str) -> bool {
        let plain = |t: &str| t.replace("\r\n", "\n").replace('\r', "\n");
        let same = |value: String| {
            let numbers = (value.trim().parse::<f64>(), text.trim().replace(',', ".").parse::<f64>());
            plain(&value).trim_end() == plain(text).trim_end() || matches!(numbers, (Ok(a), Ok(b)) if a == b)
        };
        let ready = || self.live(number).is_ok_and(|live| live.node.value.is_some_and(same));
        window::within(Duration::from_millis(150), ready)
    }

    fn focus_field(&self, live: &Live, link: &Link) -> Done<()> {
        self.focus(live, false, link)?;
        if self.focus_inside(live) {
            self.pending.set(None);
            return Ok(());
        }
        Err(Halt::Failed(format!("{} did not take the focus, so nothing was typed", live.name())))
    }

    /// Zastępuje całą zawartość pola prawdziwymi klawiszami.
    fn write_over(&mut self, live: &Live, text: &str, link: &Link) -> Done<()> {
        self.focus_field(live, link)?;
        let field = Focus::on(Some(live.element.clone()), live.node.clone(), window::hwnd(live.window));
        // W terminalu Ctrl+A zaznacza cały ekran albo skacze na początek wiersza.
        if field.is_text() && !self.in_terminal(&field) {
            let empty = text.trim_end_matches('\n').is_empty();
            self.press_keys(&parse(if empty { "ctrl+a delete" } else { "ctrl+a" })?, 1, link)?;
            self.record(&field, |draft| (draft.text, draft.sure) = (String::new(), true));
        }
        self.write(text, link)
    }

    pub(super) fn type_text(&mut self, at: Option<&At>, text: &str, link: &Link) -> Done<()> {
        let Some(At::Element(number)) = at else { return self.write(text, link) };
        let live = self.live(*number)?;
        enabled(&live)?;
        writable(&live)?;
        self.write_over(&live, text, link)
    }

    fn write(&self, text: &str, link: &Link) -> Done<()> {
        let mut focus = self.take_focus()?;
        let mut granted = Granted::default();
        let mut done = 0;
        let writes = !text.starts_with(['\n', '\t']);
        let mut unsure = still_waiting(self.pending.take(), writes, &focus)?;
        focus.unsure = unsure;
        for (i, piece) in pieces(text).into_iter().enumerate() {
            if i > 0 {
                // Tab i Enter mogły przenieść fokus, więc każdy kawałek sprawdzamy w nowym miejscu.
                focus = Focus { unsure, ..self.focus_now()? };
            }
            let line = text[done..].split(['\n', '\t']).next().unwrap_or_default();
            if !line.is_empty() {
                self.refuse_typing(&focus, line)?;
            }
            done += piece.text().len();
            let rest = text.get(done..).unwrap_or_default();
            let game = self.playing(focus.window, link)?;
            if game {
                refuse_secret(&focus.node)?;
            } else if matches!(piece, Piece::Text(_)) {
                self.accepts_text(&focus)?;
            }
            let shortcuts = if game { Vec::new() } else { piece.shortcuts(focus.is_text() && !unsure) };
            for keys in shortcuts {
                self.approve_key(&parse(keys)?[0], &focus, rest, 1, &mut granted, link)?;
            }
            link.check()?;
            if i == 0 && piece != Piece::Enter {
                link.touch(focus.node.rect);
            }
            if piece == Piece::Enter && self.completes_addresses(&focus) {
                // Pasek adresu dopisuje resztę podpowiedzi, a Enter otworzyłby ją zamiast wpisanego adresu.
                self.still_in_front()?;
                input::press(&parse("delete")?[0])?;
            }
            self.still_in_front()?;
            match (game, piece) {
                (true, Piece::Enter) => tap(&parse("enter")?[0], true, link)?,
                (true, Piece::Tab) => tap(&parse("tab")?[0], true, link)?,
                _ => input::write(piece.text())?,
            }
            self.record(&focus, |draft| match piece {
                Piece::Text(text) => draft.text += text,
                Piece::Enter => draft.entered(),
                Piece::Tab => draft.tabbed(),
            });
            if piece == Piece::Tab && !game && self.in_terminal(&focus) {
                // Powłoka coś dopisała, więc dotychczasowa zgoda dotyczy już innego polecenia.
                granted = Granted::default();
            }
            match piece {
                Piece::Text(_) => {}
                Piece::Enter | Piece::Tab => {
                    self.navigates.set(self.navigates.get() || piece == Piece::Enter);
                    link.sleep(Duration::from_millis(25))?;
                }
            }
            unsure = piece == Piece::Tab && !game && self.leaves_field(&focus) && !self.moved(&focus, FOCUS_LIMIT);
        }
        self.pending.set(unsure.then_some(Awaited::Focus));
        self.settle(link)
    }

    /// Tab przeniesie stąd fokus, a nie wstawi znak ani nie dopisze polecenia.
    fn leaves_field(&self, focus: &Focus) -> bool {
        // W oknie dialogowym Tab przechodzi dalej także z pola na wiele wierszy.
        let writes = focus.is_text()
            && !window::is_dialog(focus.window)
            && (focus.node.role == "doc"
                || focus.node.value.as_ref().is_some_and(|v| v.contains(['\n', '\r']))
                || focus.element.as_ref().is_some_and(is_multiline));
        !writes && !self.in_terminal(focus)
    }

    /// Czeka, aż fokus będzie gdzie indziej niż w `before`. Następny klawisz oceniamy na nowym miejscu.
    fn moved(&self, before: &Focus, limit: Duration) -> bool {
        // Błąd to inne okno na wierzchu, czyli też zmiana.
        window::within(limit, || self.focus_now().map_or(true, |now| !self.same_focus(&now, before)))
    }

    pub(super) fn press_keys(&mut self, chords: &[Chord], times: usize, link: &Link) -> Done<()> {
        let mut granted = Granted::default();
        let mut focus = self.take_focus()?;
        // Tyle pierwszych klawiszy obejmuje zgoda na skrót ze wstążki.
        let mut ribbon = 0;
        let all: Vec<&Chord> = chords.iter().cycle().take(chords.len() * times).collect();
        let letter = chords.first().is_some_and(|c| c.letter().is_some() && !c.has(VK_CONTROL) && !c.has_alt());
        let mut unsure = still_waiting(self.pending.take(), letter, &focus)?;
        focus.unsure = unsure;
        for (i, chord) in all.iter().copied().enumerate() {
            link.check()?;
            if i > 0 {
                focus = Focus { unsure, ..self.focus_now()? };
            }
            let (first, same) = repeats(&all, i);
            // Zgoda obejmuje tylko powtórki tego samego klawisza, bo tylko je pokazało pytanie.
            if first {
                granted = Granted::default();
            }
            if chord.writes() || risk::pastes(chord) {
                refuse_secret(&focus.node)?;
            }
            let game = self.playing(focus.window, link)?;
            if !game {
                if i >= ribbon {
                    let agreed = self.ribbon_question(&all, i, &focus, link)?;
                    if agreed > 0 {
                        (ribbon, focus) = (i + agreed, self.take_focus()?);
                    } else if chord.letter().is_some() && !chord.has_alt() {
                        self.check_tips(&focus)?;
                    }
                }
                self.approve_key(chord, &focus, "", same, &mut granted, link)?;
            }
            self.still_in_front()?;
            if let Some(element) = focus.element.as_ref().filter(|_| !focus.is_menu()) {
                self.opens_on(element, &focus.node);
            }
            let before = Front::now();
            tap(chord, game, link)?;
            self.record(&focus, |draft| draft.pressed(chord));
            self.navigates.set(self.navigates.get() || chord.is(VK_RETURN));
            if !game {
                self.track_tips(chord, focus.window);
            }
            let next = all.get(i + 1).copied();
            unsure = false;
            self.pending.set(None);
            match awaited(chord, &focus, next).filter(|_| !game) {
                // Bez tego następny klawisz ocenilibyśmy tak, jakby menu jeszcze nie było.
                Some(Awaited::Menu(time)) => {
                    let opened = self.moved(&focus, time);
                    late_menu(chord, opened || i + 1 < ribbon, next)?;
                    self.pending.set((!opened).then_some(Awaited::Menu(time)));
                }
                Some(Awaited::Focus) if focus.is_menu() || self.leaves_field(&focus) => {
                    unsure = !self.moved(&focus, FOCUS_LIMIT);
                    self.pending.set(unsure.then_some(Awaited::Focus));
                }
                // Strzałka przewija też stronę, więc brak zmiany niczego nie dowodzi.
                Some(Awaited::Row) => drop(self.moved(&focus, ROW_LIMIT)),
                _ => {}
            }
            if ribbon > 0 && i + 1 == ribbon {
                self.moved(&focus, ROW_LIMIT);
                if let Ok(now) = self.focus_now() {
                    self.ribbon_done(&now);
                }
            }
            if chord.is(VK_LWIN) || chord.has(VK_LWIN) {
                self.after_system_key(&before)?;
            }
            link.sleep(Duration::from_millis(12))?;
        }
        self.settle(link)
    }

    /// Menu Start i okna systemowe otwierają się z opóźnieniem, a dalszy tekst ma trafić do nich.
    fn after_system_key(&mut self, before: &Front) -> Done<()> {
        let front = window::foreground();
        window::within(Duration::from_millis(600), || window::foreground() != front || window::focus_is_own());
        if window::focus_is_own() {
            return Err("this shortcut opened a Dockyard window, which cannot be controlled this way; use `open` or `dockyard`".into());
        }
        // To nasz klawisz otworzył to okno, więc bierzemy je także wtedy, gdy należy do powłoki.
        if let Some(opened) = window::foreground().filter(|f| before.front != Some(*f)) {
            self.move_to(opened);
        }
        Ok(())
    }
}

/// Czy klawisz zaczyna nową serię takich samych i ile ich jeszcze z rzędu będzie.
fn repeats(all: &[&Chord], i: usize) -> (bool, usize) {
    let first = i == 0 || all[i - 1] != all[i];
    (first, all[i..].iter().take_while(|next| **next == all[i]).count())
}

/// Co klawisz powinien zmienić, zanim ocenimy następny.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Awaited {
    /// Otworzyć menu.
    Menu(Duration),
    /// Przenieść fokus.
    Focus,
    /// Przejść do innej pozycji listy.
    Row,
}

fn awaited(chord: &Chord, focus: &Focus, next: Option<&Chord>) -> Option<Awaited> {
    if !focus.is_menu() {
        if let Some(time) = opens_menu(chord) {
            return Some(Awaited::Menu(time));
        }
    }
    let plain = [VK_CONTROL, VK_MENU, VK_LWIN].iter().all(|m| !chord.has(*m));
    let steps = [VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_HOME, VK_END].iter().any(|key| chord.is(*key));
    if focus.is_menu() || (chord.is(VK_TAB) && plain) {
        return Some(Awaited::Focus);
    }
    let acts = next.is_some_and(|next| risk::presses(next) || risk::deletes(next));
    (steps && acts && !focus.is_text()).then_some(Awaited::Row)
}

/// Czy pierwszy klawisz kroku trafia w niepewne miejsce, bo poprzedni krok nie doczekał się zmiany.
/// `letter` = litera, która w spóźnionym menu wybrałaby polecenie.
pub(super) fn still_waiting(pending: Option<Awaited>, letter: bool, focus: &Focus) -> Done<bool> {
    match pending {
        Some(Awaited::Menu(_)) if focus.is_menu() => Ok(false),
        Some(Awaited::Menu(_)) if letter && !focus.is_text() => Err(
            "no menu opened after the previous key, so this one was not pressed; look again before you continue".into(),
        ),
        // Alt, który nie otworzył menu, zostawia fokus na miejscu; Tab powinien był go przenieść.
        Some(Awaited::Focus) => Ok(true),
        _ => Ok(false),
    }
}

/// Menu, które się nie otworzyło, mogłoby się otworzyć za chwilę i dostać klawisze ocenione bez niego.
fn late_menu(chord: &Chord, opened: bool, next: Option<&Chord>) -> Done<()> {
    if opened || next.is_none() {
        return Ok(());
    }
    Err(Halt::Failed(format!(
        "no menu opened after \"{}\", so the remaining keys were not pressed; look again and continue in a new step",
        chord.name()
    )))
}

/// Ile czekać na menu, które otworzy klawisz. Alt i F10 często żadnego nie otwierają.
fn opens_menu(chord: &Chord) -> Option<Duration> {
    let alone = chord.mods.is_empty();
    if chord.is(VK_APPS) || (chord.is(VK_F10) && chord.has(VK_SHIFT)) {
        return Some(Duration::from_millis(300));
    }
    let bar = alone && (chord.is(VK_F10) || chord.is(VK_MENU));
    let access = chord.has_alt() && (chord.letter().is_some() || chord.is(VK_SPACE));
    (bar || access).then_some(Duration::from_millis(150))
}

fn writable(live: &Live) -> Done<()> {
    refuse_secret(&live.node)?;
    if live.node.readonly {
        return Err(Halt::Failed(format!("{} is read-only", live.name())));
    }
    Ok(())
}

/// Kawałek wpisywanego tekstu. Tab i Enter idą osobno, bo mogą coś zatwierdzić lub zmienić fokus.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Piece<'a> {
    Text(&'a str),
    Tab,
    Enter,
}

impl<'a> Piece<'a> {
    fn text(self) -> &'a str {
        match self {
            Piece::Text(text) => text,
            Piece::Tab => "\t",
            Piece::Enter => "\n",
        }
    }

    /// Klawisze z tego kawałka, które poza polem tekstowym nie piszą, tylko coś robią.
    fn shortcuts(self, in_text: bool) -> Vec<&'static str> {
        match self {
            Piece::Enter => vec!["enter"],
            Piece::Text(text) if !in_text => {
                [(' ', "space"), ('#', "#")].iter().filter(|(c, _)| text.contains(*c)).map(|(_, keys)| *keys).collect()
            }
            _ => Vec::new(),
        }
    }
}

fn pieces(text: &str) -> Vec<Piece<'_>> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut count = 0;
    for (at, c) in text.char_indices() {
        let key = match c {
            '\t' => Some(Piece::Tab),
            '\n' => Some(Piece::Enter),
            _ => None,
        };
        if (key.is_some() || count == CHUNK) && at > start {
            out.push(Piece::Text(&text[start..at]));
            (start, count) = (at, 0);
        }
        match key {
            Some(key) => {
                out.push(key);
                (start, count) = (at + 1, 0);
            }
            None => count += 1,
        }
    }
    if start < text.len() {
        out.push(Piece::Text(&text[start..]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_consent_covers_only_a_run_of_the_same_key() {
        let runs = |keys: &str| {
            let chords = parse(keys).unwrap();
            let all: Vec<&Chord> = chords.iter().collect();
            (0..all.len()).map(|i| repeats(&all, i)).collect::<Vec<_>>()
        };
        assert_eq!(runs("enter up up enter"), [(true, 1), (true, 2), (false, 1), (true, 1)]);
        assert_eq!(runs("enter ctrl+v enter"), [(true, 1); 3]);
        assert_eq!(runs("delete delete delete"), [(true, 3), (false, 2), (false, 1)]);
    }

    #[test]
    fn the_next_key_waits_for_the_effect_of_the_previous_one() {
        let expects = |keys: &str, role: &'static str| {
            let chords = parse(keys).unwrap();
            let focus = Focus::on(None, crate::view::Node { role, ..Default::default() }, Default::default());
            awaited(&chords[0], &focus, chords.get(1))
        };
        assert!(matches!(expects("alt+f u", "edit"), Some(Awaited::Menu(_))));
        assert!(matches!(expects("apps", "item"), Some(Awaited::Menu(_))));
        for (keys, role) in [("tab enter", "edit"), ("shift+tab space", "button"), ("down enter", "menuitem"), ("u u", "menuitem")] {
            assert_eq!(expects(keys, role), Some(Awaited::Focus), "{keys}");
        }
        assert_eq!(expects("down delete", "item"), Some(Awaited::Row));
        // Na skutek ostatniego klawisza czeka następny krok.
        assert_eq!((expects("tab", "edit"), expects("down", "item")), (Some(Awaited::Focus), None));
        for (keys, role) in [("ctrl+tab enter", "edit"), ("a b", "edit"), ("down down", "item"), ("down enter", "edit")] {
            assert_eq!(expects(keys, role), None, "{keys}");
        }
        // Gdy menu się nie otworzyło, dalsze klawisze nie idą, chyba że to już koniec.
        let chords = parse("alt+f u").unwrap();
        assert!(matches!(late_menu(&chords[0], false, chords.get(1)), Err(Halt::Failed(why)) if why.contains("Alt+F")));
        assert!(late_menu(&chords[0], true, chords.get(1)).is_ok() && late_menu(&chords[0], false, None).is_ok());
        let place = |role| Focus::on(None, crate::view::Node { role, ..Default::default() }, Default::default());
        let menu = Some(Awaited::Menu(Duration::ZERO));
        assert!(still_waiting(menu, true, &place("button")).is_err());
        assert!(matches!(still_waiting(menu, true, &place("edit")), Ok(false)));
        assert!(matches!(still_waiting(menu, true, &place("menuitem")), Ok(false)));
        assert!(matches!(still_waiting(Some(Awaited::Focus), false, &place("button")), Ok(true)));
        assert!(matches!(still_waiting(None, true, &place("button")), Ok(false)));
    }

    #[test]
    fn waits_for_every_key_that_may_open_a_menu() {
        let waits = |keys: &str| opens_menu(&parse(keys).unwrap()[0]).is_some();
        for keys in ["alt", "f10", "shift+f10", "alt+f", "alt+space", "alt+1"] {
            assert!(waits(keys), "{keys}");
        }
        for keys in ["f", "ctrl+f", "alt+tab", "alt+f4", "ctrl+alt+l", "f5"] {
            assert!(!waits(keys), "{keys}");
        }
    }

    #[test]
    fn tab_and_enter_are_separate_pieces() {
        use Piece::*;
        assert_eq!(pieces("tekst\t\n"), [Text("tekst"), Tab, Enter]);
        assert_eq!(pieces("\nżółć\n"), [Enter, Text("żółć"), Enter]);
        assert_eq!(pieces(""), []);
        let long = "ą".repeat(CHUNK * 2 + 3);
        let parts = pieces(&long);
        assert_eq!(parts.len(), 3);
        assert_eq!(parts.iter().map(|p| p.text()).collect::<String>(), long);
        assert_eq!(Text("a b#").shortcuts(false), ["space", "#"]);
        assert!(Text("a b#").shortcuts(true).is_empty() && Enter.shortcuts(true) == ["enter"]);
    }
}
