//! Tekst odpowiedzi przed przeczytaniem na głos: bez znaczników, emoji i długich adresów.

/// Dłuższe zdania dzielimy na przecinkach, żeby pierwszy dźwięk nie czekał na całość.
const LONG: usize = 200;

pub fn clean(text: &str) -> String {
    let mut lines = Vec::new();
    let mut code = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with("```") || line.starts_with("~~~") {
            code = !code;
            continue;
        }
        // Kodu i kresek pod nagłówkiem tabeli nie da się sensownie przeczytać.
        if code || line.chars().all(|c| "|-:=*_ ".contains(c)) {
            continue;
        }
        let mut line = line.trim_start_matches(['#', '>', ' ']);
        for bullet in ["- [ ] ", "- [x] ", "- ", "* ", "+ ", "• "] {
            line = line.strip_prefix(bullet).unwrap_or(line);
        }
        let spoken = words(&links(line.trim_matches('|')));
        if spoken.is_empty() {
            continue;
        }
        lines.push(spoken);
    }
    let mut joined = String::new();
    for line in lines {
        if !joined.is_empty() {
            // Punkt listy czy nagłówek bez kropki zlałby się z następnym.
            if !joined.ends_with(['.', '!', '?', ':', ';', ',', '…']) {
                joined.push('.');
            }
            joined.push(' ');
        }
        joined.push_str(&line);
    }
    joined
}

/// `[opis](adres)` i `![opis](adres)` zostają samym opisem.
fn links(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(middle) = rest.find("](") {
        let Some(start) = rest[..middle].rfind('[') else { break };
        let Some(end) = rest[middle..].find(')') else { break };
        out.push_str(rest[..start].strip_suffix('!').unwrap_or(&rest[..start]));
        out.push_str(&rest[start + 1..middle]);
        rest = &rest[middle + end + 1..];
    }
    out + rest
}

fn words(line: &str) -> String {
    let marks = line.replace("**", "").replace("__", "").replace("~~", "").replace('|', ", ");
    let plain: String = marks
        .chars()
        .filter(|&c| !emoji(c) && !matches!(c, '*' | '`' | '#'))
        .map(|c| if c == '_' { ' ' } else { c })
        .collect();
    plain.split_whitespace().map(domain).collect::<Vec<_>>().join(" ")
}

fn emoji(c: char) -> bool {
    matches!(c as u32, 0x200D | 0x20E3 | 0x2190..=0x21FF | 0x2300..=0x23FF | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0xFE00..=0xFE0F | 0x1F000..=0x1FAFF | 0xE0000..=0xE007F)
}

/// Z adresu strony czytamy tylko domenę.
fn domain(word: &str) -> String {
    let Some(start) = ["https://", "http://", "www."].iter().filter_map(|scheme| word.find(scheme)).min() else {
        return word.into();
    };
    let address = &word[start..];
    let host = address.split_once("://").map_or(address, |(_, after)| after);
    let end = host.find(['/', '?', '#', ')', '>', ',', ':', '"']).unwrap_or(host.len());
    let name = host[..end].trim_end_matches('.');
    let punctuation = &address[address.trim_end_matches(['.', ',', ':', ';', '!', '?', ')', '>']).len()..];
    format!("{}{}{}", word[..start].trim_end_matches('<'), name.strip_prefix("www.").unwrap_or(name), punctuation.trim_end_matches('>'))
}

/// Kawałki do kolejnej syntezy: zdania, a zbyt długie także na przecinkach.
pub(crate) fn sentences(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let space_next = chars.peek().is_none_or(|(_, next)| next.is_whitespace());
        let length = at - start;
        let stop = matches!(c, '.' | '!' | '?' | '…') && length > 1;
        let pause = matches!(c, ',' | ';' | ':') && length > LONG;
        if space_next && (stop || pause) {
            let end = at + c.len_utf8();
            parts.push(text[start..end].trim());
            start = end;
        }
    }
    parts.push(text[start..].trim());
    parts.retain(|part| part.chars().any(char::is_alphanumeric));
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_disappears() {
        let text = "## Pogoda 🌧️\n\n**Dziś** pada, `jutro` *słońce* ✅\n- parasol\n- kurtka.\n```sh\nrm -rf\n```\n| a | b |\n|---|---|\n> koniec";
        assert_eq!(clean(text), "Pogoda. Dziś pada, jutro słońce. parasol. kurtka. a , b. koniec");
    }

    #[test]
    fn addresses_become_domains() {
        assert_eq!(clean("Zobacz https://www.example.com/a/b?c=1."), "Zobacz example.com.");
        assert_eq!(clean("Tu: [prognoza](https://imgw.pl/x_y) oraz (www.onet.pl/wiadomosci)"), "Tu: prognoza oraz (onet.pl)");
        assert_eq!(clean("<http://a.pl/b>"), "a.pl");
    }

    #[test]
    fn only_noise_gives_nothing() {
        assert_eq!(clean("🎉🎉\n---\n```\nx\n```"), "");
    }

    #[test]
    fn splits_into_sentences() {
        assert_eq!(sentences("Jest 3.5 stopnia. Pada! Weź parasol"), ["Jest 3.5 stopnia.", "Pada!", "Weź parasol"]);
        let long = format!("{}, i dalej", "bardzo ".repeat(40));
        assert_eq!(sentences(&long).len(), 2);
        assert!(sentences(" . ").is_empty());
    }
}
