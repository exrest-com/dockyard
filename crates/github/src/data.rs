//! Odpowiedzi GitHuba przełożone na to, co pokazujemy.

use crate::time::seconds;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Zapisy tej samej osoby bliższe niż tyle sekund to jedna zmiana.
const TOGETHER: i64 = 3600;

/// Osoba albo organizacja.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Account {
    pub login: String,
    pub name: String,
    /// Adres obrazka.
    pub avatar: String,
}

/// Wynik testów ostatniego zapisu na głównej gałęzi.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Ci {
    Good,
    Bad,
    Busy,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Repo {
    /// Razem z właścicielem: `firma/panel`.
    pub name: String,
    pub owner: String,
    pub about: String,
    pub url: String,
    pub private: bool,
    pub archived: bool,
    pub pushed: String,
    /// Ile prośb o scalenie czeka.
    pub open: u64,
    pub ci: Option<Ci>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Merged,
    Commit,
    Opened,
    Release,
    /// Testy na głównej gałęzi właśnie przestały przechodzić…
    Broken,
    /// …albo znowu przechodzą.
    Fixed,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Change {
    pub id: String,
    pub kind: Kind,
    pub repo: String,
    pub title: String,
    pub number: Option<u64>,
    /// Ile zapisów łączy ta zmiana.
    pub count: usize,
    /// Gałąź, na którą to weszło, o ile nie jest główna.
    pub into: Option<String>,
    pub who: String,
    pub when: String,
    pub url: String,
}

/// Prośba o scalenie, która czeka.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Pull {
    pub number: u64,
    pub title: String,
    pub who: String,
    pub when: String,
    pub url: String,
    pub draft: bool,
    pub ci: Option<Ci>,
    /// `true`: zaakceptowana, `false`: ktoś prosi o poprawki.
    pub approved: Option<bool>,
}

/// Jedno repozytorium z bliska.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RepoView {
    pub branch: String,
    pub ci: Option<Ci>,
    pub pulls: Vec<Pull>,
    pub changes: Vec<Change>,
}

/// Po czym widać, że w repozytorium coś się zmieniło, nawet gdy nikt niczego nie wysłał.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Head {
    /// Ostatni zapis na głównej gałęzi.
    pub oid: String,
    pub ci: Option<Ci>,
    /// Kiedy wyszła ostatnia wersja.
    released: String,
}

/// Szczegóły repozytorium potrzebne do listy zmian.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Detail {
    pub head: Head,
    /// Ostatnie zapisy na głównej gałęzi, od najnowszego.
    pub commits: Vec<String>,
    pub changes: Vec<Change>,
}

pub fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

/// Nazwę wstawiamy do pytania i do adresu, więc może mieć tylko znaki, na które pozwala GitHub.
pub fn plain(name: &str) -> bool {
    let known = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
    let fine = |part: &str| !["", ".", ".."].contains(&part) && part.chars().all(known);
    name.split_once('/').is_some_and(|(owner, name)| fine(owner) && fine(name))
}

/// Nazwa konta albo organizacji. Trafia też do polecenia, więc nie może wyglądać jak jego opcja.
pub fn login(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('-') && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
}

pub fn nodes(value: &Value) -> impl Iterator<Item = &Value> {
    value["nodes"].as_array().into_iter().flatten().filter(|node| !node.is_null())
}

pub fn account(value: &Value) -> Account {
    let login = text(&value["login"]);
    let name = value["name"].as_str().filter(|name| !name.trim().is_empty()).unwrap_or(&login).to_owned();
    Account { name, avatar: text(&value["avatarUrl"]), login }
}

pub fn repo(value: &Value) -> Repo {
    Repo {
        name: text(&value["nameWithOwner"]),
        owner: text(&value["owner"]["login"]),
        about: text(&value["description"]),
        url: text(&value["url"]),
        private: value["isPrivate"] == true,
        archived: value["isArchived"] == true,
        pushed: text(&value["pushedAt"]),
        open: value["open"]["totalCount"].as_u64().unwrap_or(0),
        ci: None,
    }
}

pub fn ci(commit: &Value) -> Option<Ci> {
    match commit["statusCheckRollup"]["state"].as_str()? {
        "SUCCESS" => Some(Ci::Good),
        "FAILURE" | "ERROR" => Some(Ci::Bad),
        _ => Some(Ci::Busy),
    }
}

pub fn head(value: &Value) -> Head {
    let target = &value["defaultBranchRef"]["target"];
    Head { oid: text(&target["oid"]), ci: ci(target), released: text(&value["latestRelease"]["publishedAt"]) }
}

pub fn detail(value: &Value) -> Detail {
    let mut changes = commits(value);
    changes.extend(nodes(&value["merged"]).map(|pull| merged(value, pull)));
    changes.extend(nodes(&value["open"]).map(|pull| opened(value, pull)));
    changes.extend(nodes(&value["releases"]).filter(|release| release["isDraft"] != true).map(|r| release(value, r)));
    changes.sort_by(|a, b| b.when.cmp(&a.when));
    let commits = nodes(&value["defaultBranchRef"]["target"]["history"]).map(|commit| text(&commit["oid"])).collect();
    Detail { head: head(value), commits, changes }
}

pub fn view(value: &Value) -> RepoView {
    let Detail { head, mut changes, .. } = detail(value);
    changes.retain(|change| change.kind != Kind::Opened); // mają własną listę
    let pull = |pull: &Value| Pull {
        number: pull["number"].as_u64().unwrap_or(0),
        title: text(&pull["title"]),
        who: text(&pull["author"]["login"]),
        when: text(&pull["createdAt"]),
        url: text(&pull["url"]),
        draft: pull["isDraft"] == true,
        ci: ci(&pull["commits"]["nodes"][0]["commit"]),
        approved: match pull["reviewDecision"].as_str() {
            Some("APPROVED") => Some(true),
            Some("CHANGES_REQUESTED") => Some(false),
            _ => None,
        },
    };
    let pulls = nodes(&value["open"]).map(pull).collect();
    RepoView { branch: text(&value["defaultBranchRef"]["name"]), ci: head.ci, pulls, changes }
}

fn pull(repo: &Value, pull: &Value, kind: Kind, when: &Value) -> Change {
    let into = pull["baseRefName"].as_str().filter(|base| repo["defaultBranchRef"]["name"] != *base);
    Change {
        id: format!("{}:{}", if kind == Kind::Merged { "merged" } else { "opened" }, text(&pull["url"])),
        kind,
        repo: text(&repo["nameWithOwner"]),
        title: text(&pull["title"]),
        number: pull["number"].as_u64(),
        count: 1,
        into: into.map(str::to_owned),
        who: text(&pull["author"]["login"]),
        when: text(when),
        url: text(&pull["url"]),
    }
}

fn merged(repo: &Value, value: &Value) -> Change {
    pull(repo, value, Kind::Merged, &value["mergedAt"])
}

fn opened(repo: &Value, value: &Value) -> Change {
    pull(repo, value, Kind::Opened, &value["createdAt"])
}

fn release(repo: &Value, value: &Value) -> Change {
    let name = value["name"].as_str().filter(|name| !name.trim().is_empty());
    Change {
        id: format!("release:{}", text(&value["url"])),
        kind: Kind::Release,
        repo: text(&repo["nameWithOwner"]),
        title: name.map_or_else(|| text(&value["tagName"]), str::to_owned),
        number: None,
        count: 1,
        into: None,
        who: text(&value["author"]["login"]),
        when: text(&value["publishedAt"]),
        url: text(&value["url"]),
    }
}

/// Zapisy wysłane prosto na główną gałąź. Te z prośby o scalenie pokazuje już ona sama.
fn commits(repo: &Value) -> Vec<Change> {
    let mut found: Vec<Change> = Vec::new();
    let mut last = 0;
    let history = &repo["defaultBranchRef"]["target"]["history"];
    // GitHub dopisuje prośbę do zapisu z opóźnieniem, a sam zapis scalający zna od razu.
    let pulled = |commit: &Value| {
        commit["associatedPullRequests"]["totalCount"].as_u64().unwrap_or(0) > 0
            || nodes(&repo["merged"]).any(|pull| !commit["oid"].is_null() && pull["mergeCommit"]["oid"] == commit["oid"])
    };
    for commit in nodes(history).filter(|commit| !pulled(commit)) {
        let (when, who) = (text(&commit["committedDate"]), &commit["author"]);
        let who = who["user"]["login"].as_str().or(who["name"].as_str()).unwrap_or_default().to_owned();
        let at = seconds(&when).unwrap_or(0);
        if let Some(group) = found.last_mut().filter(|group| group.who == who && last - at <= TOGETHER) {
            (group.count, last) = (group.count + 1, at);
            continue;
        }
        last = at;
        found.push(Change {
            id: format!("commit:{}", text(&commit["oid"])),
            kind: Kind::Commit,
            repo: text(&repo["nameWithOwner"]),
            title: text(&commit["messageHeadline"]),
            number: None,
            count: 1,
            into: None,
            who,
            when,
            url: text(&commit["url"]),
        });
    }
    found
}
