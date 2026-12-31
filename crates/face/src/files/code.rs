//! Kolory w podglądzie tekstu i kodu. To cudze pliki, więc każdy znak ogląda się raz: napis bez końca nie każe szukać go od nowa.

/// Dłuższe pliki zostają bez kolorów.
const COLORED: usize = 200_000;

const CODE: &str = "abstract as async await bool boolean break case catch char class const continue crate debugger def default defer delete do double dyn elif else enum except export extends extern false final finally float fn for from func function global go goto if impl implements import in instanceof int interface is lambda let long loop match mod module mut namespace new nil None not null of or and package pass private protected pub public raise readonly ref return select self Self short signed static str string struct super switch this throw throws trait true True False try type typeof undefined union unsafe unsigned use using var virtual void volatile where while with yield";
const SQL: &str = "select from where insert into update delete set values create table alter drop index primary key foreign references not null default and or on join left right inner outer group by order having limit offset as distinct union all case when then else end begin commit rollback if exists returning constraint unique check view trigger function grant";
const HASH: &[&str] = &["py", "rb", "sh", "bash", "zsh", "ps1", "psm1", "yml", "yaml", "toml", "ini", "cfg", "conf", "env", "dockerfile", "makefile", "gitignore", "editorconfig", "properties", "r", "pl", "tf"];
const MARKED: &[&str] = &["html", "htm", "xml", "svg", "vue", "svelte", "xaml", "csproj"];
const PLAIN: &[&str] = &["txt", "md", "markdown", "csv", "tsv", "log", "lock", "license"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ink {
    Note,
    Text,
    Number,
    Key,
}

/// Kolorowe miejsce: od i do, w bajtach.
pub type Spot = (usize, usize, Ink);

fn is_word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}
/// Tu `rest` się kończy, a bez `end` na końcu tekstu.
fn until(text: &str, from: usize, end: &str) -> usize {
    text[from..].find(end).map_or(text.len(), |at| from + at + end.len())
}
fn line_end(text: &str, from: usize) -> usize {
    text[from..].find('\n').map_or(text.len(), |at| from + at)
}

/// Napis od `from` do takiego samego znaku. `long`: może mieć wiele wierszy. Bez końca oddaje `None` i miejsce, w którym się urwał.
fn quoted(text: &str, from: usize, long: bool, most: usize) -> (Option<usize>, usize) {
    let bytes = text.as_bytes();
    let (quote, mut at, mut units) = (bytes[from], from + 1, 0);
    while at < bytes.len() {
        match bytes[at] {
            c if c == quote => return (Some(at + 1), at + 1),
            b'\n' if !long => break,
            b'\\' if at + 1 < bytes.len() && (long || bytes[at + 1] != b'\n') => at += 1,
            b'\\' => break,
            _ => {}
        }
        at += text[at..].chars().next().map_or(1, char::len_utf8);
        units += 1;
        if units > most {
            break;
        }
    }
    (None, at.min(bytes.len()))
}

/// Co i jak pokolorować w pliku o tej nazwie.
pub fn colored(text: &str, name: &str) -> Vec<Spot> {
    let file = name.to_lowercase();
    let end = file.rsplit('.').next().unwrap_or_default();
    if PLAIN.contains(&end) || text.len() > COLORED {
        return Vec::new();
    }
    let (marked, sql, hash, rust) = (MARKED.contains(&end), end == "sql", HASH.contains(&end), end == "rs");
    let known: std::collections::HashSet<&str> = if sql { SQL } else { CODE }.split(' ').collect();
    let bytes = text.as_bytes();
    let mut spots = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let rest = &text[at..];
        let found = match bytes[at] {
            b'<' if marked && rest.starts_with("<!--") => Some((until(text, at + 4, "-->"), Ink::Note)),
            b'"' if marked => rest[1..].find(['"', '\n']).filter(|end| rest.as_bytes()[1 + end] == b'"').map(|end| (at + end + 2, Ink::Text)),
            b'<' | b'/' | b'>' if marked => {
                let from = at + usize::from(bytes[at] == b'<') + usize::from(rest.starts_with("</"));
                let name = text[from..].find(|c: char| !(c.is_ascii_alphanumeric() || "_:-".contains(c))).map_or(text.len(), |end| from + end);
                if bytes[at] == b'<' && name > from { Some((name, Ink::Key)) } else if rest.starts_with("/>") { Some((at + 2, Ink::Key)) } else { (bytes[at] == b'>').then_some((at + 1, Ink::Key)) }
            }
            _ if marked => None,
            b'#' if hash => Some((line_end(text, at), Ink::Note)),
            b'-' if sql && rest.starts_with("--") => Some((line_end(text, at), Ink::Note)),
            b'/' if !hash && !sql && rest.starts_with("//") => Some((line_end(text, at), Ink::Note)),
            b'/' if !hash && rest.starts_with("/*") => Some((until(text, at + 2, "*/"), Ink::Note)),
            b'\'' if sql => quoted_sql(text, at).map(|end| (end, Ink::Text)),
            b'"' if !sql => {
                let (whole, broken) = quoted(text, at, false, usize::MAX);
                Some((whole.unwrap_or(broken), Ink::Text))
            }
            // Pojedynczy bywa też apostrofem, a w Ruście zaczyna nazwy takie jak 'static.
            b'\'' if !sql => quoted(text, at, false, if rust { if rest.starts_with("'\\") { 10 } else { 1 } } else { 400 }).0.filter(|end| !rust || *end > at + 2).map(|end| (end, Ink::Text)),
            b'`' if !hash && !sql => {
                let (whole, broken) = quoted(text, at, true, usize::MAX);
                Some((whole.unwrap_or(broken), Ink::Text))
            }
            c if c.is_ascii_digit() && (at == 0 || !is_word(bytes[at - 1])) => Some((bytes[at..].iter().position(|c| !is_word(*c) && *c != b'.').map_or(bytes.len(), |end| at + end), Ink::Number)),
            c if c.is_ascii_alphabetic() || c == b'_' => {
                let end = bytes[at..].iter().position(|c| !is_word(*c)).map_or(bytes.len(), |end| at + end);
                let word = &text[at..end];
                if !(if sql { known.contains(word.to_lowercase().as_str()) } else { known.contains(word) }) {
                    at = end;
                    continue;
                }
                Some((end, Ink::Key))
            }
            _ => None,
        };
        match found {
            Some((end, ink)) if end > at => {
                spots.push((at, end, ink));
                at = end;
            }
            _ => at += rest.chars().next().map_or(1, char::len_utf8),
        }
    }
    spots
}

/// W SQL cudzysłów w napisie pisze się dwa razy.
fn quoted_sql(text: &str, from: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut at = from + 1;
    loop {
        at += text[at..].find('\'')?;
        if bytes.get(at + 1) != Some(&b'\'') {
            return Some(at + 1);
        }
        at += 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str, name: &str) -> Vec<(String, Ink)> {
        colored(text, name).into_iter().map(|(from, to, ink)| (text[from..to].to_owned(), ink)).collect()
    }
    fn is(got: Vec<(String, Ink)>, want: &[(&str, Ink)]) {
        assert_eq!(got, want.iter().map(|(text, ink)| (text.to_string(), *ink)).collect::<Vec<_>>());
    }

    #[test]
    fn words_texts_numbers_and_notes_have_their_colours() {
        is(read("const żab = 12.5; // koniec\nlet a = 'it\\'s' + `b\n${c}` /* x", "a.js"), &[("const", Ink::Key), ("12.5", Ink::Number), ("// koniec", Ink::Note), ("let", Ink::Key), ("'it\\'s'", Ink::Text), ("`b\n${c}`", Ink::Text), ("/* x", Ink::Note)]);
        is(read("fn a(x: &'static str) { 'z' } \"bez końca\nlet", "a.rs"), &[("fn", Ink::Key), ("static", Ink::Key), ("str", Ink::Key), ("'z'", Ink::Text), ("\"bez końca", Ink::Text), ("let", Ink::Key)]);
        is(read("# nota\nnie = 3 // 2", "x.py"), &[("# nota", Ink::Note), ("3", Ink::Number), ("2", Ink::Number)]);
        is(read("<a href=\"x\">b</a><!-- c", "x.html"), &[("<a", Ink::Key), ("\"x\"", Ink::Text), (">", Ink::Key), ("</a", Ink::Key), (">", Ink::Key), ("<!-- c", Ink::Note)]);
        is(read("SELECT 'a''b' -- c", "x.sql"), &[("SELECT", Ink::Key), ("'a''b'", Ink::Text), ("-- c", Ink::Note)]);
        assert!(read("const x", "lista.txt").is_empty());
    }
}
