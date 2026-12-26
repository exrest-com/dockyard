//! Szukanie elementu po widocznej nazwie, także takiego, który dopiero się pojawi. Dzięki temu
//! model planuje kilka ekranów naprzód, zamiast oglądać każdy z osobna.

use super::{flatten, lines, page, Engine, Front, Seeing};
use crate::{
    link::{Done, Halt, Link},
    steps::Step,
    tree::Tree,
    view::{clip, fold, is_control, is_page, tidy, Line, Node},
    window,
};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;

const LIMIT: Duration = Duration::from_secs(3);
const POLL: Duration = Duration::from_millis(50);
/// Tyle czekamy na stronę, zanim uznamy, że chodzi o kartę, zakładkę albo przycisk przeglądarki.
const PAGE_FIRST: Duration = Duration::from_millis(700);

/// Do czego element ma się nadawać.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Want {
    Click,
    Field,
    List,
    Focus,
}

impl From<&Step> for Want {
    fn from(step: &Step) -> Self {
        match step {
            Step::Set { .. } | Step::Type { .. } => Want::Field,
            Step::Select { .. } => Want::List,
            Step::Focus(_) => Want::Focus,
            _ => Want::Click,
        }
    }
}

impl Want {
    fn fits(self, node: &Node) -> bool {
        let block = node.action && matches!(node.role, "group" | "pane" | "image");
        let field = match node.role {
            "edit" | "spinner" | "slider" => !node.readonly,
            "combo" => !node.readonly && node.value.is_some(),
            "doc" => !node.readonly && node.value.is_some() && !is_page(node),
            _ => false,
        };
        match self {
            // Pole wyszukiwania na stronie bywa listą rozwijaną, w którą można pisać.
            Want::Click if node.role == "combo" => !(field && is_search(&node.name)),
            Want::Click => (is_control(node.role) && node.role != "edit") || block,
            Want::Field => field,
            Want::List => matches!(node.role, "combo" | "list" | "tree" | "table" | "tabs" | "splitbutton" | "button"),
            Want::Focus => is_control(node.role) || field || block,
        }
    }
}

#[derive(Debug, PartialEq)]
struct Hit {
    source: usize,
    label: String,
    /// Leży na stronie, która może się jeszcze przesuwać.
    on_page: bool,
    /// Karta, zakładka albo przycisk samej przeglądarki.
    outside: bool,
}

impl Engine {
    /// Znajduje element i nadaje mu numer, tak jakby model właśnie go zobaczył.
    pub(super) fn find_named(&mut self, name: &str, want: Want, last: &Front, link: &Link) -> Done<(usize, String)> {
        let start = Instant::now();
        let mut told = false;
        loop {
            // Dialog poprzedniego kroku mógł się otworzyć dopiero teraz.
            self.follow(last);
            let hwnd = self.working().or_else(window::current).ok_or("the window is closed, look again")?;
            if let Ok(tree) = self.read(hwnd, false) {
                if let Some(found) = self.named_in(hwnd, &tree, name, want, start, link)? {
                    self.leaving = None;
                    return Ok(found);
                }
            } else if let Some(reason) = window::blocked(Some(hwnd)) {
                return Err(Halt::Failed(reason));
            }
            if start.elapsed() > LIMIT {
                return Err(Halt::Failed(format!("nothing suitable is named \"{}\"", clip(name, 80))));
            }
            if !told {
                link.step(words::say!("Szukam „{}”", "Looking for “{}”", clip(name, 60)))?;
                told = true;
            }
            link.sleep(POLL)?;
        }
    }

    fn named_in(
        &mut self,
        hwnd: HWND,
        tree: &Tree,
        name: &str,
        want: Want,
        start: Instant,
        link: &Link,
    ) -> Done<Option<(usize, String)>> {
        // Po Enterze albo kliknięciu linku przez chwilę widać jeszcze starą stronę.
        if self.leaving.as_ref().is_some_and(|mark| !mark.is_left(hwnd, tree)) {
            return Ok(None);
        }
        let browser = window::is_browser(hwnd);
        let Some(hit) = choose(&tree.root, &lines(hwnd, tree, None, false), name, want, browser) else { return Ok(None) };
        if hit.outside && start.elapsed() < PAGE_FIRST {
            return Ok(None);
        }
        let nodes = flatten(tree);
        let (element, node) = (&tree.elements[hit.source], nodes[hit.source]);
        if hit.on_page {
            link.sleep(Duration::from_millis(40))?;
            let still = self.reader.refresh(element).is_ok_and(|(_, now)| now.rect == node.rect && now.name == node.name);
            if !still {
                return Ok(None);
            }
        }
        let used = format!("used {} \"{}\"", node.role, clip(&hit.label, 80));
        self.seen.items.push(Seeing {
            window: window::id(hwnd),
            element: element.clone(),
            role: node.role,
            name: node.name.clone(),
            label: hit.label,
            rect: node.rect,
            scrolls: node.scroll.is_some(),
        });
        self.seen.next = self.seen.first + self.seen.items.len();
        self.window = Some(window::id(hwnd));
        self.address = page::address(tree).map(|address| (window::id(hwnd), address));
        Ok(Some((self.seen.next - 1, used)))
    }
}

/// Najlepszy element: najpierw strona przed ramką przeglądarki, potem zgodność nazwy, a na końcu
/// kolejność czytania.
fn choose(root: &Node, lines: &[Line], wanted: &str, want: Want, browser: bool) -> Option<Hit> {
    let paths = Paths::of(root);
    let has_page = browser || paths.nodes.iter().any(|n| is_page(n));
    let ads_wanted = is_ad(wanted);
    let mut best: Option<((bool, u8), Hit)> = None;
    for line in lines {
        let node = paths.nodes[line.source];
        let label = if line.label.is_empty() { tidy(&node.hint) } else { line.label.clone() };
        let Some(rank) = rank(&label, wanted).filter(|_| want.fits(node) && !node.disabled) else { continue };
        let on_page = paths.above(line.source).any(is_page);
        let outside = has_page && !on_page && !paths.in_popup(line.source);
        let key = (outside, rank);
        if best.as_ref().is_some_and(|(k, _)| *k <= key) || (!ads_wanted && paths.is_advert(line.source, &label)) {
            continue;
        }
        let (source, label) = if on_page && want == Want::Click { inner(node, wanted) } else { None }
            .unwrap_or((line.source, label));
        best = Some((key, Hit { source, label, on_page, outside }));
    }
    best.map(|(_, hit)| hit)
}

/// Link albo przycisk w środku wiersza listy: to on prowadzi dalej, a nie sam wiersz.
fn inner(node: &Node, wanted: &str) -> Option<(usize, String)> {
    if !matches!(node.role, "item" | "row" | "group" | "treeitem") {
        return None;
    }
    node.children.iter().find_map(|child| {
        let fits = matches!(child.role, "link" | "button") && !child.disabled && rank(&child.name, wanted).is_some();
        if fits { Some((child.source, tidy(&child.name))) } else { inner(child, wanted) }
    })
}

/// Zgodność nazwy, od najlepszej: cała, początek, słowa, kawałki słów.
fn rank(label: &str, wanted: &str) -> Option<u8> {
    let plain = |text: &str| fold(&tidy(text)).trim_end_matches(['.', '…', ' ']).to_owned();
    let words = |text: &str| -> Vec<String> {
        text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_owned).collect()
    };
    let (label, wanted) = (plain(label), plain(wanted));
    let (own, parts) = (words(&label), words(&wanted));
    if wanted.is_empty() || label.is_empty() {
        None
    } else if label == wanted {
        Some(0)
    } else if label.starts_with(&wanted) {
        Some(1)
    } else if parts.is_empty() {
        label.contains(&wanted).then_some(3)
    } else if parts.iter().all(|p| own.iter().any(|o| o.starts_with(p))) {
        Some(2)
    } else {
        parts.iter().all(|p| label.contains(p)).then_some(3)
    }
}

fn is_search(name: &str) -> bool {
    let name = fold(name);
    ["szuka", "search", "adres", "address"].iter().any(|word| name.contains(word))
}

/// Podpis reklamy: samo to słowo albo na początku, np. „Sponsorowane · Sklep”.
fn is_ad(text: &str) -> bool {
    let text = fold(&tidy(text));
    let short = text == "ad" || text.starts_with("ad ·") || text.starts_with("ad:") || text.starts_with("ad •");
    short || ["reklama", "reklamy", "sponsorowane", "sponsorowany", "sponsored"].iter().any(|word| {
        text.strip_prefix(word).is_some_and(|rest| !rest.starts_with(char::is_alphanumeric))
    })
}

/// Drzewo z drogą powrotną do rodziców.
struct Paths<'a> {
    nodes: Vec<&'a Node>,
    parents: Vec<usize>,
}

impl<'a> Paths<'a> {
    fn of(root: &'a Node) -> Self {
        fn visit<'a>(node: &'a Node, parent: usize, out: &mut Vec<(usize, usize, &'a Node)>) {
            out.push((node.source, parent, node));
            node.children.iter().for_each(|child| visit(child, node.source, out));
        }
        let mut all = Vec::new();
        visit(root, root.source, &mut all);
        all.sort_by_key(|(source, ..)| *source);
        Paths { nodes: all.iter().map(|(.., n)| *n).collect(), parents: all.iter().map(|(_, p, _)| *p).collect() }
    }

    /// Przodkowie od najbliższego, bez korzenia.
    fn above(&self, source: usize) -> impl Iterator<Item = &'a Node> + '_ {
        let up = |at: usize| Some(self.parents[at]).filter(|p| self.parents[*p] != *p);
        std::iter::successors(up(source), move |at| up(*at)).map(|at| self.nodes[at])
    }

    /// Menu i dialogi przeglądarki leżą na wierzchu, więc nie ustępują stronie.
    fn in_popup(&self, source: usize) -> bool {
        self.nodes[source].role == "menuitem" || self.above(source).any(|n| matches!(n.role, "window" | "menu"))
    }

    /// Reklama poznana po nazwie albo po podpisie w najbliższym otoczeniu.
    fn is_advert(&self, source: usize, label: &str) -> bool {
        fn size(node: &Node) -> usize {
            1 + node.children.iter().map(size).sum::<usize>()
        }
        fn signed(node: &Node) -> bool {
            (matches!(node.role, "text" | "group" | "link" | "button") && is_ad(&node.name)) || node.children.iter().any(signed)
        }
        // Większy blok to już cała lista wyników, w której reklama jest obok, a nie tutaj.
        is_ad(label) || self.above(source).take(5).take_while(|n| !is_page(n) && size(n) < 60).any(signed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::{self, Filter};

    fn node(role: &'static str, name: &str, children: Vec<Node>) -> Node {
        Node { role, name: name.into(), children, action: role == "link", rect: [0, 0, 9, 9], ..Default::default() }
    }

    fn page(children: Vec<Node>) -> Node {
        Node { value: Some("https://example.com/".into()), ..node("doc", "Strona", children) }
    }

    fn field(name: &str) -> Node {
        Node { value: Some(String::new()), ..node("edit", name, vec![]) }
    }

    fn pick_as(mut root: Node, wanted: &str, want: Want) -> Option<Hit> {
        fn number(node: &mut Node, next: &mut usize) {
            node.source = *next;
            *next += 1;
            node.children.iter_mut().for_each(|child| number(child, next));
        }
        number(&mut root, &mut 0);
        let lines = view::lines(&root, &Filter { find: None, all: true, area: [0; 4] });
        choose(&root, &lines, wanted, want, false)
    }

    fn pick(root: Node, wanted: &str) -> Option<String> {
        pick_as(root, wanted, Want::Click).map(|hit| hit.label)
    }

    #[test]
    fn better_name_wins_then_reading_order() {
        let window = || {
            let names = ["Nie zapisuj", "Zapisz jako szablon", "Zapisz jako...", "ZAPISZ"];
            node("window", "Okno", names.iter().map(|n| node("button", n, vec![])).collect())
        };
        assert_eq!(pick(window(), "zapisz").as_deref(), Some("ZAPISZ"));
        assert_eq!(pick(window(), "Zapisz jako").as_deref(), Some("Zapisz jako..."));
        assert_eq!(pick(window(), "szablon").as_deref(), Some("Zapisz jako szablon"));
        assert_eq!(pick(window(), "drukuj"), None);
        assert_eq!(rank("Zażółć gęślą", "gesla ZAZOLC"), Some(2));
        assert_eq!((rank("Book", "ok"), rank("+", "+"), rank("", "a"), rank("a", " ")), (Some(3), Some(0), None, None));
    }

    #[test]
    fn element_must_suit_the_step() {
        let window = || {
            let off = Node { disabled: true, ..node("button", "Szukaj", vec![]) };
            node("window", "Okno", vec![off, field("Szukaj"), node("text", "Szukaj tutaj", vec![]), node("link", "Szukaj dalej", vec![])])
        };
        assert_eq!(pick(window(), "szukaj").as_deref(), Some("Szukaj dalej"));
        assert_eq!(pick_as(window(), "szukaj", Want::Field).unwrap().source, 2);
        let search = Node { role: "combo", ..field("Szukaj") };
        assert_eq!(pick(node("window", "Okno", vec![search]), "szukaj"), None);
    }

    #[test]
    fn page_goes_before_the_browser_itself() {
        let window = |on_page: Vec<Node>| {
            let tab = node("tab", "queen", vec![]);
            node("window", "queen – Przeglądarka", vec![node("tabs", "Karty", vec![tab]), page(on_page)])
        };
        let hit = pick_as(window(vec![node("link", "Bohemian Rhapsody – Queen", vec![])]), "queen", Want::Click).unwrap();
        assert!(hit.on_page && !hit.outside && hit.label.starts_with("Bohemian"));
        let hit = pick_as(window(vec![]), "queen", Want::Click).unwrap();
        assert!(hit.outside && !hit.on_page);
    }

    #[test]
    fn adverts_are_skipped() {
        let result = |sign: &str, title: &str| {
            node("group", "", vec![node("text", sign, vec![]), node("link", title, vec![])])
        };
        let list = || node("window", "Okno", vec![page(vec![result("Sponsorowane", "Queen bilety"), result("5 minut", "Queen Live")])]);
        assert_eq!(pick(list(), "queen").as_deref(), Some("Queen Live"));
        let only = node("window", "Okno", vec![page(vec![node("link", "Reklama · Queen", vec![])])]);
        assert_eq!(pick(only, "queen"), None);
        let asked = node("window", "Okno", vec![page(vec![node("link", "Reklama", vec![])])]);
        assert_eq!(pick(asked, "reklama").as_deref(), Some("Reklama"));
        assert!(is_ad("Ad · Shop") && !is_ad("Adam") && !is_ad("Reklamacje") && !is_ad("Najlepsza reklama"));
    }

    #[test]
    fn link_inside_a_row_is_the_target() {
        let row = node("item", "Queen Live 5 minut", vec![node("link", "Queen Live", vec![]), node("button", "Więcej", vec![])]);
        let hit = pick_as(node("window", "Okno", vec![page(vec![node("list", "", vec![row])])]), "queen live", Want::Click).unwrap();
        assert_eq!((hit.label.as_str(), hit.source), ("Queen Live", 4));
    }
}
