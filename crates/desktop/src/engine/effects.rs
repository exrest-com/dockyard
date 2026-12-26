//! Skutki klawiszy, które działają poza elementem z fokusem: litery i Enter w menu, domyślny przycisk
//! okna dialogowego i wysłanie formularza na stronie.

use super::{
    act::handle,
    guard::{heavier, is_serious, name_of, Ask, Focus},
    Engine,
};
use crate::{
    keys::{Chord, Key},
    link::{Done, Link},
    risk,
    view::{clip, fold, is_page, Node},
    window,
};
use windows::Win32::{
    Foundation::HWND,
    UI::{
        Accessibility::IUIAutomationElement,
        Input::KeyboardAndMouse::{VK_CONTROL, VK_LWIN, VK_MENU, VK_RETURN, VK_SPACE},
    },
};

type Item = (IUIAutomationElement, Node);
type Found = Option<(Ask, String)>;

/// Większe otoczenie to już cała strona, a nie formularz.
const LARGE: usize = 400;

impl Engine {
    /// Pyta o polecenie, które klawisz wybierze w otwartym menu albo w oknie z pytaniem.
    pub(super) fn choice_question(&self, chord: &Chord, focus: &Focus, link: &Link) -> Done<Found> {
        let Some(key) = Choice::of(chord, focus) else { return Ok(None) };
        if key == Choice::Current && focus.node.role == "menuitem" {
            return Ok(None); // element z fokusem i tak zaraz sprawdzimy jak kliknięcie
        }
        let menu = focus.is_menu();
        let Some(items) = (if menu { self.menu_items(focus) } else { self.buttons(focus.window) }) else {
            return Ok(Some(self.blind_question(&chord.name(), focus)));
        };
        let current = items.iter().any(|(_, node)| node.focused || node.selected);
        let mut worst = None;
        for (element, node) in items {
            let name = name_of(&node);
            let fires = match key {
                // W oknie z ostrzeżeniem liczy się każdy przycisk, także „Zatwierdź”.
                _ if node.disabled || (menu && !risk::matters(&name)) => false,
                // Gdy nie widać, co jest podświetlone, każda pozycja może być tą wybraną.
                Choice::Current => node.focused || node.selected || !current,
                Choice::Letter(letter) => risk::may_trigger(&name, &access_key(&element), letter, menu),
            };
            if !fires {
                continue;
            }
            // Litera może trafić w kilka pozycji, więc liczy się najpoważniejsza.
            worst = heavier(worst, self.name_question(words::pick("Nacisnąć", "Press"), &name, Some((&element, &node)), focus.window, link)?);
            if is_serious(&worst) {
                break;
            }
        }
        Ok(worst)
    }

    /// Nieodczytany cel to pytanie, a nie przepuszczenie.
    pub(super) fn blind_question(&self, key: &str, focus: &Focus) -> (Ask, String) {
        let place = self.place(focus.window);
        let question = words::say!("Nacisnąć „{key}” w oknie „{place}”? Nie widać, co to wybierze.", "Press “{key}” in the window “{place}”? You cannot see what it will choose.");
        (Ask::Press(key.to_owned()), question)
    }

    /// Pozycje otwartego menu; `None`, gdy nie da się ich odczytać.
    fn menu_items(&self, focus: &Focus) -> Option<Vec<Item>> {
        if let Some(menu) = focus.element.as_ref().filter(|_| !focus.in_menu).and_then(|e| self.reader.parent(e)) {
            return self.gather(self.reader.inside(&menu.0, true), &["menuitem"]);
        }
        let process = window::pid(focus.window);
        let is_menu = |h: &HWND| window::class_name(*h) == "#32768" && window::pid(*h) == process;
        let menus = window::visible().into_iter().filter(is_menu);
        let items: Option<Vec<_>> = menus.map(|h| self.gather(self.reader.window(h, true), &["menuitem"])).collect();
        items.map(|all| all.concat())
    }

    fn buttons(&self, hwnd: HWND) -> Option<Vec<Item>> {
        if window::is_browser(hwnd) {
            return Some(Vec::new()); // litera z Altem otwiera tu tylko menu przeglądarki
        }
        self.gather(self.reader.window(hwnd, true), &["button", "splitbutton"])
    }

    fn gather(&self, tree: windows::core::Result<crate::tree::Tree>, roles: &[&str]) -> Option<Vec<Item>> {
        let tree = tree.ok()?;
        let nodes = super::flatten(&tree);
        let items = nodes.into_iter().zip(&tree.elements).filter(|(node, _)| roles.contains(&node.role));
        Some(items.map(|(node, element)| (element.clone(), node.clone())).collect())
    }

    /// Enter w oknie dialogowym poza przyciskiem naciska przycisk domyślny.
    pub(super) fn dialog_question(&self, focus: &Focus, link: &Link) -> Done<Found> {
        let hwnd = focus.window;
        if !window::is_dialog(hwnd) || matches!(focus.node.role, "button" | "splitbutton" | "link" | "menuitem") {
            return Ok(None);
        }
        if let Some((element, node)) = window::default_button(hwnd).and_then(|button| self.reader.control(button)) {
            return self.name_question(words::pick("Nacisnąć", "Press"), &name_of(&node), Some((&element, &node)), hwnd, link);
        }
        if window::class_name(hwnd) == "#32770" {
            return Ok(None);
        }
        // Nowsze programy nie mówią, który przycisk jest domyślny.
        let Some(buttons) = self.buttons(hwnd) else { return Ok(Some(self.blind_question("Enter", focus))) };
        let mut worst = None;
        for (element, node) in buttons {
            let name = name_of(&node);
            let telling = risk::is_risky(&name) || risk::is_payment(&name) || risk::is_consent(&name) || !risk::matters(&name);
            if node.disabled || !telling {
                continue;
            }
            worst = heavier(worst, self.name_question(words::pick("Nacisnąć", "Press"), &name, Some((&element, &node)), hwnd, link)?);
            if is_serious(&worst) {
                break;
            }
        }
        Ok(worst)
    }

    /// Enter w polu na stronie może wysłać formularz, czyli nacisnąć jego najbliższy przycisk.
    pub(super) fn form_question(&self, focus: &Focus, link: &Link) -> Done<Found> {
        let Some(field) = &focus.element else { return Ok(None) };
        let sends = || Ok(Some((Ask::Send, self.send_question(focus, ""))));
        let Ok(buttons) = self.form_buttons(field) else { return sends() };
        if is_multiline(field) {
            // Enter pisze tu nową linię albo wysyła, jak na czacie; rozstrzyga przycisk obok.
            return if buttons.iter().any(|name| risk::is_send_button(name)) { sends() } else { Ok(None) };
        }
        for name in buttons {
            let found = self.name_question(words::pick("Nacisnąć Enter, czyli", "Press Enter, which means"), &name, None, focus.window, link)?;
            if found.is_some() {
                return Ok(found);
            }
        }
        Ok(None)
    }

    /// Przyciski formularza, w którym jest pole. Gdy strona nie mówi, gdzie są jego granice, zbieramy je
    /// z całego otoczenia, bo najbliższy przycisk to często tylko „Pokaż hasło” albo „Wyczyść”.
    /// Błąd oznacza, że strona nie odpowiada.
    fn form_buttons(&self, field: &IUIAutomationElement) -> windows::core::Result<Vec<String>> {
        let mut best = Vec::new();
        let mut at = self.reader.parent(field);
        for _ in 0..8 {
            let Some((element, _)) = at.filter(|(_, node)| !is_page(node)) else { break };
            let form = unsafe { element.CurrentAriaRole() }.is_ok_and(|role| role == "form");
            let tree = self.reader.inside(&element, true)?;
            if tree.elements.len() > LARGE && !form {
                break;
            }
            let nodes = super::flatten(&tree);
            let buttons = nodes.into_iter().filter(|n| matches!(n.role, "button" | "splitbutton") && !n.disabled);
            best = buttons.map(name_of).collect();
            let own = handle(&element);
            if form || (!own.is_invalid() && window::root(own) == own) {
                break;
            }
            at = self.reader.parent(&element);
        }
        Ok(best)
    }

    /// Obok przycisku jest już coś napisane, więc „Odpowiedz” to wysłanie, a nie otwarcie pola.
    pub(super) fn has_draft_nearby(&self, element: &IUIAutomationElement) -> bool {
        fn filled(node: &Node) -> bool {
            let field = matches!(node.role, "edit" | "doc") && !node.readonly && !is_page(node) && !risk::is_search(&node.name);
            (field && node.value.as_ref().is_some_and(|v| !v.trim().is_empty())) || node.children.iter().any(filled)
        }
        self.around(element, 5, |root| filled(root).then_some(())).is_none_or(|found| found.is_some())
    }

    /// Czy treść obok przycisku „Tak” zapowiada usunięcie, wysłanie albo uruchomienie czegoś.
    pub(super) fn announces(&self, element: &IUIAutomationElement) -> bool {
        self.around_says(element, risk::warns)
    }

    /// Czy treść okna z pytaniem obok przycisku mówi to, czego szuka `judge`. Treść, której nie da się
    /// odczytać, mogłaby to mówić, więc też „tak”.
    pub(super) fn around_says(&self, element: &IUIAutomationElement, judge: fn(&str) -> bool) -> bool {
        fn texts(node: &Node, out: &mut Vec<String>) {
            if matches!(node.role, "text" | "edit" | "doc" | "group" | "pane" | "window") {
                out.push(node.name.clone());
                out.extend(node.value.clone().filter(|_| node.readonly));
            }
            node.children.iter().for_each(|child| texts(child, out));
        }
        let warns = self.around(element, 5, |root| {
            let mut all = Vec::new();
            texts(root, &mut all);
            // Krótkie podpisy to jeszcze nie treść pytania, więc szukamy szerzej.
            all.iter().any(|t| t.split_whitespace().count() >= 3).then(|| all.iter().any(|t| judge(t)))
        });
        warns.is_none_or(|found| found == Some(true))
    }

    /// Coraz szersze otoczenie elementu, aż `judge` coś w nim znajdzie. Nie wychodzi poza okno ani stronę.
    /// `None` = nie dało się odczytać, `Some(None)` = nic takiego tam nie ma.
    fn around<T>(
        &self,
        element: &IUIAutomationElement,
        levels: usize,
        judge: impl Fn(&Node) -> Option<T>,
    ) -> Option<Option<T>> {
        let mut at = self.reader.above(element).ok()?;
        for _ in 0..levels {
            let Some((element, node)) = at else { break };
            if is_page(&node) {
                break;
            }
            let tree = self.reader.inside(&element, true).ok()?;
            if tree.elements.len() > LARGE {
                break;
            }
            let found = judge(&tree.root);
            let own = handle(&element);
            if found.is_some() || (!own.is_invalid() && window::root(own) == own) {
                return Some(found);
            }
            at = self.reader.above(&element).ok()?;
        }
        Some(None)
    }

    // --- Przyciski, których nazwa nic nie mówi ---

    /// Pytanie o przycisk na podstawie tego, co jest obok: „Zatwierdź” pod ostrzeżeniem, przycisk bez nazwy
    /// albo włączony przełącznik ochrony.
    pub(super) fn warned_question(
        &self,
        verb: &str,
        label: &str,
        (element, node): (&IUIAutomationElement, &Node),
        hwnd: HWND,
    ) -> Found {
        let button = matches!(node.role, "button" | "splitbutton");
        let place = || self.place(self.window_of(element).unwrap_or(hwnd));
        let ask = |question: String| Some((Ask::Press(label.to_owned()), question));
        if node.checked == Some(true) && (button || node.role == "checkbox") && risk::protects(label) {
            return ask(words::say!("Wyłączyć „{}” w oknie „{}”?", "Turn off “{}” in the window “{}”?", clip(label, 80), place()));
        }
        if !button || risk::is_consent(label) {
            return None;
        }
        // Identyfikator z kodu programu to jeszcze nie nazwa.
        if node.name.trim().is_empty() {
            let risky = |text: &str| risk::warns(text) || risk::is_risky(text);
            let question = || words::say!("{verb} przycisk bez nazwy w oknie „{}”? Tekst obok mówi o ryzykownym kroku.", "{verb} an unnamed button in the window “{}”? The text next to it warns about a risky step.", place());
            return self.around_says(element, risky).then(question).and_then(ask);
        }
        let judge = risk::worry_about(label)?;
        if !self.in_question(element) || !self.around_says(element, judge) {
            return None;
        }
        ask(words::say!("{verb} „{}” w oknie „{}”? Okno ostrzega o skutkach.", "{verb} “{}” in the window “{}”? The window warns about the effects.", clip(label, 80), place()))
    }

    /// Element leży w oknie dialogowym programu albo strony, a nie na zwykłym ekranie.
    fn in_question(&self, element: &IUIAutomationElement) -> bool {
        let mut at = Some(element.clone());
        for _ in 0..15 {
            let Some(element) = at else { return false };
            let own = handle(&element);
            if !own.is_invalid() {
                return window::is_dialog(window::root(own));
            }
            let role = unsafe { element.CurrentAriaRole() }.map(|role| role.to_string()).unwrap_or_default();
            if matches!(role.as_str(), "dialog" | "alertdialog") {
                return true;
            }
            at = self.reader.parent(&element).map(|(parent, _)| parent);
        }
        false
    }

    /// Krok z tą etykietą łatwo cofnąć, a miejsce jest zwyczajne. Każda wątpliwość to „nie”.
    pub(super) fn is_easy(&self, label: &str, item: (&IUIAutomationElement, &Node), hwnd: HWND, link: &Link) -> bool {
        let deletes = risk::is_plain_delete(label) && self.bins_files(item.1, hwnd, link);
        (deletes || risk::is_reversible(label)) && self.is_calm(item, hwnd)
    }

    /// „Usuń” z paska albo menu Eksploratora przeniesie zaznaczone pliki do Kosza.
    fn bins_files(&self, node: &Node, hwnd: HWND, link: &Link) -> bool {
        if !window::program(hwnd).eq_ignore_ascii_case("explorer.exe") || window::is_dialog(hwnd) {
            return false;
        }
        let place = match node.role {
            // Menu otwarte na folderze w drzewie dotyczy jego, a nie zaznaczonych plików.
            "menuitem" => {
                let opener = self.opener.borrow().clone();
                let listed = opener.is_some_and(|(element, node)| {
                    self.listed_at(&element, &node).is_some_and(|(row, node)| node.role != "treeitem" && self.in_file_list(&row))
                });
                self.window.map(window::hwnd).map(window::main_owner).filter(|_| listed)
            }
            "button" => Some(window::main_owner(hwnd)),
            _ => None,
        };
        place.is_some_and(|h| self.selected(h).is_some_and(|rows| !rows.is_empty()) && self.recycles(h, link))
    }

    /// Miejsce, w którym nie płaci się, nie loguje, nie zmienia zabezpieczeń ani nie kasuje na zawsze.
    fn is_calm(&self, (element, node): (&IUIAutomationElement, &Node), hwnd: HWND) -> bool {
        let own = self.window_of(element).unwrap_or(hwnd);
        let windows = [own, window::main_owner(own)];
        if windows.iter().any(|h| window::is_elevated(*h) || risk::is_guarded_place(&window::title(*h)) || self.is_remote(*h)) {
            return false;
        }
        let place = Focus::on(Some(element.clone()), node.clone(), own);
        // Strona bez adresu może być każdą stroną.
        let calm = |pages: &[String]| !pages.is_empty() && !pages.iter().any(|page| risk::is_guarded_place(page));
        self.pages_of(&place).is_none_or(calm) && !self.around_says(element, risk::is_final)
    }

    /// Wyłączenie komputera z menu Start albo z menu Win+X.
    pub(super) fn power_question(&self, verb: &str, label: &str, item: (&IUIAutomationElement, &Node), hwnd: HWND) -> Found {
        if !risk::ends_session(label) {
            return None;
        }
        let program = window::program(hwnd).to_lowercase();
        let menu = item.1.role == "menuitem" && matches!(program.as_str(), "explorer.exe" | "shellexperiencehost.exe");
        // „Zamknij” w menu Eksploratora zamyka zwykle okno, chyba że obok jest „Uruchom ponownie”.
        let shuts = || {
            let siblings = self.reader.above(item.0).ok().flatten().and_then(|(menu, _)| self.reader.inside(&menu, true).ok());
            let restarts = |name: &str| matches!(fold(name).trim(), "uruchom ponownie" | "restart");
            siblings.is_none_or(|tree| super::flatten(&tree).iter().any(|n| restarts(&n.name)))
        };
        let power = program == "startmenuexperiencehost.exe" || (menu && (!matches!(fold(label).trim(), "zamknij" | "close") || shuts())); // „zamknij” i „close” to ta sama etykieta w dwóch językach, bez tłumaczenia
        power.then(|| (Ask::Press(label.to_owned()), words::say!("{verb} „{}” w menu zasilania?", "{verb} “{}” in the power menu?", clip(label, 80))))
    }
}

/// Co klawisz wybiera w menu albo oknie z pytaniem.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Choice {
    /// Pozycję podświetloną.
    Current,
    /// Pozycję z tą literą.
    Letter(char),
}

impl Choice {
    fn of(chord: &Chord, focus: &Focus) -> Option<Self> {
        let menu = focus.is_menu();
        let alt = chord.has_alt();
        if (chord.has(VK_CONTROL) && !chord.has(VK_MENU)) || chord.has(VK_LWIN) {
            return None;
        }
        match chord.key {
            Key::Code(VK_RETURN) => return menu.then_some(Choice::Current),
            Key::Code(VK_SPACE) => return (menu && !alt).then_some(Choice::Current),
            _ => {}
        }
        let letter = chord.letter()?;
        // Poza menu sama litera działa tylko w oknie z pytaniem, w którym nie ma gdzie pisać.
        let fires = menu || alt || (window::is_dialog(focus.window) && matches!(focus.node.role, "button" | "splitbutton"));
        fires.then_some(Choice::Letter(letter))
    }
}

/// Podkreślona litera przycisku albo pozycji menu, np. „Alt+u”.
fn access_key(element: &IUIAutomationElement) -> String {
    unsafe { element.CurrentAccessKey() }.map(|key| key.to_string()).unwrap_or_default()
}

/// Pole na wiele wierszy, w którym Enter zwykle pisze nową linię.
pub(super) fn is_multiline(field: &IUIAutomationElement) -> bool {
    if window::has_many_lines(handle(field)) {
        return true;
    }
    unsafe { field.CurrentAriaProperties() }.is_ok_and(|p| p.to_string().contains("multiline=true"))
}

/// Ctrl+Enter na stronie prawie zawsze wysyła.
pub(super) fn is_submit(chord: &Chord) -> bool {
    chord.is(VK_RETURN) && chord.has(VK_CONTROL)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::parse;

    #[test]
    fn letters_choose_only_where_nothing_is_typed() {
        let choice = |keys: &str, focus: &Focus| Choice::of(&parse(keys).unwrap()[0], focus);
        let focus = |role, in_menu| {
            let mut focus = Focus::on(None, Node { role, ..Default::default() }, HWND::default());
            focus.in_menu = in_menu;
            focus
        };
        assert_eq!(choice("u", &focus("menuitem", false)), Some(Choice::Letter('u')));
        assert_eq!(choice("enter", &focus("item", true)), Some(Choice::Current));
        // Klasyczne menu dostaje litery, nawet gdy fokus został w polu tekstowym.
        assert_eq!(choice("t", &focus("edit", true)), Some(Choice::Letter('t')));
        assert_eq!(choice("alt+t", &focus("edit", false)), Some(Choice::Letter('t')));
        for doubled in ["alt+shift+t", "alt+alt+t"] {
            assert_eq!(choice(doubled, &focus("edit", false)), Some(Choice::Letter('t')), "{doubled}");
        }
        assert_eq!(choice("t", &focus("edit", false)), None);
        assert_eq!(choice("ctrl+t", &focus("menuitem", false)), None);
        assert_eq!(choice("enter", &focus("button", false)), None);
    }
}
