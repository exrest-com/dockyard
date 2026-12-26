//! Wybór z list rozwijanych i przewijanie.

use super::{
    act::{enabled, fill, handle, pattern, refuse_secret, Live, Way, ACTION_LIMIT},
    guard::Gesture,
    Engine, Seeing,
};
use crate::{
    classic,
    input::{self, Veil},
    link::{Apartment, Done, Halt, Link, Shared},
    risk,
    steps::At,
    view::{fold, tidy, Node},
    window,
};
use std::time::{Duration, Instant};
use windows::Win32::UI::Accessibility::*;

impl Engine {
    pub(super) fn select(&self, number: usize, option: &str, link: &Link) -> Done<()> {
        let live = self.live(number)?;
        enabled(&live)?;
        refuse_secret(&live.node)?;
        let combo = handle(&live.element);
        let known = classic::combo_options(combo);
        // Pole bez listy przyjęłoby każdy tekst, także hasło.
        let list = live.node.role != "combo" || live.node.expanded.is_some() || known.is_some();
        if matches!(live.node.role, "edit" | "doc") || !list {
            return Err(Halt::Failed(format!("{} has no list to choose from; use \"set\" to write in it", live.name())));
        }
        if self.in_file_list(&live.element) {
            return Err(Halt::Failed("this is a list of files; use \"click\" or \"double\" on the file".into()));
        }
        self.approve(words::pick("Wybrać", "Choose"), option, None, window::hwnd(live.window), link)?;
        link.touch(live.node.rect);
        if let Some((i, name)) = known.as_ref().and_then(|names| pick_option(names, option).map(|i| (i, &names[i]))) {
            self.approve_option(option, name, &live, link)?;
            if classic::choose(combo, i) {
                return self.settle(link);
            }
        }
        let opened = live.node.expanded == Some(false);
        if opened {
            self.use_ways(&live, &[Way::Expand], link)?;
        }
        let start = Instant::now();
        let options = loop {
            let options = self.options(&live);
            if pick_option(&labels(&options), option).is_some() || start.elapsed() > Duration::from_millis(600) {
                break options;
            }
            link.sleep(Duration::from_millis(40))?;
        };
        let chosen = pick_option(&labels(&options), option).map(|i| Live {
            number,
            window: live.window,
            element: options[i].0.clone(),
            node: options[i].1.clone(),
            label: options[i].2.clone(),
        });
        if let Some(item) = &chosen {
            self.approve_option(option, &item.label, item, link)?;
        }
        let picked = match &chosen {
            Some(item) => self.use_ways(item, &[Way::Select, Way::Invoke], link)?,
            None => false,
        };
        if opened {
            self.collapse(&live, link)?;
        }
        // Lista bez dostępnych pozycji potrafi przyjąć samą nazwę.
        let label = chosen.as_ref().map_or(option, |item| &item.label).to_owned();
        let wrong = |node: &Node| node.role == "combo" && node.value.as_ref().is_some_and(|v| tidy(v) != tidy(&label));
        let unset = || self.live(number).is_ok_and(|live| wrong(&live.node));
        let listed = live.node.role == "combo";
        if !picked || !window::within(Duration::from_millis(200), || !unset()) {
            let (element, value) = (Shared(live.element.clone()), label.clone());
            let work = move || unsafe { fill(&element.take(), &value) }.is_ok();
            let filled = if listed { link.detached(Apartment::Multi, ACTION_LIMIT, work)? } else { None };
            if filled != Some(true) || unset() {
                let names: Vec<&str> = options.iter().take(30).map(|(_, _, label)| label.as_str()).collect();
                return Err(Halt::Failed(format!(
                    "could not choose \"{option}\" in {}; options: {}",
                    live.name(),
                    if names.is_empty() { "none visible".into() } else { names.join(", ") }
                )));
            }
        }
        self.settle(link)
    }

    /// Model mógł podać tylko kawałek nazwy, np. „konto” zamiast „Usuń konto”, a pytanie pokazało tylko ten kawałek.
    fn approve_option(&self, asked: &str, name: &str, item: &Live, link: &Link) -> Done<()> {
        if !risk::is_risky(asked) || tidy(asked).to_lowercase() != tidy(name).to_lowercase() {
            self.approve(words::pick("Wybrać", "Choose"), name, Some((&item.element, &item.node)), window::hwnd(item.window), link)?;
        }
        Ok(())
    }

    fn collapse(&self, live: &Live, link: &Link) -> Done<()> {
        let open = self.live(live.number).is_ok_and(|now| now.node.expanded == Some(true));
        if open {
            self.use_ways(live, &[Way::Expand], link)?;
        }
        Ok(())
    }

    /// Pozycje listy: ze środka elementu albo z osobnego okna, w którym się rozwinęła.
    fn options(&self, live: &Live) -> Vec<(IUIAutomationElement, Node, String)> {
        fn gather(node: &Node, tree: &crate::tree::Tree, out: &mut Vec<(IUIAutomationElement, Node, String)>) {
            if matches!(node.role, "item" | "treeitem" | "menuitem" | "radio" | "tab" | "row") {
                let label = if node.name.trim().is_empty() {
                    node.children.iter().map(|c| tidy(&c.name)).collect::<Vec<_>>().join(" ")
                } else {
                    tidy(&node.name)
                };
                out.push((tree.elements[node.source].clone(), node.clone(), label));
            }
            node.children.iter().for_each(|child| gather(child, tree, out));
        }
        let mut out = Vec::new();
        // Najpierw rozwinięte okienko: odczyt samej kontrolki potrafi w tej chwili trwać sekundy.
        for popup in window::popups(window::hwnd(live.window)) {
            if let Ok(tree) = self.reader.window(popup, true) {
                gather(&tree.root, &tree, &mut out);
            }
        }
        if out.is_empty() {
            if let Ok(tree) = self.reader.inside(&live.element, true) {
                tree.root.children.iter().for_each(|child| gather(child, &tree, &mut out));
            }
        }
        out
    }

    pub(super) fn scroll(&self, at: Option<&At>, by: f64, link: &Link) -> Done<Option<String>> {
        let place = at.cloned().or_else(|| self.biggest_scroll_area());
        let start = match &place {
            Some(At::Element(number)) => Some(self.live(*number)?.element),
            _ => None,
        };
        if let Some(area) = start.and_then(|element| self.scroll_area(element)) {
            if let Some(result) = self.scroll_by_pattern(&area, by, link)? {
                return Ok(result);
            }
        }
        // Zwykłe kółko nad elementem albo nad środkiem okna.
        let notches = ((by * 6.0).round() as i32).clamp(-60, 60);
        let notches = if notches == 0 { by.signum() as i32 } else { notches };
        match &place {
            Some(at) => self.mouse(at, Gesture::Wheel(notches), true, link)?,
            None => {
                let hwnd = self.window.map(window::hwnd).ok_or("there is no window to scroll")?;
                self.to_front(hwnd)?;
                let r = window::frame(hwnd);
                let (x, y) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
                let mut veil = Veil::default();
                veil.lift(x, y);
                input::wheel(x, y, notches)?;
                self.settle(link)?;
            }
        }
        Ok(None)
    }

    fn biggest_scroll_area(&self) -> Option<At> {
        let side = |from: i32, to: i32| (to as i64 - from as i64).clamp(0, 100_000);
        let area = |s: &Seeing| side(s.rect[0], s.rect[2]) * side(s.rect[1], s.rect[3]);
        let candidates = self.seen.items.iter().enumerate().filter(|(_, s)| s.scrolls);
        candidates.max_by_key(|(_, s)| area(s)).map(|(i, _)| At::Element(self.seen.first + i))
    }

    /// Najbliższy przewijalny element, licząc od wskazanego w górę drzewa.
    fn scroll_area(&self, element: IUIAutomationElement) -> Option<IUIAutomationElement> {
        let mut at = self.reader.refresh(&element).ok();
        for _ in 0..30 {
            let (element, node) = at?;
            if node.scroll.is_some() {
                return Some(element);
            }
            at = self.reader.parent(&element);
        }
        None
    }

    /// Przewija bez myszy. `None` = program tego nie obsłużył.
    fn scroll_by_pattern(&self, area: &IUIAutomationElement, by: f64, link: &Link) -> Done<Option<Option<String>>> {
        let Ok(scroll) = pattern::<IUIAutomationScrollPattern>(area, UIA_ScrollPatternId) else { return Ok(None) };
        let position = || unsafe { scroll.CurrentVerticalScrollPercent() }.unwrap_or(-1.0);
        let (from, page) = (position(), unsafe { scroll.CurrentVerticalViewSize() }.unwrap_or(0.0));
        if from < 0.0 {
            return Ok(None);
        }
        let to = scrolled(from, page, by);
        if (to - from).abs() < 0.01 {
            let edge = if by > 0.0 { "bottom" } else { "top" };
            return Ok(Some(Some(format!("already at the {edge}"))));
        }
        if unsafe { scroll.SetScrollPercent(UIA_ScrollPatternNoScroll, to) }.is_err() {
            return Ok(None);
        }
        if !window::within(Duration::from_millis(250), || (position() - from).abs() > 0.001) {
            return Ok(None);
        }
        self.settle(link)?;
        Ok(Some(None))
    }
}

/// Nowe położenie po przewinięciu o `by` ekranów. `page` to część treści widoczna naraz, w procentach.
fn scrolled(from: f64, page: f64, by: f64) -> f64 {
    if page <= 0.0 || page >= 100.0 {
        return from;
    }
    // Zostawiamy dziesiątą część poprzedniego ekranu, żeby nie zgubić wątku.
    (from + by * 0.9 * page / (100.0 - page) * 100.0).clamp(0.0, 100.0)
}

fn labels(options: &[(IUIAutomationElement, Node, String)]) -> Vec<String> {
    options.iter().map(|(_, _, label)| label.clone()).collect()
}

/// Pozycja o tej nazwie, potem zaczynająca się od niej, na końcu jedyna, która ją zawiera.
fn pick_option(options: &[String], wanted: &str) -> Option<usize> {
    let wanted = fold(&tidy(wanted));
    let names: Vec<String> = options.iter().map(|label| fold(&tidy(label))).collect();
    let exact = names.iter().position(|n| *n == wanted);
    let single = |test: &dyn Fn(&String) -> bool| {
        let mut found = names.iter().enumerate().filter(|(_, n)| test(n)).map(|(i, _)| i);
        found.next().filter(|_| found.next().is_none())
    };
    exact
        .or_else(|| single(&|n| n.starts_with(&wanted)))
        .or_else(|| single(&|n| n.contains(&wanted)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrolls_by_screens() {
        // Widać czwartą część treści: jeden ekran w dół to 0,9 z 25/75 zakresu.
        assert!((scrolled(0.0, 25.0, 1.0) - 30.0).abs() < 0.001);
        assert_eq!(scrolled(90.0, 25.0, 1.0), 100.0);
        assert_eq!(scrolled(10.0, 25.0, -5.0), 0.0);
        assert_eq!(scrolled(40.0, 100.0, 1.0), 40.0);
    }

    #[test]
    fn picks_options_without_guessing() {
        let options = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let list = options(&["Polska", "Polinezja", "Łotwa"]);
        assert_eq!(pick_option(&list, "polska"), Some(0));
        assert_eq!(pick_option(&list, "lotwa"), Some(2));
        assert_eq!(pick_option(&list, "Pol"), None); // pasują dwie
        assert_eq!(pick_option(&list, "nezja"), Some(1));
    }
}
