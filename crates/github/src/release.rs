//! Ostatnie wydanie programu i jego plik.

use crate::{
    data::text,
    gh::{Ask, Trouble},
};
use serde_json::Value;
use words::pick;

const JSON: &str = "application/vnd.github+json";

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub tag: String,
    /// Opis w takiej postaci, w jakiej go napisano.
    pub notes: String,
    pub when: String,
    /// `None`, gdy wydanie nie ma pliku o tej nazwie albo plik się jeszcze wgrywa.
    pub file: Option<File>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct File {
    /// Adres dla [`Gh::save`](crate::Gh::save).
    pub path: String,
    pub size: u64,
    /// Suma kontrolna z GitHuba, np. `sha256:…`. Starsze pliki jej nie mają.
    pub digest: Option<String>,
}

/// Najnowsze gotowe wydanie. Wersji roboczych i wstępnych GitHub tu nie podaje; `None`, gdy nie ma żadnego.
pub fn latest(source: &dyn Ask, repo: &str, file: &str) -> Result<Option<Release>, Trouble> {
    let read = |path: &str| source.read(path, JSON);
    let Some(found) = read(&format!("repos/{repo}/releases/latest"))? else {
        // GitHub tak samo mówi „nie ma wydań” i „to konto nie widzi repozytorium”.
        let hidden = || Trouble::Other(pick("Konto w GitHub CLI nie ma dostępu do wydań tego programu.", "The account in GitHub CLI has no access to the releases of this program.").into());
        return read(&format!("repos/{repo}"))?.map(|_| None).ok_or_else(hidden);
    };
    let found: Value = serde_json::from_slice(&found).map_err(|_| Trouble::Other(pick("GitHub odpowiedział niezrozumiale.", "GitHub gave an unclear answer.").into()))?;
    if found["draft"] == true || found["prerelease"] == true {
        return Ok(None);
    }
    let file = find_file(&found, repo, file);
    Ok(Some(Release { tag: text(&found["tag_name"]), notes: text(&found["body"]), when: text(&found["published_at"]), file }))
}

/// Plik wydania o podanej nazwie, o ile już jest wgrany.
fn find_file(release: &Value, repo: &str, file: &str) -> Option<File> {
    let mut files = release["assets"].as_array().into_iter().flatten();
    files.find(|asset| asset["name"] == file && asset["state"] == "uploaded").and_then(|asset| {
        Some(File {
            path: format!("repos/{repo}/releases/assets/{}", asset["id"].as_u64()?),
            size: asset["size"].as_u64()?,
            digest: asset["digest"].as_str().map(str::to_owned),
        })
    })
}

/// Ostatnie wydania od najnowszego, także wstępne (wersje beta), bez wersji roboczych. Plik szukany tak samo jak przy `latest`.
pub fn releases(source: &dyn Ask, repo: &str, file: &str) -> Result<Vec<Release>, Trouble> {
    let page = source.read(&format!("repos/{repo}/releases?per_page=30"), JSON)?.unwrap_or_default();
    let found: Value = serde_json::from_slice(&page).map_err(|_| Trouble::Other(pick("GitHub odpowiedział niezrozumiale.", "GitHub gave an unclear answer.").into()))?;
    let ready = found.as_array().into_iter().flatten().filter(|one| one["draft"] != true);
    Ok(ready.map(|one| Release { tag: text(&one["tag_name"]), notes: text(&one["body"]), when: text(&one["published_at"]), file: find_file(one, repo, file) }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Bounds, Gh};
    use serde_json::json;
    use std::time::Duration;

    /// Zna tylko podane adresy; reszty nie ma na GitHubie.
    struct Fake(Vec<(&'static str, Value)>);

    impl Ask for Fake {
        fn ask(&self, _: &str, _: Value) -> Result<Value, Trouble> {
            unreachable!()
        }

        fn read(&self, path: &str, accept: &str) -> Result<Option<Vec<u8>>, Trouble> {
            assert_eq!(accept, JSON);
            Ok(self.0.iter().find(|(known, _)| *known == path).map(|(_, page)| page.to_string().into_bytes()))
        }

        fn log(&self, _: &str) -> Result<Option<Vec<u8>>, Trouble> {
            unreachable!()
        }
    }

    const LATEST: &str = "repos/firma/panel/releases/latest";

    fn asset(id: u64, name: &str, state: &str) -> Value {
        json!({ "id": id, "name": name, "state": state, "size": 7, "digest": "sha256:ab" })
    }

    fn read(page: Value) -> Option<Release> {
        latest(&Fake(vec![(LATEST, page)]), "firma/panel", "Panel.exe").unwrap()
    }

    #[test]
    fn finds_the_file_of_the_release() {
        let assets = json!([asset(1, "Panel.zip", "uploaded"), asset(2, "Panel.exe", "uploaded")]);
        let page = json!({ "tag_name": "v0.2.0", "body": "- <b>Nowe</b>", "published_at": "2026-12-25T10:00:00Z", "draft": false, "prerelease": false, "assets": assets });
        let file = File { path: "repos/firma/panel/releases/assets/2".into(), size: 7, digest: Some("sha256:ab".into()) };
        let release = Release { tag: "v0.2.0".into(), notes: "- <b>Nowe</b>".into(), when: "2026-12-25T10:00:00Z".into(), file: Some(file) };
        assert_eq!(read(page), Some(release));
    }

    #[test]
    fn unfinished_file_does_not_count() {
        let page = |assets: Value| json!({ "tag_name": "v0.2.0", "assets": assets });
        assert_eq!(read(page(json!([asset(2, "Panel.exe", "starter")]))).unwrap().file, None);
        assert_eq!(read(page(json!([]))).unwrap().file, None);
        let old = json!([{ "id": 2, "name": "Panel.exe", "state": "uploaded", "size": 7, "digest": null }]);
        assert_eq!(read(page(old)).unwrap().file.unwrap().digest, None);
    }

    #[test]
    fn drafts_and_previews_are_not_releases() {
        assert_eq!(read(json!({ "tag_name": "v0.2.0", "draft": true })), None);
        assert_eq!(read(json!({ "tag_name": "v0.2.0", "prerelease": true })), None);
    }

    #[test]
    fn notes_of_all_releases_leave_drafts_out() {
        let page = json!([{ "tag_name": "v0.3.0", "body": "- Nowe" }, { "tag_name": "v0.4.0", "draft": true }, { "tag_name": "v0.2.0", "body": null }]);
        let known = Fake(vec![("repos/firma/panel/releases?per_page=30", page)]);
        let found = releases(&known, "firma/panel", "Panel.exe").unwrap();
        assert_eq!(found.iter().map(|one| (one.tag.as_str(), one.notes.as_str())).collect::<Vec<_>>(), [("v0.3.0", "- Nowe"), ("v0.2.0", "")]);
        assert!(releases(&Fake(vec![]), "firma/panel", "Panel.exe").is_err());
    }

    #[test]
    fn betas_are_listed_with_their_file() {
        let page = json!([{ "tag_name": "v0.3.0-beta", "prerelease": true, "assets": [asset(5, "Panel.exe", "uploaded")] }, { "tag_name": "v0.3.0-beta.2", "prerelease": true, "assets": [] }]);
        let known = Fake(vec![("repos/firma/panel/releases?per_page=30", page)]);
        let found = releases(&known, "firma/panel", "Panel.exe").unwrap();
        assert_eq!(found.iter().map(|one| (one.tag.as_str(), one.file.is_some())).collect::<Vec<_>>(), [("v0.3.0-beta", true), ("v0.3.0-beta.2", false)]);
    }

    #[test]
    fn no_releases_is_not_no_access() {
        let empty = Fake(vec![("repos/firma/panel", json!({ "private": true }))]);
        assert_eq!(latest(&empty, "firma/panel", "Panel.exe"), Ok(None));
        assert!(matches!(latest(&Fake(vec![]), "firma/panel", "Panel.exe"), Err(Trouble::Other(_))));
    }

    #[test]
    #[ignore = "potrzebuje sieci i zalogowanego gh"]
    fn reads_a_real_release() {
        let gh = Gh::find().unwrap();
        let release = latest(&gh, "jqlang/jq", "jq-windows-amd64.exe").unwrap().unwrap();
        let file = release.file.unwrap();
        println!("{} {} {} {:?}", release.tag, release.when, file.size, file.digest);
        let bounds = Bounds { size: file.size, silence: Duration::from_secs(20), whole: Duration::from_secs(120) };
        let nowhere = std::fs::File::create("NUL").unwrap(); // liczy bajty, ale niczego nie zostawia na dysku
        let mut steps = 0;
        assert_eq!(gh.save(&file.path, nowhere, bounds, &mut |_| { steps += 1; true }), Ok(file.size));
        assert!(steps > 1);
    }
}
