//! Wykonywanie serii kroków. Najpierw wzorce UI Automation, bo działają od razu i nie ruszają
//! myszy użytkownika; prawdziwa mysz i klawiatura dopiero, gdy ich brak.

use super::{
    guard::{name_of, Gesture},
    Engine, Front, Seeing,
};
use crate::{
    classic,
    input::{self, Button, Veil},
    link::{Apartment, Done, Halt, Link, Shared, Weight},
    risk,
    steps::{self, At, Step},
    view::{clip, is_control, tidy, Line, Node},
    window,
};
use agent_api::Output;
use serde_json::Value;
use std::time::{Duration, Instant};
use windows::{
    core::{Error, Interface, Result as WinResult, BSTR},
    Win32::{
        Foundation::{E_FAIL, HWND, POINT},
        UI::{Accessibility::*, Input::KeyboardAndMouse::GetDoubleClickTime, WindowsAndMessaging::WindowFromPoint},
    },
};

/// Tyle czekamy na powrót z akcji elementu. Dłużej trwa zwykle tylko otwarte okno modalne.
pub(super) const ACTION_LIMIT: Duration = Duration::from_millis(700);
/// Bliżej niż tyle pikseli „przeciągnięcie” byłoby zwykłym kliknięciem.
const MIN_DRAG: u32 = 5;
/// Łączny czas powtarzanych kroków w jednym wywołaniu.
const REPEAT_LIMIT: Duration = Duration::from_secs(60);
const MOVED: &str = "the screen changed while waiting for the user, look again";

/// Element sprawdzony tuż przed użyciem.
pub(super) struct Live {
    pub number: usize,
    pub window: isize,
    pub element: IUIAutomationElement,
    pub node: Node,
    pub label: String,
}

impl Live {
    pub fn name(&self) -> String {
        format!("#{} {} \"{}\"", self.number, self.node.role, clip(&self.label, 60))
    }
}

/// Akcja, którą element udostępnia przez UI Automation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Way {
    Invoke,
    Toggle,
    Select,
    Expand,
    /// Domyślna akcja strony, np. kliknięcie bloku nadrzędnego. Tylko Chromium.
    Default,
}

/// Element pod punktem ekranu i okno, w którym leży.
type Spot = (Option<(IUIAutomationElement, Node)>, HWND);

/// Co naprawdę leży pod pikselem, w który celujemy.
pub(super) enum Hit {
    /// Wskazany element albo coś, z czego nie da się odczytać nic więcej.
    Target,
    /// Osobny element w jego środku, np. przycisk w wierszu listy.
    Inner(IUIAutomationElement, Node),
    /// Nie da się odczytać.
    Unknown,
}

enum Miss {
    Gone,
    Disabled,
    Unsupported,
}

impl Engine {
    pub(super) fn act(&mut self, args: &Value, link: &Link) -> Done<Output> {
        let steps = steps::parse(&args["steps"], "steps")?;
        self.check_steps(&steps)?;
        let hwnd = match self.working() {
            Some(hwnd) => hwnd,
            // Zamknięcie okna nie może po cichu przenieść pisania do innego.
            None if self.window.is_some() => return Err("the window is closed, look again".into()),
            None => window::current().ok_or("there is no open window; use `open`")?,
        };
        self.window = Some(window::id(hwnd));
        // Od poprzedniego wywołania model zobaczył już nowy stan.
        self.pending.set(None);
        let before = (self.seen.window == window::id(hwnd)).then(|| self.seen.lines.clone());
        self.series(&steps, args, before, link)
    }

    pub(super) fn check_steps(&self, steps: &[Step]) -> Done<()> {
        for (i, step) in steps.iter().enumerate() {
            self.check_places(step).map_err(|e| format!("Step {}: {e}. Nothing was done.", i + 1))?;
        }
        Ok(())
    }

    /// Wykonuje kroki po kolei, a na końcu pokazuje okno. Wspólne dla `act` i `open` z `then`.
    pub(super) fn series(
        &mut self,
        steps: &[Step],
        args: &Value,
        before: Option<Vec<Line>>,
        link: &Link,
    ) -> Done<Output> {
        let front = window::foreground();
        let mut last = Front::now();
        let mut look = args["look"].as_bool().unwrap_or(true);
        let mut report = String::new();
        let (mut failed, mut missing) = (false, false);
        let mut left = REPEAT_LIMIT;
        for (i, step) in steps.iter().enumerate() {
            let now = Front::now();
            let done = match step {
                Step::Repeat { times, steps } => self.repeat(*times, steps, &mut left, link).map(|_| None),
                _ => self.run(step, &last, link),
            };
            match done {
                Ok(None) => {}
                Ok(Some(note)) => report += &format!("Step {}: {note}.\n", i + 1),
                Err(Halt::Stopped) => {
                    return Ok(Output::error(format!("Stopped by the user after {i} of {} steps.", steps.len())));
                }
                // Wszystko już zrobione, tylko nie widać oczekiwanego tekstu. Widok powie, co jest zamiast niego.
                Err(Halt::Failed(why)) if i + 1 == steps.len() && matches!(step, Step::WaitFor { .. }) => {
                    report += &format!("Step {}: {why}. Here is what is there now.\n", i + 1);
                    (missing, look) = (true, true);
                }
                Err(Halt::Failed(why)) => {
                    report += &format!("Step {} of {} failed: {why}.\nSteps done: {i}.\n", i + 1, steps.len());
                    failed = true;
                    look |= step.name().is_some();
                    break;
                }
            }
            last = now;
        }
        if !failed && !missing {
            report += &format!("Done: {} of {} steps.\n", steps.len(), steps.len());
            report += self.say(args, link);
        }
        if args["picture"].as_bool().unwrap_or(false) {
            let acted = steps.iter().any(uses_input);
            let (text, image) = self.picture(acted, link)?;
            return Ok(Output { text: report + &text, image, failed });
        }
        if look {
            report += &self.look_after(before, front, link)?;
        }
        Ok(Output { text: report, image: None, failed })
    }

    /// Powtarza kroki, dopóki mieszczą się we wspólnym limicie czasu.
    fn repeat(&mut self, times: usize, steps: &[Step], left: &mut Duration, link: &Link) -> Done<()> {
        let start = Instant::now();
        link.limit(Some(start + *left));
        let mut rounds = || -> Done<()> {
            let mut last = Front::now();
            for round in 1..=times {
                for (i, step) in steps.iter().enumerate() {
                    let now = Front::now();
                    self.run(step, &last, link).map_err(|halt| match halt {
                        Halt::Failed(why) => Halt::Failed(format!("round {round} of {times}, its step {}: {why}", i + 1)),
                        Halt::Stopped => Halt::Stopped,
                    })?;
                    last = now;
                }
            }
            Ok(())
        };
        let result = rounds();
        link.limit(None);
        *left = left.saturating_sub(start.elapsed());
        result
    }

    /// Pokazuje człowiekowi odpowiedź podaną z góry, zanim model zobaczy wynik.
    pub(super) fn say(&self, args: &Value, link: &Link) -> &'static str {
        let Some(text) = args["say"].as_str().map(str::trim).filter(|t| !t.is_empty()) else { return "" };
        link.say(text.to_owned());
        "The user has already seen your \"say\".\n"
    }

    /// Widok po serii. Kłopot z odczytem nie może ukryć tego, że kroki zostały wykonane.
    fn look_after(&mut self, before: Option<Vec<Line>>, front: Option<HWND>, link: &Link) -> Done<String> {
        let Some(hwnd) = self.working().or_else(window::current) else { return Ok("(no open windows)".into()) };
        let before = before.filter(|_| self.seen.window == window::id(hwnd));
        let mut text = match self.show_settled(hwnd, before.as_deref(), link) {
            Ok(text) => text,
            Err(Halt::Stopped) => return Err(Halt::Stopped),
            Err(Halt::Failed(why)) => return Ok(format!("(could not read the window: {why})")),
        };
        // Np. odnośnik otworzył się w przeglądarce, która działała już wcześniej.
        let other = window::foreground().filter(|f| front != Some(*f) && !window::is_own(*f) && !window::in_front(hwnd));
        if let Some(other) = other {
            text += &format!("[another window came to the front: {}]\n", window::describe(other));
        }
        Ok(text)
    }

    fn check_places(&self, step: &Step) -> Done<()> {
        step.places().into_iter().try_for_each(|at| match at {
            At::Element(number) => self.seen(*number).map(drop),
            At::Point(..) if self.shot.is_none() => Err("[x,y] needs a `screenshot` first".into()),
            At::Point(..) | At::Named(_) => Ok(()),
        })
    }

    fn seen(&self, number: usize) -> Done<&Seeing> {
        let index = number.checked_sub(self.seen.first);
        index
            .and_then(|i| self.seen.items.get(i))
            .ok_or_else(|| Halt::Failed(format!("element #{number} already gone, look again")))
    }

    /// Sprawdza, czy element nadal istnieje i jest tym samym, co widział model.
    pub(super) fn live(&self, number: usize) -> Done<Live> {
        let seen = self.seen(number)?;
        let gone = || Halt::Failed(format!("element #{number} already gone, look again"));
        let (element, node) = self.reader.refresh(&seen.element).map_err(|_| gone())?;
        if node.role != seen.role || node.name != seen.name {
            return Err(Halt::Failed(format!(
                "element #{number} already gone, look again (it is now {} \"{}\")",
                node.role,
                clip(&tidy(&node.name), 60)
            )));
        }
        Ok(Live { number, window: seen.window, element, node, label: seen.label.clone() })
    }

    /// Jeden krok razem z tym, co widzi człowiek, i z pójściem za nowym oknem. `last` to okna sprzed
    /// poprzedniego kroku: jego dialog mógł się otworzyć z opóźnieniem.
    fn run(&mut self, step: &Step, last: &Front, link: &Link) -> Done<Option<String>> {
        link.check()?;
        if let Some(reason) = window::blocked(self.working()) {
            return Err(Halt::Failed(reason));
        }
        let (step, used) = match step.name() {
            Some(name) => {
                let (number, used) = self.find_named(name, step.into(), last, link)?;
                (&step.at_element(number), Some(used))
            }
            None => (step, None),
        };
        // O sterowanie grą pytamy, zanim cokolwiek zrobimy.
        if let Some(hwnd) = self.working().filter(|_| uses_input(step)) {
            self.playing(hwnd, link)?;
        }
        link.step(self.tell(step))?;
        if !matches!(step, Step::Type { .. } | Step::Key { .. } | Step::Hold { .. } | Step::Pause(_) | Step::WaitFor { .. }) {
            self.pending.set(None);
            self.mouse_used();
        }
        let before = Front::now();
        let mark = self.mark();
        self.navigates.set(false);
        self.asked.borrow_mut().clear();
        let result = self.perform(step, link);
        if self.navigates.get() {
            self.leaving = mark;
        }
        self.follow(&before);
        let notes: Vec<String> = used.into_iter().chain(result?).collect();
        Ok((!notes.is_empty()).then(|| notes.join(", ")))
    }

    /// Opis kroku dla człowieka.
    fn tell(&self, step: &Step) -> String {
        let name = |at: &At| match at {
            At::Element(number) => {
                let label = self.seen(*number).map(|s| clip(&s.label, 60)).unwrap_or_default();
                if label.is_empty() { words::pick("element bez nazwy", "an unnamed item").into() } else { words::say!("„{label}”", "“{label}”") }
            }
            At::Point(x, y) => words::say!("punkt {x}, {y}", "the point {x}, {y}"),
            At::Named(name) => words::say!("„{}”", "“{}”", clip(name, 60)),
        };
        match step {
            Step::Click(at) => words::say!("Klikam {}", "Clicking {}", name(at)),
            Step::Double(at) => words::say!("Klikam dwa razy {}", "Double-clicking {}", name(at)),
            Step::Right(at) => words::say!("Klikam prawym {}", "Right-clicking {}", name(at)),
            Step::Hover(at) => words::say!("Najeżdżam na {}", "Hovering over {}", name(at)),
            Step::Drag { at, to, .. } => words::say!("Przeciągam {} na {}", "Dragging {} to {}", name(at), name(to)),
            Step::Set { at, .. } => words::say!("Wypełniam {}", "Filling in {}", name(at)),
            Step::Type { at: Some(at), .. } => words::say!("Piszę w {}", "Typing in {}", name(at)),
            Step::Type { .. } => words::pick("Piszę tekst", "Typing text").into(),
            Step::Key { text, .. } => words::say!("Naciskam {text}", "Pressing {text}"),
            Step::Press { at, .. } => words::say!("Przytrzymuję {}", "Holding down {}", name(at)),
            Step::Hold { text, .. } => words::say!("Trzymam {text}", "Holding {text}"),
            Step::Repeat { times, .. } => words::say!("Powtarzam {times} razy", "Repeating {times} times"),
            Step::Scroll { by, .. } => words::say!("Przewijam w {}", "Scrolling {}", if *by > 0.0 { words::pick("dół", "down") } else { words::pick("górę", "up") }),
            Step::Focus(at) => words::say!("Przechodzę do {}", "Moving to {}", name(at)),
            Step::Select { at, option } => words::say!("Wybieram „{option}” w {}", "Choosing “{option}” in {}", name(at)),
            Step::Pause(_) => words::pick("Czekam chwilę", "Waiting a moment").into(),
            Step::WaitFor { text, .. } => words::say!("Czekam na „{}”", "Waiting for “{}”", clip(text, 60)),
        }
    }

    /// Okno, nad którym pracujemy. Gdy dialog się zamknął, wracamy do okna, z którego wyszedł.
    pub(super) fn working(&mut self) -> Option<HWND> {
        loop {
            let hwnd = window::hwnd(self.window?);
            if window::is_visible(hwnd) {
                return Some(hwnd);
            }
            self.window = Some(self.earlier.pop()?);
        }
    }

    /// Przenosi pracę na okno otwarte przez krok: dialog, menu albo nowe okno. Na każde inne, także
    /// tego samego programu, mógł przejść sam użytkownik.
    pub(super) fn follow(&mut self, before: &Front) {
        let Some(front) = window::foreground().filter(|f| !window::is_own(*f)) else { return };
        let Some(working) = self.window.map(window::hwnd).filter(|w| *w != front) else { return };
        let ours = || before.is_new(front) && before.explains(front, working) && !before.human_acted();
        if window::owned_by(front, working) || ours() {
            self.move_to(front);
        }
    }

    /// Praca przechodzi do okna; po jego zamknięciu wrócimy do obecnego.
    pub(super) fn move_to(&mut self, front: HWND) {
        let id = window::id(front);
        if let Some(working) = self.window.replace(id).filter(|w| *w != id) {
            self.earlier.push(working);
        }
    }

    fn perform(&mut self, step: &Step, link: &Link) -> Done<Option<String>> {
        let number = |at: &At| match at {
            At::Element(number) => Ok(*number),
            _ => Err(Halt::Failed("this step needs an element, not coordinates".into())),
        };
        match step {
            Step::Click(at) => self.click(at, link)?,
            Step::Double(at) => self.double(at, link)?,
            Step::Right(at) => self.mouse(at, Gesture::Right, false, link)?,
            Step::Hover(at) => self.mouse(at, Gesture::Hover, false, link)?,
            Step::Drag { at, to, button } => self.drag(at, to, *button, link)?,
            Step::Press { at, button, time } => self.mouse(at, Gesture::Press(*button, *time), false, link)?,
            Step::Hold { keys, time, .. } => self.hold(keys, *time, link)?,
            Step::Repeat { .. } => return Err("\"repeat\" cannot contain another \"repeat\"".into()),
            Step::Set { at, text, enter } => self.set(number(at)?, text, *enter, link)?,
            Step::Type { at, text } => self.type_text(at.as_ref(), text, link)?,
            Step::Key { chords, times, .. } => self.press_keys(chords, *times, link)?,
            Step::Scroll { at, by } => return self.scroll(at.as_ref(), *by, link),
            Step::Focus(at) => self.focus(&self.live(number(at)?)?, false, link)?,
            Step::Select { at, option } => self.select(number(at)?, option, link)?,
            Step::Pause(time) => link.sleep(*time)?,
            Step::WaitFor { text, limit } => self.wait_for(text, *limit, link)?,
        }
        Ok(None)
    }

    // --- Klikanie ---

    fn click(&self, at: &At, link: &Link) -> Done<()> {
        let At::Element(number) = at else { return self.mouse(at, Gesture::Click, false, link) };
        let mut live = self.live(*number)?;
        enabled(&live)?;
        if self.approve_element(&live, Gesture::Click, link)? {
            // Człowiek mógł się długo zastanawiać, a ekran w tym czasie zmienić.
            live = self.live(*number)?;
        }
        link.touch(live.node.rect);
        self.opens_on(&live.element, &live.node);
        self.navigates.set(live.node.role == "link");
        if matches!(live.node.role, "edit" | "doc") {
            return self.focus(&live, true, link);
        }
        // Na klasycznych listach `Invoke` to już otwarcie pozycji, a nie jej wybranie.
        let listed = matches!(live.node.role, "item" | "row") && (is_native_item(&live) || self.in_file_list(&live.element));
        let ways = if listed { &[Way::Select] } else { ways(live.node.role) };
        if self.use_ways(&live, ways, link)? {
            if live.node.role == "item" {
                if let Some((list, _)) = self.reader.parent(&live.element) {
                    classic::list_changed(handle(&list));
                }
            }
            return self.settle(link);
        }
        self.mouse(at, Gesture::Click, true, link)
    }

    fn double(&self, at: &At, link: &Link) -> Done<()> {
        let At::Element(number) = at else { return self.mouse(at, Gesture::Double, false, link) };
        let live = self.live(*number)?;
        enabled(&live)?;
        self.approve_element(&live, Gesture::Double, link)?;
        link.touch(live.node.rect);
        if is_native_item(&live) && self.use_ways(&self.live(*number)?, &[Way::Invoke], link)? {
            return self.settle(link);
        }
        self.mouse(at, Gesture::Double, true, link)
    }

    /// Próbuje kolejnych akcji elementu. `false` = żadnej nie ma i trzeba użyć myszy.
    pub(super) fn use_ways(&self, live: &Live, ways: &'static [Way], link: &Link) -> Done<bool> {
        if ways.is_empty() {
            return Ok(false);
        }
        link.check()?;
        let element = Shared(live.element.clone());
        let work = move || {
            let element = element.take();
            for way in ways {
                match unsafe { go(&element, *way) } {
                    Ok(()) => return Ok(()),
                    Err(error) => match error.code().0 as u32 {
                        UIA_E_ELEMENTNOTAVAILABLE => return Err(Miss::Gone),
                        UIA_E_ELEMENTNOTENABLED => return Err(Miss::Disabled),
                        // Program dostał polecenie, tylko długo nie odpowiada. Drugi raz nie klikamy.
                        UIA_E_TIMEOUT => return Ok(()),
                        _ => {}
                    },
                }
            }
            Err(Miss::Unsupported)
        };
        match link.detached(Apartment::Multi, ACTION_LIMIT, work)? {
            None | Some(Ok(())) => Ok(true),
            Some(Err(Miss::Unsupported)) => Ok(false),
            Some(Err(Miss::Disabled)) => Err(Halt::Failed(format!("{} is disabled", live.name()))),
            Some(Err(Miss::Gone)) => Err(Halt::Failed(format!("element #{} already gone, look again", live.number))),
        }
    }

    // --- Mysz ---

    /// Krok prawdziwą myszą. `ready` = zgoda na ten element jest już sprawdzona.
    pub(super) fn mouse(&self, at: &At, gesture: Gesture, ready: bool, link: &Link) -> Done<()> {
        let fresh = gesture.is_click() && !ready;
        if let (At::Element(number), true) = (at, fresh) {
            let live = self.live(*number)?;
            self.approve_element(&live, gesture, link)?;
        }
        let mut veil = Veil::default();
        let (mut x, mut y) = match at {
            At::Element(number) if gesture.is_click() => self.approve_hit(*number, gesture, &mut veil, link)?,
            _ => self.aim(at, &mut veil, link)?,
        };
        let game = matches!(at, At::Point(..)) && self.playing(under(x, y), link)?;
        if game {
            // Po pytaniu na wierzchu było okno Dockyard, a gra mogła się przesunąć.
            (x, y) = self.aim(at, &mut veil, link)?;
        } else if matches!(at, At::Point(..)) && fresh {
            (x, y) = self.approve_point((x, y), gesture, || self.aim(at, &mut veil, link), link)?;
        }
        let left = matches!(gesture, Gesture::Click | Gesture::Press(Button::Left, _));
        let second = left && self.clicked.get().is_some_and(|last| is_double(last, (x, y, Instant::now()), double_time()));
        if second && !game {
            let before = self.at_spot(x, y);
            if self.approve_double(x, y, before.1, link)? {
                (x, y) = self.aim(at, &mut veil, link)?;
                self.unchanged(&before, &self.at_spot(x, y))?;
            }
        }
        link.check()?;
        if gesture.is_click() {
            // Dopiero po sprawdzeniu, co leży pod kursorem: Dockyard pokazuje tu własne okienko.
            link.touch(match at {
                At::Element(number) => self.live(*number)?.node.rect,
                _ => [x, y, x.saturating_add(1), y.saturating_add(1)],
            });
        }
        if gesture.is_click() {
            self.tips.set(None);
            let hit = if game { None } else { self.at_spot(x, y).0 };
            match hit {
                Some((element, node)) => self.opens_on(&element, &node),
                None => drop(self.opener.take()),
            }
        }
        if left {
            self.clicked.set(Some((x, y, Instant::now())));
        }
        if let Gesture::Press(button, time) = gesture {
            input::hold_button(x, y, button, time, &mut veil, link)?;
            return self.delivered((x, y), veil, link);
        }
        if game && gesture.is_click() {
            let button = if gesture == Gesture::Right { Button::Right } else { Button::Left };
            for _ in 0..if gesture == Gesture::Double { 2 } else { 1 } {
                input::hold_button(x, y, button, input::TAP, &mut veil, link)?;
            }
            return self.delivered((x, y), veil, link);
        }
        match gesture {
            Gesture::Click => input::click(x, y, Button::Left, 1),
            Gesture::Double => input::click(x, y, Button::Left, 2),
            Gesture::Right => input::click(x, y, Button::Right, 1),
            Gesture::Hover | Gesture::Press(..) => input::move_to(x, y),
            Gesture::Wheel(notches) => input::wheel(x, y, notches),
        }?;
        self.delivered((x, y), veil, link)
    }

    /// Windows dostarcza kliknięcie z opóźnieniem, więc nasze okna wracają dopiero, gdy program je dostał,
    /// ale zanim zaczniemy czekać na jego reakcję: człowiek musi móc trafić w „Stop”.
    pub(super) fn delivered(&self, (x, y): (i32, i32), veil: Veil, link: &Link) -> Done<()> {
        if veil.is_up() {
            window::flush(under(x, y));
            link.sleep(Duration::from_millis(15))?;
        }
        drop(veil);
        self.settle(link)
    }

    fn at_spot(&self, x: i32, y: i32) -> Spot {
        (self.reader.at_point(x, y), under(x, y))
    }

    /// Czy po odpowiedzi człowieka leży tu dokładnie to, o co pytaliśmy. Sama nazwa nie wystarcza: na
    /// przesuniętej liście w tym samym miejscu jest „Usuń” z innego wiersza.
    fn unchanged(&self, before: &Spot, now: &Spot) -> Done<()> {
        let same = match (&before.0, &now.0) {
            (Some((a, before)), Some((b, after))) => self.reader.same(a, b) && before.name == after.name,
            (a, b) => a.is_none() && b.is_none(),
        };
        if same && before.1 == now.1 {
            return Ok(());
        }
        let menu = |spot: &Spot| spot.0.as_ref().is_some_and(|(_, node)| node.role == "menuitem");
        Err(if menu(before) && !menu(now) { self.menu_closed() } else { MOVED.into() })
    }

    /// Zgoda na kliknięcie punktu. Po odpowiedzi celujemy od nowa (`aim`) i sprawdzamy, co tam leży.
    pub(super) fn approve_point(
        &self,
        (mut x, mut y): (i32, i32),
        gesture: Gesture,
        mut aim: impl FnMut() -> Done<(i32, i32)>,
        link: &Link,
    ) -> Done<(i32, i32)> {
        for _ in 0..3 {
            let before = self.at_spot(x, y);
            if !self.approve_at(x, y, before.1, gesture, link)? {
                return Ok((x, y));
            }
            (x, y) = aim()?;
            let now = self.at_spot(x, y);
            if before.0.is_some() || now.0.is_none() {
                return self.unchanged(&before, &now).map(|()| (x, y));
            }
            // Zgoda dotyczyła miejsca, w którym nic nie było widać, a teraz widać: oceniamy to od nowa.
        }
        Err(MOVED.into())
    }

    /// Celuje w element i pyta także o to, co leży w nim pod kursorem: kliknięcie wiersza albo grupy
    /// trafia w przycisk, który akurat jest w środku.
    fn approve_hit(&self, number: usize, gesture: Gesture, veil: &mut Veil, link: &Link) -> Done<(i32, i32)> {
        let hwnd = window::hwnd(self.seen(number)?.window);
        self.approve_inside(hwnd, gesture, || self.aim_element(number, veil, link), link)
    }

    pub(super) fn approve_inside(
        &self,
        hwnd: HWND,
        gesture: Gesture,
        mut aim: impl FnMut() -> Done<((i32, i32), Hit)>,
        link: &Link,
    ) -> Done<(i32, i32)> {
        let (mut spot, mut hit) = aim()?;
        if matches!(hit, Hit::Unknown) {
            let place = self.place(hwnd);
            self.agree(words::say!("Kliknąć w oknie „{place}”? Nie widać, co leży w tym miejscu.", "Click in the window “{place}”? You cannot see what is in that spot."), Weight::Serious, false, link)?;
            // Ta zgoda nie obejmuje przycisku, który tymczasem dało się odczytać.
            (spot, hit) = aim()?;
        }
        let Hit::Inner(before, node) = &hit else { return Ok(spot) };
        if !self.approve_inner(before, node, hwnd, gesture, link)? {
            return Ok(spot);
        }
        match aim()? {
            (spot, Hit::Inner(now, after)) if self.reader.same(before, &now) && node.name == after.name => Ok(spot),
            _ => Err(MOVED.into()),
        }
    }

    fn drag(&self, at: &At, to: &At, button: Button, link: &Link) -> Done<()> {
        let gesture = if button == Button::Right { Gesture::Right } else { Gesture::Click };
        const TOO_SHORT: &str = "\"at\" and \"to\" are the same place; use \"click\" to click";
        if at == to {
            return Err(TOO_SHORT.into());
        }
        let mut asked = false;
        for end in [at, to] {
            if let At::Element(number) = end {
                asked |= self.approve_element(&self.live(*number)?, gesture, link)?;
            }
        }
        let mut veil = Veil::default();
        let mut aim = |end: &At| -> Done<((i32, i32), bool)> {
            if let At::Element(number) = end {
                return Ok((self.approve_hit(*number, gesture, &mut veil, link)?, false));
            }
            let (x, y) = self.aim(end, &mut veil, link)?;
            // Zgoda na grę obejmuje wszystkie jej punkty.
            if self.playing(under(x, y), link)? {
                return Ok(((x, y), true));
            }
            Ok((self.approve_point((x, y), gesture, || self.aim(end, &mut veil, link), link)?, false))
        };
        let (start, game_start) = aim(at)?;
        let (end, game_end) = aim(to)?;
        if !(game_start && game_end) {
            // Celowanie odsłania oba końce spod okna Dockyard, które na czas pytania znowu łapało mysz.
            let mut lift = || {
                let ends = (self.aim(at, &mut veil, link)?, self.aim(to, &mut veil, link)?);
                if ends == (start, end) { Ok(()) } else { Err(MOVED.into()) }
            };
            asked |= self.approve_drag((at, start), (to, end), button, &mut lift, link)?;
        }
        // Drugi cel mógł wymagać przewinięcia, a pytanie czasu, więc oba końce sprawdzamy jeszcze raz.
        if self.aim(at, &mut veil, link)? != start || self.aim(to, &mut veil, link)? != end {
            return Err(if asked { MOVED } else { "both ends of the drag are not visible at once" }.into());
        }
        if start.0.abs_diff(end.0) < MIN_DRAG && start.1.abs_diff(end.1) < MIN_DRAG {
            return Err(TOO_SHORT.into());
        }
        for (x, y) in [start, end] {
            link.touch([x, y, x.saturating_add(1), y.saturating_add(1)]);
        }
        link.check()?;
        self.tips.set(None);
        self.opener.take();
        if button == Button::Left {
            // Kliknięcie w to samo miejsce zaraz po przeciągnięciu też złożyłoby się na dwuklik.
            self.clicked.set(Some((start.0, start.1, Instant::now())));
        }
        input::drag(start, end, button, link)?;
        self.delivered(end, veil, link)
    }

    /// Pyta o skutek przeciągnięcia, na podstawie tego, co leży pod oboma końcami. `true` = pytał.
    /// `lift` celuje po odpowiedzi od nowa w oba końce.
    pub(super) fn approve_drag(
        &self,
        (at, start): (&At, (i32, i32)),
        (to, end): (&At, (i32, i32)),
        button: Button,
        lift: &mut dyn FnMut() -> Done<()>,
        link: &Link,
    ) -> Done<bool> {
        let look = || (self.under_end(at, start), self.under_end(to, end), under(start.0, start.1), under(end.0, end.1));
        let before = look();
        let mut questions = Vec::new();
        match (&before.0, &before.1) {
            (Some((from, from_node)), Some((onto, onto_node))) => {
                if risk::is_trash(&name_of(onto_node)) {
                    let easy = self.in_file_list(onto) && self.in_file_list(from) && self.recycles(before.2, link);
                    let weight = if easy { Weight::Basic } else { Weight::Serious };
                    questions.push((words::pick("Przenieść do kosza przez upuszczenie na nim?", "Move to the Recycle Bin by dropping it on it?").to_owned(), weight));
                }
                let drop = self.drop_question((from, from_node), (onto, onto_node, before.3), link)?;
                questions.extend(drop.map(|question| (question, Weight::Serious)));
            }
            _ => questions.push((
                words::say!("Przeciągnąć w oknie „{}”? Nie widać, co leży w jednym z tych miejsc.", "Drag in the window “{}”? You cannot see what is in one of these places.", self.place(before.2)),
                Weight::Serious,
            )),
        }
        let double = button == Button::Left
            && self.clicked.get().is_some_and(|last| is_double(last, (start.0, start.1, Instant::now()), double_time()));
        let mut asked = double && self.approve_double(start.0, start.1, before.2, link)?;
        for (question, weight) in questions {
            self.agree(question, weight, false, link)?;
            asked = true;
        }
        if asked {
            lift()?;
            let now = look();
            self.unchanged(&(before.0, before.2), &(now.0, now.2))?;
            self.unchanged(&(before.1, before.3), &(now.1, now.3))?;
        }
        Ok(asked)
    }

    /// Element pod końcem przeciągnięcia. Gdy program zgłasza tam tylko większy kontener, liczy się wskazany.
    fn under_end(&self, at: &At, (x, y): (i32, i32)) -> Option<(IUIAutomationElement, Node)> {
        let hit = self.reader.at_point(x, y);
        let At::Element(number) = at else { return hit };
        let live = self.live(*number).ok()?;
        let inner = hit.filter(|(element, _)| self.reader.within(element, &live.element));
        Some(inner.unwrap_or((live.element, live.node)))
    }

    /// Wyciąga okno na wierzch i zwraca piksel ekranu, w który na pewno można kliknąć.
    fn aim(&self, at: &At, veil: &mut Veil, link: &Link) -> Done<(i32, i32)> {
        match at {
            At::Element(number) => self.aim_element(*number, veil, link).map(|(spot, _)| spot),
            At::Point(x, y) => self.aim_point(*x, *y, veil),
            At::Named(name) => Err(Halt::Failed(format!("\"{name}\" was not found"))),
        }
    }

    fn aim_element(&self, number: usize, veil: &mut Veil, link: &Link) -> Done<((i32, i32), Hit)> {
        let mut live = self.live(number)?;
        let hwnd = window::hwnd(live.window);
        self.to_front(hwnd)?;
        enabled(&live)?;
        if live.node.offscreen || spot(&live, hwnd).is_none() {
            if let Ok(item) = pattern::<IUIAutomationScrollItemPattern>(&live.element, UIA_ScrollItemPatternId) {
                let _ = unsafe { item.ScrollIntoView() };
                link.sleep(Duration::from_millis(80))?;
                live = self.live(number)?;
            }
        }
        let (x, y) = spot(&live, hwnd).ok_or_else(|| format!("{} is not visible; scroll to it first", live.name()))?;
        veil.lift(x, y);
        let Some((hit, node)) = self.reader.at_point(x, y) else {
            return Ok(((x, y), if is_control(live.node.role) { Hit::Target } else { Hit::Unknown }));
        };
        if self.reader.within(&hit, &live.element) {
            return Ok(((x, y), self.inner_hit(hit, node, &live)));
        }
        // Niektóre programy zgłaszają pod punktem tylko kontener, więc w tym samym oknie wystarcza przodek.
        if under(x, y) == window::root(hwnd) && self.reader.within(&live.element, &hit) {
            return Ok(((x, y), Hit::Target));
        }
        Err(Halt::Failed(format!(
            "{} is covered by {} \"{}\"; close or move that first",
            live.name(),
            node.role,
            clip(&tidy(&node.name), 60)
        )))
    }

    /// Najbliższy kursorowi element, który sam coś robi, między trafionym a wskazanym.
    pub(super) fn inner_of(
        &self,
        hit: IUIAutomationElement,
        node: Node,
        live: &Live,
    ) -> Option<(IUIAutomationElement, Node)> {
        let whole = is_control(live.node.role);
        let mut at = Some((hit.clone(), node.clone()));
        for _ in 0..40 {
            let Some((element, inner)) = at else { break };
            if self.reader.same(&element, &live.element) {
                break;
            }
            // Napis i ikona w przycisku to nadal ten sam przycisk.
            let label = whole && matches!(inner.role, "text" | "image");
            if (is_control(inner.role) || inner.action) && !label {
                return Some((element, inner));
            }
            at = self.reader.parent(&element);
        }
        (!whole && !self.reader.same(&hit, &live.element)).then_some((hit, node))
    }

    fn inner_hit(&self, hit: IUIAutomationElement, node: Node, live: &Live) -> Hit {
        self.inner_of(hit, node, live).map_or(Hit::Target, |(element, node)| Hit::Inner(element, node))
    }

    fn aim_point(&self, x: i32, y: i32, veil: &mut Veil) -> Done<(i32, i32)> {
        let shot = self.shot.ok_or("[x,y] needs a `screenshot` first")?;
        if shot.window == 0 {
            // Na zrzucie całego ekranu widać też okna Dockyard; punkt na nich jest niedozwolony.
            let (x, y) = shot.to_screen(x, y, shot.area)?;
            return match window::blocked(Some(under(x, y))) {
                Some(reason) => Err(Halt::Failed(reason)),
                None => Ok((x, y)),
            };
        }
        let hwnd = window::hwnd(shot.window);
        if !window::exists(hwnd) {
            return Err("the window from the last screenshot is closed".into());
        }
        self.to_front(hwnd)?;
        let (x, y) = shot.to_screen(x, y, window::frame(hwnd))?;
        veil.lift(x, y);
        let top = under(x, y);
        if window::is_own(top) || (top != hwnd && window::pid(top) != window::pid(hwnd)) {
            return Err(Halt::Failed(format!("[{x},{y}] is covered by \"{}\"", window::title(top))));
        }
        Ok((x, y))
    }

    /// Oddaje klawiaturę i mysz oknu, nad którym pracujemy; zwykle ma je okno rozmowy z nami.
    pub(super) fn to_front(&self, hwnd: HWND) -> Done<()> {
        if let Some(reason) = window::blocked(Some(hwnd)) {
            return Err(Halt::Failed(reason));
        }
        if window::in_front(hwnd) || window::activate(hwnd) {
            return Ok(());
        }
        Err(Halt::Failed(format!("could not bring \"{}\" to the front", window::title(hwnd))))
    }

    // --- Czekanie ---

    /// Czeka, aż program przetworzy krok i przestanie otwierać albo zamykać okna.
    pub(super) fn settle(&self, link: &Link) -> Done<()> {
        let hwnd = self.window.map(window::hwnd).unwrap_or_default();
        window::flush(hwnd);
        let start = Instant::now();
        let mut last = window::pulse(hwnd);
        while start.elapsed() < Duration::from_secs(1) {
            link.sleep(Duration::from_millis(15))?;
            let now = window::pulse(hwnd);
            if now == last {
                break;
            }
            last = now;
        }
        Ok(())
    }

    fn wait_for(&mut self, text: &str, limit: Duration, link: &Link) -> Done<()> {
        let start = Instant::now();
        loop {
            if let Some(hwnd) = self.working().or_else(window::current) {
                let found = self.read(hwnd, false).is_ok_and(|t| !super::lines(hwnd, &t, Some(text), false).is_empty());
                if found {
                    return Ok(());
                }
            }
            if start.elapsed() >= limit {
                return Err(Halt::Failed(format!("\"{text}\" did not appear within {} ms", limit.as_millis())));
            }
            link.sleep(Duration::from_millis(80))?;
        }
    }
}

/// Krok, który klika albo pisze, a nie tylko czeka.
fn uses_input(step: &Step) -> bool {
    !matches!(step, Step::Pause(_) | Step::WaitFor { .. })
}

/// Okno najwyższego poziomu pod pikselem ekranu.
fn under(x: i32, y: i32) -> HWND {
    window::root(unsafe { WindowFromPoint(POINT { x, y }) })
}

/// Pozycja klasycznej listy albo Eksploratora, której akcją jest otwarcie.
fn is_native_item(live: &Live) -> bool {
    matches!(live.node.role, "item" | "row") && matches!(framework(&live.element).as_str(), "DirectUI" | "Win32")
}

pub(super) fn enabled(live: &Live) -> Done<()> {
    if live.node.disabled {
        return Err(Halt::Failed(format!("{} is disabled", live.name())));
    }
    Ok(())
}

pub(super) fn refuse_secret(node: &Node) -> Done<()> {
    if node.password {
        return Err(Halt::Failed(format!("this is a password field; {}", risk::USER_ONLY)));
    }
    if matches!(node.role, "edit" | "combo" | "doc" | "spinner") && risk::is_secret_field(&name_of(node)) {
        return Err(Halt::Failed(format!("this field is for payment card data or a payment code; {}", risk::USER_ONLY)));
    }
    Ok(())
}

/// Dwa kliknięcia tak blisko siebie w czasie i miejscu Windows uzna za jeden dwuklik.
fn is_double(last: (i32, i32, Instant), now: (i32, i32, Instant), limit: Duration) -> bool {
    const NEAR: u32 = 8;
    last.0.abs_diff(now.0) <= NEAR && last.1.abs_diff(now.1) <= NEAR && now.2.saturating_duration_since(last.2) <= limit
}

/// Czas dwukliku ustawiony w Windows, z zapasem na nasze własne opóźnienia.
fn double_time() -> Duration {
    Duration::from_millis(unsafe { GetDoubleClickTime() } as u64 + 150)
}

/// Akcje do wypróbowania dla danego rodzaju elementu, od najbliższej zwykłemu kliknięciu.
fn ways(role: &str) -> &'static [Way] {
    use Way::*;
    match role {
        "checkbox" => &[Toggle, Invoke],
        // Pozycja listy w Eksploratorze ma też `Invoke`, ale to już otwarcie pliku.
        "radio" | "tab" | "item" | "treeitem" | "row" => &[Select, Invoke, Toggle, Default],
        "combo" => &[Expand],
        "menuitem" => &[Expand, Invoke, Toggle, Select],
        "slider" | "spinner" => &[],
        "button" | "splitbutton" | "link" | "headeritem" => &[Invoke, Toggle, Expand, Default],
        _ => &[Invoke, Select, Toggle, Default],
    }
}

unsafe fn go(element: &IUIAutomationElement, way: Way) -> WinResult<()> {
    match way {
        Way::Invoke => pattern::<IUIAutomationInvokePattern>(element, UIA_InvokePatternId)?.Invoke(),
        Way::Toggle => pattern::<IUIAutomationTogglePattern>(element, UIA_TogglePatternId)?.Toggle(),
        Way::Select => pattern::<IUIAutomationSelectionItemPattern>(element, UIA_SelectionItemPatternId)?.Select(),
        Way::Expand => {
            let expand: IUIAutomationExpandCollapsePattern = pattern(element, UIA_ExpandCollapsePatternId)?;
            let state = expand.CurrentExpandCollapseState()?;
            if state == ExpandCollapseState_LeafNode {
                Err(Error::from(E_FAIL))
            } else if state == ExpandCollapseState_Expanded {
                expand.Collapse()
            } else {
                expand.Expand()
            }
        }
        Way::Default => {
            let legacy: IUIAutomationLegacyIAccessiblePattern = pattern(element, UIA_LegacyIAccessiblePatternId)?;
            if framework(element) != "Chrome" || legacy.CurrentDefaultAction()?.is_empty() {
                return Err(Error::from(E_FAIL));
            }
            legacy.DoDefaultAction()
        }
    }
}

pub(super) fn pattern<T: Interface>(element: &IUIAutomationElement, id: UIA_PATTERN_ID) -> WinResult<T> {
    unsafe { element.GetCurrentPatternAs(id) }
}

pub(super) fn framework(element: &IUIAutomationElement) -> String {
    unsafe { element.CurrentFrameworkId() }.map(|id| id.to_string()).unwrap_or_default()
}

/// Wpisuje wartość wprost do pola albo suwaka.
pub(super) unsafe fn fill(element: &IUIAutomationElement, text: &str) -> WinResult<()> {
    if let Ok(value) = pattern::<IUIAutomationValuePattern>(element, UIA_ValuePatternId) {
        return value.SetValue(&BSTR::from(text));
    }
    let number: f64 = text.trim().replace(',', ".").parse().map_err(|_| Error::from(E_FAIL))?;
    pattern::<IUIAutomationRangeValuePattern>(element, UIA_RangeValuePatternId)?.SetValue(number)
}

/// Piksel, w który klikamy: wskazany przez program albo środek widocznej części elementu.
fn spot(live: &Live, hwnd: HWND) -> Option<(i32, i32)> {
    let mut point = POINT::default();
    let given = unsafe { live.element.GetClickablePoint(&mut point) }.is_ok_and(|ok| ok.as_bool());
    let [left, top, right, bottom] = live.node.rect;
    let inside = |x: i32, y: i32| x >= left && x < right && y >= top && y < bottom;
    if given && inside(point.x, point.y) {
        return Some((point.x, point.y));
    }
    let frame = window::frame(hwnd);
    middle(live.node.rect, [frame.left, frame.top, frame.right, frame.bottom])
}

fn middle(rect: [i32; 4], frame: [i32; 4]) -> Option<(i32, i32)> {
    let left = rect[0].max(frame[0]);
    let top = rect[1].max(frame[1]);
    let right = rect[2].min(frame[2]);
    let bottom = rect[3].min(frame[3]);
    let middle = |a: i32, b: i32| ((a as i64 + b as i64) / 2) as i32;
    (left < right && top < bottom).then_some((middle(left, right), middle(top, bottom)))
}

/// Kontrolka Win32, którą jest element; puste, gdy to tylko część większej.
pub(super) fn handle(element: &IUIAutomationElement) -> HWND {
    unsafe { element.CurrentNativeWindowHandle() }.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aims_at_the_visible_part() {
        assert_eq!(middle([-100, 0, 100, 20], [0, 0, 500, 500]), Some((50, 10)));
        assert_eq!(middle([-1900, -200, -1800, -100], [-1920, -300, 0, 0]), Some((-1850, -150)));
        assert_eq!(middle([600, 0, 700, 20], [0, 0, 500, 500]), None);
        // Cudzy program może zgłosić dowolne liczby.
        let huge = [i32::MIN, i32::MIN, i32::MAX, i32::MAX];
        assert!(middle(huge, huge).is_some());
        assert!(middle([i32::MAX - 1, 0, i32::MAX, 9], huge).is_some());
    }

    #[test]
    fn two_quick_clicks_are_a_double_click() {
        let start = Instant::now();
        let after = |ms: u64| start + Duration::from_millis(ms);
        let limit = Duration::from_millis(650);
        assert!(is_double((10, 10, start), (12, 9, after(300)), limit));
        assert!(!is_double((10, 10, start), (60, 10, after(300)), limit));
        assert!(!is_double((10, 10, start), (10, 10, after(900)), limit));
        assert!(!is_double((i32::MIN, 0, start), (i32::MAX, 0, after(1)), limit));
    }
}
