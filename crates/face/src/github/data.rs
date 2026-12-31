//! To, co program mówi o GitHubie, z tymi samymi nazwami pól co zdarzenia i odpowiedzi poleceń (crates/github, src/github).

use crate::news;
use serde::{de::DeserializeOwned, Deserialize, Deserializer, Serialize};
use serde_json::Value;
use words::pick;

/// Puste pole z GitHuba przychodzi jako `null`, a dla nas znaczy to samo co jego brak.
fn or_empty<'de, D: Deserializer<'de>, T: Default + Deserialize<'de>>(from: D) -> Result<T, D::Error> {
    Ok(Option::deserialize(from)?.unwrap_or_default())
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Account {
    pub login: String,
    pub name: String,
    pub avatar: String,
}

/// Wynik testów. `Skipped` mają tylko pojedyncze testy.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ci {
    Good,
    Bad,
    Busy,
    Skipped,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Repo {
    /// Razem z właścicielem.
    pub name: String,
    pub owner: String,
    #[serde(deserialize_with = "or_empty")]
    pub about: String,
    pub url: String,
    pub private: bool,
    pub archived: bool,
    pub pushed: String,
    pub open: u64,
    pub ci: Option<Ci>,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Pinned {
    #[serde(flatten)]
    pub repo: Repo,
    /// Pod jaką nazwą je zapisano; na GitHubie mogło się już nazywać inaczej.
    pub saved: String,
}

/// Zmiana z listy. Co się stało i jak to nazwać, wie już pasek (`news`).
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Change {
    #[serde(flatten)]
    pub base: news::Change,
    #[serde(deserialize_with = "or_empty")]
    pub who: String,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Snapshot {
    pub me: Account,
    pub owners: Vec<Account>,
    pub repos: Vec<Repo>,
    pub changes: Vec<Change>,
}

/// Dlaczego się nie udało. Pusty rodzaj to odpowiedź, której nie rozumiemy.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Trouble {
    pub kind: String,
    pub message: String,
}

impl Trouble {
    pub fn other(message: &str) -> Self {
        Trouble { kind: "other".into(), message: message.into() }
    }
}

/// Przypięte u każdego właściciela.
pub type Lists = Vec<(String, Vec<Pinned>)>;

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Pins {
    pub lists: Lists,
    /// Ile sekund temu przyszły.
    pub age: f64,
}

/// Odpowiedź `github_state` i zdarzenie `github`.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Data {
    pub now: Option<Snapshot>,
    pub trouble: Option<Trouble>,
    pub unread: Vec<String>,
    pub added: Vec<Account>,
    pub order: Vec<String>,
    pub folded: Vec<String>,
    pub pins: Option<Pins>,
}

/// Krok logowania (`github-signing`). `turn` rośnie, więc starsza wieść nie zastąpi nowszej.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Step {
    pub on: bool,
    pub code: Option<String>,
    pub trouble: Option<Trouble>,
    pub turn: Option<u64>,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Login {
    pub login: String,
    pub active: bool,
    /// `gh` ma dla niego ważne logowanie.
    pub fine: bool,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Visit {
    pub account: Account,
    pub repos: Vec<Repo>,
}

/* ---- miejsca ---- */

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Open,
    Merged,
    Closed,
}

/// Na co człowiek patrzy. `Changes` pyta o repozytorium (`github_repo`), a reszta jest pytaniem `github_look`.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(tag = "what", rename_all = "lowercase")]
pub enum Look {
    Changes { repo: String },
    Files {
        repo: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        branch: Option<String>,
        #[serde(default)]
        path: String,
        /// Adres z odnośnika, zanim przyjdzie odpowiedź z własnym.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        url: Option<String>,
    },
    Pulls { repo: String, state: State },
    Pull { repo: String, number: u64 },
    Issues { repo: String, state: State },
    Issue { repo: String, number: u64 },
    Commits {
        repo: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        branch: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<String>,
    },
    Commit { repo: String, sha: String },
    Runs { repo: String },
    Run { repo: String, id: u64 },
    Log { repo: String, job: u64, title: String, #[serde(default)] url: String },
    Releases { repo: String },
}

impl Look {
    pub fn repo(&self) -> &str {
        match self {
            Look::Changes { repo } | Look::Files { repo, .. } | Look::Pulls { repo, .. } | Look::Pull { repo, .. } | Look::Issues { repo, .. } | Look::Issue { repo, .. } | Look::Commits { repo, .. }
            | Look::Commit { repo, .. } | Look::Runs { repo } | Look::Run { repo, .. } | Look::Log { repo, .. } | Look::Releases { repo } => repo,
        }
    }
    pub fn files(repo: &str, branch: Option<&str>, path: &str) -> Self {
        Look::Files { repo: repo.into(), branch: branch.map(str::to_owned), path: path.into(), url: None }
    }
}

/// Część pull requesta.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Part {
    #[default]
    Talk,
    Files,
    Commits,
    Checks,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tab {
    #[default]
    Changes,
    Repos,
    Pinned,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Stop {
    pub look: Look,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<Part>,
    /// Już przeczytane, więc duże okno nie musi pytać drugi raz.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

/// Gdzie człowiek był w okienku. Program tylko to przechowuje, od `github_window` do `github_place`.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Spot {
    pub owner: String,
    pub tab: Tab,
    pub trail: Vec<Stop>,
    pub marks: Vec<String>,
    pub wanted: String,
    pub at: f32,
}

/* ---- odpowiedzi `github_repo` i `github_look` ---- */

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Tag {
    pub name: String,
    #[serde(deserialize_with = "or_empty")]
    pub color: String,
}

/// Pull request: na liście, a na swojej stronie razem z resztą pól.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Pull {
    pub number: u64,
    pub title: String,
    #[serde(deserialize_with = "or_empty")]
    pub who: String,
    #[serde(deserialize_with = "or_empty")]
    pub face: String,
    #[serde(deserialize_with = "or_empty")]
    pub when: String,
    #[serde(deserialize_with = "or_empty")]
    pub url: String,
    /// `open`, `draft`, `merged` albo `closed`; zgłoszenia mają tylko `open` i `closed`.
    pub state: String,
    /// Tylko w odpowiedzi `github_repo`, która nie podaje stanu.
    pub draft: bool,
    pub ci: Option<Ci>,
    pub approved: Option<bool>,
    pub labels: Vec<Tag>,
    pub comments: u64,
    pub from: String,
    pub into: String,
    #[serde(deserialize_with = "or_empty")]
    pub html: String,
    pub ended: Option<String>,
    pub ender: Option<String>,
    #[serde(deserialize_with = "or_empty")]
    pub added: u64,
    #[serde(deserialize_with = "or_empty")]
    pub removed: u64,
    pub commits: Vec<Commit>,
    pub talk: Vec<Said>,
    pub older: bool,
    pub files: Vec<File>,
    pub more: u64,
    pub checks: Vec<Check>,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Said {
    /// `comment`, `review` albo `line`.
    pub kind: String,
    #[serde(deserialize_with = "or_empty")]
    pub who: String,
    #[serde(deserialize_with = "or_empty")]
    pub face: String,
    #[serde(deserialize_with = "or_empty")]
    pub when: String,
    #[serde(deserialize_with = "or_empty")]
    pub html: String,
    /// `approved` albo `changes`.
    pub verdict: Option<String>,
    pub path: Option<String>,
    pub line: Option<u64>,
    pub solved: Option<bool>,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct File {
    pub path: String,
    pub was: Option<String>,
    /// `added`, `removed`, `renamed` albo `changed`.
    pub kind: String,
    #[serde(deserialize_with = "or_empty")]
    pub added: u64,
    #[serde(deserialize_with = "or_empty")]
    pub removed: u64,
    pub patch: Option<String>,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Check {
    pub name: String,
    pub ci: Option<Ci>,
    #[serde(deserialize_with = "or_empty")]
    pub about: String,
    pub seconds: Option<i64>,
    pub job: Option<u64>,
    #[serde(deserialize_with = "or_empty")]
    pub url: String,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Commit {
    pub sha: String,
    pub title: String,
    #[serde(deserialize_with = "or_empty")]
    pub who: String,
    #[serde(deserialize_with = "or_empty")]
    pub face: String,
    #[serde(deserialize_with = "or_empty")]
    pub when: String,
    pub ci: Option<Ci>,
    #[serde(deserialize_with = "or_empty")]
    pub url: String,
    #[serde(deserialize_with = "or_empty")]
    pub text: String,
    #[serde(deserialize_with = "or_empty")]
    pub added: u64,
    #[serde(deserialize_with = "or_empty")]
    pub removed: u64,
    pub files: Vec<File>,
    pub more: u64,
    pub checks: Vec<Check>,
    pub pulls: Vec<Named>,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Named {
    pub number: u64,
    pub title: String,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Run {
    pub id: u64,
    pub title: String,
    pub name: String,
    pub branch: String,
    #[serde(deserialize_with = "or_empty")]
    pub who: String,
    #[serde(deserialize_with = "or_empty")]
    pub when: String,
    pub event: String,
    pub ci: Option<Ci>,
    pub seconds: Option<i64>,
    #[serde(deserialize_with = "or_empty")]
    pub number: u64,
    pub url: String,
    pub sha: String,
    pub jobs: Vec<Job>,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Job {
    pub id: u64,
    pub name: String,
    pub ci: Option<Ci>,
    pub seconds: Option<i64>,
    #[serde(deserialize_with = "or_empty")]
    pub url: String,
    /// Kroki to też testy, tylko bez adresu i opisu.
    pub steps: Vec<Check>,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Release {
    pub tag: String,
    pub name: String,
    #[serde(deserialize_with = "or_empty")]
    pub who: String,
    #[serde(deserialize_with = "or_empty")]
    pub html: String,
    #[serde(deserialize_with = "or_empty")]
    pub when: String,
    pub draft: bool,
    pub pre: bool,
    pub latest: bool,
    pub assets: Vec<Asset>,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Asset {
    pub name: String,
    pub size: u64,
    pub downloads: u64,
    pub url: String,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub name: String,
    pub path: String,
    pub folder: bool,
    pub size: Option<u64>,
}

/// Folder albo plik.
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Files {
    pub folder: bool,
    pub branch: String,
    pub branches: Vec<String>,
    pub path: String,
    #[serde(deserialize_with = "or_empty")]
    pub url: String,
    pub entries: Vec<Entry>,
    pub size: Option<u64>,
    pub text: Option<String>,
    pub html: Option<String>,
    pub image: Option<String>,
    pub cut: bool,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Recent {
    pub branch: Option<String>,
    pub pulls: Vec<Pull>,
    pub changes: Vec<Change>,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Log {
    pub text: String,
    pub cut: bool,
}

#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct List<T> {
    pub items: Vec<T>,
    /// Skąd zacząć następną stronę.
    #[serde(default)]
    pub next: Option<String>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Page {
    Changes(Recent),
    Files(Files),
    Pulls(List<Pull>),
    Pull(Box<Pull>),
    Issues(List<Pull>),
    Issue(Box<Pull>),
    Commits(List<Commit>),
    Commit(Box<Commit>),
    Runs(List<Run>),
    Run(Box<Run>),
    Log(Log),
    Releases(List<Release>),
}

/// Przeczytana odpowiedź i to, z czego powstała: tę drugą duże okno dostaje bez zmian.
#[derive(PartialEq, Debug)]
pub struct Read {
    pub raw: Value,
    pub page: Page,
}

pub fn read<T: DeserializeOwned>(value: Value) -> Result<T, Trouble> {
    serde_json::from_value(value).map_err(|_| Trouble::other(pick("GitHub odpowiedział niezrozumiale.", "GitHub gave an unclear answer.")))
}

impl Read {
    pub fn new(look: &Look, raw: Value) -> Result<Self, Trouble> {
        let value = raw.clone();
        let page = match look {
            Look::Changes { .. } => Page::Changes(read(value)?),
            Look::Files { .. } => Page::Files(read(value)?),
            Look::Pulls { .. } => Page::Pulls(read(value)?),
            Look::Pull { .. } => Page::Pull(read(value)?),
            Look::Issues { .. } => Page::Issues(read(value)?),
            Look::Issue { .. } => Page::Issue(read(value)?),
            Look::Commits { .. } => Page::Commits(read(value)?),
            Look::Commit { .. } => Page::Commit(read(value)?),
            Look::Runs { .. } => Page::Runs(read(value)?),
            Look::Run { .. } => Page::Run(read(value)?),
            Look::Log { .. } => Page::Log(read(value)?),
            Look::Releases { .. } => Page::Releases(read(value)?),
        };
        Ok(Read { raw, page })
    }

    /// Skąd zacząć następną stronę listy.
    pub fn next(&self) -> Option<&str> {
        self.raw["next"].as_str()
    }

    /// Lista z następną stroną na końcu. Gdy w międzyczasie coś doszło, koniec poprzedniej strony wraca na początku następnej.
    pub fn with(&self, look: &Look, mut next: Value) -> Result<Self, Trouble> {
        let named = |item: &Value| ["id", "sha", "number", "tag"].iter().map(|key| &item[*key]).find(|value| !value.is_null()).cloned();
        let mut items = self.raw["items"].as_array().cloned().unwrap_or_default();
        let known: Vec<_> = items.iter().map(named).collect();
        let more = next["items"].as_array_mut().map(std::mem::take).unwrap_or_default();
        items.extend(more.into_iter().filter(|item| !known.contains(&named(item))));
        next["items"] = Value::Array(items);
        Read::new(look, next)
    }

    pub fn files(&self) -> Option<&Files> {
        match &self.page {
            Page::Files(files) => Some(files),
            _ => None,
        }
    }

    pub fn url(&self) -> Option<&str> {
        self.raw["url"].as_str().filter(|url| !url.is_empty())
    }
}
