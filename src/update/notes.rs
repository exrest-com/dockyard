//! Co nowego: opisy wydań wbudowane w program i te, które stoją na GitHubie przy wersjach nowszych od naszej.

use super::{told, Version, NOTES};
use github::Release;
use serde::Serialize;

/// Numer wydania i jego opis. Pusty numer to zmiana, która na wydanie dopiero czeka.
const KEPT: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/notes.rs"));

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Note {
    /// `None` dla zmian, które są już w tym programie, a wydania jeszcze nie mają.
    pub version: Option<String>,
    pub notes: String,
    /// Pusty przy opisach wbudowanych: gdy program powstaje, dnia wydania jeszcze nie ma.
    pub when: String,
}

/// To, co jest w tej wersji i we wcześniejszych, od najnowszej.
pub fn kept(ours: &str) -> Vec<Note> {
    arrange(KEPT, ours, words::english())
}

fn arrange(kept: &[(&str, &str)], ours: &str, english: bool) -> Vec<Note> {
    let ours = Version::parse(ours);
    let (mut past, waiting): (Vec<_>, Vec<_>) = kept.iter().partition(|(version, _)| Version::parse(version).is_some_and(|version| Some(&version) <= ours.as_ref()));
    past.sort_by_key(|(version, _)| std::cmp::Reverse(Version::parse(version)));
    let waiting: Vec<&str> = waiting.iter().map(|(_, text)| told(text, english)).collect();
    let fresh = (!waiting.is_empty()).then(|| Note { version: None, notes: waiting.join("\n"), when: String::new() });
    let past = past.into_iter().map(|(version, text)| Note { version: Some((*version).into()), notes: told(text, english).into(), when: String::new() });
    fresh.into_iter().chain(past).collect()
}

/// Wydania między naszą wersją a tą, która czeka: kto dawno nie aktualizował, ma zobaczyć wszystko.
pub fn between(releases: &[Release], ours: &str, next: &str) -> Vec<Note> {
    let (ours, next, english) = (Version::parse(ours), Version::parse(next), words::english());
    let mut found: Vec<_> = releases
        .iter()
        .filter_map(|release| Version::parse(&release.tag).map(|version| (version, release)))
        // Wersje beta pokazują się tylko temu, kto też jest w becie.
        .filter(|(version, _)| !version.is_pre() || ours.as_ref().is_some_and(Version::is_pre))
        .filter(|(version, _)| Some(version) > ours.as_ref() && Some(version) < next.as_ref())
        .collect();
    found.sort_by(|(a, _), (b, _)| b.cmp(a));
    let note = |(version, release): (Version, &Release)| Note {
        version: Some(version.to_string()),
        notes: told(&release.notes, english).chars().take(NOTES).collect(),
        when: release.when.clone(),
    };
    found.into_iter().map(note).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn versions(notes: &[Note]) -> Vec<Option<&str>> {
        notes.iter().map(|note| note.version.as_deref()).collect()
    }

    #[test]
    fn newest_first_and_the_unreleased_together() {
        let text = "- New\n\n## Po polsku\n\n- Nowe";
        let kept = [("0.10.0", text), ("0.2.0", text), ("0.9.0", text), ("0.11.0", "- X\n## Po polsku\n- Z następnego"), ("", "- Y\n## Po polsku\n- Czeka")];
        let notes = arrange(&kept, "0.10.0", false);
        assert_eq!(versions(&notes), [None, Some("0.10.0"), Some("0.9.0"), Some("0.2.0")]);
        assert_eq!((notes[0].notes.as_str(), notes[1].notes.as_str()), ("- Z następnego\n- Czeka", "- Nowe"));
        assert_eq!(versions(&arrange(&kept[..3], "0.10.0", false)), [Some("0.10.0"), Some("0.9.0"), Some("0.2.0")], "wydany program nie ma niczego, co czeka");
        let english = arrange(&kept, "0.10.0", true);
        assert_eq!((english[0].notes.as_str(), english[1].notes.as_str()), ("- X\n- Y", "- New"));
    }

    #[test]
    fn betas_are_told_to_betas_only() {
        let text = "- New\n## Po polsku\n- Nowe";
        let kept = [("0.3.0-beta", text), ("0.3.0", text), ("0.3.0-beta.2", text)];
        // Wydanie 0.3.0 czeka, a nie jest pokazane.
        assert_eq!(versions(&arrange(&kept, "0.3.0-beta", false)), [None, Some("0.3.0-beta")]);
        assert_eq!(versions(&arrange(&kept, "0.3.0-beta.2", false)), [None, Some("0.3.0-beta.2"), Some("0.3.0-beta")]);
        let releases = [("v0.3.0", "- X"), ("v0.3.0-beta", "- Y"), ("v0.2.0", "- Z")].map(|(tag, notes)| Release { tag: tag.into(), notes: notes.into(), when: String::new(), file: None });
        assert_eq!(versions(&between(&releases, "0.2.0", "0.4.0")), [Some("0.3.0")]);
        assert_eq!(versions(&between(&releases, "0.3.0-beta", "0.4.0")), [Some("0.3.0")]);
    }

    #[test]
    fn this_program_knows_its_own_notes() {
        let notes = kept(env!("CARGO_PKG_VERSION"));
        assert!(notes.iter().any(|note| note.version.as_deref() == Some(env!("CARGO_PKG_VERSION")) && note.notes.contains("- ")));
        assert!(notes.iter().all(|note| !note.notes.is_empty() && !note.notes.contains(super::super::POLISH)));
    }

    #[test]
    fn skipped_versions_are_told_too() {
        let release = |tag: &str| Release { tag: tag.into(), notes: format!("- New\n## Po polsku\n- {tag}"), when: "2027-01-02T10:00:00Z".into(), file: None };
        let all = ["v0.5.0", "v0.3.0", "v0.4.0", "v0.2.0", "proba"].map(release);
        let notes = between(&all, "0.2.0", "0.5.0");
        assert_eq!(versions(&notes), [Some("0.4.0"), Some("0.3.0")]);
        assert_eq!((notes[0].notes.as_str(), notes[0].when.as_str()), ("- v0.4.0", "2027-01-02T10:00:00Z"));
        assert!(between(&all, "0.4.0", "0.5.0").is_empty());
    }
}
