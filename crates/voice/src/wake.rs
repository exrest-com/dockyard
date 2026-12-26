//! Czy wypowiedź zaczyna się od hasła. Porównujemy tekst z rozpoznawania, więc wybaczamy to,
//! co brzmi podobnie (z/c, i/y, zgubione „h”), ale nie zwykłe inne litery.

/// Koszty w połówkach: podmiana na podobnie brzmiące to 1, prawdziwy błąd to więcej niż
/// cały zapas krótkiego hasła.
const SOFT: u32 = 5;
pub(crate) const HARD: u32 = 12;

#[derive(Clone, Debug)]
pub struct Wake {
    /// Hasło po [`fold`], bez spacji.
    key: Vec<char>,
    words: usize,
}

#[derive(Debug, PartialEq)]
pub struct Match<'a> {
    /// Reszta wypowiedzi, tak jak ją przepisano. Pusta, gdy padło samo hasło.
    pub rest: &'a str,
}

impl Wake {
    pub fn new(phrase: &str) -> Result<Self, String> {
        let words = words(phrase);
        let letters: usize = words.iter().map(|(word, _)| word.chars().count()).sum();
        if letters < 4 {
            return Err(words::pick("Hasło jest za krótkie: potrzebuje co najmniej 4 liter, inaczej budziłoby się przypadkiem. Spróbuj np. „hej pizza”.", "The phrase is too short: it needs at least 4 letters, or it would wake up by accident. Try e.g. “hey pizza”.").into());
        }
        let joined: String = words.iter().map(|(word, _)| *word).collect();
        Ok(Wake { key: fold(&joined), words: words.len() })
    }

    /// Tyle sekund z początku wypowiedzi wystarcza, żeby zmieściło się w nich hasło.
    pub(crate) fn seconds(&self) -> f32 {
        2.0 + self.key.len().saturating_sub(12) as f32 * 0.1
    }

    pub fn find<'a>(&self, text: &'a str) -> Option<Match<'a>> {
        let words = words(text);
        let budget = match self.key.len() {
            0..=5 => 5,
            6..=11 => 10,
            _ => 2 * HARD,
        };
        let mut joined = String::new();
        let mut best: Option<(u32, usize)> = None;
        // Jedno słowo więcej, bo rozpoznawanie potrafi rozbić hasło; mniej, bo potrafi skleić.
        for (word, end) in words.iter().take(self.words + 1) {
            joined.push_str(word);
            let cost = distance(&fold(&joined), &self.key);
            if cost <= budget && best.is_none_or(|(lowest, _)| cost < lowest) {
                best = Some((cost, *end));
            }
        }
        let (_, end) = best?;
        let rest = text[end..].trim_start_matches(|c: char| !c.is_alphanumeric());
        Some(Match { rest: rest.trim_end() })
    }
}

/// Słowa (ciągi liter i cyfr) z pozycją bajtu tuż za każdym.
fn words(text: &str) -> Vec<(&str, usize)> {
    let mut found = Vec::new();
    let mut start = None;
    for (at, c) in text.char_indices().chain([(text.len(), ' ')]) {
        match (c.is_alphanumeric(), start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                found.push((&text[from..at], at));
                start = None;
            }
            _ => {}
        }
    }
    found
}

/// Ujednolica zapis: małe litery bez polskich znaków, jak się czyta, bez podwojeń.
pub(crate) fn fold(text: &str) -> Vec<char> {
    let plain: String = text
        .chars()
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_alphanumeric())
        .map(|c| match c {
            'ą' => 'a',
            'ć' => 'c',
            'ę' => 'e',
            'ł' => 'l',
            'ń' => 'n',
            'ó' => 'o',
            'ś' => 's',
            'ź' | 'ż' => 'z',
            'y' => 'j',
            other => other,
        })
        .collect();
    let mut folded: Vec<char> = plain.replace("ch", "h").replace("ts", "c").replace("tz", "c").chars().collect();
    folded.dedup();
    folded
}

fn similar(a: char, b: char) -> bool {
    const GROUPS: [&str; 4] = ["zcs", "ij", "dt", "bp"];
    GROUPS.iter().any(|group| group.contains(a) && group.contains(b))
}

/// Odległość edycyjna z tańszymi błędami, które bierze się ze słuchu.
pub(crate) fn distance(heard: &[char], key: &[char]) -> u32 {
    // Początkowe „h” często ginie.
    let edit = |c: char, at: usize| if c == 'h' && at == 0 { SOFT } else { HARD };
    let mut row = vec![0; key.len() + 1];
    for (j, &k) in key.iter().enumerate() {
        row[j + 1] = row[j] + edit(k, j);
    }
    for (i, &h) in heard.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] += edit(h, i);
        for (j, &k) in key.iter().enumerate() {
            let change = if h == k { 0 } else if similar(h, k) { SOFT } else { HARD };
            let best = (diagonal + change).min(row[j] + edit(k, j)).min(row[j + 1] + edit(h, i));
            diagonal = row[j + 1];
            row[j + 1] = best;
        }
    }
    row[key.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rest<'a>(phrase: &str, text: &'a str) -> Option<&'a str> {
        Wake::new(phrase).unwrap().find(text).map(|found| found.rest)
    }

    #[test]
    fn command_after_the_phrase() {
        assert_eq!(rest("hej pizza", "Hej pizza, włącz muzykę."), Some("włącz muzykę."));
        assert_eq!(rest("hej pizza", "Hej, Pizza! Która godzina?"), Some("Która godzina?"));
        assert_eq!(rest("hej pizza", "Hej pizza."), Some(""));
        assert_eq!(rest("Hej, Pizza!", "hej pizza a teraz pogoda"), Some("a teraz pogoda"));
    }

    #[test]
    fn small_mishearings_still_wake() {
        for text in ["hej picca", "ej pizza", "hey pizza", "hejpizza", "Hejpizza", "hej pica", "ej picca", "hej pitsa", "hej piz za"] {
            assert_eq!(rest("hej pizza", &format!("{text}, włącz radio")), Some("włącz radio"), "{text}");
        }
    }

    #[test]
    fn ordinary_sentences_do_not_wake() {
        for text in [
            "Pizza jest już gotowa.",
            "pizza",
            "hej",
            "Ta pizza była dobra.",
            "Hej, ta pizza jest zimna.",
            "Zamów mi pizzę na kolację.",
            "Jej pizza leży na stole.",
            "Hej, piwa się napijesz?",
            "Hej, pisze do mnie szef.",
            "Hej, widziałeś tę pizzerię?",
            "Chcesz pizzę, hej?",
            "Lubię hej pizza",
            "Hej Piotrek, chodź na obiad.",
            "",
            "…",
        ] {
            assert_eq!(rest("hej pizza", text), None, "{text}");
        }
    }

    #[test]
    fn other_phrases() {
        assert_eq!(rest("komputer", "Komputer, zgaś światło"), Some("zgaś światło"));
        assert_eq!(rest("komputer", "kom puter zgaś"), Some("zgaś"));
        assert_eq!(rest("komputer", "kompot był pyszny"), None);
        assert_eq!(rest("okej Zdzisiek", "Okej, Zdzisiek. Co słychać?"), Some("Co słychać?"));
        assert_eq!(rest("okej Zdzisiek", "okej, wszystko jasne"), None);
        assert_eq!(rest("Żółwiku", "zolwiku pomóż"), Some("pomóż"));
        assert_eq!(rest("hej Claude", "Hej Claude, otwórz pocztę"), Some("otwórz pocztę"));
        assert_eq!(rest("hej Claude", "Hej, chodź tutaj"), None);
        assert_eq!(rest("Alfred", "Alfred!"), Some(""));
        assert_eq!(rest("Alfred", "a fred to mój kolega"), None);
        assert_eq!(rest("Adam", "adres mam zapisany"), None);
    }

    #[test]
    fn too_short_phrases_are_refused() {
        for phrase in ["", "ej", "hej", "o k", "?!"] {
            assert!(Wake::new(phrase).unwrap_err().contains("za krótkie"), "{phrase}");
        }
        assert!(Wake::new("Adam").is_ok());
    }
}
