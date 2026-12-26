//! Organizacja albo osoba z bliska: jej repozytoria i te, które są przypięte.

use crate::{
    data::{self, login, plain, Account, Repo},
    gh::{Ask, Trouble},
};
use serde::{Deserialize, Serialize};
use serde_json::json;

const FIELDS: &str = "fragment R on Repository {
  nameWithOwner description isPrivate isArchived pushedAt url
  owner { login avatarUrl(size: 64) }
  open: pullRequests(states: OPEN) { totalCount }
}";

/// Co człowiek zmienił u jednego właściciela względem tego, co jest przypięte na jego profilu na GitHubie.
/// Trzymamy same zmiany, a nie całą listę: konto mogło nie widzieć wszystkiego i kopia zgubiłaby resztę.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Pins {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    /// Kolejność ustawiona przez człowieka. Czego tu nie ma, stoi na końcu.
    pub order: Vec<String>,
}

impl Pins {
    pub fn arrange(&self, list: &mut [Pinned]) {
        let place = |one: &Pinned| self.order.iter().position(|name| same(name, &one.saved) || same(name, &one.repo.name));
        list.sort_by_key(|one| place(one).unwrap_or(usize::MAX));
    }
}

/// Przypięte repozytorium.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Pinned {
    #[serde(flatten)]
    pub repo: Repo,
    /// Pod jaką nazwą je zapisano. Na GitHubie mogło się już nazywać inaczej, a odpowiedź ma nową nazwę.
    pub saved: String,
}

/// Wielkość liter w nazwie nie ma na GitHubie znaczenia.
pub fn same(one: &str, other: &str) -> bool {
    one.eq_ignore_ascii_case(other)
}

/// Nazwa z tego, co człowiek wpisał albo wkleił: `firma`, `@firma`, `firma/panel` albo adres strony.
pub fn owner_in(text: &str) -> Option<&str> {
    let text = text.trim();
    let text = text.strip_prefix("https://").or(text.strip_prefix("http://")).unwrap_or(text);
    let text = text.strip_prefix("www.").unwrap_or(text);
    let text = text.strip_prefix("github.com/").unwrap_or(text);
    let text = text.strip_prefix("orgs/").or(text.strip_prefix('@')).unwrap_or(text);
    text.split(['/', '?', '#']).next().filter(|name| login(name))
}

/// Kto to jest i co ma, od ostatnio zmienionego. Także ktoś, z kim to konto nie ma nic wspólnego: wtedy widać to, co publiczne.
pub fn visit(source: &dyn Ask, name: &str) -> Result<(Account, Vec<Repo>), Trouble> {
    let nobody = || Trouble::Other(words::pick("Nie ma takiej organizacji ani konta na GitHubie.", "There is no such organization or account on GitHub.").into());
    if !login(name) {
        return Err(nobody());
    }
    let query = format!(
        "query($login: String!) {{ o: repositoryOwner(login: $login) {{
          login avatarUrl(size: 64) ... on ProfileOwner {{ name }}
          repositories(first: 100, ownerAffiliations: [OWNER], orderBy: {{ field: PUSHED_AT, direction: DESC }}) {{ nodes {{ ...R }} }}
        }} }}\n{FIELDS}"
    );
    let answer = source.ask(&query, json!({ "login": name })).map_err(|trouble| if trouble.is_gone() { nobody() } else { trouble })?;
    let found = &answer["o"];
    if found["login"].as_str().is_none() {
        return Err(nobody());
    }
    Ok((data::account(found), data::nodes(&found["repositories"]).map(data::repo).collect()))
}

/// Przypięte repozytoria każdego z podanych, jednym pytaniem: najpierw te z profilu, potem dodane przez człowieka, chyba że ustawił je inaczej.
/// Usunięte i niedostępne odpadają.
pub fn pinned(source: &dyn Ask, wanted: &[(String, Pins)]) -> Result<Vec<(String, Vec<Pinned>)>, Trouble> {
    let mut asked = Vec::new(); // czyje to, pod jaką nazwą zapisane (z profilu: żadną) i pytanie
    for (at, (owner, pins)) in wanted.iter().enumerate().filter(|(_, (owner, _))| login(owner)) {
        asked.push((at, None, format!("repositoryOwner(login: \"{owner}\") {{ ... on ProfileOwner {{ pinnedItems(first: 6, types: REPOSITORY) {{ nodes {{ ...R }} }} }} }}")));
        let added = pins.added.iter().filter(|name| plain(name));
        asked.extend(added.filter_map(|saved| saved.split_once('/').map(|(whose, name)| (at, Some(saved), format!("repository(owner: \"{whose}\", name: \"{name}\") {{ ...R }}")))));
    }
    let mut found: Vec<(String, Vec<Pinned>)> = wanted.iter().map(|(owner, _)| (owner.clone(), Vec::new())).collect();
    if asked.is_empty() {
        return Ok(found);
    }
    let parts: Vec<String> = asked.iter().enumerate().map(|(at, (_, _, one))| format!("p{at}: {one}")).collect();
    let answer = match source.ask(&format!("query {{ {} }}\n{FIELDS}", parts.join("\n")), json!({})) {
        Err(trouble) if trouble.is_gone() => return Ok(found),
        answer => answer?,
    };
    for (part, (at, saved, _)) in asked.iter().enumerate() {
        let one = &answer[format!("p{part}")];
        let ((_, pins), (_, list)) = (&wanted[*at], &mut found[*at]);
        let Some(saved) = saved else {
            let shown = data::nodes(&one["pinnedItems"]).map(data::repo).filter(|repo| !pins.removed.iter().any(|name| same(name, &repo.name)));
            list.extend(shown.map(|repo| Pinned { saved: repo.name.clone(), repo }));
            continue;
        };
        if !one["nameWithOwner"].is_string() {
            continue;
        }
        let repo = data::repo(one);
        match list.iter_mut().find(|known| known.repo.name == repo.name) {
            Some(known) => known.saved.clone_from(saved), // jest też na profilu
            None => list.push(Pinned { repo, saved: (*saved).clone() }),
        }
    }
    for ((_, pins), (_, list)) in wanted.iter().zip(&mut found) {
        pins.arrange(list);
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::sync::Mutex;

    struct Fake(Result<Value, Trouble>, Mutex<Vec<String>>);

    impl Fake {
        fn new(answer: Result<Value, Trouble>) -> Self {
            Self(answer, Mutex::default())
        }
    }

    impl Ask for Fake {
        fn ask(&self, query: &str, _: Value) -> Result<Value, Trouble> {
            self.1.lock().unwrap().push(query.into());
            self.0.clone()
        }

        fn read(&self, _: &str, _: &str) -> Result<Option<Vec<u8>>, Trouble> {
            unreachable!()
        }

        fn log(&self, _: &str) -> Result<Option<Vec<u8>>, Trouble> {
            unreachable!()
        }
    }

    fn repo(name: &str) -> Value {
        json!({ "nameWithOwner": name, "owner": { "login": name.split('/').next() }, "pushedAt": "2026-12-25T12:00:00Z", "open": { "totalCount": 2 } })
    }

    #[test]
    fn owner_is_read_from_a_name_and_from_an_address() {
        for text in ["firma", " @firma ", "firma/panel", "https://github.com/firma", "http://www.github.com/firma/panel/pulls?q=1", "github.com/orgs/firma/repositories"] {
            assert_eq!(owner_in(text), Some("firma"), "{text}");
        }
        for text in ["", "@", "-firma", "https://gitlab.com/firma", "fir ma", "firma\"){", "https://github.com/"] {
            assert_eq!(owner_in(text), None, "{text}");
        }
    }

    #[test]
    fn visits_someone_or_says_there_is_nobody() {
        let found = Fake::new(Ok(json!({ "o": { "login": "Firma", "name": "Firma SA", "avatarUrl": "f", "repositories": { "nodes": [repo("Firma/panel"), null] } } })));
        let (account, repos) = visit(&found, "firma").unwrap();
        assert_eq!((account.login.as_str(), account.name.as_str(), repos.len(), repos[0].open), ("Firma", "Firma SA", 1, 2));
        let nobody = |answer| visit(&Fake::new(answer), "nikt").unwrap_err();
        assert_eq!(nobody(Err(Trouble::gone())), nobody(Ok(json!({ "o": null }))));
        assert_eq!(nobody(Err(Trouble::Offline)), Trouble::Offline);
        let bad = Fake::new(Ok(json!({})));
        assert!(visit(&bad, "a\"b").is_err() && bad.1.lock().unwrap().is_empty());
    }

    fn pins(added: &[&str], removed: &[&str]) -> Pins {
        let own = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
        Pins { added: own(added), removed: own(removed), order: Vec::new() }
    }

    #[test]
    fn pins_come_from_the_profile_with_own_changes() {
        let source = Fake::new(Ok(json!({
            "p0": { "pinnedItems": { "nodes": [repo("ada/b"), null, repo("ada/a"), repo("ada/c")] } }, "p1": repo("ada/c"), "p2": repo("ada/nowe"),
            "p3": null, "p4": repo("firma/x"), "p5": null
        })));
        let wanted = [("ada".into(), pins(&["ada/c", "ada/stare"], &["ADA/b"])), ("firma".into(), pins(&["firma/x", "firma/nie-ma", "zła nazwa"], &[])), ("zły\"".into(), pins(&["a/b"], &[]))];
        let found = pinned(&source, &wanted).unwrap();
        let names: Vec<Vec<(&str, &str)>> = found.iter().map(|(_, all)| all.iter().map(|one| (one.repo.name.as_str(), one.saved.as_str())).collect()).collect();
        // „stare” nazywa się na GitHubie już inaczej, a profil firmy jest dla tego konta zamknięty.
        assert_eq!(names, [vec![("ada/a", "ada/a"), ("ada/c", "ada/c"), ("ada/nowe", "ada/stare")], vec![("firma/x", "firma/x")], vec![]]);
        let asked = source.1.lock().unwrap()[0].clone();
        assert!(asked.contains("p5: repository(owner: \"firma\", name: \"nie-ma\")") && !asked.contains("p6") && !asked.contains("zł"));
    }

    #[test]
    fn pins_stand_as_the_person_set_them() {
        let source = Fake::new(Ok(json!({ "p0": { "pinnedItems": { "nodes": [repo("ada/a"), repo("ada/b"), repo("ada/c")] } }, "p1": repo("ada/nowe") })));
        let order = ["ADA/c", "ada/usunięte", "ada/stare"].map(String::from).to_vec();
        let found = pinned(&source, &[("ada".into(), Pins { order, ..pins(&["ada/stare"], &[]) })]).unwrap();
        let names: Vec<&str> = found[0].1.iter().map(|one| one.repo.name.as_str()).collect();
        assert_eq!(names, ["ada/c", "ada/nowe", "ada/a", "ada/b"], "„stare” nazywa się dziś „nowe”, a nieustawione stoją na końcu, jak dotąd");
    }

    /// Pyta prawdziwego GitHuba, tylko o publiczne rzeczy: `cargo test -p github -- --ignored --nocapture real_owner`
    #[test]
    #[ignore = "potrzebuje sieci i zalogowanego gh"]
    fn real_owner_and_pins_are_read() {
        let gh = crate::Gh::find().unwrap();
        let (account, repos) = visit(&gh, "cli").unwrap();
        assert!(account.login == "cli" && !account.avatar.is_empty() && repos.iter().any(|repo| repo.name == "cli/cli"));
        let found = pinned(&gh, &[("github".into(), Pins::default()), ("cli".into(), pins(&["cli/cli", "cli/nie-ma-takiego", "atom/atom-shell"], &[]))]).unwrap();
        println!("{found:?}");
        let own = |name: &str| found[1].1.iter().find(|one| one.saved == name).map(|one| one.repo.name.as_str());
        assert!(!found[0].1.is_empty() && own("cli/cli") == Some("cli/cli") && own("cli/nie-ma-takiego").is_none());
        assert_eq!(own("atom/atom-shell"), Some("electron/electron"), "nowa nazwa repozytorium");
        assert_eq!(visit(&gh, "nie-ma-takiego-konta-xyz-123").unwrap_err(), Trouble::Other("Nie ma takiej organizacji ani konta na GitHubie.".into()));
        assert!(!gh.logins().unwrap().is_empty());
    }

    #[test]
    fn no_pins_is_not_a_trouble() {
        let source = Fake::new(Err(Trouble::gone()));
        let nothing = Ok(vec![("firma".to_owned(), vec![])]);
        assert_eq!(pinned(&source, &[]), Ok(vec![]));
        assert!(source.1.lock().unwrap().is_empty());
        assert_eq!(pinned(&source, &[("firma".into(), pins(&["firma/dawne"], &[]))]), nothing);
        assert_eq!(pinned(&Fake::new(Err(Trouble::Offline)), &[("firma".into(), Pins::default())]), Err(Trouble::Offline));
    }
}
