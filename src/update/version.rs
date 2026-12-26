//! Wersja programu jak w semver: `0.3.0`, `0.3.0-beta`, `0.3.0-beta.2`. Dziwniejsze napisy to nie wersja.

use std::{cmp::Ordering, fmt};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    core: [u64; 3],
    /// Część po myślniku, np. `beta` albo `beta.2`. Pusta dla wersji zwykłej.
    pre: Vec<Part>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Part {
    Number(u64),
    Word(String),
}

impl Version {
    /// `v0.10.0` → 0.10.0; `None` dla wszystkiego, co nie jest wersją.
    pub fn parse(text: &str) -> Option<Version> {
        let text = text.strip_prefix('v').unwrap_or(text);
        let (core, pre) = match text.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (text, None),
        };
        let parts: Option<Vec<u64>> = core.split('.').map(|part| part.parse().ok()).collect();
        let core = parts?.try_into().ok()?;
        let pre = pre.map_or(Some(Vec::new()), parse_pre)?;
        Some(Version { core, pre })
    }

    /// Wersja wstępna, np. beta.
    pub fn is_pre(&self) -> bool {
        !self.pre.is_empty()
    }
}

/// Identyfikatory po kropce; liczby bez zer z przodu, litery, cyfry i myślniki.
fn parse_pre(text: &str) -> Option<Vec<Part>> {
    text.split('.')
        .map(|part| {
            let valid = !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
            let number = part.chars().all(|c| c.is_ascii_digit());
            match part.parse::<u64>() {
                Ok(n) if number && (part == "0" || !part.starts_with('0')) => Some(Part::Number(n)),
                _ if valid && !number => Some(Part::Word(part.into())),
                _ => None,
            }
        })
        .collect()
}

fn order(a: &Part, b: &Part) -> Ordering {
    match (a, b) {
        (Part::Number(a), Part::Number(b)) => a.cmp(b),
        (Part::Number(_), Part::Word(_)) => Ordering::Less,
        (Part::Word(_), Part::Number(_)) => Ordering::Greater,
        (Part::Word(a), Part::Word(b)) => a.cmp(b),
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.core.cmp(&other.core).then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
            (true, true) => Ordering::Equal,
            // Wersja zwykła jest nowsza od swojej bety.
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            (false, false) => {
                let mut pairs = self.pre.iter().zip(&other.pre).map(|(a, b)| order(a, b));
                pairs.find(|ord| *ord != Ordering::Equal).unwrap_or_else(|| self.pre.len().cmp(&other.pre.len()))
            }
        })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [a, b, c] = self.core;
        write!(f, "{a}.{b}.{c}")?;
        for (i, part) in self.pre.iter().enumerate() {
            let sep = if i == 0 { '-' } else { '.' };
            match part {
                Part::Number(n) => write!(f, "{sep}{n}")?,
                Part::Word(word) => write!(f, "{sep}{word}")?,
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Version {
        Version::parse(text).unwrap_or_else(|| panic!("{text}"))
    }

    #[test]
    fn plain_versions_are_compared_as_numbers() {
        assert_eq!(v("v0.10.0").to_string(), "0.10.0");
        assert!(v("v0.10.0") > v("0.9.12") && v("1.0.0") > v("0.99.99"));
        for odd in ["", "v", "1.2", "1.2.3.4", "najnowsza", "v1.2.x", "1.2.3+build", "1.2.3-", "1.2.3-beta..2", "1.2.3-01", "1.2.3-beta_1"] {
            assert_eq!(Version::parse(odd), None, "{odd}");
        }
    }

    #[test]
    fn betas_come_before_the_release_in_semver_order() {
        let order = ["0.3.0-alpha", "0.3.0-beta", "0.3.0-beta.2", "0.3.0-beta.10", "0.3.0-rc.1", "0.3.0", "0.3.1-beta", "0.4.0"].map(v);
        assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{order:?}");
        assert!(v("0.3.0-1") < v("0.3.0-beta") && v("0.3.0-beta") > v("0.2.9"));
    }

    #[test]
    fn text_is_kept_as_it_was_written() {
        for text in ["0.3.0-beta", "0.3.0-beta.2", "0.3.0"] {
            assert_eq!(v(text).to_string(), text);
        }
        assert!(v("0.3.0-beta").is_pre() && !v("0.3.0").is_pre());
    }
}
