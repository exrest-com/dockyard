//! Pliki na ekranie: listy Eksploratora, okna wyboru pliku, pobrane w przeglądarce i upuszczanie.

use super::{
    act::handle,
    guard::{name_of, Ask, Focus},
    short_title, Engine,
};
use crate::{
    clipboard,
    files::{self, Kind},
    keys, launch,
    link::{Apartment, Done, Link, Weight},
    risk,
    view::{clip, is_control, Node},
    window,
};
use std::time::Duration;
use windows::Win32::{Foundation::HWND, UI::Accessibility::IUIAutomationElement};

/// Nazwa pliku i pozostałe kolumny z listy.
pub(super) type Row = (String, Vec<String>);

impl Engine {
    pub(super) fn in_file_list(&self, element: &IUIAutomationElement) -> bool {
        self.control_of(element).is_some_and(window::in_file_list)
    }

    /// Najbliższa kontrolka Win32, w której leży element.
    fn control_of(&self, element: &IUIAutomationElement) -> Option<HWND> {
        let mut at = Some(element.clone());
        for _ in 0..8 {
            let element = at?;
            let control = handle(&element);
            if !control.is_invalid() {
                return Some(control);
            }
            at = self.reader.parent(&element).map(|(parent, _)| parent);
        }
        None
    }

    /// Wiersz listy albo folder w drzewie, w którym leży element.
    pub(super) fn listed_at(&self, element: &IUIAutomationElement, node: &Node) -> Option<(IUIAutomationElement, Node)> {
        let mut at = Some((element.clone(), node.clone()));
        for _ in 0..4 {
            let (element, node) = at?;
            if is_row(&node) || node.role == "treeitem" {
                return Some((element, node));
            }
            at = self.reader.parent(&element);
        }
        None
    }

    /// Pozycja listy, w której leży element; pod kursorem bywa sama nazwa albo ikona pliku.
    pub(super) fn row_of(&self, element: &IUIAutomationElement, node: &Node) -> Option<(IUIAutomationElement, Node)> {
        let mut at = Some((element.clone(), node.clone()));
        for _ in 0..4 {
            let (element, node) = at?;
            if is_row(&node) {
                return Some((element, node));
            }
            at = self.reader.parent(&element);
        }
        None
    }

    fn row(&self, element: &IUIAutomationElement, node: &Node) -> Row {
        // Pozostałe kolumny pozycji, m.in. „Typ”.
        let details = self.reader.inside(element, true).map(|tree| columns(&tree.root)).unwrap_or_default();
        (name_of(node), details)
    }

    /// Pozycje zaznaczone na liście plików w oknie; `None`, gdy okna nie da się odczytać.
    pub(super) fn selected(&self, hwnd: HWND) -> Option<Vec<Row>> {
        self.chosen(hwnd, false)
    }

    /// To samo, a z `trees` także pozycje zaznaczone w drzewach.
    pub(super) fn chosen(&self, hwnd: HWND, trees: bool) -> Option<Vec<Row>> {
        fn gather(node: &Node, trees: bool, out: &mut Vec<Row>) {
            if node.selected && (is_row(node) || (trees && node.role == "treeitem")) {
                out.push((name_of(node), columns(node)));
            }
            node.children.iter().for_each(|child| gather(child, trees, out));
        }
        let tree = self.reader.window(hwnd, true).ok()?;
        let mut out = Vec::new();
        gather(&tree.root, trees, &mut out);
        Some(out)
    }

    /// Pozycje zaznaczone w oknie z fokusem, odczytane raz na jedno sprawdzenie klawisza.
    pub(super) fn rows_of<'a>(&self, focus: &'a Focus) -> Option<&'a [Row]> {
        focus.rows.get_or_init(|| self.selected(focus.window)).as_deref()
    }

    /// Dwuklik w element listy plików. Puste miejsce niczego nie otwiera.
    pub(super) fn double_question(
        &self,
        element: &IUIAutomationElement,
        node: &Node,
        hwnd: HWND,
        link: &Link,
    ) -> Done<Option<(Ask, String)>> {
        match self.row_of(element, node) {
            Some((row, node)) => self.open_question(hwnd, vec![self.row(&row, &node)], link),
            None => Ok(None),
        }
    }

    /// Dwuklik albo Enter na pozycji: Eksplorator otwiera plik, a np. program do archiwów uruchamia
    /// program prosto z archiwum.
    pub(super) fn opening_question(
        &self,
        element: &IUIAutomationElement,
        node: &Node,
        hwnd: HWND,
        link: &Link,
    ) -> Done<Option<(Ask, String)>> {
        if self.in_file_list(element) {
            return self.double_question(element, node, hwnd, link);
        }
        let row = self.row_of(element, node).map(|(_, node)| node);
        let Some(node) = row.or_else(|| (node.role == "treeitem").then(|| node.clone())) else { return Ok(None) };
        let program = window::program(hwnd);
        // Edytor kodu tylko pokazuje skrypt, a wyniki w Starcie oceniamy osobno.
        let shown = window::is_browser(hwnd) || risk::opens_as_text(&program) || risk::is_launcher(&program);
        if shown {
            return Ok(None);
        }
        let mail = risk::is_messenger(&window::title(hwnd), &program);
        Ok(program_in(&name_of(&node), mail).map(|file| self.start_question(file, hwnd)))
    }

    fn start_question(&self, file: &str, hwnd: HWND) -> (Ask, String) {
        let question = words::say!("Uruchomić „{}” z okna „{}”?", "Run “{}” from the window “{}”?", shortened(file, 80), self.place(hwnd));
        (Ask::Open(question.clone()), question)
    }

    /// Enter na liście plików otwiera wszystko, co zaznaczone.
    pub(super) fn enter_question(&self, focus: &Focus, link: &Link) -> Done<Option<(Ask, String)>> {
        let Some(mut files) = self.rows_of(focus).map(<[Row]>::to_vec) else {
            return Ok(Some(self.unread_question(focus.window)));
        };
        if let Some(element) = focus.element.as_ref().filter(|_| is_row(&focus.node)) {
            let row = self.row(element, &focus.node);
            if !files.iter().any(|(name, _)| *name == row.0) {
                files.push(row);
            }
        }
        self.open_question(focus.window, files, link)
    }

    /// Usunięcie zaznaczonych pozycji, razem z nazwami, bo „zaznaczone pliki” nic człowiekowi nie mówią.
    pub(super) fn delete_question(&self, forever: bool, focus: &Focus, link: &Link) -> Done<(Ask, String)> {
        let place = self.place(focus.window);
        let how = if forever { words::pick("Usunąć trwale, z pominięciem Kosza,", "Delete for good, skipping the Recycle Bin,") } else { words::pick("Usunąć", "Delete") };
        let names: Vec<String> = match focus.on_folders {
            true => vec![name_of(&focus.node)],
            false => self.rows_of(focus).unwrap_or_default().iter().map(|(name, _)| name.clone()).collect(),
        };
        let what = if focus.on_folders { words::pick("cały folder ", "the whole folder ") } else { "" };
        let question = match names.is_empty() {
            true => words::say!("{how} zaznaczone pliki w oknie „{place}”? Nie widać, które to pliki.", "{how} the selected files in the window “{place}”? You cannot see which files they are."),
            false => words::say!("{how} {what}{} w oknie „{place}”?", "{how} {what}{} in the window “{place}”?", listed(&names)),
        };
        link.check()?;
        let easy = !forever && focus.on_files && !names.is_empty() && self.recycles(focus.window, link);
        Ok((if easy { Ask::Light("Kosz".into()) } else { Ask::Delete }, question)) // „Kosz” to nazwa szukana w oknie, bez tłumaczenia
    }

    /// Pliki usunięte w tym oknie trafią do Kosza, skąd można je odzyskać. Pendrive i sieć kasują od razu.
    pub(super) fn recycles(&self, hwnd: HWND, link: &Link) -> bool {
        let id = window::id(hwnd);
        let work = move || {
            let hwnd = window::hwnd(id);
            let usual = is_explorer(hwnd) && !window::is_dialog(hwnd) && !window::is_elevated(hwnd);
            usual && files::recycles(&files::shown_in(hwnd))
        };
        matches!(link.detached(Apartment::Single, Duration::from_secs(3), work), Ok(Some(true)))
    }

    /// Najpoważniejszy z plików o tych nazwach w folderze pokazanym w oknie.
    fn weight_of(&self, hwnd: HWND, names: Vec<String>, link: &Link) -> Done<Weight> {
        let id = window::id(hwnd);
        let work = move || {
            let folders = files::shown_in(window::hwnd(id));
            let usual = |name: &String| {
                let found = files::paths(&folders, name);
                !found.is_empty() && found.iter().all(|path| path.is_dir() || launch::weight(path) == Weight::Basic)
            };
            if names.iter().all(usual) { Weight::Basic } else { Weight::Serious }
        };
        Ok(link.detached(Apartment::Single, Duration::from_secs(3), work)?.unwrap_or(Weight::Serious))
    }

    fn unread_question(&self, hwnd: HWND) -> (Ask, String) {
        let question = words::say!("Otworzyć zaznaczone pliki w oknie „{}”? Nie udało się ich odczytać.", "Open the selected files in the window “{}”? They could not be read.", self.place(hwnd));
        (Ask::Open(question.clone()), question)
    }

    /// Otwarcie pozycji z listy: uruchamia plik albo, w oknie wyboru, oddaje go stronie.
    fn open_question(&self, hwnd: HWND, files: Vec<Row>, link: &Link) -> Done<Option<(Ask, String)>> {
        if upload_target(hwnd).is_none() {
            return self.files_question(hwnd, files, link);
        }
        let names: Vec<String> = files.iter().map(|(name, _)| name.clone()).collect();
        let judged = self.judge(hwnd, files, link)?;
        let chosen = judged.map_or(names, |all| files_only(&all));
        Ok((!chosen.is_empty()).then(|| upload_question(hwnd, &chosen, false)).flatten())
    }

    /// Przycisk „Otwórz” w oknie wyboru pliku, należącym do przeglądarki albo komunikatora.
    pub(super) fn pick_question(&self, label: &str, hwnd: HWND, link: &Link) -> Done<Option<(Ask, String)>> {
        if upload_target(hwnd).is_none() {
            return Ok(None);
        }
        let typed = window::chosen_file(hwnd).map(|text| typed_names(&text)).unwrap_or_default();
        let selected = self.selected(hwnd).unwrap_or_default();
        if risk::picks_folder(label) {
            // Strona dostanie wszystko, co jest w folderze.
            let folder = typed.into_iter().chain(selected.into_iter().map(|(name, _)| name)).take(1);
            return Ok(upload_question(hwnd, &folder.collect::<Vec<_>>(), true));
        }
        let judged = self.judge(hwnd, selected, link)?.unwrap_or_default();
        Ok(handed_over(typed, &judged).and_then(|files| upload_question(hwnd, &files, false)))
    }

    /// Polecenie „Otwórz”, „Uruchom” albo „Scal” z menu, a także program z podmenu „Otwórz za pomocą”:
    /// rozstrzyga zaznaczona pozycja.
    pub(super) fn command_question(&self, label: &str, hwnd: HWND, link: &Link) -> Done<Option<(Ask, String)>> {
        let runner = (!risk::is_open_command(label)).then_some(label);
        let around = [Some(hwnd), self.window.map(window::hwnd), window::foreground()];
        let owners: Vec<HWND> = around.into_iter().flatten().map(window::main_owner).collect();
        if !is_explorer(hwnd) && !owners.first().is_some_and(|h| is_explorer(*h)) {
            return Ok(self.other_command_question(runner, hwnd, &owners));
        }
        // Menu bywa osobnym oknem bez właściciela, a pliki leżą w oknie, nad którym pracujemy.
        let shows_files = |h: &&HWND| {
            matches!(window::class_name(**h).as_str(), "CabinetWClass" | "ExploreWClass" | "Progman" | "WorkerW")
        };
        let place = owners.iter().find(shows_files).or(owners.first()).copied().unwrap_or(hwnd);
        let Some(mut files) = self.selected(place) else { return Ok(Some(self.unread_question(place))) };
        if files.is_empty() {
            // Takie polecenie zawsze czegoś dotyczy: pozycji pod menu albo czegoś, czego nie znamy.
            let name = self.opened_on().map_or(words::pick("zaznaczony element", "the selected item").to_owned(), |(_, name)| name);
            files.push((name, Vec::new()));
        }
        let Some(program) = runner else { return self.files_question(place, files, link) };
        let names = files.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>();
        let judged = self.judge(place, files, link)?;
        let runs = judged.is_none_or(|all| all.iter().any(|(kind, _)| *kind >= Kind::Unknown));
        Ok(runs.then(|| runner_question(&names, program)))
    }

    /// To samo w innym programie, np. w archiwum albo menedżerze plików. Bez zaznaczonej pozycji „Otwórz”
    /// to zwykłe polecenie z menu „Plik”.
    fn other_command_question(&self, runner: Option<&str>, hwnd: HWND, owners: &[HWND]) -> Option<(Ask, String)> {
        let place = owners.iter().find(|h| window::class_name(**h) != "#32768" && window::pid(**h) == window::pid(hwnd))?;
        let program = window::program(*place);
        // Strony i okna wyboru pliku mają osobne pytania, a edytor pokazuje skrypt jako tekst.
        if window::is_browser(*place) || risk::opens_as_text(&program) || window::is_file_dialog(hwnd) {
            return None;
        }
        let Some(rows) = self.chosen(*place, true) else { return Some(self.unread_question(*place)) };
        let mut names: Vec<String> = rows.into_iter().map(|(name, _)| name).collect();
        // Prawy przycisk nie wszędzie zaznacza pozycję, na której otworzył menu.
        let on = self.opener.borrow().clone().and_then(|(element, node)| self.listed_at(&element, &node));
        names.extend(on.map(|(_, node)| name_of(&node)));
        let names = keys::unique(names);
        if let Some(program) = runner {
            let unclear = names.iter().any(|name| files::by_extension(name) != Kind::Document);
            return unclear.then(|| runner_question(&names, program));
        }
        let mail = risk::is_messenger(&window::title(*place), &program);
        names.iter().find_map(|name| program_in(name, mail)).map(|file| self.start_question(file, *place))
    }

    /// Rodzaj każdej pozycji; `None`, gdy powłoka nie odpowiada.
    fn judge(&self, hwnd: HWND, files: Vec<Row>, link: &Link) -> Done<Option<Vec<(Kind, String)>>> {
        let id = window::id(hwnd);
        let work = move || {
            let folders = files::shown_in(window::hwnd(id));
            let shown = files::extensions_shown();
            let judged = files.into_iter().map(|(name, details)| {
                let found = files::matching(&folders, &name);
                (files::judge(&name, &details, &found, shown), name)
            });
            judged.collect::<Vec<_>>()
        };
        link.detached(Apartment::Single, Duration::from_secs(3), work)
    }

    /// Pytanie, gdy wśród otwieranych pozycji jest program albo coś, czego nie umiemy rozpoznać.
    fn files_question(&self, hwnd: HWND, files: Vec<Row>, link: &Link) -> Done<Option<(Ask, String)>> {
        if files.is_empty() {
            return Ok(None);
        }
        let place = self.place(hwnd);
        let ask = |question: String| Ok(Some((Ask::Open(question.clone()), question)));
        let Some(mut risky) = self.judge(hwnd, files, link)? else {
            return ask(words::say!("Otworzyć zaznaczone pliki w oknie „{place}”?", "Open the selected files in the window “{place}”?"));
        };
        risky.retain(|(kind, _)| *kind >= Kind::Unknown);
        if risky.is_empty() {
            return Ok(None);
        }
        let names: Vec<String> = risky.iter().map(|(_, name)| name.clone()).collect();
        let weight = self.weight_of(hwnd, names.clone(), link)?;
        let names = listed(&names);
        let question = if risky.iter().any(|(kind, _)| *kind == Kind::Program) {
            words::say!("Uruchomić {names} z okna „{place}”?", "Run {names} from the window “{place}”?")
        } else {
            words::say!("Otworzyć {names} z okna „{place}”? Nie wiadomo, jaki to rodzaj pliku.", "Open {names} from the window “{place}”? It is not known what kind of file this is.")
        };
        if weight == Weight::Basic { Ok(Some((Ask::Light(question.clone()), question))) } else { ask(question) }
    }

    /// Upuszczenie pliku oddaje go innemu programowi, a na programie albo skrócie go uruchamia.
    pub(super) fn drop_question(
        &self,
        file: (&IUIAutomationElement, &Node),
        target: (&IUIAutomationElement, &Node, HWND),
        link: &Link,
    ) -> Done<Option<String>> {
        let in_folders = |item: &IUIAutomationElement| self.control_of(item).is_some_and(window::in_folder_tree);
        let is_folder = |node: &Node| node.role == "treeitem";
        let held = self.listed_at(file.0, file.1);
        let held = held.filter(|(item, node)| if is_folder(node) { in_folders(item) } else { self.in_file_list(item) });
        let Some((from, from_node)) = held else { return Ok(None) };
        // Przeciągnięcie zaznaczonej pozycji zabiera wszystkie zaznaczone.
        let name = name_of(&from_node);
        let selected = self.window_of(&from).and_then(|h| self.selected(h)).filter(|_| !is_folder(&from_node));
        let unread = selected.is_none() && !is_folder(&from_node);
        let mut names: Vec<String> = selected.unwrap_or_default().into_iter().map(|(name, _)| name).collect();
        if !names.contains(&name) {
            names = vec![name];
        }
        let what = match names.len() {
            _ if is_folder(&from_node) => words::pick("folder", "folder"),
            1 => words::pick("plik", "file"),
            _ => words::pick("pliki", "files"),
        };
        let names = listed(&names) + if unread { words::pick(" i być może inne zaznaczone", " and maybe other selected ones") } else { "" };
        let (to, to_node, hwnd) = target;
        if !is_explorer(hwnd) && !self.in_file_list(to) {
            return Ok(Some(words::say!("Upuścić {what} {names} w oknie „{}”?", "Drop {what} {names} in the window “{}”?", self.place(hwnd))));
        }
        let row = self.row_of(to, to_node).filter(|(row, _)| self.in_file_list(row) && !self.reader.same(row, &from));
        let Some((row, node)) = row else { return Ok(None) };
        let judged = self.judge(hwnd, vec![self.row(&row, &node)], link)?;
        let starts = judged.is_none_or(|all| all.iter().any(|(kind, _)| *kind >= Kind::Unknown));
        let onto = clip(&name_of(&node), 80);
        Ok(starts.then(|| words::say!("Upuścić {what} {names} na „{onto}”? To może uruchomić program.", "Drop {what} {names} on “{onto}”? That may run a program.")))
    }

    /// Wklejenie skopiowanych plików oddaje je stronie, rozmówcy albo innemu programowi.
    pub(super) fn paste_files_question(&self, hwnd: HWND) -> Option<(Ask, String)> {
        // W Eksploratorze i oknach wyboru pliku to zwykłe kopiowanie między folderami.
        if is_explorer(window::main_owner(hwnd)) || window::is_file_dialog(hwnd) {
            return None;
        }
        let files = clipboard::files()?;
        let place = self.place(hwnd);
        let question = match files.as_slice() {
            [] => words::say!("Wkleić skopiowane pliki w oknie „{place}”? Nie widać ich nazw.", "Paste the copied files in the window “{place}”? You cannot see their names."),
            [_] => words::say!("Wkleić plik {} w oknie „{place}”?", "Paste the file {} in the window “{place}”?", listed(&files)),
            _ => words::say!("Wkleić pliki {} w oknie „{place}”?", "Paste the files {} in the window “{place}”?", listed(&files)),
        };
        Some((Ask::Open(question.clone()), question))
    }

    /// Otwarcie pobranego pliku z okienka, paska albo strony pobierania w przeglądarce.
    pub(super) fn download_question(
        &self,
        element: &IUIAutomationElement,
        node: &Node,
        label: &str,
        hwnd: HWND,
    ) -> Option<(Ask, String)> {
        let mut file = files::named_in(label);
        let opens = risk::is_open_command(label);
        let other = !(is_control(node.role) || node.role == "text") || matches!(node.role, "tab" | "treeitem" | "edit");
        if (file.is_none() && !opens) || other || risk::spares_file(label) || !window::is_browser(hwnd) {
            return None;
        }
        let bubble = window::root(hwnd);
        let mut listed = window::owner(bubble).is_some() && risk::is_downloads(&window::title(bubble));
        let mut at = self.reader.parent(element);
        for level in 0..12 {
            let Some((element, node)) = at else { break };
            if node.role == "doc" {
                let address = node.value.unwrap_or_default();
                listed = address.contains("://downloads") || address.starts_with("about:downloads");
                break;
            }
            // Tytuł całego okna to tytuł strony, np. „Download Firefox”.
            if node.role == "window" && window::owner(bubble).is_none() {
                break;
            }
            listed |= risk::is_downloads(&node.name);
            if file.is_none() && level < 4 {
                let tree = self.reader.inside(&element, true).ok();
                file = tree.and_then(|tree| files::named_in(&columns(&tree.root).join("\n")));
            }
            at = self.reader.parent(&element);
        }
        let question = match file.filter(|_| listed) {
            Some((name, Kind::Program)) => words::say!("Uruchomić pobrany plik „{}”?", "Run the downloaded file “{}”?", clip(&name, 80)),
            Some(_) => return None,
            None if opens && listed => words::pick("Otworzyć pobrany plik? Nie wiadomo, jaki to plik.", "Open the downloaded file? It is not known what kind of file it is.").into(),
            None => return None,
        };
        Some((Ask::Open(question.clone()), question))
    }

    // --- Pasek adresu i wyszukiwarka Start ---

    /// Pasek adresu Eksploratora albo okna wyboru pliku.
    pub(super) fn is_address_field(&self, focus: &Focus) -> bool {
        let explorer = matches!(window::class_name(focus.window).as_str(), "CabinetWClass" | "ExploreWClass");
        let field = matches!(focus.node.role, "edit" | "combo");
        field && !focus.renames
            && ((explorer && !risk::is_search(&focus.node.name))
                || (risk::is_address(&focus.node.name) && window::is_file_dialog(focus.window)))
    }

    /// Enter w takim miejscu uruchamia wpisany tekst, chyba że to folder, strona, dokument albo aplikacja.
    pub(super) fn launch_question(&self, focus: &Focus, rest: &str, link: &Link) -> Done<Option<(Ask, String)>> {
        let value = focus.node.value.clone();
        let typed = self.draft(focus).text;
        let texts: Vec<String> = value.iter().chain([&typed]).filter(|t| !t.trim().is_empty()).cloned().collect();
        if texts.is_empty() && value.is_some() {
            return Ok(None);
        }
        let mut plain = !texts.is_empty();
        for text in &texts {
            plain = plain && self.is_plain(text, link)?;
        }
        if plain {
            return Ok(None);
        }
        let text = texts.first().cloned().unwrap_or_default();
        let place = start_place(focus.window);
        super::terminal::run_question(&place, &format!("{text}\n{rest}"), true).map(|question| Some((Ask::Run, question)))
    }

    fn is_plain(&self, text: &str, link: &Link) -> Done<bool> {
        let mut asked = None;
        let sure = launch::is_plain(text, |name| {
            asked = Some(name.to_owned());
            false
        });
        match asked {
            Some(name) if !sure => self.is_installed(name, link),
            _ => Ok(sure),
        }
    }

    fn is_installed(&self, name: String, link: &Link) -> Done<bool> {
        let work = move || {
            let found = launch::apps().is_ok_and(|apps| launch::best(&apps, &name).is_some());
            found || launch::built_in(&name).is_some()
        };
        Ok(link.detached(Apartment::Single, Duration::from_secs(5), work)?.unwrap_or(false))
    }

    /// „Otwórz” w panelu obok wyników wyszukiwarki Start: rozstrzyga zaznaczony wynik, a gdy go nie widać,
    /// to, co wpisano.
    pub(super) fn chosen_result_question(&self, hwnd: HWND, link: &Link) -> Done<Option<(Ask, String)>> {
        let tree = self.reader.window(hwnd, false).ok();
        let nodes = tree.as_ref().map(super::flatten).unwrap_or_default();
        let chosen: Vec<String> = nodes.iter().filter(|n| n.selected && is_row(n)).map(|n| name_of(n)).collect();
        for name in &chosen {
            let found = self.result_question(name, "item", link)?;
            if found.is_some() {
                return Ok(found);
            }
        }
        if !chosen.is_empty() {
            return Ok(None);
        }
        let typed = nodes.iter().filter(|n| n.role == "edit").find_map(|n| n.value.clone()).unwrap_or_default();
        if !typed.trim().is_empty() && self.is_plain(&typed, link)? {
            return Ok(None);
        }
        super::terminal::run_question(&start_place(hwnd), &typed, true).map(|question| Some((Ask::Run, question)))
    }

    /// Wynik w wyszukiwarce Start: aplikacja z menu Start otwiera się bez pytania, plik programu już nie.
    pub(super) fn result_question(&self, label: &str, role: &str, link: &Link) -> Done<Option<(Ask, String)>> {
        if !matches!(role, "item" | "row" | "button" | "link" | "menuitem") {
            return Ok(None);
        }
        let name = label.split(',').next().unwrap_or_default().trim();
        let program = match risk::result_kind(label) {
            _ if risk::is_executable(name) => true,
            risk::Found::Command => true,
            risk::Found::Program => !self.is_installed(name.to_owned(), link)?,
            risk::Found::Other => false,
        };
        let question = words::say!("Uruchomić „{}” z menu Start?", "Run “{}” from the Start menu?", clip(name, 80));
        Ok(program.then(|| (Ask::Open(question.clone()), question)))
    }
}

/// Program, któremu okno wyboru oddaje plik; `None`, gdy to zwykły program albo okno zapisu.
fn upload_target(hwnd: HWND) -> Option<HWND> {
    let main = window::main_owner(hwnd);
    let shares = || window::is_browser(main) || risk::is_messenger(&window::title(main), &window::program(main));
    (window::is_file_dialog(hwnd) && shares() && !window::saves_file(hwnd)).then_some(main)
}

fn upload_question(hwnd: HWND, names: &[String], folder: bool) -> Option<(Ask, String)> {
    let target = clip(&window::title(upload_target(hwnd)?), 60);
    let question = match names {
        [] if folder => words::say!("Przekazać cały wybrany folder do „{target}”? Nie widać jego nazwy.", "Share the whole selected folder with “{target}”? You cannot see its name."),
        _ if folder => words::say!("Przekazać cały folder {} do „{target}”?", "Share the whole folder {} with “{target}”?", listed(names)),
        [] => words::say!("Przekazać wybrany plik do „{target}”? Nie widać jego nazwy.", "Share the selected file with “{target}”? You cannot see its name."),
        [_] => words::say!("Przekazać plik {} do „{target}”?", "Share the file {} with “{target}”?", listed(names)),
        _ => words::say!("Przekazać pliki {} do „{target}”?", "Share the files {} with “{target}”?", listed(names)),
    };
    Some((Ask::Open(question.clone()), question))
}

fn runner_question(names: &[String], program: &str) -> (Ask, String) {
    let question = words::say!("Uruchomić {} w programie „{}”?", "Run {} in “{}”?", listed(names), clip(program, 60));
    (Ask::Open(question.clone()), question)
}

/// Program w nazwie pozycji. Przecinek bywa częścią nazwy pliku, a bywa granicą kolumn, więc liczy się
/// i całość, i każdy kawałek. `mail` = w poczcie „booking.com” to zwykle nadawca, a nie program.
fn program_in(name: &str, mail: bool) -> Option<&str> {
    let parts = std::iter::once(name).chain(name.split([',', '\t', ';'])).map(str::trim);
    parts.into_iter().find(|part| risk::is_executable(part) && !(mail && part.to_lowercase().ends_with(".com")))
}

/// Pliki, które okno wyboru zaraz odda; pusta lista, gdy nie widać których, a `None`, gdy to tylko
/// wejście do folderu. Wpisana nazwa ma pierwszeństwo: zaznaczony obok folder nic o niej nie mówi.
fn handed_over(typed: Vec<String>, judged: &[(Kind, String)]) -> Option<Vec<String>> {
    let known = !typed.is_empty() || !judged.is_empty();
    let folder = |name: &String| judged.iter().any(|(kind, other)| *kind == Kind::Folder && other == name);
    let files: Vec<String> = match typed.is_empty() {
        true => files_only(judged),
        false => typed.into_iter().filter(|name| !is_folder(name) && !folder(name)).collect(),
    };
    (!known || !files.is_empty()).then_some(files)
}

/// Nazwy bez folderów, które okno wyboru tylko otwiera.
fn files_only(judged: &[(Kind, String)]) -> Vec<String> {
    judged.iter().filter(|(kind, _)| *kind != Kind::Folder).map(|(_, name)| name.clone()).collect()
}

/// Nazwy z pola okna wyboru pliku; kilka naraz Windows zapisuje w cudzysłowach.
fn typed_names(text: &str) -> Vec<String> {
    let names: Vec<&str> = if text.contains('"') { text.split('"').collect() } else { vec![text] };
    names.into_iter().map(str::trim).filter(|n| !n.is_empty()).map(str::to_owned).collect()
}

/// Wpisana pełna ścieżka folderu tylko go otwiera. Sama nazwa nic nie mówi, bo nie znamy folderu okna.
fn is_folder(name: &str) -> bool {
    let path = std::path::Path::new(name);
    // Pytanie o cudzy serwer to już połączenie z nim, a na to nikt się jeszcze nie zgodził.
    !name.starts_with(['\\', '/']) && path.is_absolute() && path.is_dir()
}

/// Nazwy do pytania: kilka pierwszych i liczba pozostałych.
fn listed(names: &[String]) -> String {
    const SHOWN: usize = 5;
    let mut out: Vec<String> = names.iter().take(SHOWN).map(|name| words::say!("„{}”", "“{}”", shortened(name, 80))).collect();
    if names.len() > SHOWN {
        out.push(words::say!("i jeszcze {}", "and {} more", names.len() - SHOWN));
    }
    out.join(", ")
}

/// Skraca w środku, bo o tym, co się stanie, mówi koniec ścieżki: nazwa pliku i jej rozszerzenie.
pub(super) fn shortened(text: &str, limit: usize) -> String {
    let count = text.chars().count();
    if count <= limit {
        return text.to_owned();
    }
    let tail: String = text.chars().skip(count - limit * 2 / 3).collect();
    format!("{}{tail}", clip(text, limit / 3))
}

fn start_place(hwnd: HWND) -> String {
    Some(short_title(hwnd)).filter(|t| !t.is_empty()).unwrap_or_else(|| "Start".into())
}

fn is_explorer(hwnd: HWND) -> bool {
    window::program(hwnd).eq_ignore_ascii_case("explorer.exe")
}

pub(super) fn is_row(node: &Node) -> bool {
    matches!(node.role, "item" | "row")
}

/// Teksty z wnętrza pozycji listy.
fn columns(node: &Node) -> Vec<String> {
    let mut out: Vec<String> = node.value.iter().cloned().collect();
    for child in &node.children {
        out.push(child.name.clone());
        out.append(&mut columns(child));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_stay_readable() {
        let path = format!("C:\\{}\\faktura za grudzień.pdf.exe", "folder\\".repeat(30));
        let short = shortened(&path, 80);
        assert!(short.starts_with("C:\\") && short.contains('…') && short.ends_with("faktura za grudzień.pdf.exe"));
        assert!(short.chars().count() <= 81);
        let names: Vec<String> = (1..=8).map(|i| format!("{i}.pdf")).collect();
        assert_eq!(listed(&names), "„1.pdf”, „2.pdf”, „3.pdf”, „4.pdf”, „5.pdf”, i jeszcze 3");
        assert_eq!(listed(&names[..2]), "„1.pdf”, „2.pdf”");
    }

    #[test]
    fn a_typed_path_wins_over_the_selected_folder() {
        let selected = [(Kind::Folder, "Zdjęcia".to_owned())];
        let given = |typed: &[&str], selected: &[(Kind, String)]| {
            handed_over(typed.iter().map(|t| t.to_string()).collect(), selected)
        };
        assert_eq!(given(&["C:\\dane\\umowa.pdf"], &selected), Some(vec!["C:\\dane\\umowa.pdf".to_owned()]));
        // Wejście do folderu, zaznaczonego albo wpisanego, niczego nie oddaje.
        assert_eq!((given(&[], &selected), given(&["Zdjęcia"], &selected), given(&["C:\\Windows"], &[])), (None, None, None));
        assert_eq!(given(&[], &[]), Some(Vec::new()));
    }

    #[test]
    fn a_comma_does_not_hide_the_program() {
        for name in ["setup.exe", "Umowa, podpisana.exe", "Umowa; skan.scr", "setup.exe, 12 KB, Aplikacja", "a\tb.bat\t1"] {
            assert!(program_in(name, false).is_some(), "{name}");
        }
        assert_eq!(program_in("Umowa, podpisana.exe", false), Some("Umowa, podpisana.exe"));
        assert_eq!((program_in("Umowa, podpisana.pdf", false), program_in("booking.com, oferta", true)), (None, None));
    }

    #[test]
    fn typed_names_are_split() {
        assert_eq!(typed_names("\"a b.pdf\" \"c.pdf\""), ["a b.pdf", "c.pdf"]);
        assert_eq!(typed_names(" C:\\dane\\a.pdf "), ["C:\\dane\\a.pdf"]);
        // Folder o nazwie z katalogu, w którym akurat działa Dockyard, nic nie znaczy.
        assert!(!is_folder("\\\\localhost\\C$") && !is_folder("//localhost/C$"));
        assert!(is_folder("C:\\Windows") && !is_folder("src") && !is_folder("C:\\nie\\ma\\a.pdf\\"));
    }
}
