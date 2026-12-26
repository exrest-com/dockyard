//! Co jakiś czas sprawdza lekkim pytaniem, które repozytoria się ruszyły, i tylko o nie dopytuje.

use crate::{
    data::{self, plain, Account, Change, Ci, Detail, Head, Kind, Repo, RepoView},
    gh::{Ask, Trouble},
    time::before,
};
use serde::Serialize;
use serde_json::{json, Value};
use std::{collections::HashMap, sync::Arc, thread};
use words::pick;

/// Tyle repozytoriów czytamy dokładnie na początku: te, w których ostatnio coś się działo.
/// Resztę doczytujemy przy następnych pulsach, po `BATCH`.
const FIRST: usize = 24;
/// Większe pytania GitHub liczy wyraźnie dłużej, więc dzielimy je i zadajemy naraz.
const BATCH: usize = 8;
/// Najwięcej naraz, np. po długiej przerwie. Reszta poczeka na następny puls.
const MOST: usize = 24;
const KEPT: usize = 150;
/// Tyle zmian zostaje dla każdego właściciela, także tego, u którego dawno nic się nie działo.
const OWN: usize = 40;
/// GitHub pokazuje zmiany z małym opóźnieniem, a zegar komputera może się trochę spieszyć.
const MARGIN: i64 = 10 * 60;

const PULSE: &str = "query {
  viewer {
    login name avatarUrl(size: 64)
    organizations(first: 50) { nodes { login name avatarUrl(size: 64) } }
    repositories(first: 100, orderBy: { field: PUSHED_AT, direction: DESC }, affiliations: [OWNER, COLLABORATOR, ORGANIZATION_MEMBER], ownerAffiliations: [OWNER, COLLABORATOR, ORGANIZATION_MEMBER]) {
      nodes {
        nameWithOwner description isPrivate isArchived pushedAt url
        owner { login avatarUrl(size: 64) }
        open: pullRequests(states: OPEN) { totalCount }
      }
    }
  }
}";

/// To, czego nie widać po czasie wysłania: wynik testów, wydania i ostatni zapis. Osobno, bo trwa dłużej.
const HEADS: &str = "query {
  viewer {
    repositories(first: 40, orderBy: { field: PUSHED_AT, direction: DESC }, affiliations: [OWNER, COLLABORATOR, ORGANIZATION_MEMBER], ownerAffiliations: [OWNER, COLLABORATOR, ORGANIZATION_MEMBER]) {
      nodes {
        nameWithOwner
        defaultBranchRef { target { ... on Commit { oid statusCheckRollup { state } } } }
        latestRelease { publishedAt }
      }
    }
  }
}";

/// Pola wspólne dla listy zmian i dla widoku jednego repozytorium.
fn fragment(commits: usize, pulls: usize, extra: &str) -> String {
    format!(
        "fragment R on Repository {{
  nameWithOwner
  defaultBranchRef {{ name target {{ ... on Commit {{
    oid statusCheckRollup {{ state }}
    history(first: {commits}) {{ nodes {{ oid messageHeadline committedDate url author {{ name user {{ login }} }} associatedPullRequests(first: 1) {{ totalCount }} }} }}
  }} }} }}
  merged: pullRequests(states: MERGED, first: {pulls}, orderBy: {{ field: UPDATED_AT, direction: DESC }}) {{ nodes {{ number title mergedAt url baseRefName mergeCommit {{ oid }} author {{ login }} }} }}
  open: pullRequests(states: OPEN, first: {pulls}, orderBy: {{ field: CREATED_AT, direction: DESC }}) {{ nodes {{ number title createdAt isDraft url baseRefName author {{ login }} {extra} }} }}
  releases(first: 2, orderBy: {{ field: CREATED_AT, direction: DESC }}) {{ nodes {{ name tagName publishedAt isDraft url author {{ login }} }} }}
  latestRelease {{ publishedAt }}
}}"
    )
}

/// Wszystko, co wiemy o koncie w tej chwili.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Snapshot {
    pub me: Account,
    /// Właściciele repozytoriów: człowiek, organizacje i inni, którzy dali mu dostęp.
    pub owners: Vec<Account>,
    pub repos: Vec<Repo>,
    /// Od najnowszej.
    pub changes: Vec<Change>,
}

/// Repozytorium, które już przeczytaliśmy.
struct Known {
    /// Ostatnie wysłanie zmian i liczba czekających próśb w chwili czytania.
    stamp: (String, u64),
    read: String,
    /// Puste, gdy GitHub nie chciał go pokazać, np. bo organizacja wymaga osobnej zgody.
    detail: Option<Detail>,
}

pub struct Watch {
    source: Arc<dyn Ask>,
    /// Czyje to konto; puste przed pierwszym pulsem.
    login: String,
    /// Co jest starsze, człowiek widział przed uruchomieniem programu.
    seen: String,
    known: HashMap<String, Known>,
    /// Kiedy ostatnio wysłano zmiany, według poprzedniego pulsu. Także dla tych, których nie czytaliśmy.
    pushes: HashMap<String, String>,
    /// Ostatni rozstrzygnięty wynik testów: `true`, gdy przechodziły.
    settled: HashMap<String, bool>,
    checks: Vec<Change>,
}

impl Watch {
    pub fn new(source: Arc<dyn Ask>, seen: String) -> Self {
        Self { source, login: String::new(), seen, known: HashMap::new(), pushes: HashMap::new(), settled: HashMap::new(), checks: Vec::new() }
    }

    /// Stan konta i to, co przyszło od poprzedniego pulsu, od najnowszego.
    pub fn pulse(&mut self, now: &str) -> Result<(Snapshot, Vec<Change>), Trouble> {
        let (answer, heads) = thread::scope(|scope| {
            let heads = scope.spawn(|| self.source.ask(HEADS, json!({})));
            (self.source.ask(PULSE, json!({})), heads.join().unwrap_or_else(|_| Err(Trouble::Offline)))
        });
        let (answer, heads) = (answer?, heads.unwrap_or_default());
        let viewer = &answer["viewer"];
        let Some(login) = viewer["login"].as_str() else {
            return Err(Trouble::Other(pick("GitHub odpowiedział bez danych konta.", "GitHub answered without the account details.").into()));
        };
        if self.login != login {
            // Po zmianie konta cała historia jest nowa, ale to nie nowości.
            let seen = if self.login.is_empty() { std::mem::take(&mut self.seen) } else { now.into() };
            *self = Self { login: login.into(), ..Self::new(self.source.clone(), seen) };
        }
        let heads = data::nodes(&heads["viewer"]["repositories"]);
        let heads: HashMap<&str, Head> = heads.filter_map(|repo| Some((repo["nameWithOwner"].as_str()?, data::head(repo)))).collect();
        let mut repos: Vec<Repo> = data::nodes(&viewer["repositories"]).map(data::repo).collect();

        // Repozytorium, do którego człowiek stracił dostęp, znika razem ze swoimi zmianami.
        let listed = |name: &str| repos.iter().any(|repo| repo.name == name);
        self.known.retain(|name, _| listed(name));
        self.settled.retain(|name, _| listed(name));
        self.checks.retain(|change| listed(&change.repo));
        // Od zapisania mógł się zmienić język.
        self.checks.iter_mut().for_each(|change| change.title = verdict(change.kind == Kind::Fixed).into());

        let first = self.known.is_empty();
        let live = repos.iter().filter(|repo| !repo.archived && plain(&repo.name));
        let (known, unknown): (Vec<&Repo>, Vec<&Repo>) = live.partition(|repo| self.known.contains_key(&repo.name));
        let moved = known.into_iter().filter(|repo| self.moved(repo, heads.get(repo.name.as_str()))).take(MOST);
        let wanted: Vec<&Repo> = moved.chain(unknown.into_iter().take(if first { FIRST } else { BATCH })).collect();
        let found = self.look(&wanted);
        // Bez żadnych szczegółów lista byłaby pusta i wyglądała, jakby nic się nie działo.
        if let (true, Some(Err(trouble)), true) = (first, found.first(), found.iter().all(Result::is_err)) {
            return Err(trouble.clone());
        }
        let mut news = Vec::new();
        for (name, detail) in found.into_iter().flatten().flatten() {
            if let Some(repo) = repos.iter().find(|repo| repo.name == name) {
                news.extend(self.take(repo, detail, now));
            }
        }
        self.pushes = repos.iter().map(|repo| (repo.name.clone(), repo.pushed.clone())).collect();

        let details = || self.known.iter().filter_map(|(name, known)| Some((name, known.detail.as_ref()?)));
        for repo in &mut repos {
            repo.ci = details().find(|(name, _)| **name == repo.name).and_then(|(_, detail)| detail.head.ci);
        }
        let mut changes: Vec<Change> = details().flat_map(|(_, detail)| &detail.changes).chain(&self.checks).cloned().collect();
        newest_first(&mut changes);
        shorten(&mut changes);
        news.retain(|new| changes.iter().any(|change| change.id == new.id));
        newest_first(&mut news);
        Ok((Snapshot { me: data::account(viewer), owners: owners(viewer), repos, changes }, news))
    }

    fn moved(&self, repo: &Repo, head: Option<&Head>) -> bool {
        self.known.get(&repo.name).is_some_and(|known| {
            let changed = known.detail.as_ref().zip(head).is_some_and(|(detail, head)| detail.head != *head);
            changed || known.stamp != (repo.pushed.clone(), repo.open)
        })
    }

    /// Szczegóły tych repozytoriów. Część, która się nie uda, zostanie ponowiona przy następnym pulsie.
    fn look(&self, repos: &[&Repo]) -> Vec<Result<Vec<(String, Option<Detail>)>, Trouble>> {
        let ask = |part: &[&Repo]| {
            let one = |(at, repo): (usize, &&Repo)| {
                let (owner, name) = repo.name.split_once('/').unwrap_or_default();
                format!("r{at}: repository(owner: \"{owner}\", name: \"{name}\") {{ ...R }}")
            };
            let asked: Vec<String> = part.iter().enumerate().map(one).collect();
            let answer = self.source.ask(&format!("query {{ {} }}\n{}", asked.join("\n"), fragment(10, 10, "")), json!({}))?;
            let detail = |at: usize| Some(&answer[format!("r{at}")]).filter(|found| !found.is_null()).map(data::detail);
            Ok(part.iter().enumerate().map(|(at, repo)| (repo.name.clone(), detail(at))).collect())
        };
        thread::scope(|scope| {
            let parts: Vec<_> = repos.chunks(BATCH).map(|part| scope.spawn(move || ask(part))).collect();
            parts.into_iter().map(|part| part.join().unwrap_or_else(|_| Err(Trouble::Other(pick("Błąd odczytu", "Could not read").into())))).collect()
        })
    }

    /// Zapamiętuje szczegóły repozytorium i zwraca to, co w nim nowe.
    fn take(&mut self, repo: &Repo, mut detail: Option<Detail>, now: &str) -> Vec<Change> {
        let mut news = Vec::new();
        if let Some(detail) = &mut detail {
            news = self.compare(repo, detail);
            if let Some(good) = detail.head.ci.filter(|ci| *ci != Ci::Busy).map(|ci| ci == Ci::Good) {
                if self.settled.insert(repo.name.clone(), good).is_some_and(|before| before != good) {
                    let change = checked(repo, &detail.head.oid, good, now);
                    self.checks.push(change.clone());
                    news.push(change);
                }
            }
        }
        self.known.insert(repo.name.clone(), Known { stamp: (repo.pushed.clone(), repo.open), read: now.into(), detail });
        news
    }

    /// Porównuje repozytorium z tym, co wiedzieliśmy. Zapis sprzed tygodnia, wysłany przed chwilą,
    /// dostaje datę wysłania, bo dopiero teraz wszedł.
    fn compare(&self, repo: &Repo, detail: &mut Detail) -> Vec<Change> {
        let known = self.known.get(&repo.name);
        let past = known.and_then(|known| known.detail.as_ref());
        let limit = known.map_or_else(|| self.seen.clone(), |known| before(&known.read, MARGIN));
        // Wszystko przed pierwszym znanym zapisem jest nowe. Głębsze mogły tylko wrócić po przepisaniu historii.
        let met = past.and_then(|past| detail.commits.iter().position(|oid| past.commits.contains(oid)));
        let pushed = self.pushes.get(&repo.name);
        let mut news = Vec::new();
        for change in &mut detail.changes {
            let old = past.and_then(|past| past.changes.iter().find(|old| old.id == change.id));
            let new = if change.kind == Kind::Commit {
                let place = || detail.commits.iter().position(|oid| change.id.ends_with(oid.as_str()));
                let sent = match met {
                    Some(met) => place().is_some_and(|at| at < met),
                    None => pushed.is_some_and(|pushed| change.when > *pushed),
                };
                match old {
                    Some(old) => change.when.clone_from(&old.when),
                    None if sent && change.when < repo.pushed => change.when.clone_from(&repo.pushed),
                    None => {}
                }
                old.is_none() && (sent || met.is_none() && change.when > limit)
            } else {
                old.is_none() && change.when > limit
            };
            if new {
                news.push(change.clone());
            }
        }
        news
    }
}

fn verdict(good: bool) -> &'static str {
    if good { pick("Testy znowu przechodzą", "Checks pass again") } else { pick("Testy nie przechodzą", "Checks are failing") }
}

fn checked(repo: &Repo, head: &str, good: bool, now: &str) -> Change {
    Change {
        id: format!("ci:{head}:{good}:{now}"),
        kind: if good { Kind::Fixed } else { Kind::Broken },
        repo: repo.name.clone(),
        title: verdict(good).into(),
        number: None,
        count: 1,
        into: None,
        who: String::new(),
        when: now.into(),
        url: format!("{}/commit/{head}", repo.url),
    }
}

fn newest_first(changes: &mut [Change]) {
    changes.sort_by(|a, b| b.when.cmp(&a.when).then_with(|| a.id.cmp(&b.id)));
}

fn shorten(changes: &mut Vec<Change>) {
    let mut own: HashMap<String, usize> = HashMap::new();
    let mut at = 0;
    changes.retain(|change| {
        let count = own.entry(change.repo.split('/').next().unwrap_or_default().to_owned()).or_default();
        (at, *count) = (at + 1, *count + 1);
        at <= KEPT || *count <= OWN
    });
}

fn owners(viewer: &Value) -> Vec<Account> {
    let mut owners = vec![data::account(viewer)];
    let others = data::nodes(&viewer["repositories"]).map(|repo| &repo["owner"]);
    for owner in data::nodes(&viewer["organizations"]).chain(others).map(data::account) {
        if !owners.iter().any(|known| known.login == owner.login) {
            owners.push(owner);
        }
    }
    owners
}

/// Jedno repozytorium z bliska, na żądanie.
pub fn view(source: &dyn Ask, name: &str) -> Result<RepoView, Trouble> {
    let (owner, repo) = name.split_once('/').filter(|_| plain(name)).ok_or_else(|| Trouble::Other(pick("Nieznane repozytorium", "Unknown repository").into()))?;
    let extra = "reviewDecision commits(last: 1) { nodes { commit { statusCheckRollup { state } } } }";
    let query = format!("query($owner: String!, $name: String!) {{ r: repository(owner: $owner, name: $name) {{ ...R }} }}\n{}", fragment(30, 25, extra));
    Ok(data::view(&source.ask(&query, json!({ "owner": owner, "name": repo }))?["r"]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    const NOW: &str = "2026-12-25T12:00:00Z";
    const OLD: &str = "2026-12-20T10:00:00Z";

    /// Odpowiada z pamięci i zapisuje, o co pytano.
    #[derive(Default)]
    struct Fake {
        repos: Mutex<Vec<(Value, Value)>>,
        asked: Mutex<Vec<String>>,
        /// Pytania o szczegóły tego repozytorium kończą się błędem.
        broken: Mutex<String>,
        /// Czyje jest konto; puste to `ada`.
        login: Mutex<String>,
    }

    impl Fake {
        fn set(&self, repos: Vec<(Value, Value)>) {
            *self.repos.lock().unwrap() = repos;
        }

        fn one(&self, pushed: &str, detail: Value) {
            self.set(vec![(repo("ada/a", pushed, 0), detail)]);
        }

        /// Nazwy repozytoriów, o które dopytano od ostatniego razu.
        fn looked(&self) -> Vec<String> {
            let asked = std::mem::take(&mut *self.asked.lock().unwrap());
            let mut names: Vec<String> = asked.iter().flat_map(|query| names(query)).collect();
            names.sort();
            names
        }
    }

    fn names(query: &str) -> Vec<String> {
        let name = |line: &str| line.split('"').skip(1).step_by(2).take(2).collect::<Vec<_>>().join("/");
        query.lines().filter(|line| line.contains(": repository(")).map(name).collect()
    }

    impl Ask for Fake {
        fn ask(&self, query: &str, variables: Value) -> Result<Value, Trouble> {
            let repos = self.repos.lock().unwrap();
            if query == PULSE {
                let list: Vec<&Value> = repos.iter().map(|(repo, _)| repo).collect();
                let login = self.login.lock().unwrap().clone();
                return Ok(json!({ "viewer": {
                    "login": if login.is_empty() { "ada" } else { &login }, "name": "Ada", "avatarUrl": "a",
                    "organizations": { "nodes": [{ "login": "firma", "name": "Firma", "avatarUrl": "f" }, null] },
                    "repositories": { "nodes": list },
                } }));
            }
            if query == HEADS {
                let list: Vec<&Value> = repos.iter().map(|(_, detail)| detail).collect();
                return Ok(json!({ "viewer": { "repositories": { "nodes": list } } }));
            }
            self.asked.lock().unwrap().push(query.into());
            let detail = |full: &str| repos.iter().find(|(repo, _)| repo["nameWithOwner"] == full).map(|(_, detail)| detail.clone());
            if let Some(name) = variables["name"].as_str() {
                return Ok(json!({ "r": detail(&format!("{}/{name}", variables["owner"].as_str().unwrap())) }));
            }
            let names = names(query);
            if names.contains(&self.broken.lock().unwrap()) {
                return Err(Trouble::Offline);
            }
            Ok(names.iter().enumerate().map(|(at, name)| (format!("r{at}"), json!(detail(name)))).collect::<serde_json::Map<_, _>>().into())
        }

        fn read(&self, path: &str, _: &str) -> Result<Option<Vec<u8>>, Trouble> {
            panic!("lista zmian nie czyta spod adresów: {path}")
        }

        fn log(&self, path: &str) -> Result<Option<Vec<u8>>, Trouble> {
            self.read(path, "")
        }
    }

    fn repo(name: &str, pushed: &str, open: u64) -> Value {
        let owner = name.split('/').next().unwrap();
        json!({ "nameWithOwner": name, "url": format!("https://github.com/{name}"), "pushedAt": pushed, "owner": { "login": owner, "avatarUrl": "x" }, "open": { "totalCount": open } })
    }

    fn commit(oid: &str, when: &str, pulls: u64) -> Value {
        json!({ "oid": oid, "messageHeadline": format!("zapis {oid}"), "committedDate": when, "url": "u", "author": { "name": "Ada", "user": null }, "associatedPullRequests": { "totalCount": pulls } })
    }

    fn inside(name: &str, state: Option<&str>, commits: Vec<Value>, merged: Vec<Value>) -> Value {
        let head = commits.first().map(|commit| commit["oid"].clone());
        json!({
            "nameWithOwner": name,
            "defaultBranchRef": { "name": "main", "target": { "oid": head, "statusCheckRollup": state.map(|state| json!({ "state": state })), "history": { "nodes": commits } } },
            "merged": { "nodes": merged },
        })
    }

    fn pull(number: u64, when: &str, base: &str) -> Value {
        json!({ "number": number, "title": format!("zmiana {number}"), "mergedAt": when, "url": format!("https://github.com/p/{number}"), "baseRefName": base, "mergeCommit": { "oid": format!("m{number}") }, "author": { "login": "ewa" } })
    }

    fn watch(fake: &Arc<Fake>) -> Watch {
        Watch::new(fake.clone(), NOW.into())
    }

    fn told(changes: &[Change]) -> Vec<(Kind, &str, &str)> {
        changes.iter().map(|change| (change.kind, change.title.as_str(), change.when.as_str())).collect()
    }

    fn titles(changes: &[Change]) -> Vec<&str> {
        changes.iter().map(|change| change.title.as_str()).collect()
    }

    #[test]
    fn shows_what_went_in_from_the_newest() {
        let fake = Arc::new(Fake::default());
        let commits = vec![
            commit("m7", "2026-12-25T11:00:00Z", 0), // sam zapis scalający
            commit("c5", "2026-12-25T10:30:00Z", 0),
            commit("c4", "2026-12-25T10:10:00Z", 0),
            commit("c3", "2026-12-25T10:05:00Z", 1), // z prośby o scalenie
            commit("c2", "2026-12-24T10:00:00Z", 0),
        ];
        let merged = vec![pull(7, "2026-12-25T11:00:00Z", "main"), pull(6, "2026-12-24T11:00:00Z", "develop")];
        fake.set(vec![(repo("firma/panel", "2026-12-25T11:00:00Z", 2), inside("firma/panel", Some("SUCCESS"), commits, merged))]);
        let (now, news) = Watch::new(fake, "2026-12-25T10:45:00Z".into()).pulse(NOW).unwrap();
        assert_eq!(told(&now.changes), [
            (Kind::Merged, "zmiana 7", "2026-12-25T11:00:00Z"),
            (Kind::Commit, "zapis c5", "2026-12-25T10:30:00Z"),
            (Kind::Merged, "zmiana 6", "2026-12-24T11:00:00Z"),
            (Kind::Commit, "zapis c2", "2026-12-24T10:00:00Z"),
        ]);
        assert_eq!(titles(&news), ["zmiana 7"], "nowe jest to, czego człowiek jeszcze nie widział");
        assert_eq!(now.changes[1].count, 2, "zapisy jeden po drugim to jedna zmiana");
        assert_eq!((&now.changes[0].into, now.changes[2].into.as_deref()), (&None, Some("develop")));
        assert_eq!((now.repos[0].ci, now.repos[0].open), (Some(Ci::Good), 2));
        assert_eq!(now.owners.iter().map(|owner| owner.login.as_str()).collect::<Vec<_>>(), ["ada", "firma"]);
    }

    #[test]
    fn reads_everything_once_and_then_only_what_moved() {
        let fake = Arc::new(Fake::default());
        let list = |pushed: &str, open: u64| {
            let one = |n: usize| {
                let (name, (pushed, open)) = (format!("firma/r{n:02}"), if n == 28 { (pushed, open) } else { (OLD, 0) });
                (repo(&name, pushed, open), inside(&name, None, vec![], vec![]))
            };
            (0..36).map(one).collect::<Vec<_>>()
        };
        fake.set(list(OLD, 0));
        let mut watch = watch(&fake);
        for expected in [FIRST, BATCH, 36 - FIRST - BATCH, 0] {
            watch.pulse(NOW).unwrap();
            assert_eq!(fake.looked().len(), expected);
        }
        fake.set(list(OLD, 1));
        watch.pulse(NOW).unwrap();
        assert_eq!(fake.looked(), ["firma/r28"], "nowa prośba o scalenie");
        // Nieudane pytanie wraca przy następnym pulsie.
        fake.set(list("2026-12-25T09:00:00Z", 1));
        *fake.broken.lock().unwrap() = "firma/r28".into();
        assert!(watch.pulse(NOW).is_ok());
        fake.looked();
        fake.broken.lock().unwrap().clear();
        watch.pulse(NOW).unwrap();
        assert_eq!(fake.looked(), ["firma/r28"]);
    }

    #[test]
    fn one_failing_part_does_not_hide_the_rest() {
        let fake = Arc::new(Fake::default());
        let list = |count: usize| (0..count).map(|n| (repo(&format!("ada/r{n:02}"), OLD, 0), inside("x", None, vec![], vec![]))).collect();
        *fake.broken.lock().unwrap() = "ada/r03".into();
        fake.set(list(8));
        let mut watch = watch(&fake);
        assert_eq!(watch.pulse(NOW), Err(Trouble::Offline), "bez żadnych szczegółów to kłopot");
        fake.set(list(16));
        assert!(watch.pulse(NOW).is_ok());
        fake.looked();
        fake.broken.lock().unwrap().clear();
        watch.pulse(NOW).unwrap();
        assert_eq!(fake.looked().len(), 8, "nieudana część wraca");
    }

    #[test]
    fn hidden_repository_is_asked_once() {
        let fake = Arc::new(Fake::default());
        fake.set(vec![(repo("firma/a", OLD, 0), Value::Null), (repo("ada/b", OLD, 0), inside("ada/b", None, vec![], vec![]))]);
        let mut watch = watch(&fake);
        watch.pulse(NOW).unwrap();
        fake.looked();
        watch.pulse(NOW).unwrap();
        assert!(fake.looked().is_empty());
    }

    #[test]
    fn old_commit_sent_now_is_new() {
        let fake = Arc::new(Fake::default());
        let (a, b) = (commit("a", OLD, 0), commit("b", "2026-12-22T10:00:00Z", 0));
        fake.one(OLD, inside("ada/a", None, vec![a.clone()], vec![]));
        let mut watch = watch(&fake);
        assert!(watch.pulse(NOW).unwrap().1.is_empty());
        let both = inside("ada/a", None, vec![b, a], vec![]);
        fake.one("2026-12-25T11:59:00Z", both.clone());
        let (now, news) = watch.pulse(NOW).unwrap();
        assert_eq!(told(&now.changes), [(Kind::Commit, "zapis b", "2026-12-25T11:59:00Z"), (Kind::Commit, "zapis a", OLD)]);
        assert_eq!(titles(&news), ["zapis b"]);
        // Następne wysłanie nie odmładza starego.
        fake.one("2026-12-25T12:30:00Z", both);
        let (now, news) = watch.pulse(NOW).unwrap();
        assert_eq!((now.changes[0].when.as_str(), news.len()), ("2026-12-25T11:59:00Z", 0));
    }

    #[test]
    fn push_to_a_repository_not_read_yet_is_new() {
        let fake = Arc::new(Fake::default());
        let list = |pushed: &str| {
            let all = (0..60).map(|n| (repo(&format!("ada/r{n:02}"), OLD, 0), inside("x", None, vec![], vec![])));
            let sent = inside("ada/daleko", None, vec![commit("b", "2026-12-25T09:00:00Z", 0), commit("a", OLD, 0)], vec![]);
            let mut all: Vec<_> = all.collect();
            all.insert(if pushed == OLD { 59 } else { 0 }, (repo("ada/daleko", pushed, 0), sent));
            all
        };
        fake.set(list(OLD));
        let mut watch = watch(&fake);
        watch.pulse(NOW).unwrap();
        fake.set(list("2026-12-25T12:00:30Z"));
        assert_eq!(told(&watch.pulse("2026-12-25T12:01:00Z").unwrap().1), [(Kind::Commit, "zapis b", "2026-12-25T12:00:30Z")]);
    }

    #[test]
    fn rewritten_history_brings_no_false_news() {
        let fake = Arc::new(Fake::default());
        let days: Vec<Value> = (10..20).rev().map(|day| commit(&format!("d{day}"), &format!("2026-12-{day}T10:00:00Z"), 0)).collect();
        fake.one(OLD, inside("ada/a", None, days[..6].to_vec(), vec![]));
        let mut watch = watch(&fake);
        watch.pulse(NOW).unwrap();
        // Trzy ostatnie zapisy złączone w jeden: od dołu wchodzą starsze, dotąd niewidziane.
        let squashed = [vec![commit("nowy", "2026-12-25T11:58:00Z", 0)], days[3..].to_vec()].concat();
        fake.one("2026-12-25T11:59:00Z", inside("ada/a", None, squashed, vec![]));
        let (now, news) = watch.pulse(NOW).unwrap();
        assert_eq!((titles(&news), now.changes.last().unwrap().when.as_str()), (vec!["zapis nowy"], "2026-12-10T10:00:00Z"));
    }

    #[test]
    fn late_answer_is_still_news() {
        let fake = Arc::new(Fake::default());
        fake.one(OLD, inside("ada/a", None, vec![], vec![]));
        let mut watch = watch(&fake);
        watch.pulse(NOW).unwrap();
        // Scalone o 12:05, a szczegóły udało się przeczytać dopiero po godzinie.
        fake.one("2026-12-25T12:05:00Z", inside("ada/a", None, vec![], vec![pull(1, "2026-12-25T12:05:00Z", "main"), pull(0, OLD, "main")]));
        *fake.broken.lock().unwrap() = "ada/a".into();
        assert!(watch.pulse("2026-12-25T12:06:00Z").unwrap().1.is_empty());
        fake.broken.lock().unwrap().clear();
        assert_eq!(titles(&watch.pulse("2026-12-25T13:06:00Z").unwrap().1), ["zmiana 1"]);
    }

    #[test]
    fn tests_and_releases_are_noticed_without_a_push() {
        let fake = Arc::new(Fake::default());
        let mut watch = watch(&fake);
        let mut pulse = |state: &str, released: Option<&str>| {
            let mut detail = inside("ada/a", Some(state), vec![commit("a", OLD, 0)], vec![]);
            if let Some(when) = released {
                detail["latestRelease"] = json!({ "publishedAt": when });
                detail["releases"] = json!({ "nodes": [{ "name": "", "tagName": "v2", "publishedAt": when, "url": "r", "author": null }] });
            }
            fake.one(OLD, detail);
            let (_, news) = watch.pulse(NOW).unwrap();
            news.iter().map(|change| change.kind).collect::<Vec<_>>()
        };
        assert_eq!(pulse("FAILURE", None), [], "o starym kłopocie mówi kropka przy repozytorium");
        assert_eq!(pulse("PENDING", None), []);
        assert_eq!(pulse("FAILURE", None), []);
        assert_eq!(pulse("SUCCESS", None), [Kind::Fixed]);
        assert_eq!(pulse("FAILURE", None), [Kind::Broken]);
        assert_eq!(pulse("FAILURE", Some("2026-12-25T11:59:00Z")), [Kind::Release]);
        assert_eq!(pulse("FAILURE", Some("2026-12-25T11:59:00Z")), []);
    }

    #[test]
    fn another_account_starts_without_news() {
        let fake = Arc::new(Fake::default());
        let one = |name: &str| vec![(repo(name, "2026-12-25T12:00:30Z", 0), inside(name, None, vec![commit("c1", "2026-12-25T12:00:30Z", 0)], vec![]))];
        fake.set(one("firma/panel"));
        let mut watch = watch(&fake);
        assert_eq!(titles(&watch.pulse("2026-12-25T12:01:00Z").unwrap().1), ["zapis c1"]);
        *fake.login.lock().unwrap() = "ewa".into();
        fake.set(one("ewa/blog"));
        let (now, news) = watch.pulse("2026-12-25T12:02:00Z").unwrap();
        assert_eq!((now.me.login.as_str(), now.changes.len(), news.len()), ("ewa", 1, 0));
        assert_eq!(now.changes[0].repo, "ewa/blog");
    }

    #[test]
    fn one_repository_is_shown_closely() {
        let fake = Fake::default();
        let mut detail = inside("firma/panel", Some("ERROR"), vec![], vec![pull(3, "2026-12-25T11:00:00Z", "main")]);
        detail["open"] = json!({ "nodes": [{ "number": 9, "title": "t", "createdAt": NOW, "url": "u", "isDraft": true, "author": null, "reviewDecision": "CHANGES_REQUESTED",
            "commits": { "nodes": [{ "commit": { "statusCheckRollup": { "state": "PENDING" } } }] } }] });
        fake.set(vec![(repo("firma/panel", NOW, 1), detail)]);
        let shown = view(&fake, "firma/panel").unwrap();
        assert_eq!((shown.branch.as_str(), shown.ci, shown.changes.len()), ("main", Some(Ci::Bad), 1));
        let [pull] = shown.pulls.as_slice() else { panic!() };
        assert_eq!((pull.number, pull.draft, pull.ci, pull.approved), (9, true, Some(Ci::Busy), Some(false)));
        assert!(view(&fake, "firma/pa\"nel").is_err() && view(&fake, "panel").is_err());
    }

    #[test]
    fn questions_are_well_formed() {
        let balanced = |text: &str| text.matches('{').count() == text.matches('}').count() && text.matches('(').count() == text.matches(')').count();
        assert!(balanced(PULSE) && balanced(HEADS) && balanced(&fragment(1, 1, "")));
    }
}
