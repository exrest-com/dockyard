//! Słowa okna „Pliki”: rozmiary, daty, kolejność i podział na dni, i to, co wynika z samej ścieżki.

use super::data::{Drive, DriveKind, Entry, Sort};
use crate::time::Local;
use std::{cmp::Ordering, collections::HashMap, rc::Rc, time::{SystemTime, UNIX_EPOCH}};
use words::{pick, plural, say};

/* ---- kolejność ---- */

/// Miejsce nazwy w kolejności, jak w `Intl.Collator` z `numeric`: liczby po wartości, a wielkość liter i obce znaki dopiero na końcu.
/// Policzone raz, bo przy tysiącach plików porównuje się je setki tysięcy razy.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub struct Order {
    main: Box<[u32]>,
    marks: Box<[u8]>,
    large: Box<[u8]>,
}

/// Znaki, które stoją przed cyframi, w tej kolejności.
const SIGNS: &str = " _-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";
// bez tłumaczenia od tego miejsca
/// Litery ze znakami i ich podstawy.
const MARKED: [(&str, char); 18] = [
    ("àáâãäåāăą", 'a'), ("çćĉċč", 'c'), ("ď", 'd'), ("èéêëēĕėęě", 'e'), ("ĝğġģ", 'g'), ("ĥ", 'h'), ("ìíîïĩīĭį", 'i'), ("ĵ", 'j'), ("ķ", 'k'), ("ĺļľł", 'l'), ("ñńņň", 'n'),
    ("òóôõöōŏő", 'o'), ("ŕŗř", 'r'), ("śŝşšș", 's'), ("ţťț", 't'), ("ùúûüũūŭůűų", 'u'), ("ýÿŷ", 'y'), ("źżž", 'z'),
];
/// Litery, które w polskim alfabecie są osobne.
const OWN: &str = "ąćęłńóśźż";
// bez tłumaczenia do tego miejsca

fn base(c: char) -> char {
    if c.is_ascii() { c } else { MARKED.iter().find(|(all, _)| all.contains(c)).map_or(c, |found| found.1) }
}

impl Order {
    pub fn new(name: &str) -> Self {
        let polish = !words::english();
        let (mut main, mut marks, mut large) = (Vec::with_capacity(name.len()), Vec::new(), Vec::new());
        let mut chars = name.chars().peekable();
        while let Some(c) = chars.next() {
            if ('\u{300}'..'\u{370}').contains(&c) {
                marks.push(1);
                continue;
            }
            if c.is_ascii_digit() {
                let mut digits = vec![c];
                while let Some(next) = chars.next_if(char::is_ascii_digit) {
                    digits.push(next);
                }
                let value = &digits[digits.iter().take_while(|c| **c == '0').count()..];
                main.push(0x100 + value.len() as u32);
                main.extend(value.iter().map(|c| *c as u32 - '0' as u32));
                continue;
            }
            for low in c.to_lowercase() {
                let letter = base(low);
                let own = polish.then(|| OWN.chars().position(|one| one == low)).flatten();
                main.push(match letter {
                    'a'..='z' => 0x1000 + (letter as u32 - 'a' as u32) * 16 + own.map_or(0, |at| at as u32 + 1),
                    _ => SIGNS.find(letter).map_or(0x1_0000 + letter as u32, |at| at as u32 + 1),
                });
                marks.push(u8::from(low != letter && own.is_none()));
                large.push(u8::from(low != c));
            }
        }
        Order { main: main.into(), marks: marks.into(), large: large.into() }
    }
}

fn by_name(a: &Entry, b: &Entry) -> Ordering {
    a.order.cmp(&b.order).then_with(|| Order::new(&a.path).cmp(&Order::new(&b.path)))
}

/// Foldery zawsze pierwsze. Rozmiaru nie mają, więc wtedy stoją po nazwie.
pub fn sorted(entries: impl IntoIterator<Item = Rc<Entry>>, sort: Sort, down: bool) -> Vec<Rc<Entry>> {
    let (mut folders, mut files): (Vec<_>, Vec<_>) = entries.into_iter().partition(|entry| entry.folder);
    let kinds: HashMap<String, Order> = if sort == Sort::Kind { files.iter().chain(&folders).map(|entry| (entry.kind.clone(), Order::new(&entry.kind))).collect() } else { HashMap::new() };
    let by = |a: &Rc<Entry>, b: &Rc<Entry>| {
        let first = match sort {
            Sort::Name => by_name(a, b),
            Sort::Changed => a.changed.unwrap_or(0).cmp(&b.changed.unwrap_or(0)),
            Sort::Size => a.size.unwrap_or(0).cmp(&b.size.unwrap_or(0)),
            Sort::Kind => kinds[&a.kind].cmp(&kinds[&b.kind]),
        };
        if down { first.reverse() } else { first }.then_with(|| by_name(a, b))
    };
    if sort == Sort::Size { folders.sort_by(|a, b| by_name(a, b)) } else { folders.sort_by(by) }
    files.sort_by(by);
    folders.extend(files);
    folders
}

/// Bez wielkości liter i polskich znaków, żeby „lodz” znalazło „Łódź”.
pub fn plain(text: &str) -> String {
    text.chars().flat_map(char::to_lowercase).map(base).filter(|c| !('\u{300}'..'\u{370}').contains(c)).collect()
}

/// Rozszerzenie ze ścieżki, bo nazwa skrótu go nie pokazuje.
pub fn ending(entry: &Entry) -> String {
    let file = entry.path.rsplit('\\').next().unwrap_or_default();
    match file.rfind('.') {
        Some(dot) if dot > 0 && !entry.folder => file[dot + 1..].to_lowercase(),
        _ => String::new(),
    }
}

/* ---- ścieżki ---- */

pub const COMPUTER: &str = "computer:";
pub const BIN: &str = "bin:";
pub const RECENT: &str = "recent:";

pub fn is_special(path: &str) -> bool {
    path.len() > 3 && path.strip_suffix(':').is_some_and(|name| name.bytes().all(|c| c.is_ascii_alphabetic()))
}
pub fn bare(path: &str) -> String {
    path.trim_end_matches('\\').to_lowercase()
}
pub fn same(a: &str, b: &str) -> bool {
    a == b || bare(a) == bare(b)
}
/// Czy `path` to `folder` albo coś w nim.
pub fn under(folder: &str, path: &str) -> bool {
    let (folder, path) = (bare(folder), bare(path));
    path.strip_prefix(&folder).is_some_and(|rest| rest.is_empty() || rest.starts_with('\\'))
}
/// Folder wyżej; nad dyskiem i nad miejscami specjalnymi jest „Ten komputer”.
pub fn above(path: &str) -> String {
    let short = path.trim_end_matches('\\');
    let cut = short.rfind('\\').filter(|_| !is_special(path) && !(short.starts_with("\\\\") && short.split('\\').count() <= 4));
    let Some(cut) = cut else { return COMPUTER.into() };
    let up = &short[..cut];
    if up.ends_with(':') { format!("{up}\\") } else { up.into() }
}
/// Nazwa miejsca, którego program jeszcze nie opisał.
pub fn name_of(path: &str) -> String {
    match path {
        RECENT => pick("Ostatnie", "Recent").into(),
        BIN => pick("Kosz", "Recycle Bin").into(),
        COMPUTER => pick("Ten komputer", "This PC").into(),
        _ => path.trim_end_matches('\\').rsplit('\\').next().filter(|name| !name.is_empty()).unwrap_or(path).into(),
    }
}
/// Droga do folderu z samej ścieżki.
pub fn steps(path: &str) -> Vec<(String, String)> {
    let mut list = vec![(name_of(path), path.to_owned())];
    let mut up = above(path);
    while up != COMPUTER {
        list.insert(0, (name_of(&up), up.clone()));
        up = above(&up);
    }
    list
}
/// Dysk albo komputer w sieci: od niego zależy, czy upuszczenie przenosi, czy kopiuje.
pub fn disk(path: &str) -> String {
    if path.starts_with("\\\\") { path.split('\\').take(4).collect::<Vec<_>>().join("\\") } else { path.chars().take(2).collect::<String>() }.to_lowercase()
}

/* ---- rozmiary i daty ---- */

const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];

/// Najwyżej tyle miejsc po przecinku, bez zer na końcu.
fn number(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    let (whole, rest) = text.split_once('.').map_or((text.as_str(), ""), |(whole, rest)| (whole, rest.trim_end_matches('0')));
    let whole = grouped(whole.parse().unwrap_or(0));
    if rest.is_empty() { whole } else { format!("{whole}{}{rest}", pick(',', '.')) }
}
/// „50 000” albo „50,000”. Po polsku cztery cyfry stoją razem.
pub fn grouped(value: u64) -> String {
    let digits = value.to_string();
    if digits.len() < pick(5, 4) {
        return digits;
    }
    digits.char_indices().fold(String::new(), |mut text, (at, digit)| {
        if at > 0 && (digits.len() - at) % 3 == 0 {
            text.push(pick('\u{a0}', ','));
        }
        text.push(digit);
        text
    })
}

pub fn bytes(size: u64) -> String {
    let (mut size, mut unit) = (size as f64, 0);
    while size >= 999.5 && unit < UNITS.len() - 1 {
        (size, unit) = (size / 1024.0, unit + 1);
    }
    format!("{} {}", number(size, usize::from(size < 10.0 && unit > 0)), UNITS[unit])
}
/// Dokładnie, do dymka: 259,31 GB (278 432 123 904 B).
fn exact(size: u64) -> String {
    let unit = (size.max(1).ilog2() as usize / 10).min(UNITS.len() - 1);
    if unit == 0 { bytes(size) } else { format!("{} {} ({} B)", number(size as f64 / 1024f64.powi(unit as i32), 2), UNITS[unit], grouped(size)) }
}

/// Litera dysku, o ile nie ma jej już w nazwie.
pub fn letter_of(drive: &Drive) -> &str {
    let letter = drive.path.get(..2).unwrap_or(&drive.path);
    if drive.name.contains(letter) { "" } else { letter }
}

/// Co powiedzieć o miejscu na dysku.
#[derive(Clone, PartialEq, Debug)]
pub struct Room {
    pub words: String,
    /// Zostało go mało.
    pub low: bool,
    /// Zajęta część, od 0 do 1.
    pub used: Option<f32>,
    /// Dokładnie, do dymka.
    pub hint: String,
}

pub fn room_of(drive: &Drive) -> Room {
    let letter = letter_of(drive);
    let kind = match drive.kind {
        DriveKind::Fixed if drive.portable => pick("Dysk przenośny", "Portable drive"),
        DriveKind::Fixed => pick("Dysk lokalny", "Local drive"),
        DriveKind::Removable => pick("Dysk wymienny", "Removable drive"),
        DriveKind::Network => pick("Dysk sieciowy", "Network drive"),
        DriveKind::Disc => pick("Napęd płyt", "Disc drive"),
    };
    let name = if letter.is_empty() { drive.name.clone() } else { format!("{} ({letter})", drive.name) };
    let hint = |rest: &[String]| [&[name.clone(), kind.to_owned()], rest].concat().join("\n");
    let Some(total) = drive.total.filter(|total| *total > 0) else {
        let words = match drive.kind {
            _ if drive.asked => pick("sprawdzam…", "checking…"),
            DriveKind::Network => pick("nie odpowiada", "not responding"),
            DriveKind::Disc => pick("bez płyty", "no disc"),
            _ => pick("nie da się odczytać", "cannot be read"),
        }.to_owned();
        return Room { hint: hint(&[words.clone()]), words, low: false, used: None };
    };
    if drive.kind == DriveKind::Disc {
        return Room { words: say!("{} na płycie", "{} on the disc", bytes(total)), low: false, used: None, hint: hint(&[exact(total)]) }; // płyta jest zawsze pełna
    }
    let free = drive.free.unwrap_or(0);
    let used = 1.0 - free as f64 / total as f64;
    // Na dysku z 8 TB dziesiąta część to jeszcze dużo miejsca.
    let low = (free as f64) < total as f64 * 0.1 && free < 100 << 30;
    let mut lines = Vec::new();
    if low {
        lines.push(pick("Zostało mało miejsca.", "Little space is left.").to_owned());
    }
    let percent = (used * 100.0).round();
    lines.extend([say!("Wolne: {}", "Free: {}", exact(free)), say!("Zajęte: {}, {percent}%", "Used: {}, {percent}%", exact(total.saturating_sub(free))), say!("Razem: {}", "Total: {}", exact(total))]);
    Room { words: say!("{} wolne z {}", "{} free of {}", bytes(free), bytes(total)), low, used: Some(used as f32), hint: hint(&lines) }
}

/// Długość nagrania: 0:42, 1:03:20.
pub fn length(seconds: f64) -> String {
    let all = seconds.round() as u64;
    let (h, m, s) = (all / 3600, all / 60 % 60, all % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// Zegar człowieka: teraz, w milisekundach od 1970 roku, i przesunięcie strefy w minutach w podanej chwili. Plik z lata ma letnią godzinę.
#[derive(Clone, Copy)]
pub struct Clock {
    pub now: fn() -> i64,
    pub offset: fn(i64) -> i64,
}

impl Clock {
    /// Prawdziwa godzina, tylko bez strefy, bo tę zna program.
    pub fn new() -> Self {
        Clock { now: || SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |past| past.as_millis() as i64), offset: |_| 0 }
    }
    pub fn local(&self, at: i64) -> Local {
        Local::new(at, (self.offset)(at))
    }
    pub fn today(&self) -> Local {
        self.local((self.now)())
    }

    /// `long` to miesiąc całym słowem.
    pub fn when(&self, at: Option<i64>, long: bool) -> String {
        let Some(date) = at.map(|at| self.local(at)) else { return String::new() };
        let day = match self.today().days() - date.days() {
            0 => pick("dzisiaj", "today").to_owned(),
            1 => pick("wczoraj", "yesterday").to_owned(),
            _ => format!("{} {}", if long { date.date() } else { date.brief() }, date.year),
        };
        format!("{day}, {}:{:02}", date.hour, date.minute)
    }

    /// Nagłówek grupy: Dzisiaj, Wczoraj, W tym tygodniu, W tym miesiącu, a dawniej nazwa miesiąca.
    pub fn group(&self, at: Option<i64>) -> String {
        let Some(date) = at.map(|at| self.local(at)) else { return pick("Bez daty", "No date").into() };
        let now = self.today();
        let days = now.days() - date.days();
        match days {
            ..=0 => pick("Dzisiaj", "Today").into(),
            1 => pick("Wczoraj", "Yesterday").into(),
            _ if days <= (now.weekday as i64 + 6) % 7 => pick("W tym tygodniu", "This week").into(), // tydzień zaczyna się w poniedziałek
            _ if (date.year, date.month) == (now.year, now.month) => pick("W tym miesiącu", "This month").into(),
            _ => {
                let name = date.heading();
                let first = name.chars().next().map(char::len_utf8).unwrap_or(0);
                name[..first].to_uppercase() + &name[first..]
            }
        }
    }
}

pub fn things(n: usize) -> String {
    format!("{n} {}", plural(n as u64, ["pozycja", "pozycje", "pozycji"], ["item", "items"]))
}
pub fn quoted(name: &str) -> String {
    say!("„{name}”", "“{name}”")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(names: &[&str]) -> Vec<String> {
        let mut list: Vec<_> = names.iter().map(|name| (Order::new(name), name.to_string())).collect();
        list.sort();
        list.into_iter().map(|one| one.1).collect()
    }

    #[test]
    fn names_stand_like_in_a_polish_dictionary_and_numbers_by_their_value() {
        // Wynik `Intl.Collator("pl-PL", { numeric: true })`.
        let right = "_a | ;x | .ukryty | (a) | [x] | {x} | @x | &x | #a | %x | `x | ^x | =x | ~x | $x | 1a | a - kopia.txt | a (2).txt | a b | a_b | a-b | a,b | a.b | a.txt | a'b | a+b | a9c | a10b | ab | e | é | ea | Ea | lody | łódź | Łódź | osa | ósmy | plik 2 | Plik 2 | plik 10 | resume | Resume | résumé | x! | zebra | źle | żaba | жук | 日本";
        let right: Vec<&str> = right.split(" | ").collect();
        let mut mixed = right.clone();
        mixed.reverse();
        mixed.rotate_left(17);
        assert_eq!(order(&mixed), right);
        assert_eq!(plain("Łódź ŻÓŁĆ Re\u{301}sume\u{301}"), "lodz zolc resume");
    }

    #[test]
    fn sizes_and_lengths_are_short() {
        assert_eq!([0, 999, 1000, 1536, 10_240, 1_048_064, 278_432_123_904].map(bytes), ["0 B", "999 B", "1 KB", "1,5 KB", "10 KB", "1 MB", "259 GB"]);
        assert_eq!(exact(278_432_123_904), "259,31 GB (278\u{a0}432\u{a0}123\u{a0}904 B)");
        assert_eq!([41.6, 3800.0].map(length), ["0:42", "1:03:20"]);
        assert_eq!([grouped(5000), grouped(50_000)], ["5000", "50\u{a0}000"]);
        assert_eq!([1, 3, 5, 12].map(things), ["1 pozycja", "3 pozycje", "5 pozycji", "12 pozycji"]);
    }

    #[test]
    fn paths_know_what_is_above_them() {
        assert_eq!(["C:\\A\\B", "C:\\A", "C:\\", "\\\\serwer\\dane", "\\\\serwer\\dane\\x", BIN].map(above), ["C:\\A", "C:\\", COMPUTER, COMPUTER, "\\\\serwer\\dane", COMPUTER]);
        assert!(under("C:\\", "c:\\a\\b") && under("C:\\A\\", "C:\\a") && !under("C:\\A", "C:\\Ab") && same("D:\\", "d:"));
        assert!(is_special(COMPUTER) && !is_special("C:") && !is_special("C:\\x:"));
        assert_eq!(steps("C:\\A\\B").into_iter().map(|one| one.0).collect::<Vec<_>>(), ["C:", "A", "B"]);
        assert_eq!([disk("C:\\x"), disk("\\\\S\\Dane\\x")], ["c:", "\\\\s\\dane"]);
        let file = |path: &str| ending(&Entry { path: path.into(), ..Entry::default() });
        assert_eq!([file("C:\\a.b\\zdjęcie.JPG"), file("C:\\.ukryty"), file("C:\\a.b\\bez")], ["jpg", "", ""]);
    }

    #[test]
    fn days_have_names_only_while_they_are_near() {
        // Czwartek, 17 grudnia 2026, 12:00 w Warszawie.
        const NOW: i64 = 1_797_505_200_000;
        let clock = Clock { now: || NOW, offset: |at| if at < 1_792_890_000_000 { 120 } else { 60 } };
        let day = 86_400_000;
        assert_eq!([0, 1, 3, 4, 17].map(|ago| clock.group(Some(NOW - ago * day))), ["Dzisiaj", "Wczoraj", "W tym tygodniu", "W tym miesiącu", "Listopad 2026"]);
        assert_eq!(clock.group(None), "Bez daty");
        assert_eq!([clock.when(Some(NOW), true), clock.when(Some(NOW - 90_000_000), false), clock.when(Some(NOW - 100 * day), false), clock.when(Some(NOW - 100 * day), true)], ["dzisiaj, 12:00", "wczoraj, 11:00", "8 wrz 2026, 13:00", "8 września 2026, 13:00"]);
    }

    #[test]
    fn a_drive_says_how_much_room_is_left() {
        let gb = 1u64 << 30;
        let drive = Drive { name: "Windows".into(), path: "C:\\".into(), free: Some(259 * gb), total: Some(930 * gb), ..Drive::default() };
        let room = room_of(&drive);
        assert_eq!((room.words.as_str(), room.low, letter_of(&drive)), ("259 GB wolne z 930 GB", false, "C:"));
        assert!(room.hint.starts_with("Windows (C:)\nDysk lokalny\nWolne: 259 GB (278") && room.hint.contains("72%\nRazem: 930 GB"), "{}", room.hint);
        let low = room_of(&Drive { free: Some(38 * gb), portable: true, ..drive.clone() });
        assert!(low.low && low.hint.contains("Dysk przenośny\nZostało mało miejsca.\nWolne"));
        let silent = |kind, asked| room_of(&Drive { kind, asked, free: None, total: None, ..drive.clone() }).words;
        assert_eq!([silent(DriveKind::Network, true), silent(DriveKind::Network, false), silent(DriveKind::Disc, false), silent(DriveKind::Fixed, false)], ["sprawdzam…", "nie odpowiada", "bez płyty", "nie da się odczytać"]);
    }
}
