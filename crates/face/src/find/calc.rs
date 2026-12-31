//! Wynik działania wpisanego w wyszukiwarkę („12,5*8”, „23% z 1450”).

/// Tyle nawiasów i minusów naraz się liczy; każdy zajmuje kawałek stosu, a wklejony tekst może ich mieć dowolnie dużo.
const DEEP: usize = 64;

struct Sum {
    tokens: Vec<Token>,
    at: usize,
    deep: usize,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Token {
    Number(f64),
    Sign(u8),
}

/// `None`, gdy to nie działanie.
pub fn calculate(text: &str) -> Option<String> {
    let mut source: String = text.chars().filter(|c| !c.is_whitespace()).map(|c| match c {
        ',' => '.',
        '×' => '*',
        '÷' => '/',
        c => c.to_ascii_lowercase(),
    }).collect();
    source = source.replace("%z", "%*").replace("%of", "%*");
    let bytes = source.as_bytes();
    if !bytes.iter().all(|b| b.is_ascii_digit() || b".+-*/()%".contains(b)) || !acts(bytes) {
        return None;
    }
    let mut sum = Sum { tokens: tokens(&source)?, at: 0, deep: 0 };
    let value = sum.total()?;
    (sum.at == sum.tokens.len() && value.is_finite()).then(|| written(value))
}

/// Za jakąś liczbą stoi znak działania; sama liczba nie jest działaniem.
fn acts(bytes: &[u8]) -> bool {
    (1..bytes.len()).any(|at| {
        let before = bytes[..at].iter().rposition(|b| !b"%)".contains(b));
        b"+-*/%".contains(&bytes[at]) && before.is_some_and(|at| bytes[at].is_ascii_digit())
    })
}

fn tokens(source: &str) -> Option<Vec<Token>> {
    let (bytes, mut at, mut all) = (source.as_bytes(), 0, Vec::new());
    while at < bytes.len() {
        if !(bytes[at].is_ascii_digit() || bytes[at] == b'.') {
            all.push(Token::Sign(bytes[at]));
            at += 1;
            continue;
        }
        let digits = |from: usize| bytes[from..].iter().take_while(|b| b.is_ascii_digit()).count();
        let mut end = at + digits(at);
        if bytes.get(end) == Some(&b'.') {
            let rest = digits(end + 1);
            if rest == 0 {
                return None; // kropka bez cyfr za nią
            }
            end += 1 + rest;
        }
        all.push(Token::Number(source[at..end].parse().ok()?));
        at = end;
    }
    Some(all)
}

impl Sum {
    fn take(&mut self, wanted: &[u8]) -> Option<u8> {
        match self.tokens.get(self.at) {
            Some(Token::Sign(sign)) if wanted.contains(sign) => {
                self.at += 1;
                Some(*sign)
            }
            _ => None,
        }
    }
    fn atom(&mut self) -> Option<f64> {
        if self.deep == DEEP {
            return None;
        }
        if self.take(b"-").is_some() {
            self.deep += 1;
            let value = self.atom()?;
            self.deep -= 1;
            return Some(-value);
        }
        let mut value = if self.take(b"(").is_some() {
            self.deep += 1;
            let value = self.total()?;
            self.deep -= 1;
            self.take(b")")?;
            value
        } else {
            let Some(Token::Number(value)) = self.tokens.get(self.at).copied() else { return None };
            self.at += 1;
            value
        };
        while self.take(b"%").is_some() {
            value /= 100.0;
        }
        Some(value)
    }
    fn product(&mut self) -> Option<f64> {
        let mut value = self.atom()?;
        while let Some(sign) = self.take(b"*/") {
            let next = self.atom()?;
            value = if sign == b'*' { value * next } else { value / next };
        }
        Some(value)
    }
    fn total(&mut self) -> Option<f64> {
        let mut value = self.product()?;
        while let Some(sign) = self.take(b"+-") {
            let next = self.product()?;
            value = if sign == b'+' { value + next } else { value - next };
        }
        Some(value)
    }
}

/// Najwyżej dziesięć miejsc po przecinku, bez końcowych zer.
fn written(value: f64) -> String {
    let mut text = value.to_string();
    if text.split_once('.').is_some_and(|(_, rest)| rest.len() > 10) {
        text = format!("{value:.10}").trim_end_matches('0').trim_end_matches('.').to_owned();
    }
    text.replace('.', ",")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_are_counted_like_on_paper() {
        let of = |text: &str| calculate(text).unwrap_or_default();
        assert_eq!(of("12,5*8"), "100");
        assert_eq!(of("23% z 1450"), "333,5");
        assert_eq!(of("10 % OF 50"), "5");
        assert_eq!(of("2 + 2 × 3 ÷ 4"), "3,5");
        assert_eq!(of("-(2+3)*2"), "-10");
        assert_eq!(of("50%"), "0,5");
        assert_eq!((of("0,1+0,2"), of("1/3"), of("2*.5")), ("0,3".into(), "0,3333333333".into(), "1".into()));
        assert_eq!(of("100000000*1000000000000"), "100000000000000000000");
    }

    #[test]
    fn a_sum_nested_without_end_gives_nothing() {
        let nested = |deep: usize| format!("{}1+1{}", "(".repeat(deep), ")".repeat(deep));
        assert_eq!((calculate(&nested(40)).as_deref(), calculate(&nested(200_000))), (Some("2"), None));
        assert_eq!((calculate(&format!("1{}1", "-".repeat(32))).as_deref(), calculate(&format!("1{}1", "-".repeat(200_000)))), (Some("2"), None));
        assert_eq!(calculate(&["(1)"; 500].join("+")).as_deref(), Some("500"), "obok siebie może ich być dużo");
    }

    #[test]
    fn what_is_not_a_sum_gives_nothing() {
        for text in ["", "12", "(5)", "-5", "1/0", "5.+1", "2+", "(2+3", "2 3+", "notatnik", "5+a", "1..2+1", "2*(", "+5"] {
            assert_eq!(calculate(text), None, "{text}");
        }
    }
}
