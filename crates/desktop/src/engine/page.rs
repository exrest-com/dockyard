//! Wczytywanie stron: kiedy stara strona już znikła, a nowa nadaje się do pokazania.

use super::{lines, Engine};
use crate::{
    link::{Done, Link},
    tree::{self, Tree},
    view::{is_page, Node},
    window,
};
use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::HWND,
    UI::Accessibility::{IUIAutomationElement, UIA_LegacyIAccessibleStatePropertyId},
};

/// Tyle dajemy stronie na pierwszą reakcję po Enterze albo kliknięciu linku.
const START: Duration = Duration::from_millis(400);
/// Tyle najwyżej czekamy, aż się wczyta.
const LIMIT: Duration = Duration::from_millis(2_500);

/// Strona sprzed kroku, który mógł z niej wyjść.
pub(super) struct Mark {
    window: isize,
    title: String,
    address: Option<String>,
    at: Instant,
}

impl Mark {
    /// Dla świeżo otwartej strony: każdy stan jest już nowy.
    pub fn nothing(hwnd: HWND) -> Self {
        Mark { window: window::id(hwnd), title: String::new(), address: None, at: Instant::now() }
    }

    fn moved(&self, hwnd: HWND, tree: &Tree) -> bool {
        let address = address(tree);
        window::id(hwnd) != self.window
            || window::title(hwnd) != self.title
            || (self.address.is_some() && address.is_some() && address != self.address)
    }

    /// Czy na ekranie nie ma już starej strony, o ile krok w ogóle z niej wyszedł.
    pub fn is_left(&self, hwnd: HWND, tree: &Tree) -> bool {
        self.moved(hwnd, tree) || self.at.elapsed() > if is_loading(tree) { LIMIT } else { START }
    }
}

impl Engine {
    /// Stan strony przed krokiem; `None` poza przeglądarką.
    pub(super) fn mark(&self) -> Option<Mark> {
        let id = self.window?;
        let hwnd = window::hwnd(id);
        let address = self.address.as_ref().filter(|(window, _)| *window == id).map(|(_, address)| address.clone());
        window::is_browser(hwnd).then(|| Mark { window: id, title: window::title(hwnd), address, at: Instant::now() })
    }

    /// Czeka, aż otwierana strona się wczyta i przestanie zmieniać. `None` poza przeglądarką, a `false`,
    /// gdy żadna strona się nie otwiera.
    pub(super) fn settle_page(&mut self, hwnd: HWND, link: &Link) -> Done<Option<(Tree, bool)>> {
        let mark = self.leaving.take();
        if !window::is_browser(hwnd) {
            return Ok(None);
        }
        let start = Instant::now();
        let mut loading = Loading { expected: mark.is_some(), ..Default::default() };
        loop {
            let tree = self.read(hwnd, false)?;
            let moved = mark.as_ref().is_some_and(|mark| mark.moved(hwnd, &tree));
            let busy = is_loading(&tree) || tree::is_unready(&tree, hwnd);
            match loading.next(start.elapsed(), moved, busy, lines(hwnd, &tree, None, false).len()) {
                Verdict::Wait => link.sleep(Duration::from_millis(60))?,
                Verdict::Ready => return Ok(Some((tree, true))),
                Verdict::Nothing => return Ok(Some((tree, false))),
            }
        }
    }
}

#[derive(Debug, PartialEq)]
enum Verdict {
    Wait,
    Ready,
    Nothing,
}

#[derive(Default)]
struct Loading {
    expected: bool,
    started: bool,
    last: Option<usize>,
}

impl Loading {
    fn next(&mut self, elapsed: Duration, moved: bool, busy: bool, lines: usize) -> Verdict {
        self.started |= moved || busy;
        let steady = self.last.replace(lines).is_some_and(|last| last.abs_diff(lines) * 100 <= last.max(lines) * 3);
        if !self.started {
            return if self.expected && elapsed < START { Verdict::Wait } else { Verdict::Nothing };
        }
        if (!busy && steady && lines > 0) || elapsed >= LIMIT { Verdict::Ready } else { Verdict::Wait }
    }
}

/// Adres głównej strony w oknie.
pub(super) fn address(tree: &Tree) -> Option<String> {
    main_page(&tree.root).and_then(|page| page.value.clone())
}

fn main_page(node: &Node) -> Option<&Node> {
    if is_page(node) { Some(node) } else { node.children.iter().find_map(main_page) }
}

/// Przeglądarka oznacza dokument jako zajęty, dopóki się nie wczyta.
fn is_loading(tree: &Tree) -> bool {
    const BUSY: i32 = 0x800;
    let state = |element: &IUIAutomationElement| {
        let value = unsafe { element.GetCurrentPropertyValue(UIA_LegacyIAccessibleStatePropertyId) }.ok()?;
        i32::try_from(&value).ok()
    };
    main_page(&tree.root).and_then(|page| state(&tree.elements[page.source])).is_some_and(|state| state & BUSY != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(expected: bool, reads: &[(u64, bool, bool, usize)]) -> (Verdict, u64) {
        let mut loading = Loading { expected, ..Default::default() };
        for (ms, moved, busy, lines) in reads {
            let verdict = loading.next(Duration::from_millis(*ms), *moved, *busy, *lines);
            if verdict != Verdict::Wait {
                return (verdict, *ms);
            }
        }
        (Verdict::Wait, 0)
    }

    #[test]
    fn waits_for_the_new_page_and_its_content() {
        let reads = [(0, false, false, 90), (100, true, true, 20), (200, true, false, 60), (300, true, false, 120), (400, true, false, 122)];
        assert_eq!(run(true, &reads), (Verdict::Ready, 400));
    }

    #[test]
    fn does_not_wait_without_a_reason() {
        assert_eq!(run(false, &[(0, false, false, 90)]), (Verdict::Nothing, 0));
        let still = [(0, false, false, 90), (200, false, false, 90), (410, false, false, 90)];
        assert_eq!(run(true, &still), (Verdict::Nothing, 410));
    }

    #[test]
    fn endless_page_is_shown_anyway() {
        let endless = [(0, true, true, 10), (1_000, true, true, 500), (2_500, true, true, 900)];
        assert_eq!(run(true, &endless), (Verdict::Ready, 2_500));
    }
}
