//! Organizacja albo osoba z bliska: jej repozytoria i te, które są przypięte.

use crate::{
    data::{self, login, plain, Account, Repo},
    gh::{Ask, Trouble},
};
use serde_json::json;

const FIELDS: &str = "fragment R on Repository {
  nameWithOwner description isPrivate isArchived pushedAt url
  owner { login avatarUrl(size: 64) }
  open: pullRequests(states: OPEN) { totalCount }
}";

/// Właściciel, o którego przypięte repozytoria pytamy. Bez własnej listy bierzemy tę z jego profilu na GitHubie.
pub type Pins = (String, Option<Vec<String>>);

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
    let nobody = || Trouble::Other("Nie ma takiej organizacji ani konta na GitHubie.".into());
    if !login(name) {
        return Err(nobody());
    }
    let query = format!(
        "query($login: String!) {{ o: repositoryOwner(login: $login) {{
          login avatarUrl(size: 64) ... on ProfileOwner {{ name }}
          repositories(first: 100, ownerAffiliations: [OWNER], orderBy: {{ field: PUSHED_AT, direction: DESC }}) {{ nodes {{ ...R }} }}
        }} }}\n{FIELDS}"
    );
    let answer = source.ask(&query, json!({ "login": name })).map_err(|trouble| if trouble == Trouble::gone() { nobody() } else { trouble })?;
    let found = &answer["o"];
    if found["login"].as_str().is_none() {
        return Err(nobody());
    }
    Ok((data::account(found), data::nodes(&found["repositories"]).map(data::repo).collect()))
}

/// Przypięte repozytoria każdego z podanych, jednym pytaniem i w ich kolejności. Usunięte i niedostępne odpadają.
pub fn pinned(source: &dyn Ask, wanted: &[Pins]) -> Result<Vec<(String, Vec<Repo>)>, Trouble> {
    let mut asked = Vec::new();
    for (owner, names) in wanted.iter().filter(|(owner, _)| login(owner)) {
        match names {
            None => asked.push((owner, format!("repositoryOwner(login: \"{owner}\") {{ ... on ProfileOwner {{ pinnedItems(first: 6, types: REPOSITORY) {{ nodes {{ ...R }} }} }} }}"))),
            Some(names) => {
                let names = names.iter().filter(|name| plain(name)).filter_map(|name| name.split_once('/'));
                asked.extend(names.map(|(whose, name)| (owner, format!("repository(owner: \"{whose}\", name: \"{name}\") {{ ...R }}"))));
            }
        }
    }
    let mut found: Vec<(String, Vec<Repo>)> = wanted.iter().map(|(owner, _)| (owner.clone(), Vec::new())).collect();
    if asked.is_empty() {
        return Ok(found);
    }
    let parts: Vec<String> = asked.iter().enumerate().map(|(at, (_, one))| format!("p{at}: {one}")).collect();
    let answer = match source.ask(&format!("query {{ {} }}\n{FIELDS}", parts.join("\n")), json!({})) {
        Err(trouble) if trouble == Trouble::gone() => return Ok(found),
        answer => answer?,
    };
    for (at, (owner, _)) in asked.iter().enumerate() {
        let one = &answer[format!("p{at}")];
        let repos = data::nodes(&one["pinnedItems"]).chain(Some(one).filter(|one| one["nameWithOwner"].is_string()));
        if let Some((_, list)) = found.iter_mut().find(|(login, _)| login == *owner) {
            list.extend(repos.map(data::repo));
        }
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

    #[test]
    fn own_pins_replace_those_from_the_profile() {
        let source = Fake::new(Ok(json!({ "p0": { "pinnedItems": { "nodes": [repo("ada/b"), repo("ada/a")] } }, "p1": repo("firma/x"), "p2": null })));
        let wanted = [("ada".into(), None), ("firma".into(), Some(vec!["firma/x".into(), "firma/nie-ma".into(), "zła nazwa".into()])), ("pusta".into(), Some(vec![]))];
        let found = pinned(&source, &wanted).unwrap();
        let names: Vec<(&str, Vec<&str>)> = found.iter().map(|(owner, repos)| (owner.as_str(), repos.iter().map(|repo| repo.name.as_str()).collect())).collect();
        assert_eq!(names, [("ada", vec!["ada/b", "ada/a"]), ("firma", vec!["firma/x"]), ("pusta", vec![])]);
        let asked = source.1.lock().unwrap()[0].clone();
        assert!(asked.contains("p2: repository(owner: \"firma\", name: \"nie-ma\")") && !asked.contains("p3") && !asked.contains("zła"));
    }

    /// Pyta prawdziwego GitHuba, tylko o publiczne rzeczy: `cargo test -p github -- --ignored --nocapture real_owner`
    #[test]
    #[ignore = "potrzebuje sieci i zalogowanego gh"]
    fn real_owner_and_pins_are_read() {
        let gh = crate::Gh::find().unwrap();
        let (account, repos) = visit(&gh, "cli").unwrap();
        assert!(account.login == "cli" && !account.avatar.is_empty() && repos.iter().any(|repo| repo.name == "cli/cli"));
        let found = pinned(&gh, &[("github".into(), None), ("cli".into(), Some(vec!["cli/cli".into(), "cli/nie-ma-takiego".into()]))]).unwrap();
        println!("{found:?}");
        assert!(!found[0].1.is_empty() && found[1].1.len() == 1 && found[1].1[0].open > 0);
        assert_eq!(visit(&gh, "nie-ma-takiego-konta-xyz-123").unwrap_err(), Trouble::Other("Nie ma takiej organizacji ani konta na GitHubie.".into()));
        assert!(!gh.logins().unwrap().is_empty());
    }

    #[test]
    fn no_pins_is_not_a_trouble() {
        let source = Fake::new(Err(Trouble::gone()));
        let nothing = Ok(vec![("firma".to_owned(), vec![])]);
        assert_eq!(pinned(&source, &[("firma".into(), Some(vec![]))]), nothing);
        assert!(source.1.lock().unwrap().is_empty());
        assert_eq!(pinned(&source, &[("firma".into(), Some(vec!["firma/dawne".into()]))]), nothing);
        assert_eq!(pinned(&Fake::new(Err(Trouble::Offline)), &[("firma".into(), None)]), Err(Trouble::Offline));
    }
}
