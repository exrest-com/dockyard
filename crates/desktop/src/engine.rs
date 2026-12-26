//! Narzędzia widoczne dla modelu i pamięć ostatniego widoku.

mod act;
mod consent;
mod effects;
mod find;
mod game;
mod guard;
mod items;
mod keyboard;
mod lists;
mod page;
#[cfg(test)]
mod scenes;
mod terminal;

use crate::{
    browsers,
    input,
    launch::{self, Program, Start, Target},
    link::{Apartment, Done, Halt, Link, Weight},
    risk,
    shot::{self, Frame},
    steps::{self, At, Step},
    tree::{self, Reader, Tree},
    view::{self, clip, Filter, Line},
    window,
};
use agent_api::{Image, Output};
use consent::Promise;
use guard::Ask;
use keyboard::Awaited;
use page::Mark;
use terminal::Draft;
use serde_json::Value;
use std::{
    cell::{Cell, RefCell},
    path::Path,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::HWND,
    System::SystemInformation::{GetLocalTime, GetSystemTimeAsFileTime},
    UI::{
        Accessibility::{IUIAutomationElement, IUIAutomationTextPattern, UIA_TextPatternId},
        WindowsAndMessaging::{SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE},
    },
};

const READ_LIMIT: usize = 20_000;
/// Po tym numerze liczymy znów od 1.
const LAST_NUMBER: usize = 9_000;

pub struct Engine {
    reader: Reader,
    /// Okno, nad którym pracujemy: ostatnio pokazane modelowi albo otwarte przez jego krok.
    window: Option<isize>,
    /// Okna, z których wyszły kolejne dialogi; po zamknięciu dialogu wracamy do poprzedniego.
    earlier: Vec<isize>,
    /// Teksty wpisane od ostatniego Entera, do pokazania w pytaniu o zgodę.
    drafts: RefCell<Vec<Draft>>,
    /// Ostatnie prawdziwe kliknięcie lewym przyciskiem.
    clicked: Cell<Option<(i32, i32, Instant)>>,
    /// Bieżący krok mógł wyjść ze strony: Enter albo link.
    navigates: Cell<bool>,
    /// Strona, z której właśnie wychodzimy.
    leaving: Option<Mark>,
    /// Okno i adres strony, którą w nim ostatnio czytaliśmy.
    address: Option<(isize, String)>,
    /// Pytania o cel myszy, na które człowiek zgodził się w tym kroku.
    asked: RefCell<Vec<(Ask, String)>>,
    /// Zgoda na pozycję menu z ostatniego pytania.
    agreed: RefCell<Option<Promise>>,
    /// Ta sama zgoda, gdy menu zniknęło, zanim z niej skorzystaliśmy.
    promise: RefCell<Option<Promise>>,
    /// Element, na którym nasz krok otworzył menu; mówi, czego dotyczą jego pozycje.
    opener: RefCell<Option<(IUIAutomationElement, view::Node)>>,
    /// Zdalne komputery (okno, proces i tytuł), którymi człowiek pozwolił sterować, i kiedy ostatnio ich użyto.
    remotes: RefCell<Vec<(Computer, Instant)>>,
    /// Okno z otwartymi podpowiedziami klawiszy na wstążce i to, czy wybrano już z nich jakąś literę.
    tips: Cell<Option<(isize, bool)>>,
    /// Zmiana, której nie doczekał się ostatni klawisz: dotyczy też pierwszego klawisza w następnym kroku.
    pending: Cell<Option<Awaited>>,
    /// Czy okno jest grą, żeby nie czytać go przed każdym krokiem: od kiedy, a `None` dla zwykłych okien.
    games: RefCell<Vec<(isize, Option<Instant>)>>,
    /// Gry (okno i proces), którymi człowiek pozwolił sterować.
    allowed: RefCell<Vec<(isize, u32)>>,
    /// Ostatni obraz po krokach, do sprawdzenia, czy gra w ogóle reaguje.
    last_picture: Option<(isize, Vec<u8>)>,
    seen: Seen,
    shot: Option<Frame>,
}

/// Okno, proces i tytuł okna ze zdalnym komputerem.
type Computer = (isize, u32, String);

/// Ostatni widok. Numeracja biegnie dalej z widoku na widok, więc stary numer nigdy nie wskaże
/// po cichu innego elementu.
struct Seen {
    window: isize,
    first: usize,
    next: usize,
    items: Vec<Seeing>,
    /// Wszystkie linie, do sprawdzenia, czy ekran się zmienił.
    lines: Vec<Line>,
}

/// Element w chwili, gdy model go zobaczył.
#[derive(Clone)]
struct Seeing {
    window: isize,
    element: IUIAutomationElement,
    role: &'static str,
    name: String,
    label: String,
    rect: [i32; 4],
    scrolls: bool,
}

impl Engine {
    pub fn new() -> windows::core::Result<Self> {
        let seen = Seen { window: 0, first: 1, next: 1, items: Vec::new(), lines: Vec::new() };
        Ok(Engine {
            reader: Reader::new()?,
            window: None,
            earlier: Vec::new(),
            drafts: RefCell::default(),
            clicked: Cell::default(),
            navigates: Cell::default(),
            leaving: None,
            address: None,
            asked: RefCell::default(),
            agreed: RefCell::default(),
            promise: RefCell::default(),
            opener: RefCell::default(),
            remotes: RefCell::default(),
            tips: Cell::default(),
            pending: Cell::default(),
            games: RefCell::default(),
            allowed: RefCell::default(),
            last_picture: None,
            seen,
            shot: None,
        })
    }

    pub fn call(&mut self, name: &str, args: &Value, link: &Link) -> Output {
        // Te narzędzia same wybierają okno, więc nie wracamy już do poprzednich.
        if matches!(name, "look" | "open" | "windows" | "screenshot") {
            self.earlier.clear();
            self.leaving = None;
        }
        // Gra mogła tymczasem pokazać zwykłe okno, a zamknięte okna nie mają po co zostawać na liście.
        self.games.borrow_mut().retain(|(id, game)| game.is_none() && window::exists(window::hwnd(*id)));
        let result = match name {
            "look" => self.look(args, link),
            "act" => self.act(args, link),
            "open" => self.open(args, link),
            "windows" => self.windows(args, link),
            "screenshot" => self.screenshot(args, link),
            "read" => self.read_text(args, link),
            other => Err(Halt::Failed(format!("Unknown tool \"{other}\""))),
        };
        result.unwrap_or_else(|halt| match halt {
            Halt::Stopped => Output::error("Stopped by the user."),
            Halt::Failed(text) => Output::error(text),
        })
    }

    fn look(&mut self, args: &Value, link: &Link) -> Done<Output> {
        let hwnd = pick(&args["window"])?;
        let find = args["find"].as_str().map(str::trim).filter(|f| !f.is_empty());
        let all = args["all"].as_bool().unwrap_or(false) || find.is_some();
        link.step(words::say!("Czytam okno „{}”", "Reading the window “{}”", short_title(hwnd)))?;
        let tree = self.read_ready(hwnd, all, link)?;
        Ok(Output::text(self.show(hwnd, tree, find, all)))
    }

    /// Drzewo okna razem z jego menu i dialogami.
    fn read(&self, hwnd: HWND, all: bool) -> Done<Tree> {
        if let Some(reason) = window::blocked(Some(hwnd)) {
            return Err(Halt::Failed(reason));
        }
        let mut tree = self.reader.window(hwnd, all).map_err(|error| {
            if window::exists(hwnd) {
                format!("\"{}\" does not respond: {}", window::title(hwnd), error.message())
            } else {
                "the window is closed; use `windows` to see what is open".into()
            }
        })?;
        for popup in window::popups(hwnd).into_iter().rev() {
            if !tree.contains_window(popup) {
                if let Ok(inner) = self.reader.window(popup, all) {
                    tree.put_on_top(inner);
                }
            }
        }
        Ok(tree)
    }

    /// Jak `read`, ale czeka, aż Chromium zbuduje drzewo, o które właśnie pierwszy raz poproszono.
    fn read_ready(&self, hwnd: HWND, all: bool, link: &Link) -> Done<Tree> {
        let start = Instant::now();
        loop {
            let tree = self.read(hwnd, all)?;
            if !tree::is_unready(&tree, hwnd) || start.elapsed() > Duration::from_millis(1_500) {
                return Ok(tree);
            }
            link.sleep(Duration::from_millis(100))?;
        }
    }

    /// Zapamiętuje widok i zwraca go jako tekst z numerami.
    fn show(&mut self, hwnd: HWND, tree: Tree, find: Option<&str>, all: bool) -> String {
        let lines = lines(hwnd, &tree, find, all);
        let first = if self.seen.next > LAST_NUMBER { 1 } else { self.seen.next };
        let (text, shown) = view::number(&lines, first);
        let nodes = flatten(&tree);
        let items = lines[..shown].iter().map(|line| {
            let node = nodes[line.source];
            Seeing {
                window: window::id(hwnd),
                element: tree.elements[line.source].clone(),
                role: node.role,
                name: node.name.clone(),
                label: if line.label.is_empty() { node.hint.clone() } else { line.label.clone() },
                rect: node.rect,
                scrolls: node.scroll.is_some(),
            }
        });
        let items: Vec<Seeing> = items.collect();
        let empty = match (items.is_empty(), find) {
            (false, _) => String::new(),
            (true, Some(find)) => format!("(nothing contains \"{find}\")\n"),
            (true, None) => "(no readable text here, probably a game: use `screenshot`, then `act` with [x,y], `hold`, \
                `press`, `repeat` and \"picture\":true to get a new picture after the steps)\n"
                .into(),
        };
        self.window = Some(window::id(hwnd));
        self.address = page::address(&tree).map(|address| (window::id(hwnd), address));
        self.seen = Seen {
            window: window::id(hwnd),
            first,
            next: first + shown,
            items,
            lines: if find.is_none() && !all { lines } else { self::lines(hwnd, &tree, None, false) },
        };
        format!("Window {}\n{text}{empty}", window::describe(hwnd))
    }

    /// Czeka, aż ekran zareaguje na kroki i przestanie się zmieniać, a potem go pokazuje.
    fn show_settled(&mut self, hwnd: HWND, before: Option<&[Line]>, link: &Link) -> Done<String> {
        const GAP: Duration = Duration::from_millis(30);
        let start = Instant::now();
        let mut tree = match self.settle_page(hwnd, link)? {
            Some((tree, true)) => return Ok(self.show(hwnd, tree, None, false)),
            Some((tree, false)) => tree,
            None => self.read_ready(hwnd, false, link)?,
        };
        // Stare programy oddają drzewo dopiero po sekundzie; drugi odczyt tylko podwoiłby czekanie.
        let slow = start.elapsed() > Duration::from_millis(300);
        let mut now = lines(hwnd, &tree, None, false);
        loop {
            let changed = before.is_none_or(|before| before != now);
            let limit = if changed { 1_000 } else { 300 };
            if (changed && slow) || start.elapsed() > Duration::from_millis(limit) {
                break;
            }
            link.sleep(GAP)?;
            // Dialog mógł się zamknąć razem ze swoim oknem między odczytami.
            let Ok(next_tree) = self.read(hwnd, false) else { break };
            let next = lines(hwnd, &next_tree, None, false);
            let steady = next == now;
            (tree, now) = (next_tree, next);
            if steady && changed {
                break;
            }
        }
        Ok(self.show(hwnd, tree, None, false))
    }

    fn open(&mut self, args: &Value, link: &Link) -> Done<Output> {
        let what = args["what"].as_str().ok_or("\"what\" is missing")?;
        let text = |name: &str| args[name].as_str().map(str::trim).filter(|t| !t.is_empty());
        // Wszystko sprawdzamy, zanim cokolwiek się otworzy.
        let steps = if args["then"].is_null() { Vec::new() } else { steps::parse(&args["then"], "then")? };
        self.check_steps(&steps)?;
        let target = launch::classify(what)?;
        link.step(words::say!("Otwieram „{}”", "Opening “{}”", clip(what, 80)))?;
        if let Some(reason) = window::blocked(None) {
            return Err(Halt::Failed(reason));
        }
        let mut plan = self.plan(target, text("with"), text("profile"), link)?;
        let start = match plan.launch {
            Launch::Running(id) => {
                window::activate(window::hwnd(id));
                return self.arrive(window::hwnd(id), plan.note, &steps, args, link);
            }
            Launch::Start(start) => start,
        };
        let before = Front::now();
        let since = now();
        let slow = Duration::from_secs(60); // tyle użytkownik może się namyślać nad zgodą UAC
        let started = link.detached(Apartment::Single, slow, move || launch::start(&start))?;
        started.ok_or("still waiting for Windows to open it; the user may have to answer a prompt")??;
        let found = self.wait_for_window(&before, since, plan.page, plan.program.take(), link)?;
        let Some((hwnd, sure)) = found else {
            let text = format!("Opened, but no new window appeared within 5 s. Open windows:\n{}", window::listing());
            return Ok(Output { text, image: None, failed: !steps.is_empty() });
        };
        if plan.page {
            self.leaving = Some(Mark::nothing(hwnd));
        }
        if !sure && !steps.is_empty() {
            self.window = Some(window::id(hwnd));
            let view = self.show_settled(hwnd, None, link)?;
            return Ok(Output::error(format!(
                "Opened, but this new window may not belong to it, so \"then\" was not run. If it is the right one, \
                 continue with `act`.\n{}{view}",
                plan.note
            )));
        }
        self.arrive(hwnd, plan.note, &steps, args, link)
    }

    /// Otwarte okno: wykonuje w nim dalsze kroki, jeśli są, i je pokazuje.
    fn arrive(&mut self, hwnd: HWND, note: String, steps: &[Step], args: &Value, link: &Link) -> Done<Output> {
        self.window = Some(window::id(hwnd));
        let Some(first) = steps.first() else {
            let said = self.say(args, link);
            return Ok(Output::text(note + said + &self.show_settled(hwnd, None, link)?));
        };
        // Krok po nazwie sam czeka na swój element, a np. klawisze poszłyby w okno, które się dopiero rysuje.
        if first.name().is_none() {
            self.show_settled(hwnd, None, link)?;
        }
        let mut output = self.series(steps, args, None, link)?;
        output.text.insert_str(0, &note);
        Ok(output)
    }

    /// Czym i jak otworzyć cel.
    fn plan(&self, target: Target, with: Option<&str>, profile: Option<&str>, link: &Link) -> Done<Plan> {
        let browser = with.and_then(browsers::named);
        let through = |browser: &browsers::Browser, what: Option<&str>| -> Done<Plan> {
            let (start, note) = browser.start(what, profile)?;
            let page = what.is_some();
            Ok(Plan { launch: Launch::Start(start), page, program: Some(Program::of_exe(browser.exe)), note })
        };
        let plain = |launch, page, program| Ok(Plan { launch, page, program, note: String::new() });
        // Pytanie o skojarzenie trwa chwilę, więc tylko tam, gdzie decyduje powłoka.
        let usual = with.is_none().then(|| Program::opening(&target)).flatten();
        match target {
            Target::Address(address) if with.is_some() || profile.is_some() => {
                if !address.contains("://") {
                    return Err("\"with\" and \"profile\" work only with http(s) addresses and files".into());
                }
                let chosen = if with.is_some() { browser } else { browsers::default() };
                let chosen = chosen.ok_or_else(|| format!("choose the browser in \"with\": {}", browsers::KNOWN))?;
                through(chosen, Some(&address))
            }
            Target::Address(address) => {
                let page = address.contains("://");
                plain(Launch::Start(Start::Shell(address)), page, usual)
            }
            Target::Path(path) => {
                if !path.starts_with(r"\\") && !Path::new(&path).exists() {
                    return Err(Halt::Failed(format!("\"{path}\" does not exist")));
                }
                if with.is_none() && profile.is_none() {
                    if let Some((launch, program)) = self.known_program(&path, link)? {
                        return plain(launch, false, Some(program));
                    }
                }
                if let Some(question) = launch::question(&path) {
                    let file = path.clone();
                    let work = move || launch::weight(Path::new(&file));
                    // Wskazany program może być interpreterem, więc wtedy pytamy zawsze.
                    let usual = if with.is_none() { link.detached(Apartment::Single, Duration::from_secs(3), work)? } else { None };
                    link.confirm(question, usual.unwrap_or(Weight::Serious))?;
                }
                match (with, browser) {
                    (_, Some(browser)) => through(browser, Some(&path)),
                    (Some(name), None) => {
                        let start = self.program_with(name, path, link)?;
                        let program = if let Start::Program { exe, .. } = &start { Some(Program::of_exe(exe)) } else { None };
                        plain(Launch::Start(start), false, program)
                    }
                    (None, None) if profile.is_some() => Err("\"profile\" needs a browser in \"with\"".into()),
                    (None, None) => plain(Launch::Start(Start::Shell(path)), false, usual),
                }
            }
            Target::App(_) if with.is_some() => {
                Err("with \"with\", \"what\" must be an http(s) address or a full path of a file".into())
            }
            Target::App(name) if profile.is_some() => {
                let browser = browsers::named(&name).ok_or("\"profile\" works only with a browser")?;
                through(browser, None)
            }
            Target::App(name) => {
                let (launch, program) = self.find_app(name, link)?;
                plain(launch, false, Some(program))
            }
        }
    }

    /// Otwarcie pliku we wskazanym programie z menu Start.
    fn program_with(&self, name: &str, path: String, link: &Link) -> Done<Start> {
        let wanted = name.to_owned();
        let work = move || launch::all().ok().and_then(|apps| launch::exe_of(&apps, &wanted));
        let found = link.detached(Apartment::Single, Duration::from_secs(10), work)?;
        let exe = found.flatten().ok_or_else(|| format!("\"{name}\" cannot be used to open files; open it without \"with\""))?;
        if risk::runs_files(&exe.file_name().unwrap_or_default().to_string_lossy()) {
            link.confirm(words::say!("Uruchomić „{path}” w programie „{name}”?", "Run “{path}” in “{name}”?"), Weight::Serious)?;
        }
        Ok(Start::Program { exe, args: vec![path] })
    }

    fn find_app(&self, name: String, link: &Link) -> Done<(Launch, Program)> {
        let work = move || -> Result<(Launch, Program, Option<String>), String> {
            let apps = launch::all().map_err(|e| format!("could not read the Start menu: {}", e.message()))?;
            if let Some(app) = launch::find(&apps, &name) {
                return ready(app);
            }
            let path = launch::built_in(&name).ok_or_else(|| {
                format!(
                    "no app called \"{name}\". If one of the installed names below is the same program under another \
                     name, call `open` again with it. Another program or another part of a game is not the same: \
                     then say that it is not installed and what is there instead. Installed: {}",
                    launch::names(&apps)
                )
            })?;
            let program = Program::of_exe(&path);
            Ok((Launch::Start(Start::Shell(path)), program, None))
        };
        let found = link.detached(Apartment::Single, Duration::from_secs(10), work)?;
        let (launch, program, question) = found.ok_or("the Start menu does not respond")??;
        if let Some(question) = question {
            link.confirm(question, Weight::Serious)?;
        }
        Ok((launch, program))
    }

    /// Program podany ścieżką, który i tak jest w menu Start albo na pulpicie.
    fn known_program(&self, path: &str, link: &Link) -> Done<Option<(Launch, Program)>> {
        if !path.to_lowercase().ends_with(".exe") {
            return Ok(None);
        }
        let path = path.to_owned();
        let work = move || launch::all().ok().and_then(|apps| launch::known_at(&apps, &path).and_then(|app| ready(app).ok()));
        let found = link.detached(Apartment::Single, Duration::from_secs(10), work)?;
        // Skrót, o który trzeba by pytać, nie zastępuje pytania o samą ścieżkę.
        Ok(found.flatten().filter(|(.., question)| question.is_none()).map(|(launch, program, _)| (launch, program)))
    }

    /// Okno otwartego programu i to, czy na pewno do niego należy. Okna, które człowiek otworzył albo
    /// wybrał w tym czasie, pomijamy. `since` to chwila uruchomienia.
    fn wait_for_window(
        &self,
        before: &Front,
        since: u64,
        page: bool,
        program: Option<Program>,
        link: &Link,
    ) -> Done<Option<(HWND, bool)>> {
        let start = Instant::now();
        let owns = |h: &HWND| program.as_ref().is_some_and(|p| p.owns(*h));
        // Program mógł oddać pracę innemu; tamten rusza wtedy dopiero po naszym uruchomieniu.
        let fresh = |h: &HWND| window::started(window::pid(*h)).is_some_and(|started| started >= since);
        while start.elapsed() < Duration::from_secs(5) {
            link.sleep(Duration::from_millis(30))?;
            let new: Vec<HWND> = window::list().into_iter().filter(|h| before.is_new(*h)).collect();
            if let Some(hwnd) = new.iter().find(|h| owns(h)) {
                return Ok(Some((*hwnd, true)));
            }
            let patient = program.is_none() || start.elapsed() > Duration::from_millis(1_500);
            if let Some(hwnd) = new.iter().find(|h| patient && (program.is_none() || fresh(h))) {
                return Ok(Some((*hwnd, false)));
            }
            let Some(front) = window::foreground().filter(|h| !window::is_own(*h) && owns(h)) else { continue };
            // Nowa karta w działającej już przeglądarce zmienia jej tytuł, więc nie ma na co czekać dłużej.
            if page && before.is_renamed(front) {
                return Ok(Some((front, true)));
            }
            // Plik lub strona może się otworzyć w programie, który już działa. Jego okno bierzemy dopiero
            // po chwili, bo zwykle zaraz pojawi się nowe.
            let moved = before.front != Some(front) || page || before.is_renamed(front);
            if moved && start.elapsed() > Duration::from_millis(700) {
                return Ok(Some((front, true)));
            }
        }
        Ok(None)
    }

    fn windows(&mut self, args: &Value, link: &Link) -> Done<Output> {
        let action = args["do"].as_str().unwrap_or("list");
        if action == "list" {
            link.step(words::pick("Sprawdzam otwarte okna", "Checking the open windows").into())?;
            return Ok(Output::text(window::listing()));
        }
        if matches!(action, "close_all" | "minimize_all") {
            return self.all_windows(action == "close_all", &args["except"], link);
        }
        if args["id"].is_null() {
            return Err(Halt::Failed(format!("\"{action}\" needs \"id\"")));
        }
        let hwnd = pick(&args["id"])?;
        let title = short_title(hwnd);
        if let Some(reason) = window::blocked(Some(hwnd)) {
            return Err(Halt::Failed(reason));
        }
        match action {
            "minimize" => {
                link.step(words::say!("Minimalizuję „{title}”", "Minimising “{title}”"))?;
                window::show(hwnd, SW_MINIMIZE);
                window::within(Duration::from_millis(400), || window::is_minimized(hwnd));
                Ok(Output::text(window::listing()))
            }
            "close" => {
                link.step(words::say!("Zamykam „{title}”", "Closing “{title}”"))?;
                window::close(hwnd);
                if window::within(Duration::from_secs(1), || !window::is_visible(hwnd)) {
                    return Ok(Output::text(format!("Closed. Open windows:\n{}", window::listing())));
                }
                let view = self.show_settled(hwnd, None, link)?;
                Ok(Output::text(format!("Still open, it may be asking something:\n{view}")))
            }
            "activate" | "maximize" | "restore" => {
                link.step(words::say!("Przełączam na „{title}”", "Switching to “{title}”"))?;
                match action {
                    "maximize" => window::show(hwnd, SW_MAXIMIZE),
                    "restore" => window::show(hwnd, SW_RESTORE),
                    _ => {}
                }
                if !window::activate(hwnd) {
                    return Err("Windows did not let this window come to the front".into());
                }
                Ok(Output::text(self.show_settled(hwnd, None, link)?))
            }
            other => Err(Halt::Failed(format!("unknown action \"{other}\""))),
        }
    }

    /// Zamyka albo minimalizuje wszystko poza wyjątkami. Pytania programów o zapis zostają dla człowieka.
    fn all_windows(&mut self, close: bool, except: &Value, link: &Link) -> Done<Output> {
        let except: Vec<String> = match except {
            Value::Null => Vec::new(),
            Value::Array(some) => some.iter().map(|one| one.as_str().map_or_else(|| one.to_string(), str::to_owned)).collect(),
            _ => return Err("\"except\" must be a list".into()),
        };
        let open: Vec<_> = window::list().into_iter().map(|h| (window::id(h), window::title(h), window::program(h))).collect();
        let chosen: Vec<HWND> = window::all_but(&open, &except)?.into_iter().map(window::hwnd).collect();
        link.step(match close {
            true => words::pick("Zamykam okna", "Closing windows").into(),
            false => words::pick("Minimalizuję okna", "Minimising windows").into(),
        })?;
        if cfg!(test) {
            return Err("tests never touch the windows of this computer".into());
        }
        let (barred, free): (Vec<HWND>, Vec<HWND>) = chosen.into_iter().partition(|h| window::blocked(Some(*h)).is_some());
        let left = |h: &HWND| if close { window::is_visible(*h) } else { !window::is_minimized(*h) };
        for hwnd in free.iter().filter(|h| left(h)) {
            link.check()?;
            if close { window::close(*hwnd) } else { window::show(*hwnd, SW_MINIMIZE) }
        }
        window::within(Duration::from_secs(2), || link.check().is_err() || !free.iter().any(left));
        link.check()?;
        let named = |some: &[HWND]| some.iter().map(|h| window::describe(*h)).collect::<Vec<_>>().join("\n");
        let staying: Vec<HWND> = free.iter().copied().filter(left).collect();
        let mut text = format!("{} {} of {} windows.", if close { "Closed" } else { "Minimized" }, free.len() - staying.len(), free.len() + barred.len());
        if !staying.is_empty() {
            text += &format!("\nStill open, they may be asking the user about unsaved work. Leave the answer to the user:\n{}", named(&staying));
        }
        if !barred.is_empty() {
            text += &format!("\nSkipped, because they run as administrator:\n{}", named(&barred));
        }
        Ok(Output::text(text))
    }

    fn screenshot(&mut self, args: &Value, link: &Link) -> Done<Output> {
        let screen = args["window"].as_str().is_some_and(|w| w.eq_ignore_ascii_case("screen"));
        let hwnd = if screen { window::current().unwrap_or_default() } else { pick(&args["window"])? };
        if let Some(reason) = window::blocked((!screen).then_some(hwnd)) {
            return Err(Halt::Failed(reason));
        }
        if !screen && window::is_minimized(hwnd) {
            return Err("the window is minimized; restore it first with `windows`".into());
        }
        let subject = if screen { words::pick("ekranu", "the screen").into() } else { words::say!("okna „{}”", "the window “{}”", short_title(hwnd)) };
        link.step(words::say!("Robię zrzut {subject}", "Taking a screenshot of {subject}"))?;
        let id = window::id(hwnd);
        let monitor = move |side| {
            move || {
                crate::use_real_pixels();
                shot::of_monitor(window::hwnd(id), side)
            }
        };
        let take = |side| -> Done<(Frame, Vec<u8>)> {
            if !screen {
                return self.capture(hwnd, side, link);
            }
            let taken = link.detached(Apartment::Multi, Duration::from_secs(4), monitor(side))?;
            Ok(taken.ok_or("the screen could not be captured")??)
        };
        // Najpierw plik, bo to o niego prosił człowiek.
        let saved = if args["save"] == true { save(take(shot::FULL)?)? } else { String::new() };
        let (frame, bytes) = take(shot::MAX_SIDE)?;
        self.shot = Some(frame);
        if !screen {
            self.window = Some(window::id(hwnd));
        }
        let what = if screen { "Whole monitor".into() } else { format!("Window {}", window::describe(hwnd)) };
        Ok(Output {
            text: format!("{saved}{what}, {}x{} px. Use [x,y] of this picture as \"at\" in `act`.", frame.width, frame.height),
            image: Some(Image { mime: "image/jpeg", bytes }),
            failed: false,
        })
    }

    fn read_text(&mut self, args: &Value, link: &Link) -> Done<Output> {
        let Some(At::Element(number)) = steps::at(&args["at"])? else {
            return Err("\"at\" must be an element number".into());
        };
        let live = self.live(number)?;
        link.step(words::say!("Czytam „{}”", "Reading “{}”", clip(&live.label, 60)))?;
        if live.node.password {
            return Err("this is a password field; its content is never read".into());
        }
        // Treść całej strony zawiera też hasło odsłonięte przyciskiem „Pokaż hasło”, a nazwy elementów już nie.
        let whole = matches!(live.node.role, "group" | "pane" | "window") || view::is_page(&live.node);
        let hides = whole && self.reader.inside(&live.element, true).is_ok_and(|tree| flatten(&tree).iter().any(|n| n.password));
        let text = (!hides)
            .then(|| document_text(&live.element))
            .flatten()
            .or_else(|| live.node.value.clone().filter(|v| !v.is_empty()))
            .or_else(|| self.inner_text(&live.element))
            .unwrap_or_else(|| live.node.name.clone());
        let cut = text.chars().nth(READ_LIMIT).is_some();
        let note = if cut { "\n[cut at 20,000 characters]" } else { "" };
        Ok(Output::text(clip(&text, READ_LIMIT) + note))
    }

    /// Tekst z nazw elementów w środku, gdy program nie udostępnia treści wprost.
    fn inner_text(&self, element: &IUIAutomationElement) -> Option<String> {
        let tree = self.reader.inside(element, true).ok()?;
        let filter = Filter { find: None, all: true, area: [0; 4] };
        let labels: Vec<String> = view::lines(&tree.root, &filter).into_iter().map(|line| line.label).collect();
        Some(labels.join("\n")).filter(|text| !text.trim().is_empty())
    }
}

/// Zapisuje zrzut tam, gdzie robi to Windows. W testach nigdzie, bo to folder człowieka.
fn save((frame, png): (Frame, Vec<u8>)) -> Done<String> {
    if cfg!(test) {
        return Err("tests never write to the user's folders".into());
    }
    let folder = crate::files::screenshots().ok_or("the Screenshots folder was not found")?;
    let now = unsafe { GetLocalTime() };
    let name = format!(
        "{} {}-{:02}-{:02} {:02}{:02}{:02}",
        words::pick("Zrzut ekranu", "Screenshot"),
        now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond
    );
    let path = shot::save(&folder, &name, &png).map_err(|e| format!("the picture could not be saved: {e}"))?;
    Ok(format!("Saved in full size, {}x{} px: {}\n", frame.width, frame.height, path.display()))
}

/// Program gotowy do otwarcia i pytanie, które trzeba przedtem zadać. O okno, które już jest, nie pytamy.
fn ready(app: &launch::App) -> Result<(Launch, Program, Option<String>), String> {
    let program = Program::of_app(app);
    if let Some(hwnd) = launch::running(app) {
        return Ok((Launch::Running(hwnd), program, None));
    }
    if let Some(target) = launch::missing(app) {
        return Err(format!("the desktop has a shortcut \"{}\", but the program it points to is gone: {target}. Tell the user", app.name));
    }
    Ok((Launch::Start(Start::Shell(launch::app_path(app))), program, launch::shortcut_question(app)))
}

enum Launch {
    Running(isize),
    Start(Start),
}

struct Plan {
    launch: Launch,
    page: bool,
    /// Program, w którego oknie to się otworzy, o ile z góry wiadomo.
    program: Option<Program>,
    note: String,
}

/// Okna sprzed kroku, żeby po nim rozpoznać nowe.
pub(crate) struct Front {
    pub(crate) visible: Vec<(HWND, String)>,
    pub(crate) front: Option<HWND>,
    /// Stan licznika kliknięć człowieka.
    pub(crate) presses: u32,
}

impl Front {
    fn now() -> Self {
        let visible = window::visible().into_iter().map(|h| (h, window::title(h))).collect();
        Front { visible, front: window::foreground(), presses: input::human_presses() }
    }

    /// Człowiek sam w tym czasie coś kliknął albo zatwierdził.
    fn human_acted(&self) -> bool {
        input::human_presses() != self.presses
    }

    fn is_new(&self, hwnd: HWND) -> bool {
        !self.visible.iter().any(|(h, _)| *h == hwnd)
    }

    /// Czy nowe okno na wierzchu mógł otworzyć nasz krok, a nie człowiek zajęty czymś obok.
    pub(crate) fn explains(&self, new: HWND, working: HWND) -> bool {
        if window::pid(new) == window::pid(working) {
            return true;
        }
        // Start i wyszukiwanie otwiera tylko klawisz Windows, a ten krok obsługujemy osobno.
        let shell = ["SearchHost.exe", "StartMenuExperienceHost.exe", "ShellExperienceHost.exe"];
        let by_user = shell.iter().any(|name| window::program(new).eq_ignore_ascii_case(name));
        // Gdy na wierzchu był Dockyard, człowiek czekał na nas.
        let ours = |front: HWND| front == working || window::owned_by(front, working) || window::is_own(front);
        !by_user && self.front.is_some_and(ours)
    }

    fn is_renamed(&self, hwnd: HWND) -> bool {
        let title = window::title(hwnd);
        self.visible.iter().any(|(h, before)| *h == hwnd && *before != title)
    }
}

/// Okno wskazane przez model albo to, nad którym pracuje użytkownik.
fn pick(wanted: &Value) -> Done<HWND> {
    match wanted {
        Value::String(text) if !text.trim().is_empty() => Ok(window::find(text)?),
        Value::Number(number) => Ok(window::find(&number.to_string())?),
        _ => window::current().ok_or_else(|| "there is no open window; use `open`".into()),
    }
}

/// Teraz, w tych samych jednostkach co start procesu.
fn now() -> u64 {
    let time = unsafe { GetSystemTimeAsFileTime() };
    (time.dwHighDateTime as u64) << 32 | time.dwLowDateTime as u64
}

fn short_title(hwnd: HWND) -> String {
    clip(&window::title(hwnd), 60)
}

fn lines(hwnd: HWND, tree: &Tree, find: Option<&str>, all: bool) -> Vec<Line> {
    // Zminimalizowane okno leży poza ekranem, ale często nadal da się je czytać i obsługiwać.
    let all = all || window::is_minimized(hwnd);
    let mut area = window::frame(hwnd);
    for popup in window::popups(hwnd) {
        let r = window::frame(popup);
        area.left = area.left.min(r.left);
        area.top = area.top.min(r.top);
        area.right = area.right.max(r.right);
        area.bottom = area.bottom.max(r.bottom);
    }
    let area = [area.left, area.top, area.right, area.bottom];
    view::lines(&tree.root, &Filter { find, all, area })
}

/// Węzły drzewa ułożone tak, że indeks równa się `source`.
fn flatten(tree: &Tree) -> Vec<&view::Node> {
    fn visit<'a>(node: &'a view::Node, out: &mut [Option<&'a view::Node>]) {
        out[node.source] = Some(node);
        node.children.iter().for_each(|child| visit(child, out));
    }
    let mut out = vec![None; tree.elements.len()];
    visit(&tree.root, &mut out);
    out.into_iter().flatten().collect()
}

fn document_text(element: &IUIAutomationElement) -> Option<String> {
    let text = unsafe {
        let pattern: IUIAutomationTextPattern = element.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
        pattern.DocumentRange().ok()?.GetText(READ_LIMIT as i32 + 1).ok()?.to_string()
    };
    Some(text.replace("\r\n", "\n").replace('\r', "\n")).filter(|t| !t.trim().is_empty())
}
