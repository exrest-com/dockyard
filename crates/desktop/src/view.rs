//! Zamienia surowe drzewo UI na zwięzły tekst: jedna linia na element, bez pustych kontenerów
//! i powtórzeń. Czyste funkcje, bez wywołań systemowych.

const MAX_LINES: usize = 250;
const MAX_CHARS: usize = 12_000;
const NAME_LIMIT: usize = 160;

/// Element odczytany z UI Automation.
#[derive(Clone, Debug, Default)]
pub struct Node {
    pub role: &'static str,
    pub name: String,
    pub value: Option<String>,
    /// Podpowiedź albo identyfikator, przydatne, gdy element nie ma nazwy.
    pub hint: String,
    /// Lewo, góra, prawo, dół w pikselach ekranu.
    pub rect: [i32; 4],
    pub disabled: bool,
    pub focused: bool,
    pub offscreen: bool,
    pub password: bool,
    pub readonly: bool,
    /// Ma własną akcję, np. klikalna grupa na stronie.
    pub action: bool,
    pub checked: Option<bool>,
    pub selected: bool,
    pub expanded: Option<bool>,
    /// Położenie w pionie w procentach, o ile da się przewijać.
    pub scroll: Option<f64>,
    pub children: Vec<Node>,
    /// Numer elementu na liście obok drzewa.
    pub source: usize,
}

/// Linia widoku. Dwa takie same zestawy linii oznaczają, że ekran się nie zmienił.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    depth: usize,
    text: String,
    /// To, po czym element rozpozna człowiek, np. „Zapisz”.
    pub label: String,
    pub source: usize,
}

pub struct Filter<'a> {
    pub find: Option<&'a str>,
    /// Pokaż też to, co jest poza ekranem.
    pub all: bool,
    /// Widoczna część okna; elementy spoza niej są pomijane.
    pub area: [i32; 4],
}

/// Małe litery bez polskich znaków, żeby „wyslij” pasowało do „Wyślij”.
pub fn fold(text: &str) -> String {
    let plain = |c: char| match c {
        'ą' => 'a',
        'ć' => 'c',
        'ę' => 'e',
        'ł' => 'l',
        'ń' => 'n',
        'ó' => 'o',
        'ś' => 's',
        'ź' | 'ż' => 'z',
        '\u{a0}' => ' ',
        other => other,
    };
    text.chars().flat_map(char::to_lowercase).map(plain).collect()
}

/// Jedna linia bez nadmiarowych odstępów i niewidocznych znaków.
pub fn tidy(text: &str) -> String {
    // Ikony z prywatnego zakresu Unicode (Segoe Fluent Icons) nic modelowi nie mówią.
    let noise = |c: &char| matches!(c, '\u{e000}'..='\u{f8ff}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}' | '\u{fffc}');
    let clean: String = text.chars().filter(|c| !noise(c)).collect();
    clean.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn clip(text: &str, limit: usize) -> String {
    match text.char_indices().nth(limit) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

fn is_text(role: &str) -> bool {
    role == "text"
}

/// Elementy, które się klika albo wypełnia. Ich teksty to po prostu ich nazwa.
pub fn is_control(role: &str) -> bool {
    matches!(
        role,
        "button" | "link" | "checkbox" | "radio" | "combo" | "edit" | "item" | "treeitem" | "tab" | "menuitem"
            | "slider" | "spinner" | "row" | "headeritem" | "splitbutton"
    )
}

/// Dokument otwarty w przeglądarce; jego wartością jest adres.
pub fn is_page(node: &Node) -> bool {
    node.role == "doc" && node.value.as_ref().is_some_and(|v| v.contains("://"))
}

/// Kontenery warte linii nawet bez nazwy, bo mówią, że dalej jest zbiór podobnych elementów.
fn is_collection(role: &str) -> bool {
    matches!(role, "list" | "tree" | "table" | "tabs" | "menu")
}

/// Element po uproszczeniu, gotowy do wypisania.
struct Item<'a> {
    node: &'a Node,
    label: String,
    cells: Vec<String>,
    children: Vec<Item<'a>>,
}

impl Item<'_> {
    fn is_plain_text(&self) -> bool {
        is_text(self.node.role) && self.children.is_empty() && !self.node.action
    }

    fn whole_text(&self) -> String {
        let parts = std::iter::once(&self.label).chain(&self.cells).filter(|t| !t.is_empty());
        parts.cloned().collect::<Vec<_>>().join(" ")
    }

    /// Goły tekst albo komórka tabeli, której nie da się edytować.
    fn as_cell(&self, parent: &str) -> Option<String> {
        if !self.children.is_empty() {
            return None;
        }
        match self.node.role {
            "edit" if self.node.readonly => Some(self.node.value.as_deref().map(tidy).unwrap_or_default()),
            // Przeglądarki zgłaszają wiersz i jego komórki jako ten sam rodzaj elementu.
            "row" if parent == "row" => Some(self.whole_text()),
            _ => self.is_plain_text().then(|| self.label.clone()),
        }
    }
}

/// Wszystkie linie drzewa po uproszczeniu i filtrach.
pub fn lines(root: &Node, filter: &Filter) -> Vec<Line> {
    let mut items = merge_texts(root.children.iter().flat_map(|n| simplify(n, filter)).collect());
    // Panel nazwany jak okno powtarza tylko tytuł z pierwszej linii.
    if items.len() == 1 && matches!(items[0].node.role, "pane" | "group") && items[0].node.name == root.name {
        items = items.remove(0).children;
    }
    let mut out = Vec::new();
    for item in &items {
        push(item, 0, &mut out);
    }
    if let Some(needle) = filter.find.map(fold) {
        out.retain(|line: &Line| fold(&line.text).contains(&needle));
        out.iter_mut().for_each(|line| line.depth = 0);
    }
    out
}

/// Składa linie w tekst z numerami od `first`. Zwraca też, ile elementów się zmieściło.
pub fn number(lines: &[Line], first: usize) -> (String, usize) {
    let mut text = String::new();
    let mut shown = 0;
    for line in lines.iter().take(MAX_LINES) {
        let row = format!("{}#{} {}\n", " ".repeat(line.depth.min(8)), first + shown, line.text);
        if text.len() + row.len() > MAX_CHARS {
            break;
        }
        text += &row;
        shown += 1;
    }
    if shown < lines.len() {
        text += &format!(
            "[cut: {shown} of {} elements shown; use look with find:\"text\" or scroll to see the rest]\n",
            lines.len()
        );
    }
    (text, shown)
}

fn visible(node: &Node, filter: &Filter) -> bool {
    let ([l, t, r, b], area) = (node.rect, filter.area);
    if filter.all {
        return true;
    }
    !node.offscreen && r > l && b > t && l < area[2] && r > area[0] && t < area[3] && b > area[1]
}

/// Zwraca element z uproszczonym wnętrzem albo — gdy sam nic nie wnosi — tylko jego dzieci.
fn simplify<'a>(node: &'a Node, filter: &Filter) -> Vec<Item<'a>> {
    // Paski przewijania i przyciski okna zastępują `scroll` i `windows`.
    if matches!(node.role, "scrollbar" | "thumb" | "titlebar" | "separator") {
        return Vec::new();
    }
    let children: Vec<Item> = node.children.iter().flat_map(|n| simplify(n, filter)).collect();
    let mut item = Item { node, label: tidy(&node.name), cells: Vec::new(), children: merge_texts(children) };
    if !visible(node, filter) {
        return item.children;
    }
    if is_control(node.role) || is_clickable_block(&item) {
        absorb_texts(&mut item);
        return vec![item];
    }
    // Kontener nazwany tak samo jak to, co w nim jest, mówi dwa razy to samo.
    item.children.retain(|c| !(c.is_plain_text() && c.label == item.label));
    let echo = item.children.len() == 1 && item.children[0].label == item.label;
    let named = !item.label.is_empty() && !echo;
    let has_value = node.value.as_ref().is_some_and(|v| !v.trim().is_empty());
    let keep = match node.role {
        "text" | "image" => named,
        "doc" => named || has_value || node.focused,
        role if is_collection(role) => !item.children.is_empty() || node.scroll.is_some(),
        "progress" | "calendar" => true,
        _ => named || node.scroll.is_some() || node.focused,
    };
    if keep { vec![item] } else { item.children }
}

/// Klikalny blok na stronie, np. kafelek bez roli przycisku. Strony podpinają kliknięcia także pod
/// całe sekcje, więc liczy się tylko taki, który ma w środku sam krótki tekst.
fn is_clickable_block(item: &Item) -> bool {
    let texts: usize = item.children.iter().map(|c| c.label.len()).sum();
    item.node.action
        && matches!(item.node.role, "group" | "pane" | "image")
        && item.children.iter().all(Item::is_plain_text)
        && (!item.label.is_empty() || texts > 0)
        && texts < NAME_LIMIT
}

/// Wciąga teksty z wnętrza przycisku, linku czy wiersza do jego własnej linii.
fn absorb_texts(item: &mut Item) {
    let node = item.node;
    if node.role == "edit" {
        // Treść pola jest już w jego wartości; w polach edytora stron dzieci to jego akapity.
        item.children.retain(|c| !is_text(c.node.role));
        return;
    }
    let known = fold(&item.label);
    let mut cells: Vec<String> = Vec::new();
    item.children.retain(|child| {
        if child.node.role == "image" && child.children.is_empty() && (known.contains(&fold(&child.label))) {
            return false;
        }
        let Some(cell) = child.as_cell(node.role) else { return true };
        if !cell.is_empty() && !known.contains(&fold(&cell)) && !cells.contains(&cell) {
            cells.push(cell);
        }
        false
    });
    // Zagnieżdżony link lub przycisk o tej samej nazwie to ten sam cel.
    if item.children.len() == 1 && item.children[0].children.is_empty() {
        let child = &item.children[0];
        let same = !child.label.is_empty() && child.label == item.label && child.node.value.is_none();
        if same && child.node.checked.is_none() && child.cells.is_empty() {
            item.children.clear();
        }
    }
    if item.label.is_empty() && !cells.is_empty() {
        item.label = cells.join(if node.role == "row" { " | " } else { " " });
        cells.clear();
    }
    item.cells = cells;
}

/// Skleja kawałki tekstu leżące obok siebie w jednym wierszu ekranu.
fn merge_texts(items: Vec<Item>) -> Vec<Item> {
    let mut out: Vec<Item> = Vec::new();
    for item in items {
        if let Some(last) = out.last_mut().filter(|l| l.is_plain_text() && item.is_plain_text()) {
            if last.label == item.label {
                continue;
            }
            let ([_, top, _, bottom], [_, t, _, b]) = (last.node.rect, item.node.rect);
            let middle = (t + b) / 2;
            if middle > top && middle < bottom && last.label.len() + item.label.len() < NAME_LIMIT {
                last.label = format!("{} {}", last.label, item.label);
                continue;
            }
        }
        out.push(item);
    }
    out
}

fn push(item: &Item, depth: usize, out: &mut Vec<Line>) {
    out.push(Line { depth, text: describe(item), label: item.label.clone(), source: item.node.source });
    for child in &item.children {
        push(child, depth + 1, out);
    }
}

fn describe(item: &Item) -> String {
    let node = item.node;
    let mut text = if is_text(node.role) { String::new() } else { node.role.to_owned() };
    let mut add = |part: String| {
        if !text.is_empty() {
            text.push(' ');
        }
        text += &part;
    };
    if !item.label.is_empty() {
        add(format!("\"{}\"", clip(&item.label, NAME_LIMIT)));
    } else if !node.hint.is_empty() {
        add(format!("({})", clip(&tidy(&node.hint), 60)));
    }
    if !item.cells.is_empty() {
        add(format!("| {}", clip(&item.cells.join(" | "), NAME_LIMIT)));
    }
    let value = node.value.as_deref().map(tidy).unwrap_or_default();
    let field = matches!(node.role, "edit" | "combo");
    if !node.password && value != item.label && (field || !value.is_empty()) {
        add(format!("= \"{}\"", clip(&value, NAME_LIMIT)));
    }
    let states = [
        (node.password, "[password]"),
        (node.checked == Some(true), "[checked]"),
        (node.selected, "[selected]"),
        (node.expanded == Some(true), "[expanded]"),
        (node.expanded == Some(false) && node.role == "treeitem", "[collapsed]"),
        (node.disabled, "[disabled]"),
        (node.focused, "[focused]"),
        (node.offscreen, "[offscreen]"),
        (node.readonly && node.role == "edit", "[readonly]"),
    ];
    states.iter().filter(|(on, _)| *on).for_each(|(_, state)| add((*state).to_owned()));
    if let Some(percent) = node.scroll.filter(|_| !is_control(node.role)) {
        add(format!("[scroll {percent:.0}%]"));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: [i32; 4] = [0, 0, 1000, 1000];

    fn node(role: &'static str, name: &str, children: Vec<Node>) -> Node {
        Node { role, name: name.into(), rect: [10, 10, 100, 30], children, ..Default::default() }
    }

    fn text_of(children: Vec<Node>, find: Option<&str>, all: bool) -> String {
        let root = node("window", "Okno", children);
        number(&lines(&root, &Filter { find, all, area: AREA }), 1).0
    }

    #[test]
    fn button_with_text_child_is_one_line() {
        let button = node("button", "Zapisz", vec![node("text", "Zapisz", vec![])]);
        assert_eq!(text_of(vec![button], None, false), "#1 button \"Zapisz\"\n");
    }

    #[test]
    fn unnamed_button_takes_name_from_inside_or_hint() {
        let inside = node("button", "", vec![node("group", "", vec![node("text", "Nowy", vec![])])]);
        let hinted = Node { hint: "closeButton".into(), ..node("button", "", vec![]) };
        assert_eq!(text_of(vec![inside, hinted], None, false), "#1 button \"Nowy\"\n#2 button (closeButton)\n");
    }

    #[test]
    fn empty_containers_vanish_and_collections_indent() {
        let list = node("list", "Pliki", vec![node("pane", "", vec![node("item", "a.txt", vec![])])]);
        let tree = node("pane", "", vec![node("group", "", vec![]), list]);
        assert_eq!(text_of(vec![tree], None, false), "#1 list \"Pliki\"\n #2 item \"a.txt\"\n");
    }

    #[test]
    fn row_cells_join_the_row() {
        let cell = |v: &str| Node { value: Some(v.into()), readonly: true, ..node("edit", "Kolumna", vec![]) };
        let row = node("item", "a.txt", vec![cell("a.txt"), cell("12 KB"), cell("wczoraj")]);
        assert_eq!(text_of(vec![row], None, false), "#1 item \"a.txt\" | 12 KB | wczoraj\n");
    }

    #[test]
    fn web_table_rows_and_clickable_sections() {
        let row = node("row", "", vec![node("row", "SPA", vec![]), node("row", "", vec![node("text", "szybsze", vec![])])]);
        let section = Node { action: true, ..node("group", "", vec![node("button", "Kup", vec![])]) };
        let tile = Node { action: true, ..node("group", "", vec![node("text", "Kafelek", vec![])]) };
        let expected = "#1 row \"SPA | szybsze\"\n#2 button \"Kup\"\n#3 group \"Kafelek\"\n";
        assert_eq!(text_of(vec![row, section, tile], None, false), expected);
    }

    #[test]
    fn password_value_never_shows() {
        let secret = Node { password: true, value: Some("tajne".into()), ..node("edit", "Hasło", vec![]) };
        assert_eq!(text_of(vec![secret], None, false), "#1 edit \"Hasło\" [password]\n");
    }

    #[test]
    fn states_and_values() {
        let edit = Node { value: Some("abc".into()), focused: true, ..node("edit", "Szukaj", vec![]) };
        let check = Node { checked: Some(true), disabled: true, ..node("checkbox", "Zgoda", vec![]) };
        let expected = "#1 edit \"Szukaj\" = \"abc\" [focused]\n#2 checkbox \"Zgoda\" [checked] [disabled]\n";
        assert_eq!(text_of(vec![edit, check], None, false), expected);
    }

    #[test]
    fn offscreen_only_on_request() {
        let far = Node { offscreen: true, ..node("button", "Daleko", vec![]) };
        let outside = Node { rect: [2000, 10, 2100, 30], ..node("button", "Obok", vec![]) };
        let both = vec![far, outside];
        assert_eq!(text_of(both.clone(), None, false), "");
        assert_eq!(text_of(both, None, true), "#1 button \"Daleko\" [offscreen]\n#2 button \"Obok\"\n");
    }

    #[test]
    fn find_ignores_case_and_polish_letters() {
        let nodes = vec![node("button", "Wyślij", vec![]), node("button", "Anuluj", vec![])];
        assert_eq!(text_of(nodes, Some("WYSLIJ"), false), "#1 button \"Wyślij\"\n");
    }

    #[test]
    fn texts_in_one_row_merge() {
        let below = Node { rect: [10, 50, 100, 70], ..node("text", "niżej", vec![]) };
        let nodes = vec![node("text", "Ala", vec![]), node("text", "ma kota", vec![]), below];
        assert_eq!(text_of(nodes, None, false), "#1 \"Ala ma kota\"\n#2 \"niżej\"\n");
    }

    #[test]
    fn long_views_say_they_are_cut() {
        let many: Vec<Node> = (0..400).map(|i| node("button", &format!("Przycisk {i}"), vec![])).collect();
        let text = text_of(many, None, false);
        assert!(text.contains("[cut: 250 of 400 elements shown"));
        let long: Vec<Node> = (0..200).map(|i| node("button", &format!("{i} {}", "x".repeat(150)), vec![])).collect();
        assert!(text_of(long, None, false).len() < MAX_CHARS + 200);
    }
}
