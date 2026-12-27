//! Wiersze pliku iCal: długie są w nim złamane, a parametry stoją między nazwą i wartością.

/// Dłuższe wiersze to zwykle załączniki. Reszta takiego przepada.
const LONGEST: usize = 16 * 1024;

/// Kolejne wiersze po złożeniu. Program zapisujący plik mógł złamać wiersz w środku litery, więc składamy bajty, a nie napisy.
pub struct Lines<'a> {
    rest: &'a [u8],
}

impl<'a> Lines<'a> {
    pub fn new(file: &'a [u8]) -> Self {
        Self { rest: file.strip_prefix(b"\xef\xbb\xbf").unwrap_or(file) }
    }

    /// Jeden wiersz taki, jaki jest w pliku, bez końca linii.
    fn raw(&mut self) -> Option<&'a [u8]> {
        if self.rest.is_empty() {
            return None;
        }
        let end = self.rest.iter().position(|byte| *byte == b'\n').unwrap_or(self.rest.len());
        let line = &self.rest[..end];
        self.rest = self.rest.get(end + 1..).unwrap_or_default();
        Some(line.strip_suffix(b"\r").unwrap_or(line))
    }
}

impl Iterator for Lines<'_> {
    type Item = String;

    fn next(&mut self) -> Option<String> {
        let mut whole = self.raw()?.to_vec();
        while matches!(self.rest.first(), Some(b' ' | b'\t')) {
            let more = self.raw().unwrap_or_default().get(1..).unwrap_or_default();
            whole.extend_from_slice(&more[..more.len().min(LONGEST.saturating_sub(whole.len()))]);
        }
        whole.truncate(LONGEST);
        Some(String::from_utf8_lossy(&whole).into_owned())
    }
}

/// `NAZWA;PARAMETR=wartość:treść`
#[derive(Debug, PartialEq)]
pub struct Line<'a> {
    pub name: String,
    params: Vec<(&'a str, &'a str)>,
    pub value: &'a str,
}

impl<'a> Line<'a> {
    pub fn read(line: &'a str) -> Option<Self> {
        let (mut parts, mut from, mut quoted) = (Vec::new(), 0, false);
        for (at, byte) in line.bytes().enumerate() {
            match byte {
                b'"' => quoted = !quoted,
                b';' | b':' if !quoted => {
                    parts.push(&line[from..at]);
                    from = at + 1;
                    if byte == b':' {
                        let name = parts.remove(0).trim().to_ascii_uppercase();
                        let params = parts.into_iter().filter_map(|part| part.split_once('=')).map(|(name, value)| (name.trim(), value.trim().trim_matches('"'))).collect();
                        return Some(Self { name, params, value: &line[from..] });
                    }
                }
                _ => {}
            }
        }
        None
    }

    pub fn param(&self, name: &str) -> Option<&'a str> {
        self.params.iter().find(|(one, _)| one.eq_ignore_ascii_case(name)).map(|(_, value)| *value)
    }
}

/// Tekst dla człowieka: bez sekwencji ucieczki, w jednym wierszu i nie dłuższy niż `longest` znaków.
/// `gap` staje tam, gdzie w pliku był koniec wiersza.
pub fn words(value: &str, gap: &str, longest: usize) -> Option<Box<str>> {
    let mut plain = String::new();
    let mut letters = value.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '\\' => match letters.next() {
                Some('n' | 'N') => plain.push('\n'),
                Some(other) => plain.push(other),
                None => {}
            },
            other => plain.push(other),
        }
    }
    self::plain(&plain, gap, longest)
}

/// To samo z tekstu, w którym nic nie jest ukryte za ukośnikiem.
pub fn plain(value: &str, gap: &str, longest: usize) -> Option<Box<str>> {
    let mut text = String::new();
    for part in value.lines().map(str::trim).filter(|part| !part.is_empty()) {
        if !text.is_empty() {
            text.push_str(gap);
        }
        // Znaki odwracające kierunek pisma potrafią udawać inny tekst, niż jest.
        text.extend(part.chars().filter(|letter| !letter.is_control() && !matches!(letter, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')));
    }
    let text: String = match text.char_indices().nth(longest) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text,
    };
    (!text.trim().is_empty()).then(|| text.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broken_lines_are_joined_even_inside_a_letter() {
        let file = b"\xef\xbb\xbfSUMMARY:Za\xc5\r\n \xbc\xc3\xb3\xc5\x82\xc4\x87 g\n\t\xc4\x99\xc5\x9bl\xc4\x85\r\n\r\nX:1\n  dwa";
        assert_eq!(Lines::new(file).collect::<Vec<_>>(), ["SUMMARY:Zażółć gęślą", "", "X:1 dwa"]);
        assert_eq!(Lines::new(b"").count(), 0);
        assert_eq!(Lines::new(b" a\n b").collect::<Vec<_>>(), [" ab"]);
        assert_eq!(Lines::new(b"A:\n \n \nB:").collect::<Vec<_>>(), ["A:", "B:"]);
    }

    #[test]
    fn an_endless_line_is_cut() {
        let mut file = b"ATTACH:".to_vec();
        for _ in 0..1000 {
            file.extend_from_slice(b"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\r\n ");
        }
        file.extend_from_slice(b"\r\nSUMMARY:x");
        let lines: Vec<_> = Lines::new(&file).collect();
        assert_eq!((lines[0].len(), lines[1].as_str(), lines.len()), (LONGEST, "SUMMARY:x", 2));
    }

    #[test]
    fn parameters_may_hold_anything_in_quotes() {
        let line = Line::read(r#"dtstart;TZID="Moja: strefa; druga";value=DATE-TIME:20261227T090000"#).unwrap();
        assert_eq!((line.name.as_str(), line.param("tzid"), line.param("VALUE"), line.value), ("DTSTART", Some("Moja: strefa; druga"), Some("DATE-TIME"), "20261227T090000"));
        assert_eq!(Line::read("SUMMARY:a:b;c").unwrap().value, "a:b;c");
        for wrong in ["", "SUMMARY", r#"X;A="b:c"#] {
            assert_eq!(Line::read(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn text_for_people_is_plain() {
        assert_eq!(words(r" Obiad\, a potem\; kawa \\o/ ", " ", 99).as_deref(), Some(r"Obiad, a potem; kawa \o/"));
        assert_eq!(words(r"ul. Długa 1\n\n00-001 Warszawa\N", ", ", 99).as_deref(), Some("ul. Długa 1, 00-001 Warszawa"));
        assert_eq!(words("żółw żółw", " ", 5).as_deref(), Some("żółw…"));
        assert_eq!(words("a\u{202e}b\u{7}c\\", " ", 99).as_deref(), Some("abc"));
        assert_eq!((words("", " ", 9), words(r" \n ", " ", 9), words("\u{202e}", " ", 9)), (None, None, None));
    }
}
