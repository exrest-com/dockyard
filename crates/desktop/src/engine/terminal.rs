//! Terminale i okno „Uruchamianie”: co dokładnie wykona Enter. Pytanie zawsze pokazuje cały wiersz
//! albo mówi wprost, że jego początku nie widać.

use super::{guard::Focus, Engine};
use crate::{
    clipboard,
    keys::{Chord, Key},
    link::{Apartment, Done, Link, Shared},
    risk,
    view::{clip, tidy},
    window,
};
use std::time::Duration;
use windows::Win32::{
    Foundation::HWND,
    UI::{
        Accessibility::{
            IUIAutomationElement, IUIAutomationTextPattern, IUIAutomationTextPattern2, TextPatternRangeEndpoint_End,
            UIA_TextPattern2Id, UIA_TextPatternId,
        },
        Input::KeyboardAndMouse::{VK_RETURN, VK_SHIFT, VK_SPACE, VK_TAB},
    },
};

/// Dłuższego polecenia człowiek i tak by nie przeczytał, a skracać go nie wolno.
const LONGEST: usize = 3_000;

/// Tekst wpisany od ostatniego Entera w jednym polu albo terminalu.
#[derive(Clone, Default)]
pub(super) struct Draft {
    window: isize,
    element: Option<IUIAutomationElement>,
    /// Miejsce, w którym Enter wykonuje polecenie.
    terminal: bool,
    pub text: String,
    /// W wierszu nie ma nic poza `text`.
    pub sure: bool,
}

impl Draft {
    /// Skutek klawisza, który trafił w to miejsce.
    pub fn pressed(&mut self, chord: &Chord) {
        if chord.is(VK_RETURN) && chord.has(VK_SHIFT) && !self.terminal {
            self.text.push('\n');
        } else if risk::runs(chord) {
            self.entered();
        } else if risk::pastes(chord) {
            self.pasted();
        } else {
            match chord.key {
                Key::Code(code) if chord.writes() && matches!(code.0, 0x41..=0x5a) => {
                    let letter = (code.0 as u8 as char).to_ascii_lowercase();
                    self.text.push(if chord.has(VK_SHIFT) { letter.to_ascii_uppercase() } else { letter });
                }
                Key::Code(VK_SPACE) if chord.mods.is_empty() => self.text.push(' '),
                Key::Code(VK_TAB) if chord.mods.is_empty() => self.tabbed(),
                // Strzałki przywołują wcześniejsze polecenia, a inne klawisze zmieniają wiersz po swojemu.
                _ => self.sure = false,
            }
        }
    }

    /// Tab w terminalu dopisuje resztę nazwy, której nie znamy, a gdzie indziej zwykle zmienia pole.
    pub fn tabbed(&mut self) {
        if self.terminal {
            self.text.push('\t');
        }
        self.sure = false;
    }

    pub fn entered(&mut self) {
        self.text.clear();
        self.sure = true;
    }

    /// Po wklejeniu kilku wierszy na Enter czeka już tylko ostatni.
    pub fn pasted(&mut self) {
        let Some(text) = clipboard::text() else { return self.sure = false };
        match text.rsplit_once('\n') {
            Some((_, last)) => self.text = last.to_owned(),
            None => self.text += &text,
        }
    }
}

impl Engine {
    /// To, co wpisaliśmy w tym miejscu od ostatniego Entera.
    pub(super) fn draft(&self, focus: &Focus) -> Draft {
        let found = self.drafts.borrow().iter().position(|d| self.is_here(d, focus));
        found.and_then(|i| self.drafts.borrow().get(i).cloned()).unwrap_or_default()
    }

    /// W oknie terminala jest jeden wiersz, a gdzie indziej każde pole ma swój tekst.
    fn is_here(&self, draft: &Draft, focus: &Focus) -> bool {
        let same = || match (&draft.element, &focus.element) {
            (Some(a), Some(b)) => self.reader.same(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        draft.window == window::id(focus.window) && (is_terminal(focus.window) || same())
    }

    pub(super) fn record(&self, focus: &Focus, change: impl FnOnce(&mut Draft)) {
        let found = self.drafts.borrow().iter().position(|d| self.is_here(d, focus));
        let mut drafts = self.drafts.borrow_mut();
        let at = found.unwrap_or(drafts.len());
        if at == drafts.len() {
            drafts.retain(|d| window::exists(window::hwnd(d.window)));
            let (element, terminal) = (focus.element.clone(), self.in_terminal(focus) || self.is_remote(focus.window));
            drafts.push(Draft { window: window::id(focus.window), element, terminal, ..Default::default() });
        }
        if let Some(draft) = drafts.last_mut().filter(|_| found.is_none()) {
            change(draft);
        } else if let Some(draft) = drafts.get_mut(at) {
            change(draft);
        }
    }

    /// Po kroku myszą nie wiadomo, co czeka w zwykłym polu, a w terminalu mogła się zmienić karta.
    pub(super) fn mouse_used(&self) {
        let mut drafts = self.drafts.borrow_mut();
        drafts.retain(|d| d.terminal);
        drafts.iter_mut().for_each(|d| d.sure = false);
    }

    /// Terminal rozpoznany po oknie albo po miejscu fokusu, bo edytory mają go w swoim wnętrzu.
    pub(super) fn in_terminal(&self, focus: &Focus) -> bool {
        if is_terminal(focus.window) {
            return true;
        }
        let mut at = focus.element.clone().map(|element| (element, focus.node.clone()));
        for _ in 0..6 {
            let Some((element, node)) = at else { break };
            // Tytuł strony albo całego okna niczego jeszcze nie mówi.
            if matches!(node.role, "window" | "doc") {
                break;
            }
            let class = unsafe { element.CurrentClassName() }.map(|c| c.to_string()).unwrap_or_default();
            if risk::is_terminal_field(&node.name, &class) {
                return true;
            }
            at = self.reader.parent(&element);
        }
        // Konsola przeglądarki wykonuje wpisany kod na otwartej stronie.
        (window::is_browser(focus.window) || window::class_name(focus.window).starts_with("Chrome_WidgetWin"))
            && self.pages_of(focus).is_some_and(|pages| pages.iter().any(|page| risk::is_devtools(page)))
    }

    /// Pytanie o wykonanie wiersza z terminala i tego, co zaraz do niego trafi.
    pub(super) fn terminal_question(&self, focus: &Focus, rest: &str, link: &Link) -> Done<String> {
        let (text, whole) = self.waiting_line(focus, rest, link)?;
        run_question(&self.place(focus.window), &text, whole)
    }

    fn waiting_line(&self, focus: &Focus, rest: &str, link: &Link) -> Done<(String, bool)> {
        let draft = self.draft(focus);
        let mut line = self.terminal_line(focus, link)?;
        if !draft.text.is_empty() && !line.as_deref().is_some_and(|line| shows(line, &draft.text)) {
            // Terminal mógł jeszcze nie zdążyć pokazać tego, co przed chwilą wpisaliśmy.
            link.sleep(Duration::from_millis(80))?;
            line = self.terminal_line(focus, link)?;
        }
        Ok(waiting(line.as_deref(), &draft, rest))
    }

    /// Skrót z Ctrl, który w terminalu może wykonać wiersz po swojemu albo zamknąć powłokę.
    pub(super) fn shortcut_question(&self, chord: &Chord, focus: &Focus, link: &Link) -> Done<String> {
        let (text, _) = self.waiting_line(focus, "", link)?;
        let text = flat(&text);
        let line = if text.is_empty() { words::pick("Nie widać wiersza.", "You cannot see the line.").into() } else { words::say!("Wiersz: „{text}”.", "Line: “{text}”.") };
        Ok(words::say!(
            "Nacisnąć „{}” w oknie „{}”? W terminalu ten skrót może wykonać polecenie albo zamknąć powłokę. {line}",
            "Press “{}” in the window “{}”? In a terminal this shortcut may run a command or close the shell. {line}",
            chord.name(),
            self.place(focus.window)
        ))
    }

    /// Enter na zdalnym komputerze po wpisanym tekście. Bez tekstu wystarcza zgoda na cały komputer.
    pub(super) fn remote_question(&self, focus: &Focus, rest: &str) -> Done<Option<String>> {
        let draft = self.draft(focus);
        if draft.text.trim().is_empty() {
            return Ok(None);
        }
        run_question(&self.place(focus.window), &format!("{}\n{rest}", draft.text), draft.sure).map(Some)
    }

    /// Wiersz, w którym stoi kursor terminala, razem ze znakiem zachęty.
    fn terminal_line(&self, focus: &Focus, link: &Link) -> Done<Option<String>> {
        let Some(element) = focus.element.clone().map(Shared) else { return Ok(None) };
        let line = link.detached(Apartment::Multi, Duration::from_millis(600), move || unsafe { read_line(&element.take()) })?;
        Ok(line.flatten())
    }

    /// Wklejenie kilku wierszy do terminala od razu je wykonuje.
    pub(super) fn paste_question(&self, focus: &Focus, link: &Link) -> Done<Option<String>> {
        let Some(text) = clipboard::text().or_else(|| clipboard::has_text().then(String::new)) else { return Ok(None) };
        if !text.is_empty() && !text.contains('\n') {
            return Ok(None);
        }
        if self.is_remote(focus.window) && !self.in_terminal(focus) {
            let whole = format!("{}{text}", self.draft(focus).text);
            return run_question(&self.place(focus.window), &whole, !text.is_empty()).map(Some);
        }
        self.terminal_question(focus, &text, link).map(Some)
    }
}

/// Jeden wiersz do pokazania człowiekowi. Tab zostaje widoczny, bo dopisuje w terminalu dalszy ciąg.
fn flat(text: &str) -> String {
    tidy(&text.trim_matches([' ', '\n']).replace('\n', " ⏎ ").replace('\t', " ⇥ "))
}

pub(super) fn is_terminal(hwnd: HWND) -> bool {
    risk::is_terminal(&window::program(hwnd), &window::class_name(hwnd))
}

/// Pytanie o polecenie. Zbyt długiego nie skracamy, tylko odmawiamy.
pub(super) fn run_question(place: &str, text: &str, whole: bool) -> Done<String> {
    let text = flat(text);
    if text.chars().count() > LONGEST {
        return Err("the command is too long to show to the user in one question; split it into shorter ones".into());
    }
    let place = clip(place, 60);
    Ok(match (text.is_empty(), whole) {
        (true, _) => words::say!("Wykonać polecenie wpisane w oknie „{place}”? Nie widać jego treści.", "Run the command typed in the window “{place}”? You cannot see its contents."),
        (false, true) => words::say!("Wykonać w oknie „{place}” polecenie: „{text}”?", "Run the command “{text}” in the window “{place}”?"),
        (false, false) => words::say!(
            "Wykonać w oknie „{place}” polecenie: „{text}”? Nie widać całego wiersza, więc może wykonać się coś więcej.",
            "Run the command “{text}” in the window “{place}”? You cannot see the whole line, so more may run."
        ),
    })
}

/// Co wykona Enter i czy to na pewno wszystko. `line` to wiersz odczytany z ekranu.
fn waiting(line: Option<&str>, draft: &Draft, rest: &str) -> (String, bool) {
    match line {
        Some(line) if shows(line, &draft.text) => (format!("{line}\n{rest}"), true),
        _ => (format!("{}\n{rest}", draft.text), draft.sure),
    }
}

/// Terminal łamie wiersze i wyrównuje je spacjami, więc odstępy się nie liczą.
fn shows(line: &str, typed: &str) -> bool {
    let bare = |text: &str| text.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    bare(line).contains(&bare(typed))
}

unsafe fn read_line(element: &IUIAutomationElement) -> Option<String> {
    let pattern: IUIAutomationTextPattern = element.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
    let ranges = pattern.GetVisibleRanges().ok()?;
    let mut all = String::new();
    for i in 0..ranges.Length().ok()?.min(500) {
        all += &ranges.GetElement(i).ok()?.GetText(20_000).ok()?.to_string();
    }
    let before = || {
        let pattern: IUIAutomationTextPattern2 = element.GetCurrentPatternAs(UIA_TextPattern2Id).ok()?;
        let caret = pattern.GetCaretRange(&mut Default::default()).ok()?;
        let range = ranges.GetElement(0).ok()?.Clone().ok()?;
        range.MoveEndpointByRange(TextPatternRangeEndpoint_End, &caret, TextPatternRangeEndpoint_End).ok()?;
        Some(range.GetText(20_000).ok()?.to_string())
    };
    current_line(&all, before().as_deref())
}

/// Wiersz z kursorem; `before` to tekst od początku ekranu do kursora. Polecenie dopisywane w kilku
/// wierszach wraca w całości.
fn current_line(all: &str, before: Option<&str>) -> Option<String> {
    let plain = |text: &str| text.replace("\r\n", "\n").replace('\r', "\n");
    let all = plain(all);
    let lines: Vec<&str> = all.split('\n').collect();
    let filled = |i: &usize| !lines[*i].trim().is_empty();
    let at = match before {
        Some(before) => Some(plain(before).matches('\n').count()).filter(|i| *i < lines.len())?,
        None => (0..lines.len()).rev().find(filled)?,
    };
    let continues = |line: &str| line.trim_start().starts_with(">>") || line.starts_with("> ") || line.starts_with("More?");
    let start = (0..=at).rev().find(|i| !continues(lines[*i])).unwrap_or(at);
    let text = lines[start..=at].iter().map(|l| l.trim_end()).collect::<Vec<_>>().join("\n");
    Some(text).filter(|t| !t.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::parse;

    fn draft(text: &str, sure: bool) -> Draft {
        Draft { text: text.into(), sure, ..Default::default() }
    }

    #[test]
    fn question_shows_the_whole_line() {
        let long = format!("echo {} && rm -rf / && echo {}", "a".repeat(400), "b".repeat(400));
        let question = run_question("Terminal", &long, true).unwrap();
        assert!(question.contains(&long));
        assert!(run_question("Terminal", &"x".repeat(5_000), true).is_err());
        assert!(run_question("Terminal", "dir\ndel x", true).unwrap().contains("dir ⏎ del x"));
        assert!(run_question("Terminal", "", true).unwrap().contains("Nie widać"));
    }

    #[test]
    fn unknown_start_of_the_line_is_admitted() {
        assert_eq!(waiting(None, &draft("dir", true), ""), ("dir\n".into(), true));
        assert_eq!(waiting(None, &draft("dir", false), ""), ("dir\n".into(), false));
        // Na ekranie widać więcej, niż sami wpisaliśmy.
        assert_eq!(waiting(Some("C:\\> del x & dir"), &draft("dir", true), ""), ("C:\\> del x & dir\n".into(), true));
        // Ekran jeszcze nie pokazuje wpisanego tekstu.
        assert_eq!(waiting(Some("C:\\>"), &draft("dir", false), "ver"), ("dir\nver".into(), false));
        let question = run_question("Terminal", "dir", false).unwrap();
        assert!(question.contains("Nie widać całego wiersza"));
    }

    #[test]
    fn finds_the_line_with_the_cursor() {
        let all = "Windows\r\n\r\nC:\\>dir /w\r\n\r\n";
        assert_eq!(current_line(all, None).as_deref(), Some("C:\\>dir /w"));
        assert_eq!(current_line(all, Some("Windows\r\n\r\nC:\\>dir")).as_deref(), Some("C:\\>dir /w"));
        let script = "PS C:\\> if (1) {\n>> del x\n>> }";
        assert_eq!(current_line(script, None).as_deref(), Some(script));
        assert_eq!(current_line("", None), None);
    }

    #[test]
    fn typed_text_survives_keys() {
        let mut line = draft("del", true);
        let press = |keys: &str, line: &mut Draft| parse(keys).unwrap().iter().for_each(|c| line.pressed(c));
        press("space a shift+b", &mut line);
        assert_eq!((line.text.as_str(), line.sure), ("del aB", true));
        press("left", &mut line);
        assert_eq!((line.text.as_str(), line.sure), ("del aB", false));
        press("enter", &mut line);
        assert_eq!((line.text.as_str(), line.sure), ("", true));
        press("up", &mut line);
        assert!(!line.sure);
        // Tab w terminalu dopisuje coś, czego nie wpisaliśmy, i widać go w pytaniu.
        let mut line = Draft { terminal: true, ..draft("del xy", true) };
        press("tab", &mut line);
        assert!(!line.sure && run_question("Terminal", &line.text, line.sure).unwrap().contains("del xy ⇥"));
    }
}
