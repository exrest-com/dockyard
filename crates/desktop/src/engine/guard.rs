//! Pytania o zgodę przed krokami, które coś wysyłają, usuwają albo uruchamiają. Działają na tym, co
//! naprawdę jest na ekranie i pod klawiaturą, a nie na tym, co o kroku myśli model.

use super::{
    act::{handle, refuse_secret, Live},
    effects::is_submit,
    items::{is_row, Row},
    short_title,
    terminal::{is_terminal, run_question},
    Engine,
};
use crate::{
    files,
    input::{self, Button},
    keys::Chord,
    link::{Done, Halt, Link, Weight},
    risk,
    view::{clip, is_page, tidy, Node},
    window,
};
use std::{cell::OnceCell, time::Duration};
use windows::Win32::{
    Foundation::HWND,
    UI::{
        Accessibility::IUIAutomationElement,
        Input::KeyboardAndMouse::{VK_DELETE, VK_F4, VK_MENU, VK_RETURN, VK_SHIFT},
    },
};

/// Element, do którego trafią klawisze, i to, co o nim wiadomo w tej chwili.
#[derive(Clone, Default)]
pub(super) struct Focus {
    pub element: Option<IUIAutomationElement>,
    pub node: Node,
    pub window: HWND,
    /// Otwarte jest klasyczne menu, więc klawisze idą do niego, a nie do elementu.
    pub in_menu: bool,
    /// Fokus jest na liście plików.
    pub on_files: bool,
    /// Fokus jest w drzewie folderów.
    pub on_folders: bool,
    /// Trwa zmiana nazwy pliku.
    pub renames: bool,
    /// Adresy strony i ramek, w których leży element, od najbliższej; `None` poza stroną, a pusta lista,
    /// gdy strona nie podaje adresu.
    pub pages: OnceCell<Option<Vec<String>>>,
    /// Zaznaczone pozycje w oknie; `None`, gdy nie da się ich odczytać.
    pub rows: OnceCell<Option<Vec<Row>>>,
    /// Poprzedni klawisz miał przenieść fokus, ale tego nie widać, więc ten element może być już nieaktualny.
    pub unsure: bool,
}

impl Focus {
    pub fn on(element: Option<IUIAutomationElement>, node: Node, window: HWND) -> Self {
        Focus { element, node, window, ..Default::default() }
    }

    /// Klawisze zmieniają tu tekst, zamiast sterować programem.
    pub fn is_text(&self) -> bool {
        let page = self.node.value.as_ref().is_some_and(|v| v.contains("://"));
        match self.node.role {
            "edit" | "combo" | "spinner" => !self.node.readonly,
            "doc" => !self.node.readonly && !page,
            _ => false,
        }
    }

    pub fn is_menu(&self) -> bool {
        self.in_menu || matches!(self.node.role, "menuitem" | "menu")
    }
}

/// Co ma się stać po naciśnięciu klawisza.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Ask {
    Run,
    Send,
    Delete,
    Press(String),
    Open(String),
    /// Zwykły krok, który łatwo cofnąć; jedyny, o który człowiek może kazać nie pytać.
    Light(String),
}

impl Ask {
    pub fn weight(&self) -> Weight {
        if matches!(self, Ask::Light(_)) { Weight::Basic } else { Weight::Serious }
    }
}

/// Z dwóch powodów do pytania zostawia poważniejszy.
pub(super) fn heavier(a: Option<(Ask, String)>, b: Option<(Ask, String)>) -> Option<(Ask, String)> {
    let light = |found: &Option<(Ask, String)>| found.as_ref().is_none_or(|(ask, _)| ask.weight() == Weight::Basic);
    if light(&a) && !light(&b) { b } else { a.or(b) }
}

pub(super) fn is_serious(found: &Option<(Ask, String)>) -> bool {
    found.as_ref().is_some_and(|(ask, _)| ask.weight() == Weight::Serious)
}

/// Zgody na to, co pokazały już pytania: na wszystkie wiersze jednego tekstu albo na powtórki jednego klawisza.
#[derive(Default)]
pub(super) struct Granted(Vec<(Ask, Focus)>);

/// Sposób użycia myszy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Gesture {
    Click,
    Double,
    Right,
    /// Przytrzymanie przycisku.
    Press(Button, Duration),
    Hover,
    Wheel(i32),
}

impl Gesture {
    pub fn is_click(self) -> bool {
        matches!(self, Gesture::Click | Gesture::Double | Gesture::Right | Gesture::Press(..))
    }

    pub fn is_right(self) -> bool {
        matches!(self, Gesture::Right | Gesture::Press(Button::Right, _))
    }
}

pub(super) fn name_of(node: &Node) -> String {
    tidy(if node.name.trim().is_empty() { &node.hint } else { &node.name })
}

/// Treść wiadomości do pokazania w pytaniu. Koniec zostaje widoczny, bo tam mogłoby się coś schować.
fn brief(text: &str) -> String {
    let line = tidy(&text.trim().replace('\n', " ⏎ "));
    let count = line.chars().count();
    if count <= 220 {
        return line;
    }
    let tail: String = line.chars().skip(count - 80).collect();
    words::say!("{} [pominięto {} znaków] …{tail}", "{} [skipped {} characters] …{tail}", clip(&line, 130), count - 210)
}

/// Same nazwy zaznaczonych pozycji.
fn names(rows: Option<&[Row]>) -> Vec<&str> {
    rows.unwrap_or_default().iter().map(|(name, _)| name.as_str()).collect()
}

/// Tekst bez godzin takich jak „12:03:05”.
pub(super) fn without_clock(text: &str) -> String {
    let clock = |word: &&str| {
        let digits = word.trim_matches(|c: char| !c.is_ascii_digit());
        !digits.contains(':') || digits.chars().any(|c| !c.is_ascii_digit() && !matches!(c, ':' | '.' | ','))
    };
    text.split_whitespace().filter(clock).collect::<Vec<_>>().join(" ")
}

impl Engine {
    /// Pyta człowieka, gdy element robi coś trudnego do cofnięcia. `true` = pytał i dostał zgodę.
    pub(super) fn approve(
        &self,
        verb: &str,
        label: &str,
        item: Option<(&IUIAutomationElement, &Node)>,
        hwnd: HWND,
        link: &Link,
    ) -> Done<bool> {
        let found = self.name_question(verb, label, item, hwnd, link)?;
        let menu = item.is_some_and(|(_, node)| node.role == "menuitem");
        self.agree_if(found, menu, link)
    }

    /// Zadaje pytanie, jeśli jest o co. `true` = człowiek się zgodził.
    fn agree_if(&self, found: Option<(Ask, String)>, menu: bool, link: &Link) -> Done<bool> {
        Ok(found.map(|(ask, question)| self.agree(question, ask.weight(), menu, link)).transpose()?.is_some())
    }

    /// Zgoda na użycie myszy lub akcji elementu.
    pub(super) fn approve_element(&self, live: &Live, gesture: Gesture, link: &Link) -> Done<bool> {
        let asked = self.approve_target(&live.element, &live.node, &live.label, window::hwnd(live.window), gesture, link)?;
        if asked && live.node.role == "menuitem" && self.live(live.number).is_err() {
            return Err(self.menu_closed());
        }
        Ok(asked)
    }

    /// Zgoda na element, który leży pod kursorem w środku wskazanego. O to samo nie pytamy drugi raz.
    pub(super) fn approve_inner(
        &self,
        element: &IUIAutomationElement,
        node: &Node,
        hwnd: HWND,
        gesture: Gesture,
        link: &Link,
    ) -> Done<bool> {
        if gesture.is_right() && is_terminal(hwnd) {
            return Ok(false); // o wklejenie pytaliśmy już przy wskazanym elemencie
        }
        let found = self.click_question(words::pick("Kliknąć", "Click"), element, node, &name_of(node), hwnd, gesture, link)?;
        let new = found.filter(|found| !self.asked.borrow().contains(found));
        self.agree_if(new, node.role == "menuitem", link)
    }

    /// To samo dla punktu ze zrzutu.
    pub(super) fn approve_at(&self, x: i32, y: i32, hwnd: HWND, gesture: Gesture, link: &Link) -> Done<bool> {
        let Some((element, node)) = self.reader.at_point(x, y) else {
            if gesture.is_right() && is_terminal(hwnd) {
                return self.approve_paste(&Focus::on(None, Node::default(), hwnd), link);
            }
            let place = self.place(hwnd);
            self.agree(words::say!("Kliknąć w oknie „{place}”? Nie widać, co leży w tym miejscu.", "Click in the window “{place}”? You cannot see what is in that spot."), Weight::Serious, false, link)?;
            return Ok(true);
        };
        self.approve_target(&element, &node, &name_of(&node), hwnd, gesture, link)
    }

    pub(super) fn approve_target(
        &self,
        element: &IUIAutomationElement,
        node: &Node,
        label: &str,
        hwnd: HWND,
        gesture: Gesture,
        link: &Link,
    ) -> Done<bool> {
        // Prawy przycisk w terminalu wkleja schowek.
        if gesture.is_right() && is_terminal(hwnd) {
            return self.approve_paste(&Focus::on(Some(element.clone()), node.clone(), hwnd), link);
        }
        let found = self.click_question(words::pick("Kliknąć", "Click"), element, node, label, hwnd, gesture, link)?;
        self.asked.borrow_mut().extend(found.clone());
        let asked = self.agree_if(found, node.role == "menuitem", link)?;
        let main = window::main_owner(hwnd);
        if risk::is_paste_command(label) && is_terminal(main) {
            self.record(&Focus::on(None, Node::default(), main), |draft| draft.pasted());
        }
        Ok(asked)
    }

    fn approve_paste(&self, focus: &Focus, link: &Link) -> Done<bool> {
        let question = self.paste_question(focus, link)?;
        let asked = question.map(|question| link.confirm(question, Weight::Serious)).transpose()?.is_some();
        self.record(focus, |draft| draft.pasted());
        Ok(asked)
    }

    /// Dwuklik w pozycję listy, także złożony z dwóch osobnych kliknięć.
    pub(super) fn approve_double(&self, x: i32, y: i32, hwnd: HWND, link: &Link) -> Done<bool> {
        let Some((element, node)) = self.reader.at_point(x, y) else { return Ok(false) };
        let found = self.opening_question(&element, &node, hwnd, link)?;
        self.agree_if(found, false, link)
    }

    /// Pytanie o to, co zrobi kliknięcie elementu albo naciśnięcie go klawiszem.
    #[allow(clippy::too_many_arguments)]
    fn click_question(
        &self,
        verb: &str,
        element: &IUIAutomationElement,
        node: &Node,
        label: &str,
        hwnd: HWND,
        gesture: Gesture,
        link: &Link,
    ) -> Done<Option<(Ask, String)>> {
        let left = matches!(gesture, Gesture::Click | Gesture::Press(Button::Left, _));
        let opens = gesture == Gesture::Double || (left && files::open_with_one_click());
        if gesture == Gesture::Double || (opens && self.in_file_list(element)) {
            let found = self.opening_question(element, node, hwnd, link)?;
            if found.is_some() || self.in_file_list(element) {
                return Ok(found);
            }
        }
        let found = self.name_question(verb, label, Some((element, node)), hwnd, link)?;
        if found.is_some() || crate::view::is_control(node.role) {
            return Ok(found);
        }
        // Napis albo ikona to często wnętrze przycisku i klika się właśnie jego.
        let mut at = self.reader.parent(element);
        for _ in 0..4 {
            let Some((element, node)) = at else { break };
            if crate::view::is_control(node.role) {
                return self.name_question(verb, &name_of(&node), Some((&element, &node)), hwnd, link);
            }
            at = self.reader.parent(&element);
        }
        Ok(None)
    }

    /// Pytanie o element na podstawie jego nazwy i okna, w którym naprawdę leży, a gdy nazwa nic nie mówi,
    /// na podstawie tego, co jest obok.
    pub(super) fn name_question(
        &self,
        verb: &str,
        label: &str,
        item: Option<(&IUIAutomationElement, &Node)>,
        hwnd: HWND,
        link: &Link,
    ) -> Done<Option<(Ask, String)>> {
        let found = self.label_question(verb, label, item, hwnd, link)?;
        Ok(found.or_else(|| self.warned_question(verb, label, item?, hwnd)))
    }

    fn label_question(
        &self,
        verb: &str,
        label: &str,
        item: Option<(&IUIAutomationElement, &Node)>,
        hwnd: HWND,
        link: &Link,
    ) -> Done<Option<(Ask, String)>> {
        if risk::is_payment(label) {
            return Err(Halt::Failed(format!("\"{}\" moves money; {}", clip(label, 60), risk::USER_ONLY)));
        }
        if let Some((element, node)) = item {
            if let Some(found) = self.download_question(element, node, label, hwnd) {
                return Ok(Some(found));
            }
            if risk::is_launcher(&window::program(hwnd)) {
                if let Some(found) = self.result_question(label, node.role, link)? {
                    return Ok(Some(found));
                }
                if risk::is_open_command(label) {
                    return self.chosen_result_question(hwnd, link);
                }
            }
            if let Some(found) = self.power_question(verb, label, (element, node), hwnd) {
                return Ok(Some(found));
            }
        }
        let reply = risk::is_reply(label) && item.is_some_and(|(element, _)| self.has_draft_nearby(element));
        let pastes = risk::is_paste_command(label);
        if !reply && !pastes && !risk::matters(label) {
            return Ok(None);
        }
        // Widok łączy okno z jego menu i dialogami, a pytanie dotyczy tego, w którym jest element.
        let hwnd = item.and_then(|(element, _)| self.window_of(element)).unwrap_or(hwnd);
        let place = self.place(hwnd);
        let consent = risk::is_consent(label);
        if consent && window::is_run_dialog(hwnd) {
            return self.run_dialog_question(hwnd, "").map(|question| Some((Ask::Run, question)));
        }
        let announced = || risk::is_risky(&window::title(hwnd)) || item.is_some_and(|(element, _)| self.announces(element));
        let saving = || item.is_some_and(|(element, _)| self.around_says(element, risk::offers_saving));
        let loses = || risk::is_refusal(label) && saving();
        if reply || risk::is_risky(label) || (consent && announced()) || loses() {
            let question = words::say!("{verb} „{}” w oknie „{place}”?", "{verb} “{}” in the window “{place}”?", clip(label, 80));
            let easy = !reply && item.is_some_and(|item| self.is_easy(label, item, hwnd, link));
            let ask = if easy { Ask::Light(label.to_owned()) } else { Ask::Press(label.to_owned()) };
            return Ok(Some((ask, question)));
        }
        if risk::is_pick_command(label) {
            let found = self.pick_question(label, hwnd, link)?;
            if found.is_some() {
                return Ok(found);
            }
        }
        let main = window::main_owner(hwnd);
        if pastes && is_terminal(main) {
            let focus = Focus::on(item.map(|(element, _)| element.clone()), Node::default(), main);
            return Ok(self.paste_question(&focus, link)?.map(|question| (Ask::Run, question)));
        }
        if pastes {
            return Ok(self.paste_files_question(hwnd));
        }
        let runner = risk::is_runner(label) && item.is_some_and(|(_, node)| node.role == "menuitem");
        if risk::is_open_command(label) || runner { self.command_question(label, hwnd, link) } else { Ok(None) }
    }

    /// Nazwa okna do pytania. Menu nie mają tytułu, więc liczy się okno, z którego wyszły.
    pub(super) fn place(&self, hwnd: HWND) -> String {
        let windows = [Some(hwnd), Some(window::main_owner(hwnd)), self.window.map(window::hwnd)];
        let titles = windows.into_iter().flatten().chain(self.earlier.iter().rev().map(|id| window::hwnd(*id)));
        titles.map(short_title).find(|title| !title.is_empty()).unwrap_or_else(|| window::program(hwnd))
    }

    /// Okno najwyższego poziomu, w którym leży element.
    pub(super) fn window_of(&self, element: &IUIAutomationElement) -> Option<HWND> {
        let mut at = Some(element.clone());
        for _ in 0..12 {
            let element = at?;
            let control = handle(&element);
            if !control.is_invalid() {
                return Some(window::root(control));
            }
            at = self.reader.parent(&element).map(|(parent, _)| parent);
        }
        None
    }

    // --- Klawisze ---

    /// Pyta przed klawiszem, który coś wysyła, usuwa, uruchamia albo naciska ryzykowny przycisk.
    /// `rest` to tekst, który trafi tu zaraz po nim, a `times` to liczba powtórzeń z rzędu.
    pub(super) fn approve_key(
        &self,
        chord: &Chord,
        focus: &Focus,
        rest: &str,
        times: usize,
        granted: &mut Granted,
        link: &Link,
    ) -> Done<()> {
        let covers = |ask: &Ask| granted.0.iter().any(|(given, place)| given == ask && self.same_focus(place, focus));
        // Znak ocenia się jako klawisz, który naprawdę zostanie wciśnięty.
        let real = input::resolve(chord)?;
        let known = covers(&Ask::Run);
        let judge = |focus: &Focus| -> Done<Option<(Ask, String)>> {
            let found = self.key_question(&real, focus, rest, known, link)?;
            if is_serious(&found) || real == *chord {
                return Ok(found);
            }
            Ok(heavier(found, self.key_question(chord, focus, rest, known, link)?))
        };
        let found = judge(focus)?;
        let Some((ask, question)) = found.filter(|(ask, _)| !covers(ask)) else { return Ok(()) };
        // Liczniki w tytule okna, np. „(3) Poczta”, i zegar w wierszu poleceń zmieniają się same.
        let bare = |question: &str, focus: &Focus| without_clock(&question.replace(&self.place(focus.window), ""));
        let shown = bare(&question, focus);
        let more = if times > 1 { words::say!(" Klawisz zostanie naciśnięty {times} razy z rzędu.", " The key will be pressed {times} times in a row.") } else { String::new() };
        self.agree(question + &more, ask.weight(), focus.is_menu(), link)?;
        // Odpowiadając, człowiek przeszedł do okna Dockyard, więc oddajemy fokus i sprawdzamy miejsce.
        let now = Focus { unsure: focus.unsure, ..self.take_focus()? };
        if focus.is_menu() && !now.is_menu() {
            return Err(self.menu_closed());
        }
        if !self.same_focus(&now, focus) {
            return Err("the focus moved while waiting for the user, look again".into());
        }
        // Wiersz terminala albo zaznaczone pliki mogły się tymczasem zmienić.
        let again = judge(&now)?;
        // Pytanie skraca długą listę plików, więc porównujemy wszystkie nazwy.
        let other_files = focus.rows.get().is_some() && names(self.rows_of(focus)) != names(self.rows_of(&now));
        let same = |(now_ask, question): (Ask, String)| now_ask.weight() == ask.weight() && bare(&question, &now) == shown;
        if other_files || !again.is_some_and(same) {
            return Err("what this key would do changed while waiting for the user, look again".into());
        }
        granted.0.push((ask, now));
        Ok(())
    }

    pub(super) fn same_focus(&self, a: &Focus, b: &Focus) -> bool {
        let same = match (&a.element, &b.element) {
            (Some(a), Some(b)) => self.reader.same(a, b),
            (None, None) => true,
            _ => false,
        };
        same && a.window == b.window && a.is_menu() == b.is_menu()
    }

    /// `known` = człowiek zatwierdził już całą treść, którą zaraz wykona terminal.
    pub(super) fn key_question(
        &self,
        chord: &Chord,
        focus: &Focus,
        rest: &str,
        known: bool,
        link: &Link,
    ) -> Done<Option<(Ask, String)>> {
        let found = self.key_reason(chord, focus, rest, known, link)?;
        // Gdy nie wiadomo, gdzie jest fokus, nie wiadomo też, czy krok jest zwykły.
        Ok(found.map(|found| match found {
            (Ask::Light(what), question) if focus.unsure => (Ask::Press(what), question),
            found => found,
        }))
    }

    fn key_reason(
        &self,
        chord: &Chord,
        focus: &Focus,
        rest: &str,
        known: bool,
        link: &Link,
    ) -> Done<Option<(Ask, String)>> {
        let hwnd = focus.window;
        let enter = chord.is(VK_RETURN);
        let (runs, pastes) = (risk::runs(chord), risk::pastes(chord));
        if runs && window::is_run_dialog(hwnd) {
            return self.run_dialog_question(hwnd, rest).map(|question| Some((Ask::Run, question)));
        }
        if (runs || pastes || risk::acts_in_terminal(chord)) && self.in_terminal(focus) {
            let question = match (runs, pastes) {
                (true, _) | (_, true) if known => return Ok(None),
                (true, _) => Some(self.terminal_question(focus, rest, link)?),
                (_, true) => self.paste_question(focus, link)?,
                _ => Some(self.shortcut_question(chord, focus, link)?),
            };
            return Ok(question.map(|question| (Ask::Run, question)));
        }
        if (runs || pastes) && self.is_remote(hwnd) {
            // Resztę obejmuje zgoda na cały zdalny komputer.
            let question = match pastes {
                _ if known => None,
                true => self.paste_question(focus, link)?,
                false => self.remote_question(focus, rest)?,
            };
            if question.is_some() {
                return Ok(question.map(|question| (Ask::Run, question)));
            }
        }
        if pastes {
            if let Some(found) = self.paste_files_question(hwnd) {
                return Ok(Some(found));
            }
        }
        let chosen = self.choice_question(chord, focus, link)?;
        if chosen.is_some() {
            return Ok(chosen);
        }
        // Element z fokusem mógł się zmienić po poprzednim klawiszu, a w klasycznym menu nie widać go wcale.
        let presses = risk::presses(chord) || (focus.is_menu() && chord.letter().is_some());
        if focus.unsure && presses && (focus.node.role == "menuitem" || !focus.is_menu()) {
            return Ok(Some(self.blind_question(&chord.name(), focus)));
        }
        let place = self.place(hwnd);
        if chord.is(VK_F4) && chord.has(VK_MENU) && window::is_desktop(hwnd) {
            let question = words::pick("Nacisnąć Alt+F4 na pulpicie? To otwiera zamykanie systemu Windows.", "Press Alt+F4 on the desktop? It opens the Windows shut-down dialog.");
            return Ok(Some((Ask::Press("Alt+F4".into()), question.into())));
        }
        if risk::deletes(chord) && (focus.on_folders || focus.on_files) {
            let forever = chord.is(VK_DELETE) && chord.has(VK_SHIFT);
            return Ok(Some(self.delete_question(forever, focus, link)?));
        }
        let program = window::program(hwnd);
        let messenger = risk::is_messenger(&window::title(hwnd), &program);
        if messenger && risk::deletes_message(chord, &program) && !focus.is_text() {
            return Ok(Some((Ask::Delete, words::say!("Usunąć zaznaczoną wiadomość w oknie „{place}”?", "Delete the selected message in the window “{place}”?"))));
        }
        if chord.is(VK_DELETE) && !focus.is_text() && window::is_browser(hwnd) && self.on_web_list(focus) {
            let name = clip(&name_of(&focus.node), 80);
            let what = if name.is_empty() { words::pick("zaznaczone pozycje", "the selected items").into() } else { words::say!("„{name}”", "“{name}”") };
            return Ok(Some((Ask::Delete, words::say!("Usunąć {what} w oknie „{place}”?", "Delete {what} in the window “{place}”?"))));
        }
        let searches = enter && chord.mods.is_empty() && focus.is_text() && risk::is_search(&focus.node.name);
        if messenger && risk::sends(chord) && !searches && !window::is_file_dialog(hwnd) {
            return Ok(Some((Ask::Send, self.send_question(focus, rest))));
        }
        if focus.on_files && enter && !chord.has(VK_MENU) {
            return self.enter_question(focus, link);
        }
        if !risk::presses(chord) {
            return Ok(None);
        }
        if focus.is_text() || matches!(focus.node.role, "edit" | "doc") {
            return if enter { self.field_question(chord, focus, rest, &program, link) } else { Ok(None) };
        }
        if focus.element.is_none() {
            return Ok(Some(self.blind_question(&chord.name(), focus)));
        }
        if let Some(element) = &focus.element {
            let label = name_of(&focus.node);
            // Alt+Enter pokazuje właściwości pliku.
            let opened = if enter && !chord.has(VK_MENU) { self.opening_question(element, &focus.node, hwnd, link)? } else { None };
            if opened.is_some() {
                return Ok(opened);
            }
            let found = self.click_question(words::pick("Nacisnąć", "Press"), element, &focus.node, &label, hwnd, Gesture::Hover, link)?;
            if found.is_some() {
                return Ok(found);
            }
        }
        if enter { self.dialog_question(focus, link) } else { Ok(None) }
    }

    /// Pozycja listy na stronie, np. plik na Dysku Google.
    fn on_web_list(&self, focus: &Focus) -> bool {
        let item = is_row(&focus.node) || focus.node.role == "treeitem";
        item || self.pages_of(focus).is_some_and(|pages| pages.iter().any(|page| risk::is_cloud_drive(page)))
    }

    /// Enter w polu tekstowym: uruchamia wpisany tekst, wysyła go albo naciska przycisk obok.
    fn field_question(
        &self,
        chord: &Chord,
        focus: &Focus,
        rest: &str,
        program: &str,
        link: &Link,
    ) -> Done<Option<(Ask, String)>> {
        if risk::is_launcher(program) || self.is_address_field(focus) {
            return self.launch_question(focus, rest, link);
        }
        let browser = window::is_browser(focus.window);
        let Some(pages) = self.pages_of(focus) else {
            // Okno wyboru pliku też należy do przeglądarki, ale nie jest paskiem adresu.
            if browser && !window::is_dialog(focus.window) {
                self.refuse_address(focus)?;
                if focus.node.value.is_none() && !self.draft(focus).sure {
                    let place = self.place(focus.window);
                    let question = words::say!("Otworzyć adres wpisany w oknie „{place}”? Nie widać jego treści.", "Open the address typed in the window “{place}”? You cannot see its contents.");
                    return Ok(Some((Ask::Open(question.clone()), question)));
                }
            }
            return self.dialog_question(focus, link);
        };
        if is_submit(chord) {
            return Ok(Some((Ask::Send, self.send_question(focus, rest))));
        }
        if chord.has(VK_SHIFT) || risk::is_search(&focus.node.name) {
            return Ok(None);
        }
        // Bez adresu nie wiadomo, czy to nie portal, na którym Enter publikuje.
        if pages.iter().any(|page| risk::is_social(page)) || (pages.is_empty() && browser) {
            return Ok(Some((Ask::Send, self.send_question(focus, rest))));
        }
        self.form_question(focus, link)
    }

    pub(super) fn send_question(&self, focus: &Focus, rest: &str) -> String {
        let text = self.content(focus) + rest;
        let what = if text.trim().is_empty() { String::new() } else { words::say!(": „{}”", ": “{}”", brief(&text)) };
        words::say!("Nacisnąć Enter w oknie „{}”? To może wysłać wiadomość{what}", "Press Enter in the window “{}”? It may send a message{what}", short_title(focus.window))
    }

    /// Zawartość pola: odczytana z ekranu, a gdy ekran jeszcze nie nadążył, to z pamięci.
    fn content(&self, focus: &Focus) -> String {
        let typed = self.draft(focus).text;
        let value = focus.node.value.clone().filter(|v| focus.is_text() && !v.trim().is_empty());
        value.filter(|v| tidy(v).contains(&tidy(&typed))).unwrap_or(typed)
    }

    fn run_dialog_question(&self, hwnd: HWND, rest: &str) -> Done<String> {
        let command = window::run_command(hwnd);
        run_question(&short_title(hwnd), &format!("{}\n{rest}", command.as_deref().unwrap_or_default()), true)
    }

    /// Pasek adresu przeglądarki przyjmuje tylko strony i zwykłe frazy: `javascript:` wykonałby kod na
    /// stronie, a `file:` mógłby pobrać albo otworzyć program.
    fn refuse_address(&self, focus: &Focus) -> Done<()> {
        let value = focus.node.value.clone().unwrap_or_default();
        match [value, self.draft(focus).text].into_iter().find(|text| risk::leaves_web(text)) {
            Some(text) => Err(not_a_page(&text)),
            None => Ok(()),
        }
    }

    /// To samo już przy wpisywaniu: taki tekst nie powinien nawet czekać w pasku adresu na czyjś Enter.
    pub(super) fn refuse_typing(&self, focus: &Focus, text: &str) -> Done<()> {
        let typed = self.draft(focus).text + text;
        let mut lines = text.lines().chain(typed.lines());
        match lines.find(|line| risk::leaves_web(line)) {
            Some(line) if self.completes_addresses(focus) => Err(not_a_page(line)),
            _ => Ok(()),
        }
    }

    /// Pole przeglądarki poza stroną, czyli pasek adresu. Okno wyboru pliku też należy do przeglądarki.
    pub(super) fn completes_addresses(&self, focus: &Focus) -> bool {
        let dialog = || focus.element.as_ref().and_then(|e| self.window_of(e)).is_some_and(window::is_dialog);
        focus.node.role == "edit" && window::is_browser(focus.window) && self.pages_of(focus).is_none() && !dialog()
    }

    /// Adresy strony i jej ramek, w których leży element z fokusem. Liczy się też strona główna, bo pole
    /// komentarza bywa w ramce z innego adresu.
    pub(super) fn pages_of<'a>(&self, focus: &'a Focus) -> Option<&'a [String]> {
        let find = || {
            let (mut pages, mut inside) = (Vec::new(), false);
            let mut at = match focus.element.as_ref().map(|element| self.reader.above(element)) {
                Some(Ok(parent)) => parent,
                Some(Err(_)) => return Some(Vec::new()),
                None => None,
            };
            for _ in 0..120 {
                let Some((element, node)) = at else { break };
                inside |= node.role == "doc";
                if is_page(&node) {
                    pages.extend(node.value);
                }
                at = match self.reader.above(&element) {
                    Ok(next) => next,
                    // Nie wiadomo, co jest wyżej, więc może to portal: tak jak strona bez adresu.
                    Err(_) => return Some(Vec::new()),
                };
            }
            inside.then_some(pages)
        };
        focus.pages.get_or_init(find).as_deref()
    }

    // --- Fokus ---

    /// Oddaje klawiaturę oknu, nad którym pracujemy, i mówi, co ma w nim fokus.
    pub(super) fn take_focus(&self) -> Done<Focus> {
        let hwnd = self.window.map(window::hwnd).filter(|h| window::is_visible(*h));
        self.to_front(hwnd.ok_or("the window is closed, look again")?)?;
        self.focus_now()
    }

    /// Fokus bez wyciągania okna na wierzch: jeśli człowiek przeszedł gdzie indziej, przestajemy pisać.
    pub(super) fn focus_now(&self) -> Done<Focus> {
        self.still_in_front()?;
        let (element, node) = self.reader.focused().map_or((None, Node::default()), |(e, n)| (Some(e), n));
        Ok(Focus {
            in_menu: window::in_menu(),
            on_files: window::focus_on_files(),
            on_folders: window::in_folder_tree(window::focus_window()),
            renames: window::renames(window::focus_window()),
            ..Focus::on(element, node, window::foreground().unwrap_or_default())
        })
    }

    /// Zwykły tekst nie może trafić w menu ani w przyciski okna z pytaniem, bo litery by je wybrały.
    pub(super) fn accepts_text(&self, focus: &Focus) -> Done<()> {
        refuse_secret(&focus.node)?;
        self.check_tips(focus)?;
        let buttons = window::is_dialog(focus.window) && matches!(focus.node.role, "button" | "splitbutton");
        if focus.is_menu() || buttons {
            return Err("a menu or a question is open, not a text field; use `click` on what you want there".into());
        }
        Ok(())
    }

    /// Ostatnie sprawdzenie tuż przed klawiszem.
    pub(super) fn still_in_front(&self) -> Done<()> {
        if window::focus_is_own() {
            return Err(Halt::Failed(format!("the keyboard focus is in Dockyard, so nothing was typed; {}", window::OWN)));
        }
        if self.window.is_some_and(|w| window::in_front(window::hwnd(w))) {
            return Ok(());
        }
        Err("the user switched to another window, so typing stopped".into())
    }
}

fn not_a_page(text: &str) -> Halt {
    Halt::Failed(format!(
        "\"{}\" is not a web page: the address bar may be used only for http(s) addresses and searches",
        clip(&tidy(text), 60)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn question_shows_both_ends_of_the_command() {
        assert_eq!(brief("dir\ncd ..\n"), "dir ⏎ cd ..");
        let long = format!("echo {} && rm -rf /", "a".repeat(500));
        let shown = brief(&long);
        assert!(shown.starts_with("echo aaa") && shown.ends_with("&& rm -rf /") && shown.chars().count() < 260);
    }

    #[test]
    fn clock_in_the_prompt_does_not_change_the_command() {
        assert_eq!(without_clock("[12:03:05] C:\\> dir"), without_clock("[12:03:09] C:\\> dir"));
        assert_ne!(without_clock("12:03 C:\\> dir"), without_clock("12:03 C:\\> del x"));
        assert_ne!(without_clock("ssh host:22 a"), without_clock("ssh host:23 a"));
    }

    #[test]
    fn page_is_not_a_text_field() {
        let focus = |role, value: &str, readonly| {
            Focus::on(None, Node { role, value: Some(value.into()), readonly, ..Default::default() }, HWND::default())
        };
        assert!(focus("edit", "abc", false).is_text() && focus("doc", "list", false).is_text());
        assert!(!focus("doc", "https://mail.google.com/", false).is_text());
        assert!(!focus("item", "", false).is_text() && !focus("edit", "", true).is_text());
    }
}
