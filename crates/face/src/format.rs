//! Tekst, który napisał model: akapity, listy, bloki kodu, pogrubienie i `kod`. Reszta znaczników zostaje
//! zwykłym tekstem, bo treść może pochodzić z cudzej strony albo maila.

use crate::theme;
use canvas::{
    geom::Edges,
    layout::measure,
    node::{blank, column, row, text, Node, Side},
    stage::Cx,
    text::{Align, Face, Run},
};

#[derive(Clone, PartialEq, Debug)]
pub enum Piece {
    Words(Line),
    /// Z liczbą, od której zaczyna się numerowanie.
    List(Option<u32>, Vec<Line>),
    Code(String),
}

/// Wiersz bez znaczników i to, co w nim wyróżnione: od którego znaku UTF-16, ile ich i czy to `kod`, a nie pogrubienie.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Line {
    pub words: String,
    pub marks: Vec<(u32, u32, bool)>,
}

impl Line {
    fn add(&mut self, source: &str) {
        let mut rest = source;
        while let Some(first) = rest.chars().next() {
            let marked = |sign: &str| {
                let inside = rest.strip_prefix(sign)?;
                let end = inside.find(&sign[..1]).filter(|end| *end > 0)?;
                Some((&inside[..end], inside[end..].strip_prefix(sign)?))
            };
            if let Some((inside, after, code)) = marked("**").map(|(inside, after)| (inside, after, false)).or_else(|| marked("`").map(|(inside, after)| (inside, after, true))) {
                self.marks.push((self.words.encode_utf16().count() as u32, inside.encode_utf16().count() as u32, code));
                self.words.push_str(inside);
                rest = after;
            } else {
                self.words.push(first);
                rest = &rest[first.len_utf8()..];
            }
        }
    }
}

/// Punkt listy: jego numer, o ile go ma, i treść.
fn item(line: &str) -> Option<(Option<u32>, &str)> {
    let line = line.trim_start();
    let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let (number, rest) = if digits > 0 { (Some(line[..digits].parse().unwrap_or(1)), line[digits..].strip_prefix(['.', ')'])?) } else { (None, line.strip_prefix(['-', '*', '•'])?) };
    rest.starts_with(char::is_whitespace).then(|| (number, rest.trim_start()))
}

pub fn read(source: &str) -> Vec<Piece> {
    let mut all: Vec<Piece> = Vec::new();
    // Czy następne wiersze dochodzą do ostatniego kawałka.
    let mut open = false;
    for line in source.split('\n') {
        let fence = line.trim_start().starts_with("```");
        match (all.last_mut().filter(|_| open), item(line)) {
            (Some(Piece::Code(_)), _) if fence => open = false,
            (Some(Piece::Code(code)), _) => {
                if !code.is_empty() {
                    code.push('\n');
                }
                code.push_str(line);
            }
            _ if fence => {
                all.push(Piece::Code(String::new()));
                open = true;
            }
            (last, Some((number, words))) => {
                let mut one = Line::default();
                one.add(words);
                match last {
                    Some(Piece::List(from, items)) if from.is_some() == number.is_some() => items.push(one),
                    _ => all.push(Piece::List(number, vec![one])),
                }
                open = true;
            }
            // Puste wiersze między punktami nie dzielą listy.
            (last, None) if line.trim().is_empty() => open &= !matches!(last, Some(Piece::Words(_))),
            (last, None) => {
                let bare = line.trim_start_matches('#');
                let words = if bare.len() < line.len() && bare.starts_with(char::is_whitespace) { bare.trim_start() } else { line };
                match last {
                    Some(Piece::Words(one)) => {
                        one.words.push('\n');
                        one.add(words);
                    }
                    _ => {
                        let mut one = Line::default();
                        one.add(words);
                        all.push(Piece::Words(one));
                    }
                }
                open = true;
            }
        }
    }
    all
}

/// Wymiary tekstu, inne w każdej rozmowie.
pub struct Print {
    pub size: f32,
    pub high: f32,
    /// Pismo i wiersz kodu.
    pub code: (f32, f32),
    /// Wcięcie listy i odstęp między jej punktami.
    pub list: (f32, f32),
}

/// W okienku OpenBota.
pub const SMALL: Print = Print { size: 13.0, high: 18.85, code: (12.0, 17.4), list: (19.0, 0.0) };
/// W oknie asystenta.
pub const LARGE: Print = Print { size: 14.0, high: 20.3, code: (12.5, 18.125), list: (20.0, 3.0) };

fn words<M>(line: Line, print: &Print) -> Node<M> {
    let back = theme::now().raised;
    let runs = line.marks.iter().map(|&(from, len, code)| {
        let run = Run { from, len, ..Run::default() };
        if code { Run { mono: true, size: Some(print.code.0), back: Some(back), ..run } } else { Run { weight: Some(700), ..run } }
    }).collect();
    text(line.words).font(print.size, 400).line(print.high).lines(0).runs(runs)
}

/// Tak szeroki, jak chce treść, ale najwyżej `most`. Złamany napis zajmuje całą szerokość, tak jak na stronie.
pub fn fit<M>(cx: &Cx, node: Node<M>, most: f32) -> Node<M> {
    let free = measure(&node, None, cx.words()).w;
    node.w(free.min(most)).shrink(0.0)
}

/// Gotowe kawałki, jeden pod drugim. `wrap` dostaje każdy napis z jego numerem, żeby dało się go zaznaczyć.
pub fn nodes<M: 'static>(source: &str, print: &Print, mut wrap: impl FnMut(usize, Node<M>) -> Node<M>) -> Vec<Node<M>> {
    let theme = theme::now();
    let (indent, between) = print.list;
    let mut count = 0;
    let mut wrap = |node| {
        count += 1;
        wrap(count, node)
    };
    read(source).into_iter().map(|piece| match piece {
        Piece::Words(line) => wrap(words(line, print)),
        Piece::Code(code) => column([wrap(text(code).font(print.code.0, 400).face(Face::Mono).line(print.code.1).lines(0))]).pad(Edges::sides(8.0, 10.0)).round(5.0).fill(theme.raised),
        Piece::List(from, items) => column(items.into_iter().enumerate().map(|(at, line)| {
            let sign = match from {
                Some(from) => row([text(format!("{}.", from as usize + at)).font(print.size, 400).line(print.high).text_align(Align::End).flex()]).w(indent).pad(Edges { r: 4.0, ..Edges::default() }),
                None => row([blank().size(5.0, 5.0).round(2.5).fill(theme.text).margin(Edges::css(0.0, 0.0, 0.0, 5.0))]).size(indent, print.high),
            };
            row([sign, wrap(words(line, print)).flex()]).align(Side::Start)
        })).gap(between),
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(words: &str, marks: &[(u32, u32, bool)]) -> Line {
        Line { words: words.into(), marks: marks.to_vec() }
    }

    #[test]
    fn an_answer_is_split_into_what_it_is_made_of() {
        let seen = read("## Raport\n\n**Trzy** sprawy:\n- jedna\n\n- druga <img src=x>\n\n```\nkod\n\n- nie lista\n```\nKoniec\ni `ąę` tyle");
        assert_eq!(seen, [
            Piece::Words(line("Raport", &[])), Piece::Words(line("Trzy sprawy:", &[(0, 4, false)])), Piece::List(None, vec![line("jedna", &[]), line("druga <img src=x>", &[])]),
            Piece::Code("kod\n\n- nie lista".into()), Piece::Words(line("Koniec\ni ąę tyle", &[(9, 2, true)])),
        ]);
    }

    #[test]
    fn numbers_and_signs_make_separate_lists() {
        let seen = read("3. trzecia\n4) czwarta\n- inna\n-bez odstępu\n#bez odstępu");
        assert_eq!(seen, [Piece::List(Some(3), vec![line("trzecia", &[]), line("czwarta", &[])]), Piece::List(None, vec![line("inna", &[])]), Piece::Words(line("-bez odstępu\n#bez odstępu", &[]))]);
    }

    #[test]
    fn a_lonely_sign_stays_a_sign() {
        assert_eq!(read("2 ** 3 i `kod bez końca, *a*, ****"), [Piece::Words(line("2 ** 3 i `kod bez końca, *a*, ****", &[]))]);
        assert_eq!(read(""), []);
    }
}
