//! Szukanie programów, plików i ustawień, wspólne dla Startu, wyszukiwarki, wyboru aplikacji i Launchpada: lista programów, dopasowanie do zapytania i to, co z niego wynika. Listę na ekranie rysuje `list`.

pub mod calc;
pub mod icons;
pub mod list;
pub mod pages;

use canvas::stage::Cx;
use list::{Does, Image, Item};
use serde::Deserialize;
use serde_json::Value;
use words::say;

/// Program z menu Start (`list_apps`): `used` mówi, jak długo ostatnio go używano.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct App {
    pub name: String,
    pub target: String,
    pub used: u32,
}

/// Plik albo folder (`recent_files`, `find_files`) i miejsce, w którym leży.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct File {
    pub name: String,
    pub target: String,
    pub place: String,
}

/// O co proszą listy. Każda pozycja to jedno polecenie programu.
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// Otwórz i schowaj okienko (`open_from_popup`).
    Open(String),
    /// Menu pod prawym przyciskiem (`entry_menu`).
    Menu { name: String, target: String },
    /// Polecenie dla asystenta (`ask_assistant`).
    Assistant(String),
    /// Pliki dla zapytania (`find_files`); odpowiedź przychodzi do `files`.
    Files(String),
    /// Lista programów (`list_apps`); odpowiedź przychodzi do `apps`.
    Apps,
    /// Czy asystent może przyjąć polecenie (`agent_state` i `center_state`); odpowiedź przychodzi do `assistant`.
    Assistants,
    /// Schowaj okienko (`close_popup`).
    Close,
}

pub mod keys {
    pub const BACK: u16 = 0x08;
    pub const TAB: u16 = 0x09;
    pub const ENTER: u16 = 0x0d;
    pub const ESCAPE: u16 = 0x1b;
    pub const SPACE: u16 = 0x20;
    pub const PAGE_UP: u16 = 0x21;
    pub const PAGE_DOWN: u16 = 0x22;
    pub const END: u16 = 0x23;
    pub const HOME: u16 = 0x24;
    pub const LEFT: u16 = 0x25;
    pub const UP: u16 = 0x26;
    pub const RIGHT: u16 = 0x27;
    pub const DOWN: u16 = 0x28;
}

/* ---- dopasowanie ---- */

/// Litera bez znaków nad i pod nią, tak jak po rozłożeniu w Unicode, oraz „ł”, którego nie da się rozłożyć.
fn bare(c: char) -> char {
    const ALL: [(char, &str); 22] = [
        ('a', "ąàáâãäåāăǎ"), ('c', "ćçĉċč"), ('d', "ď"), ('e', "èéêëēĕėęěẽ"), ('g', "ĝğġģ"), ('h', "ĥ"), ('i', "ìíîïĩīĭįǐ"), ('j', "ĵ"), ('k', "ķ"), ('l', "łĺļľ"), ('n', "ńñņň"), ('o', "òóôõöōŏőǒ"),
        ('r', "ŕŗř"), ('s', "śŝşšș"), ('t', "ţťț"), ('u', "ùúûüũūŭůűųǔ"), ('w', "ŵẁẃẅ"), ('y', "ýÿŷỳ"), ('z', "źżž"), ('и', "й"), ('е', "ё"), ('і', "ї"),
    ];
    if c.is_ascii() {
        return c;
    }
    ALL.iter().find(|(_, marked)| marked.contains(c)).map_or(c, |(bare, _)| *bare)
}

fn is_mark(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}')
}

/// Bez wielkości liter i polskich znaków, żeby „lodz” znalazło „Łódź”.
pub fn plain(text: &str) -> String {
    text.chars().flat_map(char::to_lowercase).filter(|c| !is_mark(*c)).map(bare).collect()
}

/// Klucz do ustawiania po nazwach, jak w polskim słowniku: „ą” stoi za „a”, a obce znaki i wielkość liter nic nie zmieniają.
pub fn order(name: &str) -> Vec<(u8, char, u8)> {
    const SIGNS: &str = "_-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";
    name.trim().chars().flat_map(char::to_lowercase).filter(|c| !is_mark(*c)).map(|c| match c {
        'ą' | 'ć' | 'ę' | 'ł' | 'ń' | 'ó' | 'ś' | 'ź' => (3, bare(c), 1),
        'ż' => (3, 'z', 2),
        c if c.is_whitespace() => (0, ' ', 0),
        c => match SIGNS.find(c) {
            Some(at) => (1, char::from(at as u8), 0),
            None if c.is_numeric() => (2, c, 0),
            None => (3, bare(c), 0),
        },
    }).collect()
}

/// Pozycje pasujące wszystkimi słowami; najpierw te, których nazwa zaczyna się od zapytania. `named` podaje nazwę i dodatkowe słowa.
pub fn best<'a, T>(list: &'a [T], query: &str, most: usize, named: impl Fn(&T) -> (&str, &str)) -> Vec<&'a T> {
    let wanted = plain(query).trim().to_owned();
    let words: Vec<&str> = wanted.split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<((u8, usize), &T)> = list.iter().filter_map(|item| {
        let (name, more) = named(item);
        let name = plain(name);
        let more = plain(more);
        if !words.iter().all(|word| name.contains(word) || more.contains(word)) {
            return None;
        }
        let spaced = format!(" {name}");
        let starts = |word: &&str| spaced.match_indices(*word).any(|(at, _)| spaced[..at].ends_with(' '));
        let rank = if name.starts_with(&wanted) { 0 } else if words.iter().all(starts) { 1 } else { 2 };
        Some(((rank, name.encode_utf16().count()), item))
    }).collect();
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().take(most).map(|(_, item)| item).collect()
}

/* ---- wyniki ---- */

const LENS: &str = r#"<svg viewBox="0 0 20 20"><circle cx="8.8" cy="8.8" r="5.3"/><path d="m12.8 12.8 4 4"/></svg>"#;
const SUM: &str = r#"<svg viewBox="0 0 20 20"><path d="M5 7.5h10M5 12.5h10"/></svg>"#;
const SPARK: &str = r#"<svg viewBox="0 0 20 20"><path d="M10 3c.6 4.2 2.8 6.4 7 7-4.2.6-6.4 2.8-7 7-.6-4.2-2.8-6.4-7-7 4.2-.6 6.4-2.8 7-7Z"/></svg>"#;

pub fn lens() -> &'static str {
    LENS
}

/// To, co znaleziono, w działach.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Groups {
    pub sums: Vec<Item>,
    pub apps: Vec<Item>,
    pub pages: Vec<Item>,
    pub files: Vec<Item>,
    pub more: Vec<Item>,
}

/// Adres po znaku zapytania, jak `encodeURIComponent`.
fn encoded(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

impl App {
    pub fn item(&self) -> Item {
        Item { name: self.name.clone(), target: self.target.clone(), ..Item::default() }
    }
}

impl File {
    pub fn item(&self) -> Item {
        Item { name: self.name.clone(), target: self.target.clone(), place: self.place.clone(), ..Item::default() }
    }
}

/// Programy i pliki, które pasują do pisanego zapytania.
#[derive(Default)]
pub struct Finder {
    apps: Vec<App>,
    asked: Option<f64>,
    loaded: bool,
    assistant: bool,
    /// Na jakie zapytanie są te pliki.
    files: (String, Vec<File>),
    /// Kiedy zapytać o pliki: dopiero gdy człowiek na chwilę przestanie pisać.
    ask: Option<f64>,
    query: String,
}

/// Nowo zainstalowane programy pojawiają się bez restartu, bo lista odświeża się najwyżej tak rzadko.
const FRESH: f64 = 60_000.0;
const PAUSE: f64 = 120.0;

impl Finder {
    /// Pyta program o to, co mogło się zmienić od ostatniego otwarcia.
    pub fn refresh(&mut self, cx: &Cx, tell: &dyn Fn(Act)) {
        if self.asked.is_none_or(|asked| cx.now - asked > FRESH) {
            self.asked = Some(cx.now);
            tell(Act::Apps);
        }
        tell(Act::Assistants);
    }

    /// Zwraca, czy lista jest inna.
    pub fn set_apps(&mut self, mut apps: Vec<App>) -> bool {
        apps.sort_by_cached_key(|app| order(&app.name));
        self.loaded = true;
        let changed = self.apps != apps;
        self.apps = apps;
        changed
    }
    pub fn apps(&self) -> &[App] {
        &self.apps
    }
    /// Asystent jest włączony (`center_state.assistant`) i nic mu nie przeszkadza (`agent_state.problem`).
    pub fn set_assistant(&mut self, on: bool, problem: Option<&Value>) {
        self.assistant = on && problem.is_none_or(|problem| problem.is_null() || problem == "");
    }

    /// Nowe zapytanie, już bez odstępów na końcach.
    pub fn typed(&mut self, query: &str, cx: &mut Cx) {
        self.query = query.to_owned();
        self.files = Default::default();
        self.ask = (!query.is_empty()).then_some(cx.now + PAUSE);
    }
    pub fn query(&self) -> &str {
        &self.query
    }

    /// Woła się w każdej klatce.
    pub fn tick(&mut self, cx: &mut Cx, tell: &dyn Fn(Act)) {
        let Some(at) = self.ask else { return };
        if cx.now >= at {
            self.ask = None;
            tell(Act::Files(self.query.clone()));
        } else {
            let left = at - cx.now;
            cx.later(left);
        }
    }

    /// Odpowiedź na `Act::Files`. Ta na starsze zapytanie przepada, a pusta niczego nie zmienia. Zwraca, czy coś doszło.
    pub fn set_files(&mut self, query: &str, files: Vec<File>) -> bool {
        let good = query == self.query && !files.is_empty();
        if good {
            self.files = (query.to_owned(), files);
        }
        good
    }

    pub fn groups(&self) -> Groups {
        let query = self.query.as_str();
        let apps: Vec<Item> = best(&self.apps, query, 6, |app| (app.name.as_str(), "")).into_iter().map(App::item).collect();
        let pages = pages::pages();
        let pages = best(&pages, query, if apps.is_empty() { 6 } else { 3 }, |page| (page.name, page.words)).into_iter().map(|page| Item {
            name: page.name.into(), target: page.target(), icon: Image::Of(pages::APP.into()), fixed: true, ..Item::default()
        }).collect();
        let sums = calc::calculate(query).map(|sum| Item {
            name: sum.clone(), place: words::pick("Skopiuj wynik", "Copy the result").into(), target: "calc".into(), icon: Image::Drawing(SUM), fixed: true, does: Does::Copy(sum), ..Item::default()
        });
        let ask = self.assistant.then(|| Item {
            name: say!("Zleć asystentowi: „{query}”", "Ask the assistant: “{query}”"), target: "assistant".into(), icon: Image::Drawing(SPARK), fixed: true, does: Does::Ask(query.into()), ..Item::default()
        });
        let web = Item {
            name: say!("Szukaj „{query}” w Google", "Search “{query}” on Google"), target: format!("https://www.google.com/search?q={}", encoded(query)), icon: Image::Drawing(LENS), fixed: true, ..Item::default()
        };
        Groups { sums: sums.into_iter().collect(), apps, pages, files: self.files.1.iter().map(File::item).collect(), more: ask.into_iter().chain([web]).collect() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str], query: &str) -> String {
        best(list, query, 9, |name| (name, "")).into_iter().copied().collect::<Vec<_>>().join(",")
    }

    #[test]
    fn letters_lose_their_marks() {
        assert_eq!(plain("Łódź ĄĆĘŃÓŚŻ Café naïve"), "lodz acenosz cafe naive");
        assert_eq!(plain("e\u{301}"), "e");
        assert_eq!([bare('ž'), bare('ŵ'), bare('ů'), bare('ř'), bare('ň'), bare('ģ')], ['z', 'w', 'u', 'r', 'n', 'g']);
    }

    #[test]
    fn the_name_that_starts_with_the_words_comes_first() {
        assert_eq!(names(&["Notion", "Notatnik", "Keynote", "Moje notatki", "Lista"], "not"), "Notion,Notatnik,Moje notatki,Keynote");
        assert_eq!(names(&["Visual Studio Code", "Visual Studio", "Studio"], "stu vis"), "Visual Studio,Visual Studio Code");
        assert_eq!(names(&["Zażółć"], "ZAZOLC"), "Zażółć");
        assert_eq!(names(&["Lista"], "  "), "");
    }

    #[test]
    fn names_stand_as_in_a_polish_dictionary() {
        let mut list = ["Żaba", "Zegar", "ćma", "Cebula", "7-Zip", "Édith", "edytor", "Łódka", "Lupa", "Ananas", "ął", "VLC 2", "VLC"];
        list.sort_by_cached_key(|name| order(name));
        assert_eq!(list, ["7-Zip", "Ananas", "ął", "Cebula", "ćma", "Édith", "edytor", "Lupa", "Łódka", "VLC", "VLC 2", "Zegar", "Żaba"]);
    }

    #[test]
    fn groups_hold_what_fits_and_ways_further() {
        let mut finder = Finder::default();
        finder.set_apps(vec![App { name: "Notatnik".into(), target: "a".into(), used: 0 }]);
        finder.query = "nota & sum".into();
        let groups = finder.groups();
        assert!(groups.apps.is_empty() && groups.sums.is_empty() && groups.more.len() == 1);
        assert_eq!(groups.more[0].target, "https://www.google.com/search?q=nota%20%26%20sum");
        finder.set_assistant(true, Some(&Value::Null));
        finder.query = "12,5*8".into();
        let groups = finder.groups();
        assert_eq!((groups.sums[0].name.as_str(), groups.more[0].name.as_str()), ("100", "Zleć asystentowi: „12,5*8”"));
        finder.set_assistant(true, Some(&"kłopot".into()));
        assert_eq!(finder.groups().more.len(), 1);
        assert!(!finder.set_files("inne", vec![File::default()]) && !finder.set_files("12,5*8", Vec::new()) && finder.set_files("12,5*8", vec![File::default()]));
    }
}
