//! Zgody człowieka: jednorazowe ponowienie, gdy w czasie pytania zamknęło się menu, zgoda na zdalny
//! komputer i podpowiedzi klawiszy na wstążce.

use super::{
    guard::{name_of, without_clock, Focus},
    items::shortened,
    Engine,
};
use crate::{
    keys::{Chord, Key},
    link::{Done, Halt, Link, Weight},
    risk,
    view::{clip, is_control, Node},
    window,
};
use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::HWND,
    UI::{
        Accessibility::IUIAutomationElement,
        Input::KeyboardAndMouse::{VK_ESCAPE, VK_F10, VK_MENU},
    },
};

/// Tyle czasu ma model na ponowne otwarcie menu po zgodzie.
const REPEAT: Duration = Duration::from_secs(30);
/// Silnik nie wie, kiedy kończy się zadanie, więc zgoda na zdalny komputer wygasa bez użycia.
const REMOTE_IDLE: Duration = Duration::from_secs(600);

/// Zgoda na pozycję menu: to samo pytanie, to samo okno, te same zaznaczone pozycje i to samo miejsce,
/// na którym otwarto menu.
pub(super) struct Promise {
    question: String,
    weight: Weight,
    window: isize,
    selection: Vec<String>,
    /// `None` tylko w testach.
    on: Option<IUIAutomationElement>,
    at: Instant,
}

impl Promise {
    fn matches(&self, now: &Promise) -> bool {
        self.question == now.question
            && self.weight == now.weight
            && self.window == now.window
            && self.selection == now.selection
            && now.at.saturating_duration_since(self.at) <= REPEAT
    }
}

impl Engine {
    /// Pyta człowieka. `menu` = pytanie dotyczy pozycji menu, które zaraz zniknie, bo człowiek kliknie
    /// w okno Dockyard; zgoda na nie jest ważna jeszcze raz, przez chwilę.
    pub(super) fn agree(&self, mut question: String, weight: Weight, menu: bool, link: &Link) -> Done<()> {
        let old = self.promise.take();
        self.agreed.take();
        let opened = if menu { self.opened_on() } else { None };
        if let Some((_, name)) = &opened {
            question += &words::say!(" Menu otwarto na „{}”.", " The menu was opened on “{}”.", clip(name, 80));
        }
        // Bez miejsca, na którym otwarto menu, nie wiadomo, czego dotyczy powtórka, więc zapytamy znowu.
        let mut now = opened.and_then(|(on, _)| self.promise_for(&question, weight, on));
        let same = |old: &Promise, now: &Promise| {
            old.matches(now) && old.on.as_ref().zip(now.on.as_ref()).is_some_and(|(a, b)| self.reader.same(a, b))
        };
        if old.zip(now.as_ref()).is_some_and(|(old, now)| same(&old, now)) {
            return Ok(());
        }
        link.confirm(question, weight)?;
        if let Some(now) = &mut now {
            now.at = Instant::now();
        }
        self.agreed.replace(now);
        Ok(())
    }

    fn promise_for(&self, question: &str, weight: Weight, on: IUIAutomationElement) -> Option<Promise> {
        // Samo menu bywa osobnym oknem, a po ponownym otwarciu ma już inny numer.
        let windows = self.window.iter().chain(self.earlier.iter().rev()).map(|id| window::hwnd(*id));
        let base = windows.into_iter().find(|h| window::class_name(*h) != "#32768").map(window::main_owner)?;
        let selection = self.chosen(base, true)?.into_iter().map(|(name, _)| name).collect();
        let question = question.to_owned();
        Some(Promise { question, weight, window: window::id(base), selection, on: Some(on), at: Instant::now() })
    }

    /// Człowiek się zgodził, ale menu w tym czasie zniknęło: zgoda czeka na ponowienie kroku.
    pub(super) fn menu_closed(&self) -> Halt {
        self.promise.replace(self.agreed.take());
        // Powtórka musi zacząć się od otwarcia menu, bo mogło je tymczasem otworzyć co innego.
        self.opener.take();
        let once = if self.promise.borrow().is_some() { "they will not be asked twice" } else { "they will be asked once more" };
        format!(
            "the menu closed while the user was answering. The user agreed: open the same menu again and repeat this step now; \
             {once}"
        )
        .into()
    }

    /// Zapamiętuje element, na którym krok może zaraz otworzyć menu. Pozycja otwartego już menu niczego
    /// nie zmienia, chyba że to pasek menu.
    pub(super) fn opens_on(&self, element: &IUIAutomationElement, node: &Node) {
        let inside = node.role == "menuitem" && self.reader.parent(element).is_none_or(|(_, up)| up.role != "menubar");
        if !inside {
            self.opener.replace(Some((element.clone(), node.clone())));
        }
    }

    /// Element, na którym otwarto menu, z nazwą dla człowieka: wiersz listy, folder w drzewie albo przycisk.
    pub(super) fn opened_on(&self) -> Option<(IUIAutomationElement, String)> {
        let (element, node) = self.opener.borrow().clone()?;
        let named = |(element, node): (IUIAutomationElement, Node)| (element, name_of(&node));
        let thing = self.listed_at(&element, &node).map(named).or_else(|| {
            let mut at = Some((element, node));
            for _ in 0..4 {
                let (element, node) = at?;
                if is_control(node.role) || !name_of(&node).is_empty() {
                    return Some(named((element, node)));
                }
                at = self.reader.parent(&element);
            }
            None
        });
        thing.filter(|(_, name)| !name.is_empty())
    }

    // --- Zdalne komputery ---

    pub(super) fn is_remote(&self, hwnd: HWND) -> bool {
        risk::is_remote(&window::program(hwnd), &window::title(hwnd), &window::class_name(hwnd))
    }

    /// Za obrazem zdalnego pulpitu nie widać przycisków ani plików, więc pytamy raz o cały komputer.
    pub(super) fn admit_remote(&self, hwnd: HWND, link: &Link) -> Done<()> {
        if !self.is_remote(hwnd) {
            return Ok(());
        }
        // Ten sam program potrafi w tym samym oknie połączyć się z innym komputerem; zdradza to tytuł.
        let computer = (window::id(hwnd), window::pid(hwnd), without_clock(&window::title(hwnd)));
        let mut remotes = self.remotes.borrow_mut();
        remotes.retain(|(_, used)| used.elapsed() < REMOTE_IDLE);
        if let Some(known) = remotes.iter_mut().find(|known| known.0 == computer) {
            known.1 = Instant::now();
            return Ok(());
        }
        link.confirm(words::say!("Pozwolić sterować zdalnym komputerem „{}”?", "Let the assistant control the remote computer “{}”?", self.place(hwnd)), Weight::Serious)?;
        remotes.push((computer, Instant::now()));
        Ok(())
    }

    // --- Wstążka ---

    /// Pyta o cały ciąg klawiszy ze wstążki, zanim padnie pierwszy: pytanie w środku zamknęłoby
    /// podpowiedzi i dalsze litery trafiłyby do dokumentu. Zwraca liczbę zatwierdzonych klawiszy.
    pub(super) fn ribbon_question(&self, all: &[&Chord], i: usize, focus: &Focus, link: &Link) -> Done<usize> {
        let sequence = ribbon_sequence(all, i).filter(|_| !focus.is_menu() && window::has_ribbon(focus.window));
        let Some(names) = sequence else { return Ok(0) };
        let sequence = names.join(" ");
        let place = self.place(focus.window);
        let keys = shortened(&sequence, 120);
        let question = words::say!(
            "Nacisnąć „{keys}” w oknie „{place}”? To skrót ze wstążki i nie widać, jakie polecenie wybierze.",
            "Press “{keys}” in the window “{place}”? It is a shortcut from the ribbon, and you cannot see which command it will choose."
        );
        self.agree(question, Weight::Serious, false, link)?;
        Ok(names.len())
    }

    /// Zapamiętuje, czy klawisz otworzył albo zamknął podpowiedzi na wstążce.
    pub(super) fn track_tips(&self, chord: &Chord, hwnd: HWND) {
        let id = window::id(hwnd);
        if opens_tips(chord) {
            self.tips.set(window::has_ribbon(hwnd).then_some((id, chord.letter().is_some())));
        } else if chord.is(VK_ESCAPE) {
            // Esc cofa podpowiedzi o jeden poziom, a dopiero z pierwszego je zamyka.
            self.tips.set(self.tips.get().filter(|(_, used)| *used).map(|(id, _)| (id, false)));
        } else if chord.letter().is_some() {
            self.tips.set(self.tips.get().map(|(id, _)| (id, true)));
        }
    }

    /// Zatwierdzony ciąg się skończył. Jeśli wybrał polecenie, fokus wrócił do dokumentu, a podpowiedzi
    /// zniknęły; jeśli tylko otworzył kolejny poziom, fokus jest nadal na wstążce.
    pub(super) fn ribbon_done(&self, focus: &Focus) {
        const RIBBON: &[&str] =
            &["button", "splitbutton", "tab", "tabs", "menuitem", "menu", "combo", "checkbox", "toolbar", "headeritem"];
        if !focus.is_menu() && !RIBBON.contains(&focus.node.role) {
            self.tips.set(None);
        }
    }

    /// Litera wybrałaby teraz polecenie ze wstążki. Gdy po wybraniu polecenia fokus jest w polu
    /// tekstowym, podpowiedzi już zniknęły i można pisać.
    pub(super) fn check_tips(&self, focus: &Focus) -> Done<()> {
        match self.tips.get() {
            Some((id, used)) if id == window::id(focus.window) && !(used && focus.is_text()) => Err(
                "ribbon key tips are open, so letters would choose commands. Send the whole sequence in one `key` step \
                 (\"alt h b\"), or press \"esc\" first"
                    .into(),
            ),
            _ => Ok(()),
        }
    }
}

/// Alt, F10 albo Alt+litera pokazują podpowiedzi klawiszy.
fn opens_tips(chord: &Chord) -> bool {
    (chord.is(VK_MENU) && chord.mods.is_empty())
        || (chord.is(VK_F10) && chord.mods.is_empty())
        || (chord.has_alt() && chord.letter().is_some())
}

/// Ciąg klawiszy wybierający polecenie ze wstążki, od `i`; `None`, gdy to tylko otwarcie podpowiedzi.
fn ribbon_sequence(all: &[&Chord], i: usize) -> Option<Vec<String>> {
    let first = all.get(i).filter(|chord| opens_tips(chord))?;
    let letters: Vec<String> =
        all[i + 1..].iter().take_while(|c| c.letter().is_some() && !c.has_alt()).map(|c| c.name()).collect();
    // Alt+cyfra od razu uruchamia przycisk z paska szybkiego dostępu.
    let direct = first.has_alt() && matches!(first.key, Key::Code(code) if matches!(code.0, 0x30..=0x39));
    (direct || !letters.is_empty()).then(|| [vec![first.name()], letters].concat())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::parse;

    #[test]
    fn ribbon_sequences_are_shown_whole() {
        let sequence = |keys: &str| {
            let chords = parse(keys).unwrap();
            ribbon_sequence(&chords.iter().collect::<Vec<_>>(), 0).map(|names| names.join(" "))
        };
        assert_eq!(sequence("alt h b enter").as_deref(), Some("Alt H B"));
        assert_eq!(sequence("alt+h d").as_deref(), Some("Alt+H D"));
        assert_eq!(sequence("f10 y 2").as_deref(), Some("F10 Y 2"));
        assert_eq!(sequence("alt+1").as_deref(), Some("Alt+1"));
        // Samo otwarcie karty albo zwykły skrót o nic nie pyta.
        for keys in ["alt", "alt+h", "alt+tab", "alt+f4", "ctrl+b", "a b", "alt esc"] {
            assert_eq!(sequence(keys), None, "{keys}");
        }
    }

    #[test]
    fn agreement_can_be_used_once_for_the_same_thing() {
        let made = |question: &str, selection: &[&str]| Promise {
            question: question.into(),
            weight: Weight::Serious,
            window: 1,
            selection: selection.iter().map(|s| s.to_string()).collect(),
            on: None,
            at: Instant::now(),
        };
        let given = made("Usunąć?", &["a.pdf"]);
        assert!(given.matches(&made("Usunąć?", &["a.pdf"])));
        assert!(!given.matches(&made("Usunąć?", &["b.pdf"])) && !given.matches(&made("Wysłać?", &["a.pdf"])));
        // Zgoda na zwykły krok nie obejmuje tego samego pytania w poważniejszym miejscu.
        assert!(!Promise { weight: Weight::Basic, ..made("Usunąć?", &["a.pdf"]) }.matches(&given));
        let late = Promise { at: Instant::now() + REPEAT + Duration::from_secs(1), ..made("Usunąć?", &["a.pdf"]) };
        assert!(!given.matches(&late));
    }
}
