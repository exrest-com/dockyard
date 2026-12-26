//! Wnętrze repozytorium na żądanie: kod, prośby o scalenie, zgłoszenia, zapisy, testy i wydania.
//!
//! Interfejs mówi tylko, co chce zobaczyć. Pytania i adresy składamy tutaj, a wszystko, co przyszło
//! z zewnątrz, najpierw sprawdzamy: do GraphQL trafia jako zmienna, do adresu zakodowane.

use crate::{
    data::{ci, nodes, plain, text},
    gh::{Ask, Trouble},
    time::seconds,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{cmp::Reverse, thread};
use words::pick;

/// Dłuższego pliku i tak nikt nie przeczyta w małym okienku, a rysowałby się długo.
const TEXT: usize = 512 * 1024;
const IMAGE: u64 = 5 * 1024 * 1024;
/// Powód błędu jest na końcu logu, więc początek pomijamy.
const LINES: usize = 2000;
/// Bywają logi z całym zminifikowanym plikiem w jednej linii.
const LINE: usize = 8 * 1024;
/// Tyle wyników mieści się na stronie list czytanych przez REST.
const PAGE: u64 = 30;

const JSON: &str = "application/vnd.github+json";
const HTML: &str = "application/vnd.github.html";
const RAW: &str = "application/vnd.github.raw";

const WHO: &str = "login avatarUrl(size: 64)";
const LABELS: &str = "labels(first: 20) { nodes { name color } }";
const COMMIT: &str = "oid message committedDate url author { name user { login avatarUrl(size: 64) } } statusCheckRollup { state }";
const OLDER: &str = "pageInfo { hasPreviousPage }";
const CHECKS: &str = "statusCheckRollup { state contexts(first: 100) { nodes {
  __typename
  ... on CheckRun { name status conclusion startedAt completedAt detailsUrl url title checkSuite { app { name } workflowRun { workflow { name } } } }
  ... on StatusContext { context state description targetUrl }
} } }";

/// O co pyta okienko.
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "what", rename_all = "lowercase")]
pub enum Look {
    /// Katalog albo plik. Pusta ścieżka to katalog główny, brak gałęzi to gałąź główna.
    Files {
        repo: String,
        branch: Option<String>,
        #[serde(default)]
        path: String,
    },
    Pulls { repo: String, state: State, after: Option<String> },
    Pull { repo: String, number: u64 },
    Issues { repo: String, state: State, after: Option<String> },
    Issue { repo: String, number: u64 },
    Commits { repo: String, branch: Option<String>, path: Option<String>, after: Option<String> },
    Commit { repo: String, sha: String },
    /// `after` to numer następnej strony.
    Runs { repo: String, after: Option<String> },
    Run { repo: String, id: u64 },
    Log { repo: String, job: u64 },
    Releases { repo: String, after: Option<String> },
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Open,
    Merged,
    /// Dla próśb: zamknięte bez scalenia.
    Closed,
}

/// Odpowiedź w kształcie, który rysuje okienko.
pub type Found = Value;

pub fn look(source: &dyn Ask, look: &Look) -> Result<Found, Trouble> {
    let (Look::Files { repo, .. }
    | Look::Pulls { repo, .. }
    | Look::Pull { repo, .. }
    | Look::Issues { repo, .. }
    | Look::Issue { repo, .. }
    | Look::Commits { repo, .. }
    | Look::Commit { repo, .. }
    | Look::Runs { repo, .. }
    | Look::Run { repo, .. }
    | Look::Log { repo, .. }
    | Look::Releases { repo, .. }) = look;
    if !plain(repo) {
        return Err(other(pick("Nieznane repozytorium.", "Unknown repository.")));
    }
    let hub = Hub { source, repo };
    match look {
        Look::Files { branch, path, .. } => hub.files(branch.as_deref(), path),
        Look::Pulls { state, after, .. } => hub.pulls(*state, after),
        Look::Pull { number, .. } => hub.pull(*number),
        Look::Issues { state, after, .. } => hub.issues(*state, after),
        Look::Issue { number, .. } => hub.issue(*number),
        Look::Commits { branch, path, after, .. } => hub.commits(branch.as_deref(), path.as_deref().unwrap_or_default(), after),
        Look::Commit { sha, .. } => hub.commit(sha),
        Look::Runs { after, .. } => hub.runs(after.as_deref()),
        Look::Run { id, .. } => hub.run(*id),
        Look::Log { job, .. } => hub.log(*job),
        Look::Releases { after, .. } => hub.releases(after),
    }
}

fn other(message: &str) -> Trouble {
    Trouble::Other(message.into())
}

/// Jedno repozytorium o sprawdzonej nazwie.
struct Hub<'a> {
    source: &'a dyn Ask,
    repo: &'a str,
}

impl Hub<'_> {
    /// Pola repozytorium przez GraphQL. `params` to deklaracje zmiennych poza właścicielem i nazwą.
    fn ask(&self, params: &str, fields: &str, mut variables: Value) -> Result<Value, Trouble> {
        let (owner, name) = self.repo.split_once('/').unwrap_or_default();
        (variables["owner"], variables["name"]) = (owner.into(), name.into());
        let query = format!("query($owner: String!, $name: String!{params}) {{ r: repository(owner: $owner, name: $name) {{ {fields} }} }}");
        let found = self.source.ask(&query, variables)?["r"].take();
        if found.is_null() { Err(Trouble::gone()) } else { Ok(found) }
    }

    fn read(&self, path: &str, accept: &str) -> Result<Option<Vec<u8>>, Trouble> {
        self.source.read(&format!("repos/{}/{path}", self.repo), accept)
    }

    fn json(&self, path: &str) -> Result<Option<Value>, Trouble> {
        let understand = |bytes: Vec<u8>| serde_json::from_slice(&bytes).map_err(|_| other(pick("GitHub odpowiedział niezrozumiale.", "GitHub gave an unclear answer.")));
        self.read(path, JSON)?.map(understand).transpose()
    }

    /// REST tak samo mówi „testy są wyłączone” i „nie ma repozytorium”, więc przy braku pytamy jeszcze o nie.
    fn exists(&self) -> Result<(), Trouble> {
        self.ask("", "id", json!({})).map(drop)
    }

    fn files(&self, branch: Option<&str>, path: &str) -> Result<Found, Trouble> {
        let ending = path.rsplit_once('.').map(|(_, ending)| ending.to_ascii_lowercase()).unwrap_or_default();
        let (page, mime) = (["md", "markdown"].contains(&ending.as_str()), mime(&ending));
        let (mut found, mut contents) = (Value::Null, None);
        for at in places(branch, path)? {
            // Po nazwie widać, czego jeszcze trzeba, więc nie czekamy z tym na odpowiedź.
            let aside = || {
                let from = branch.map(|_| format!("?ref={}", encode(&at))).unwrap_or_default();
                let accept = if page { HTML } else { RAW };
                if page || mime.is_some() { self.read(&format!("contents/{}{from}", encode(path)), accept) } else { Ok(None) }
            };
            let main = || {
                let fields = "isEmpty defaultBranchRef { name }
                  refs(refPrefix: \"refs/heads/\", first: 100, orderBy: { field: ALPHABETICAL, direction: ASC }) { nodes { name } }
                  object(expression: $at) { __typename
                    ... on Tree { entries { name path type size } }
                    ... on Blob { byteSize isBinary isTruncated text } }";
                self.ask(", $at: String!", fields, json!({ "at": format!("{at}:{path}") }))
            };
            let (answer, extra) = both(main, aside);
            // Bez podglądu zostaje jeszcze sam tekst pliku.
            (found, contents) = (answer?, extra.unwrap_or_default());
            if found["isEmpty"] == true || !found["object"].is_null() {
                break;
            }
            // W adresie nie widać, gdzie kończy się nazwa gałęzi z ukośnikiem, a zaczyna ścieżka.
            let whole = format!("{}/{path}", branch.unwrap_or_default());
            let longer = |name: &str| name.len() > branch.map_or(whole.len(), str::len);
            let split = nodes(&found["refs"]).filter_map(|one| one["name"].as_str()).filter(|name| longer(name));
            let split = split.filter_map(|name| Some((name, whole.strip_prefix(name)?))).find(|(_, rest)| rest.is_empty() || rest.starts_with('/'));
            if let Some((name, rest)) = split {
                return self.files(Some(name), rest.trim_matches('/'));
            }
        }

        let usual = text(&found["defaultBranchRef"]["name"]);
        let others = nodes(&found["refs"]).map(|branch| text(&branch["name"])).filter(|name| *name != usual);
        let branches: Vec<String> = Some(usual.clone()).filter(|name| !name.is_empty()).into_iter().chain(others).take(100).collect();
        let branch = branch.map_or(usual, str::to_owned);
        let object = &found["object"];
        let folder = found["isEmpty"] == true || object["__typename"] == "Tree";
        let base = json!({ "folder": folder, "branch": branch, "branches": branches, "path": path, "url": self.address(&branch, path, folder) });
        if folder {
            return Ok(with(base, json!({ "entries": entries(&object["entries"]) })));
        }
        if object["__typename"] != "Blob" {
            return Err(other(pick("Nie ma takiego pliku na tej gałęzi.", "There is no such file on this branch.")));
        }
        let size = object["byteSize"].as_u64().unwrap_or(0);
        let shown = object["text"].as_str().map(|text| start(text, TEXT));
        let cut = shown.is_some_and(|shown| object["isTruncated"] == true || Some(shown) != object["text"].as_str());
        let html = contents.as_ref().filter(|_| page).map(|bytes| String::from_utf8_lossy(bytes));
        let image = mime.zip(contents.as_ref()).filter(|(_, bytes)| size <= IMAGE && bytes.len() as u64 <= IMAGE);
        let image = image.map(|(mime, bytes)| format!("data:{mime};base64,{}", base64(bytes)));
        Ok(with(base, json!({ "size": size, "binary": object["isBinary"] == true, "text": shown, "html": html, "image": image, "cut": cut })))
    }

    /// Ta sama strona na GitHubie.
    fn address(&self, branch: &str, path: &str, folder: bool) -> String {
        let home = format!("https://github.com/{}", self.repo);
        if branch.is_empty() {
            return home;
        }
        let place = format!("{home}/{}/{}", if folder { "tree" } else { "blob" }, encode(branch));
        if path.is_empty() { place } else { format!("{place}/{}", encode(path)) }
    }

    fn pulls(&self, state: State, after: &Option<String>) -> Result<Found, Trouble> {
        let (states, order) = match state {
            State::Open => ("OPEN", "CREATED_AT"),
            State::Merged => ("MERGED", "UPDATED_AT"),
            State::Closed => ("CLOSED", "UPDATED_AT"),
        };
        let fields = format!(
            "list: pullRequests(states: {states}, first: 30, after: $after, orderBy: {{ field: {order}, direction: DESC }}) {{
              totalCount pageInfo {{ hasNextPage endCursor }} nodes {{ {} }}
            }}",
            pull_fields()
        );
        Ok(list(&self.ask(", $after: String", &fields, json!({ "after": after }))?["list"], pull))
    }

    fn pull(&self, number: u64) -> Result<Found, Trouble> {
        let fields = format!(
            "pull: pullRequest(number: $number) {{ {} {CHECKS}
              bodyHTML mergedAt closedAt additions deletions changedFiles mergedBy {{ login }}
              closing: timelineItems(last: 1, itemTypes: CLOSED_EVENT) {{ nodes {{ ... on ClosedEvent {{ actor {{ login }} }} }} }}
              commits(last: 100) {{ nodes {{ commit {{ {COMMIT} }} }} }}
              comments(last: 100) {{ {OLDER} nodes {{ createdAt bodyHTML url author {{ {WHO} }} }} }}
              reviews(last: 100) {{ {OLDER} nodes {{ state submittedAt bodyHTML url author {{ {WHO} }} }} }}
              reviewThreads(last: 100) {{ {OLDER} nodes {{ isResolved path line originalLine
                comments(first: 50) {{ nodes {{ state createdAt bodyHTML url author {{ {WHO} }} }} }} }} }}
            }}",
            pull_fields()
        );
        let main = || self.ask(", $number: Int!", &fields, json!({ "number": number }));
        let (found, changed) = both(main, || self.json(&format!("pulls/{number}/files?per_page=100")));
        let found = &found?["pull"];
        if found.is_null() {
            return Err(other(pick("Nie ma takiej prośby o scalenie.", "There is no such pull request.")));
        }
        let ended = found["mergedAt"].as_str().or(found["closedAt"].as_str());
        let closer = &found["closing"]["nodes"][0]["actor"]["login"];
        let ender = found["mergedBy"]["login"].as_str().or(closer.as_str()).filter(|_| ended.is_some());
        let commits: Vec<Value> = nodes(&found["commits"]).map(|node| commit(&node["commit"])).collect();
        // Bardzo duża różnica potrafi się nie policzyć. Rozmowa jest warta pokazania i bez niej.
        let (files, more) = files(&changed.ok().flatten().unwrap_or_default(), found["changedFiles"].as_u64());
        Ok(with(pull(found), json!({
            "html": text(&found["bodyHTML"]),
            "ended": ended,
            "ender": ender,
            "added": found["additions"],
            "removed": found["deletions"],
            "commits": commits,
            "talk": talk(found),
            "older": older(found),
            "files": files,
            "more": more,
            "checks": checks(found),
        })))
    }

    fn issues(&self, state: State, after: &Option<String>) -> Result<Found, Trouble> {
        let (states, order) = match state {
            State::Open => ("OPEN", "CREATED_AT"),
            State::Closed => ("CLOSED", "UPDATED_AT"),
            State::Merged => return Err(other(pick("Zgłoszeń się nie scala.", "Issues are not merged."))),
        };
        let fields = format!(
            "list: issues(states: {states}, first: 30, after: $after, orderBy: {{ field: {order}, direction: DESC }}) {{
              totalCount pageInfo {{ hasNextPage endCursor }} nodes {{ {} }}
            }}",
            issue_fields()
        );
        Ok(list(&self.ask(", $after: String", &fields, json!({ "after": after }))?["list"], issue))
    }

    fn issue(&self, number: u64) -> Result<Found, Trouble> {
        let fields = format!(
            "issue(number: $number) {{ {} bodyHTML closedAt comments(last: 100) {{ {OLDER} nodes {{ createdAt bodyHTML url author {{ {WHO} }} }} }} }}",
            issue_fields()
        );
        let found = &self.ask(", $number: Int!", &fields, json!({ "number": number }))?["issue"];
        if found.is_null() {
            return Err(other(pick("Nie ma takiego zgłoszenia.", "There is no such issue.")));
        }
        Ok(with(issue(found), json!({ "html": text(&found["bodyHTML"]), "ended": found["closedAt"], "talk": talk(found), "older": older(found) })))
    }

    fn commits(&self, branch: Option<&str>, path: &str, after: &Option<String>) -> Result<Found, Trouble> {
        let fields = format!(
            "isEmpty object(expression: $at) {{ ... on Commit {{ history(first: 30, after: $after, path: $path) {{
              totalCount pageInfo {{ hasNextPage endCursor }} nodes {{ {COMMIT} }}
            }} }} }}"
        );
        let only = Some(path).filter(|path| !path.is_empty());
        for at in places(branch, path)? {
            let found = self.ask(", $at: String!, $after: String, $path: String", &fields, json!({ "at": at, "after": after, "path": only }))?;
            if found["isEmpty"] == true || !found["object"].is_null() {
                return Ok(list(&found["object"]["history"], commit));
            }
        }
        Err(other(pick("Nie ma takiej gałęzi.", "There is no such branch.")))
    }

    fn commit(&self, sha: &str) -> Result<Found, Trouble> {
        if !is_sha(sha) {
            return Err(other(pick("To nie jest numer zapisu.", "This is not a commit number.")));
        }
        let fields = format!(
            "object(expression: $sha) {{ ... on Commit {{ {COMMIT} {CHECKS} additions deletions changedFilesIfAvailable
              associatedPullRequests(first: 10) {{ nodes {{ number title }} }} }} }}"
        );
        let main = || self.ask(", $sha: String!", &fields, json!({ "sha": sha }));
        let (found, changed) = both(main, || self.json(&format!("commits/{sha}?per_page=100")));
        let found = &found?["object"];
        if found["oid"].is_null() {
            return Err(other(pick("Nie ma takiego zapisu.", "There is no such commit.")));
        }
        let changed = changed.ok().flatten().unwrap_or_default();
        let (files, more) = files(&changed["files"], found["changedFilesIfAvailable"].as_u64());
        let pulls: Vec<Value> = nodes(&found["associatedPullRequests"]).map(|pull| json!({ "number": pull["number"], "title": pull["title"] })).collect();
        Ok(with(commit(found), json!({
            "text": message(found).1,
            "added": found["additions"],
            "removed": found["deletions"],
            "files": files,
            "more": more,
            "checks": checks(found),
            "pulls": pulls,
        })))
    }

    fn runs(&self, after: Option<&str>) -> Result<Found, Trouble> {
        let page: u32 = after.map_or(Ok(1), str::parse).map_err(|_| other(pick("Nieznana strona listy.", "Unknown page of the list.")))?;
        let Some(found) = self.json(&format!("actions/runs?per_page={PAGE}&page={page}"))? else {
            // Testy są wyłączone, chyba że nie ma całego repozytorium.
            self.exists()?;
            return Ok(json!({ "items": [], "next": null, "total": null }));
        };
        let items: Vec<Value> = found["workflow_runs"].as_array().into_iter().flatten().map(run).collect();
        let total = found["total_count"].as_u64();
        let next = total.filter(|total| !items.is_empty() && u64::from(page) * PAGE < *total).map(|_| (u64::from(page) + 1).to_string());
        Ok(json!({ "items": items, "next": next, "total": total }))
    }

    fn run(&self, id: u64) -> Result<Found, Trouble> {
        let main = || self.json(&format!("actions/runs/{id}"));
        let (found, jobs) = both(main, || self.json(&format!("actions/runs/{id}/jobs?per_page=100")));
        let found = found?.ok_or_else(Trouble::gone)?;
        let jobs = jobs?.unwrap_or_default();
        let step = |step: &Value| json!({ "name": text(&step["name"]), "ci": result(step), "seconds": lasted(&step["started_at"], &step["completed_at"]) });
        let job = |job: &Value| json!({
            "id": job["id"],
            "name": text(&job["name"]),
            "ci": result(job),
            "when": job["started_at"],
            "seconds": lasted(&job["started_at"], &job["completed_at"]),
            "url": text(&job["html_url"]),
            "steps": job["steps"].as_array().into_iter().flatten().map(step).collect::<Vec<_>>(),
        });
        let jobs: Vec<Value> = jobs["jobs"].as_array().into_iter().flatten().map(job).collect();
        Ok(with(run(&found), json!({ "sha": text(&found["head_sha"]), "jobs": jobs })))
    }

    fn log(&self, job: u64) -> Result<Found, Trouble> {
        let log = self.source.log(&format!("repos/{}/actions/jobs/{job}/logs", self.repo))?;
        let log = log.ok_or_else(|| other(pick("Nie ma logu. Pojawia się, gdy test się skończy, a po pewnym czasie GitHub go usuwa.", "There is no log. It appears when the check ends, and GitHub deletes it after some time.")))?;
        let (text, cut) = tail(&String::from_utf8_lossy(&log));
        Ok(json!({ "text": text, "cut": cut }))
    }

    fn releases(&self, after: &Option<String>) -> Result<Found, Trouble> {
        let fields = format!(
            "list: releases(first: 10, after: $after, orderBy: {{ field: CREATED_AT, direction: DESC }}) {{
              totalCount pageInfo {{ hasNextPage endCursor }}
              nodes {{ tagName name descriptionHTML createdAt publishedAt isDraft isPrerelease isLatest url author {{ {WHO} }}
                releaseAssets(first: 100) {{ nodes {{ name size downloadCount downloadUrl }} }} }}
            }}"
        );
        Ok(list(&self.ask(", $after: String", &fields, json!({ "after": after }))?["list"], release))
    }
}

/// Dwa niezależne pytania naraz, bo każde trwa około sekundy.
fn both<A, B: Send>(
    main: impl FnOnce() -> Result<A, Trouble>,
    aside: impl FnOnce() -> Result<B, Trouble> + Send,
) -> (Result<A, Trouble>, Result<B, Trouble>) {
    thread::scope(|scope| {
        let aside = scope.spawn(aside);
        (main(), aside.join().unwrap_or_else(|_| Err(other(pick("Błąd odczytu", "Could not read")))))
    })
}

fn is_sha(text: &str) -> bool {
    (7..=40).contains(&text.len()) && text.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}

/// Gdzie w historii szukać pod tą nazwą, po kolei: gałąź, a gdy jej nie ma, znacznik wersji albo początek
/// numeru zapisu. Pełne nazwy, bo gałąź i znacznik mogą nazywać się tak samo. Sprawdza też ścieżkę.
fn places(branch: Option<&str>, path: &str) -> Result<Vec<String>, Trouble> {
    let clean = |text: &str| text.split('/').all(|part| !["", ".", ".."].contains(&part)) && !text.contains(char::is_control);
    if !path.is_empty() && !clean(path) {
        return Err(other(pick("Nieprawidłowa ścieżka.", "This path is not valid.")));
    }
    let Some(branch) = branch else { return Ok(vec!["HEAD".into()]) };
    if branch.len() == 40 && is_sha(branch) {
        return Ok(vec![branch.into()]);
    }
    // Tych znaków git w nazwach nie dopuszcza, a w wyrażeniu znaczą co innego niż nazwa.
    if !clean(branch) || branch.contains([' ', '~', '^', ':', '?', '*', '[', '\\']) || branch.contains("..") || branch.contains("@{") {
        return Err(other(pick("Nieprawidłowa gałąź.", "This branch name is not valid.")));
    }
    let second = if is_sha(branch) { branch.into() } else { format!("refs/tags/{branch}") };
    Ok(vec![format!("refs/heads/{branch}"), second])
}

/// Koduje tekst do adresu, zostawiając ukośniki między członami ścieżki.
fn encode(text: &str) -> String {
    let one = |byte: u8| match byte {
        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => char::from(byte).to_string(),
        _ => format!("%{byte:02X}"),
    };
    text.bytes().map(one).collect()
}

/// Osobna biblioteka dla kilku linijek nie jest warta nowej zależności.
fn base64(bytes: &[u8]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for part in bytes.chunks(3) {
        let all = part.iter().fold(0, |all, byte| all << 8 | u32::from(*byte)) << (8 * (3 - part.len()));
        for at in 0..4 {
            out.push(if at <= part.len() { char::from(SIGNS[(all >> (18 - 6 * at)) as usize & 63]) } else { '=' });
        }
    }
    out
}

fn mime(ending: &str) -> Option<&'static str> {
    Some(match ending {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "svg" => "image/svg+xml",
        _ => return None,
    })
}

/// Początek tekstu, nie dłuższy niż tyle bajtów i nieurwany w środku znaku.
fn start(text: &str, limit: usize) -> &str {
    let end = (0..=limit.min(text.len())).rev().find(|at| text.is_char_boundary(*at));
    &text[..end.unwrap_or(0)]
}

/// Dokłada pola do obiektu.
fn with(mut base: Value, more: Value) -> Value {
    if let (Value::Object(base), Value::Object(more)) = (&mut base, more) {
        base.extend(more);
    }
    base
}

/// Strona listy z GraphQL.
fn list(found: &Value, item: impl Fn(&Value) -> Value) -> Value {
    let page = &found["pageInfo"];
    let next = page["endCursor"].as_str().filter(|_| page["hasNextPage"] == true);
    json!({ "items": nodes(found).map(item).collect::<Vec<_>>(), "next": next, "total": found["totalCount"] })
}

/// Nazwa i obrazek konta, z GraphQL albo z REST. Puste, gdy konto usunięto.
fn person(value: &Value) -> Value {
    // REST daje adres dużego obrazka, a rysujemy mały.
    let small = |face: &str| format!("{face}{}s=64", if face.contains('?') { '&' } else { '?' });
    let face = value["avatarUrl"].as_str().map(str::to_owned).or_else(|| value["avatar_url"].as_str().map(small));
    json!({ "who": text(&value["login"]), "face": face.unwrap_or_default() })
}

fn labels(value: &Value) -> Vec<Value> {
    nodes(&value["labels"]).map(|label| json!({ "name": label["name"], "color": label["color"] })).collect()
}

/// Katalogi pierwsze, potem pliki. Podmoduł nie ma tu zawartości, więc stoi między plikami.
fn entries(value: &Value) -> Vec<Value> {
    let mut all: Vec<&Value> = value.as_array().into_iter().flatten().collect();
    all.sort_by_cached_key(|entry| (Reverse(entry["type"] == "tree"), text(&entry["name"]).to_lowercase()));
    let entry = |entry: &Value| {
        let size = entry["size"].as_u64().filter(|_| entry["type"] == "blob");
        json!({ "name": entry["name"], "path": entry["path"], "folder": entry["type"] == "tree", "size": size })
    };
    all.into_iter().map(entry).collect()
}

/// Pola prośby na liście. Wynik testów wprost z prośby GitHub liczy dwa razy szybciej niż przez jej ostatni zapis.
fn pull_fields() -> String {
    format!(
        "number title createdAt url state isDraft reviewDecision totalCommentsCount headRefName baseRefName
         author {{ {WHO} }} {LABELS} statusCheckRollup {{ state }}"
    )
}

fn pull(value: &Value) -> Value {
    let state = match value["state"].as_str() {
        Some("MERGED") => "merged",
        Some("CLOSED") => "closed",
        _ if value["isDraft"] == true => "draft",
        _ => "open",
    };
    let approved = match value["reviewDecision"].as_str() {
        Some("APPROVED") => Some(true),
        Some("CHANGES_REQUESTED") => Some(false),
        _ => None,
    };
    with(person(&value["author"]), json!({
        "number": value["number"],
        "title": text(&value["title"]),
        "when": value["createdAt"],
        "state": state,
        "ci": ci(value),
        "approved": approved,
        "labels": labels(value),
        "comments": value["totalCommentsCount"].as_u64().unwrap_or(0),
        "from": text(&value["headRefName"]),
        "into": text(&value["baseRefName"]),
        "url": text(&value["url"]),
    }))
}

fn issue_fields() -> String {
    format!("number title createdAt url state author {{ {WHO} }} {LABELS} count: comments {{ totalCount }}")
}

fn issue(value: &Value) -> Value {
    with(person(&value["author"]), json!({
        "number": value["number"],
        "title": text(&value["title"]),
        "when": value["createdAt"],
        "state": if value["state"] == "CLOSED" { "closed" } else { "open" },
        "labels": labels(value),
        "comments": value["count"]["totalCount"].as_u64().unwrap_or(0),
        "url": text(&value["url"]),
    }))
}

/// Rozmowa pod zgłoszeniem albo prośbą, od najstarszej wypowiedzi.
fn talk(value: &Value) -> Vec<Value> {
    let said = |from: &Value, kind: &str, when: &Value, more: Value| {
        let base = json!({ "kind": kind, "when": when, "html": text(&from["bodyHTML"]), "url": text(&from["url"]), "verdict": null, "path": null, "line": null, "solved": null });
        with(with(base, person(&from["author"])), more)
    };
    let mut all: Vec<Value> = nodes(&value["comments"]).map(|comment| said(comment, "comment", &comment["createdAt"], json!({}))).collect();
    // Zaczęta i niewysłana recenzja jest widoczna tylko dla autora, więc to jeszcze nie rozmowa.
    let sent = |from: &&Value| from["state"] != "PENDING";
    for review in nodes(&value["reviews"]).filter(sent) {
        let verdict = match review["state"].as_str() {
            Some("APPROVED") => Some("approved"),
            Some("CHANGES_REQUESTED") => Some("changes"),
            _ => None,
        };
        if verdict.is_some() || !text(&review["bodyHTML"]).trim().is_empty() {
            all.push(said(review, "review", &review["submittedAt"], json!({ "verdict": verdict })));
        }
    }
    for thread in nodes(&value["reviewThreads"]) {
        // Po późniejszych zmianach linii może już nie być; zostaje jej dawny numer.
        let line = thread["line"].as_u64().or(thread["originalLine"].as_u64());
        let place = json!({ "path": thread["path"], "line": line, "solved": thread["isResolved"] == true });
        all.extend(nodes(&thread["comments"]).filter(sent).map(|comment| said(comment, "line", &comment["createdAt"], place.clone())));
    }
    all.sort_by_cached_key(|said| text(&said["when"]));
    all
}

/// Pytamy o sto ostatnich wypowiedzi każdego rodzaju. Czy są jeszcze starsze?
fn older(value: &Value) -> bool {
    ["comments", "reviews", "reviewThreads"].iter().any(|kind| value[kind]["pageInfo"]["hasPreviousPage"] == true)
}

/// Pliki różnicy i ile jest ich jeszcze poza listą.
fn files(value: &Value, total: Option<u64>) -> (Vec<Value>, u64) {
    let file = |file: &Value| {
        let kind = match file["status"].as_str() {
            Some("added" | "copied") => "added",
            Some("removed") => "removed",
            Some("renamed") => "renamed",
            _ => "changed",
        };
        json!({
            "path": file["filename"],
            "was": file["previous_filename"].as_str().filter(|_| kind == "renamed"),
            "kind": kind,
            "added": file["additions"],
            "removed": file["deletions"],
            "patch": file["patch"],
        })
    };
    let files: Vec<Value> = value.as_array().into_iter().flatten().take(100).map(file).collect();
    let more = total.unwrap_or(0).saturating_sub(files.len() as u64);
    (files, more)
}

/// Pierwsza linia opisu zapisu i reszta. GitHub sam skraca pierwszą linię, więc bierzemy cały opis.
fn message(commit: &Value) -> (String, String) {
    let all = text(&commit["message"]);
    let (first, rest) = all.trim().split_once('\n').unwrap_or((all.trim(), ""));
    (first.trim_end().into(), rest.trim().into())
}

fn commit(value: &Value) -> Value {
    let author = &value["author"];
    let who = if author["user"].is_null() { json!({ "who": text(&author["name"]), "face": "" }) } else { person(&author["user"]) };
    with(who, json!({ "sha": value["oid"], "title": message(value).0, "when": value["committedDate"], "ci": ci(value), "url": text(&value["url"]) }))
}

/// Wynik jednego testu. GraphQL pisze te same słowa wielkimi literami, a REST małymi.
fn outcome(status: &Value, conclusion: &Value) -> &'static str {
    if !text(status).eq_ignore_ascii_case("completed") {
        return "busy";
    }
    match text(conclusion).to_ascii_lowercase().as_str() {
        "success" => "good",
        "skipped" | "neutral" | "cancelled" | "stale" => "skipped",
        _ => "bad",
    }
}

fn result(value: &Value) -> &'static str {
    outcome(&value["status"], &value["conclusion"])
}

/// Pominięte testy potrafią mieć koniec przed początkiem; wtedy czasu nie ma.
fn lasted(from: &Value, to: &Value) -> Option<i64> {
    Some(seconds(to.as_str()?)? - seconds(from.as_str()?)?).filter(|lasted| *lasted >= 0)
}

/// Testy zapisu albo prośby: z Actions i te, które zgłosiły inne usługi.
fn checks(value: &Value) -> Vec<Value> {
    let check = |check: &Value| {
        if check["__typename"] == "StatusContext" {
            let ci = match check["state"].as_str() {
                Some("SUCCESS") => "good",
                Some("FAILURE" | "ERROR") => "bad",
                _ => "busy",
            };
            let about = text(&check["description"]);
            return json!({ "name": text(&check["context"]), "ci": ci, "about": about, "seconds": null, "job": null, "url": text(&check["targetUrl"]) });
        }
        let suite = &check["checkSuite"];
        let abouts = [&suite["workflowRun"]["workflow"]["name"], &check["title"], &suite["app"]["name"]];
        let url = check["detailsUrl"].as_str().filter(|url| !url.is_empty()).map_or_else(|| text(&check["url"]), str::to_owned);
        json!({
            "name": text(&check["name"]),
            "ci": result(check),
            "about": abouts.iter().filter_map(|about| about.as_str()).find(|about| !about.is_empty()).unwrap_or_default(),
            "seconds": lasted(&check["startedAt"], &check["completedAt"]),
            "job": job(&url).filter(|_| !suite["workflowRun"].is_null()),
            "url": url,
        })
    };
    nodes(&value["statusCheckRollup"]["contexts"]).map(check).collect()
}

/// Numer joba z adresu `…/actions/runs/1/job/2`. Log mają tylko joby, a wynik testu potrafi dopisać też inny program.
fn job(url: &str) -> Option<u64> {
    let (_, id) = url.strip_prefix("https://github.com/").filter(|rest| rest.contains("/actions/runs/"))?.split_once("/job/")?;
    id.split(['?', '#', '/']).next()?.parse().ok()
}

fn run(value: &Value) -> Value {
    let ci = result(value);
    let who = if value["triggering_actor"].is_null() { &value["actor"] } else { &value["triggering_actor"] };
    with(person(who), json!({
        "id": value["id"],
        "title": text(&value["display_title"]),
        "name": text(&value["name"]),
        "branch": text(&value["head_branch"]),
        "when": value["created_at"],
        "event": text(&value["event"]),
        "ci": Some(ci).filter(|ci| *ci != "skipped"),
        "seconds": lasted(&value["run_started_at"], &value["updated_at"]).filter(|_| ci != "busy"),
        "number": value["run_number"],
        "url": text(&value["html_url"]),
    }))
}

fn release(value: &Value) -> Value {
    let asset = |asset: &Value| json!({ "name": asset["name"], "size": asset["size"], "downloads": asset["downloadCount"], "url": asset["downloadUrl"] });
    let name = value["name"].as_str().filter(|name| !name.trim().is_empty());
    with(person(&value["author"]), json!({
        "tag": text(&value["tagName"]),
        "name": name.map_or_else(|| text(&value["tagName"]), str::to_owned),
        "html": text(&value["descriptionHTML"]),
        "when": value["publishedAt"].as_str().or(value["createdAt"].as_str()),
        "draft": value["isDraft"] == true,
        "pre": value["isPrerelease"] == true,
        "latest": value["isLatest"] == true,
        "url": text(&value["url"]),
        "assets": nodes(&value["releaseAssets"]).map(asset).collect::<Vec<_>>(),
    }))
}

/// Koniec logu bez znaczników czasu i kolorów, i to, czy coś pominięto.
fn tail(log: &str) -> (String, bool) {
    let mut room = TEXT;
    let mut kept: Vec<String> = Vec::new();
    let mut lines = log.lines().rev();
    let mut next = lines.next();
    while let Some(line) = next {
        let line = bare(line);
        if kept.len() == LINES || line.len() >= room {
            break;
        }
        room -= line.len() + 1;
        kept.push(line);
        next = lines.next();
    }
    kept.reverse();
    (kept.join("\n"), next.is_some())
}

/// Linia logu bez czasu na początku i bez sekwencji sterujących terminalem.
fn bare(line: &str) -> String {
    let line = line.trim_start_matches('\u{feff}');
    let stamp = |word: &str| word.len() >= 20 && word.ends_with('Z') && word.as_bytes()[10] == b'T' && seconds(word).is_some();
    let (first, rest) = line.split_once(' ').unwrap_or((line, ""));
    let line = if stamp(first) { rest } else { line };
    let mut out = String::with_capacity(line.len().min(LINE));
    let mut signs = line.chars().peekable();
    while let Some(sign) = signs.next() {
        if sign != '\u{1b}' {
            out.push(sign);
        } else if signs.next_if_eq(&'[').is_some() {
            // Kolory i ruchy kursora kończy pierwsza litera albo znak z tego zakresu.
            signs.by_ref().find(|sign| ('@'..='~').contains(sign));
        } else if signs.next_if_eq(&']').is_some() {
            // Odnośniki i tytuły okna: do dzwonka albo do `ESC \`.
            if signs.by_ref().find(|sign| ['\u{7}', '\u{1b}'].contains(sign)) == Some('\u{1b}') {
                signs.next_if_eq(&'\\');
            }
        } else {
            signs.next();
        }
        if out.len() >= LINE {
            out.push('…');
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Gh;
    use std::{sync::Mutex, time::Instant};

    /// Odpowiada z pamięci i zapisuje, o co pytano.
    #[derive(Default)]
    struct Fake {
        /// Pole `r` odpowiedzi GraphQL.
        repo: Value,
        /// Jedyne miejsce w historii, w którym coś jest; bez niego jest wszędzie.
        only: Option<&'static str>,
        /// Odpowiedzi REST: adres bez `repos/firma/panel/` i treść. Czego tu nie ma, tego nie ma na GitHubie.
        pages: Vec<(&'static str, Vec<u8>)>,
        asked: Mutex<Vec<(String, Value)>>,
        paths: Mutex<Vec<(String, String)>>,
    }

    impl Fake {
        fn new(repo: Value, pages: &[(&'static str, Value)]) -> Self {
            Self { repo, pages: pages.iter().map(|(path, page)| (*path, page.to_string().into_bytes())).collect(), ..Self::default() }
        }

        fn look(&self, look: Value) -> Result<Value, Trouble> {
            super::look(self, &about(look))
        }

        fn calls(&self) -> usize {
            self.asked.lock().unwrap().len() + self.paths.lock().unwrap().len()
        }
    }

    impl Ask for Fake {
        fn ask(&self, query: &str, variables: Value) -> Result<Value, Trouble> {
            assert_eq!(query.matches('{').count(), query.matches('}').count(), "{query}");
            let mut repo = self.repo.clone();
            if self.only.is_some_and(|only| variables["at"] != only) {
                repo["object"] = json!(null);
            }
            self.asked.lock().unwrap().push((query.into(), variables));
            Ok(json!({ "r": repo }))
        }

        fn read(&self, path: &str, accept: &str) -> Result<Option<Vec<u8>>, Trouble> {
            self.paths.lock().unwrap().push((path.into(), accept.into()));
            let path = path.strip_prefix("repos/firma/panel/").unwrap();
            Ok(self.pages.iter().find(|(known, _)| *known == path).map(|(_, page)| page.clone()))
        }

        fn log(&self, path: &str) -> Result<Option<Vec<u8>>, Trouble> {
            self.read(path, "log")
        }
    }

    /// Pytanie takie, jakie przysyła okienko.
    fn about(look: Value) -> Look {
        serde_json::from_value(with(json!({ "repo": "firma/panel" }), look)).unwrap()
    }

    fn ada() -> Value {
        json!({ "login": "ada", "avatarUrl": "a.png" })
    }

    fn saved() -> Value {
        json!({
            "oid": "abcdef1", "message": "Naprawia pasek\n\nDłuższy opis\nw dwóch liniach\n", "committedDate": "2026-12-25T10:00:00Z", "url": "z",
            "author": { "name": "Ada", "user": ada() }, "statusCheckRollup": { "state": "SUCCESS" },
        })
    }

    fn saved_item() -> Value {
        json!({ "sha": "abcdef1", "title": "Naprawia pasek", "who": "ada", "face": "a.png", "when": "2026-12-25T10:00:00Z", "ci": "good", "url": "z" })
    }

    fn tests() -> Value {
        let actions = json!({ "app": { "name": "GitHub Actions" }, "workflowRun": { "workflow": { "name": "Testy" } } });
        json!({ "state": "FAILURE", "contexts": { "nodes": [
            { "__typename": "CheckRun", "name": "windows", "status": "COMPLETED", "conclusion": "FAILURE", "startedAt": "2026-12-25T10:00:00Z", "completedAt": "2026-12-25T10:01:30Z",
              "detailsUrl": "https://github.com/firma/panel/actions/runs/7/job/8", "url": "u", "title": null, "checkSuite": actions },
            { "__typename": "CheckRun", "name": "raport", "status": "IN_PROGRESS", "conclusion": null, "startedAt": "2026-12-25T10:00:00Z", "completedAt": null,
              "detailsUrl": "", "url": "https://github.com/firma/panel/runs/9", "title": "12 testów", "checkSuite": { "app": { "name": "Raporty" }, "workflowRun": null } },
            { "__typename": "StatusContext", "context": "podgląd", "state": "PENDING", "description": "Czeka", "targetUrl": "https://example.com" },
        ] } })
    }

    fn tests_shown() -> Value {
        json!([
            { "name": "windows", "ci": "bad", "about": "Testy", "seconds": 90, "job": 8, "url": "https://github.com/firma/panel/actions/runs/7/job/8" },
            { "name": "raport", "ci": "busy", "about": "12 testów", "seconds": null, "job": null, "url": "https://github.com/firma/panel/runs/9" },
            { "name": "podgląd", "ci": "busy", "about": "Czeka", "seconds": null, "job": null, "url": "https://example.com" },
        ])
    }

    fn changed() -> Value {
        json!([
            { "filename": "nowy.rs", "previous_filename": "stary.rs", "status": "renamed", "additions": 1, "deletions": 2, "patch": "@@ -1 +1 @@" },
            { "filename": "obraz.png", "status": "added", "additions": 0, "deletions": 0 },
            { "filename": "a.rs", "status": "modified", "additions": 3, "deletions": 0, "patch": "@@" },
        ])
    }

    fn changed_shown() -> Value {
        json!([
            { "path": "nowy.rs", "was": "stary.rs", "kind": "renamed", "added": 1, "removed": 2, "patch": "@@ -1 +1 @@" },
            { "path": "obraz.png", "was": null, "kind": "added", "added": 0, "removed": 0, "patch": null },
            { "path": "a.rs", "was": null, "kind": "changed", "added": 3, "removed": 0, "patch": "@@" },
        ])
    }

    fn asked_pull() -> Value {
        json!({
            "number": 3, "title": "Pasek", "createdAt": "2026-12-24T10:00:00Z", "url": "p", "state": "OPEN", "isDraft": false, "reviewDecision": "APPROVED",
            "totalCommentsCount": 4, "headRefName": "pasek", "baseRefName": "main", "author": ada(), "labels": { "nodes": [{ "name": "błąd", "color": "d73a4a" }] },
            "statusCheckRollup": tests(),
        })
    }

    fn pull_item() -> Value {
        json!({
            "number": 3, "title": "Pasek", "who": "ada", "face": "a.png", "when": "2026-12-24T10:00:00Z", "state": "open", "ci": "bad", "approved": true,
            "labels": [{ "name": "błąd", "color": "d73a4a" }], "comments": 4, "from": "pasek", "into": "main", "url": "p",
        })
    }

    fn page(items: Value, next: Option<&str>) -> Value {
        json!({ "totalCount": 31, "pageInfo": { "hasNextPage": next.is_some(), "endCursor": next.unwrap_or("koniec") }, "nodes": items })
    }

    fn root(object: Value) -> Value {
        json!({ "isEmpty": false, "defaultBranchRef": { "name": "main" }, "refs": { "nodes": [{ "name": "a" }, { "name": "main" }] }, "object": object })
    }

    #[test]
    fn missing_and_extra_fields_are_fine() {
        for look in [
            json!({ "what": "files" }), json!({ "what": "files", "branch": null, "path": "a" }), json!({ "what": "pulls", "state": "open" }), json!({ "what": "issues", "state": "open" }),
            json!({ "what": "commits" }), json!({ "what": "runs" }), json!({ "what": "releases" }), json!({ "what": "log", "job": 8, "title": "windows", "url": "u" }),
        ] {
            about(look);
        }
    }

    #[test]
    fn folder_lists_folders_first() {
        let entry = |name: &str, kind: &str, size: u64| json!({ "name": name, "path": format!("src/{name}"), "type": kind, "size": size });
        let all = [entry("b.rs", "blob", 5), entry("wspolne", "commit", 0), entry("A.rs", "blob", 0), entry("ui", "tree", 0), entry("Ikony", "tree", 0)];
        let hub = Fake::new(root(json!({ "__typename": "Tree", "entries": all })), &[]);
        let shown = |name: &str, folder: bool, size: Option<u64>| json!({ "name": name, "path": format!("src/{name}"), "folder": folder, "size": size });
        assert_eq!(hub.look(json!({ "what": "files", "path": "src" })), Ok(json!({
            "folder": true, "branch": "main", "branches": ["main", "a"], "path": "src", "url": "https://github.com/firma/panel/tree/main/src",
            "entries": [shown("Ikony", true, None), shown("ui", true, None), shown("A.rs", false, Some(0)), shown("b.rs", false, Some(5)), shown("wspolne", false, None)],
        })));
        assert_eq!(hub.calls(), 1);
        assert_eq!(hub.asked.lock().unwrap()[0].1, json!({ "owner": "firma", "name": "panel", "at": "HEAD:src" }));
        let top = hub.look(json!({ "what": "files", "branch": "a" })).unwrap();
        assert_eq!((&top["url"], &top["branch"]), (&json!("https://github.com/firma/panel/tree/a"), &json!("a")));
        assert_eq!(hub.asked.lock().unwrap()[1].1["at"], "refs/heads/a:");
        let sha = "0c8853f0".repeat(5);
        let _ = hub.look(json!({ "what": "files", "branch": sha, "path": "a" }));
        assert_eq!(hub.asked.lock().unwrap()[2].1["at"], format!("{sha}:a"));
    }

    #[test]
    fn file_comes_with_what_its_name_promises() {
        let blob = |text: Option<&str>, binary: bool| root(json!({ "__typename": "Blob", "byteSize": 5, "isBinary": binary, "isTruncated": false, "text": text }));
        let file = |path: &str, url: &str, more: Value| {
            let base = json!({ "folder": false, "branch": "main", "branches": ["main", "a"], "path": path, "url": url, "size": 5, "binary": false, "text": null, "html": null, "image": null, "cut": false });
            Ok(with(base, more))
        };
        let hub = Fake::new(blob(Some("fn a"), false), &[]);
        assert_eq!(hub.look(json!({ "what": "files", "path": "a.rs" })), file("a.rs", "https://github.com/firma/panel/blob/main/a.rs", json!({ "text": "fn a" })));
        assert_eq!(hub.calls(), 1);

        // Nazwa ze spacją, `#`, `?` i `ą` trafia do adresu zakodowana, a do GraphQL taka, jaka jest.
        let hub = Fake { repo: blob(Some("# A"), false), pages: vec![("contents/do%20%C4%85%23%3F.MD?ref=refs/heads/a%23b", "<h1>A</h1>".into())], ..Fake::default() };
        let found = hub.look(json!({ "what": "files", "branch": "a#b", "path": "do ą#?.MD" }));
        let more = json!({ "branch": "a#b", "text": "# A", "html": "<h1>A</h1>" });
        assert_eq!(found, file("do ą#?.MD", "https://github.com/firma/panel/blob/a%23b/do%20%C4%85%23%3F.MD", more));
        assert_eq!(hub.asked.lock().unwrap()[0].1["at"], "refs/heads/a#b:do ą#?.MD");
        assert_eq!(hub.paths.lock().unwrap()[0].1, HTML);

        let hub = Fake { repo: blob(None, true), pages: vec![("contents/a.png", b"\x89PNG".to_vec())], ..Fake::default() };
        let more = json!({ "binary": true, "image": "data:image/png;base64,iVBORw==" });
        assert_eq!(hub.look(json!({ "what": "files", "path": "a.png" })), file("a.png", "https://github.com/firma/panel/blob/main/a.png", more));
        assert_eq!(hub.paths.lock().unwrap()[0].1, RAW);

        assert!(Fake::new(root(json!(null)), &[]).look(json!({ "what": "files", "path": "nie.rs" })).is_err());
        assert_eq!(Fake::default().look(json!({ "what": "files" })), Err(Trouble::gone()));
    }

    #[test]
    fn names_from_links_are_branches_tags_or_commits() {
        let blob = json!({ "__typename": "Blob", "byteSize": 2, "isBinary": false, "isTruncated": false, "text": "fn" });
        let mut repo = root(blob);
        repo["refs"]["nodes"] = json!([{ "name": "nowe" }, { "name": "nowe/okno" }]);
        for (branch, path, only, shown) in [
            ("v1.2", "a.rs", "refs/tags/v1.2:a.rs", ["v1.2", "a.rs"]),
            ("abcdef1", "a.rs", "abcdef1:a.rs", ["abcdef1", "a.rs"]),
            ("nowe", "okno/src/a.rs", "refs/heads/nowe/okno:src/a.rs", ["nowe/okno", "src/a.rs"]),
            ("nowe", "okno", "refs/heads/nowe/okno:", ["nowe/okno", ""]),
        ] {
            let hub = Fake { repo: repo.clone(), only: Some(only), ..Fake::default() };
            let found = hub.look(json!({ "what": "files", "branch": branch, "path": path })).unwrap();
            assert_eq!([&found["branch"], &found["path"]], shown);
            assert_eq!(hub.calls(), 2);
        }
        let none = Fake { repo, only: Some("nigdzie"), ..Fake::default() };
        assert!(none.look(json!({ "what": "files", "branch": "nowe", "path": "okna/a.rs" })).is_err());

        let history = json!({ "isEmpty": false, "object": { "history": page(json!([saved()]), None) } });
        let hub = Fake { repo: history, only: Some("refs/tags/v1.2"), ..Fake::default() };
        assert_eq!(hub.look(json!({ "what": "commits", "branch": "v1.2" })).unwrap()["items"], json!([saved_item()]));
    }

    #[test]
    fn long_file_is_cut_between_letters() {
        let long = "ą".repeat(TEXT);
        let hub = Fake::new(root(json!({ "__typename": "Blob", "byteSize": long.len(), "isBinary": false, "isTruncated": false, "text": long })), &[]);
        let found = hub.look(json!({ "what": "files", "path": "a.txt" })).unwrap();
        assert_eq!((found["text"].as_str().unwrap().len(), &found["cut"]), (TEXT, &json!(true)));
        assert_eq!((start("aą", 2), start("aą", 3), start("", 3)), ("a", "aą", ""));
    }

    #[test]
    fn empty_repository_is_not_a_trouble() {
        let hub = Fake::new(json!({ "isEmpty": true, "defaultBranchRef": null, "refs": { "nodes": [] }, "object": null }), &[]);
        assert_eq!(hub.look(json!({ "what": "files", "path": "" })), Ok(json!({
            "folder": true, "branch": "", "branches": [], "path": "", "url": "https://github.com/firma/panel", "entries": [],
        })));
        assert_eq!(hub.look(json!({ "what": "commits" })), Ok(json!({ "items": [], "next": null, "total": null })));
    }

    #[test]
    fn pulls_come_in_pages() {
        let mut merged = asked_pull();
        (merged["state"], merged["reviewDecision"], merged["author"], merged["statusCheckRollup"]) = ("MERGED".into(), json!(null), json!(null), json!(null));
        let mut draft = asked_pull();
        (draft["isDraft"], draft["reviewDecision"]) = (true.into(), "CHANGES_REQUESTED".into());
        let hub = Fake::new(json!({ "list": page(json!([asked_pull(), draft, merged]), Some("dalej")) }), &[]);
        let found = hub.look(json!({ "what": "pulls", "state": "open", "after": "tu" })).unwrap();
        let second = with(pull_item(), json!({ "state": "draft", "approved": false }));
        let third = with(pull_item(), json!({ "state": "merged", "approved": null, "who": "", "face": "", "ci": null }));
        assert_eq!(found, json!({ "items": [pull_item(), second, third], "next": "dalej", "total": 31 }));
        for (state, asked) in [("merged", "MERGED"), ("closed", "CLOSED")] {
            hub.look(json!({ "what": "pulls", "state": state })).unwrap();
            let (query, variables) = hub.asked.lock().unwrap().pop().unwrap();
            assert!(query.contains(&format!("states: {asked},")) && query.contains("UPDATED_AT"));
            assert_eq!(variables["after"], json!(null));
        }
        assert_eq!(hub.asked.lock().unwrap()[0].1["after"], "tu");
    }

    #[test]
    fn pull_has_the_whole_story() {
        let said = |html: &str, when: &str, more: Value| with(json!({ "bodyHTML": html, "createdAt": when, "submittedAt": when, "url": "w", "author": ada() }), more);
        let review = |html: &str, when: &str, state: &str| said(html, when, json!({ "state": state }));
        let more = json!({
            "bodyHTML": "<p>Opis</p>", "mergedAt": "2026-12-25T11:00:00Z", "closedAt": "2026-12-25T11:00:00Z", "additions": 4, "deletions": 2, "changedFiles": 5, "mergedBy": { "login": "ewa" },
            "state": "MERGED", "commits": { "nodes": [{ "commit": saved() }] },
            "comments": { "nodes": [said("trzecie", "2026-12-25T03:00:00Z", json!({}))] },
            "reviews": { "nodes": [
                review("", "2026-12-25T04:00:00Z", "APPROVED"), review("", "2026-12-25T02:30:00Z", "COMMENTED"),
                review("pierwsze", "2026-12-25T01:00:00Z", "CHANGES_REQUESTED"), review("szkic", "2026-12-25T02:00:00Z", "PENDING"),
            ] },
            "reviewThreads": { "nodes": [{ "isResolved": true, "path": "a.rs", "line": null, "originalLine": 7, "comments": { "nodes": [said("drugie", "2026-12-25T02:00:00Z", json!({ "state": "SUBMITTED" }))] } }] },
        });
        let hub = Fake::new(json!({ "pull": with(asked_pull(), more.clone()) }), &[("pulls/3/files?per_page=100", changed())]);
        let talk = |html: &str, when: &str, kind: &str, more: Value| {
            let base = json!({ "who": "ada", "face": "a.png", "when": when, "html": html, "kind": kind, "verdict": null, "path": null, "line": null, "solved": null, "url": "w" });
            with(base, more)
        };
        let whole = with(pull_item(), json!({
            "state": "merged", "html": "<p>Opis</p>", "ended": "2026-12-25T11:00:00Z", "ender": "ewa", "added": 4, "removed": 2, "commits": [saved_item()],
            "talk": [
                talk("pierwsze", "2026-12-25T01:00:00Z", "review", json!({ "verdict": "changes" })),
                talk("drugie", "2026-12-25T02:00:00Z", "line", json!({ "path": "a.rs", "line": 7, "solved": true })),
                talk("trzecie", "2026-12-25T03:00:00Z", "comment", json!({})),
                talk("", "2026-12-25T04:00:00Z", "review", json!({ "verdict": "approved" })),
            ],
            "older": false, "files": changed_shown(), "more": 2, "checks": tests_shown(),
        }));
        assert_eq!(hub.look(json!({ "what": "pull", "number": 3 })), Ok(whole));
        assert_eq!(hub.calls(), 2);

        // Bez policzonej różnicy widać resztę, a zamkniętą prośbę zamknął ktoś inny niż scalający.
        let closed = json!({ "reviews": { "pageInfo": { "hasPreviousPage": true } }, "state": "CLOSED", "mergedAt": null, "mergedBy": null, "closing": { "nodes": [{ "actor": { "login": "jan" } }] } });
        let found = Fake::new(json!({ "pull": with(with(asked_pull(), more), closed) }), &[]).look(json!({ "what": "pull", "number": 3 })).unwrap();
        assert_eq!((&found["state"], &found["ender"], &found["files"], &found["more"]), (&json!("closed"), &json!("jan"), &json!([]), &json!(5)));
        assert_eq!(found["older"], true);
        assert!(Fake::new(json!({ "pull": null }), &[]).look(json!({ "what": "pull", "number": 4 })).is_err());
    }

    #[test]
    fn issues_and_one_of_them() {
        let asked = json!({ "number": 5, "title": "Nie działa", "createdAt": "2026-12-24T10:00:00Z", "url": "i", "state": "CLOSED", "author": ada(), "labels": { "nodes": [] }, "count": { "totalCount": 1 } });
        let item = json!({ "number": 5, "title": "Nie działa", "who": "ada", "face": "a.png", "when": "2026-12-24T10:00:00Z", "state": "closed", "labels": [], "comments": 1, "url": "i" });
        let hub = Fake::new(json!({ "list": page(json!([asked]), None) }), &[]);
        assert_eq!(hub.look(json!({ "what": "issues", "state": "closed" })), Ok(json!({ "items": [item], "next": null, "total": 31 })));
        assert!(hub.look(json!({ "what": "issues", "state": "merged" })).is_err());

        let said = json!({ "createdAt": "2026-12-25T01:00:00Z", "bodyHTML": "już działa", "url": "w", "author": null });
        let whole = with(asked, json!({ "bodyHTML": "opis", "closedAt": "2026-12-25T02:00:00Z", "comments": { "nodes": [said] } }));
        let talk = json!([{ "who": "", "face": "", "when": "2026-12-25T01:00:00Z", "html": "już działa", "kind": "comment", "verdict": null, "path": null, "line": null, "solved": null, "url": "w" }]);
        let found = Fake::new(json!({ "issue": whole }), &[]).look(json!({ "what": "issue", "number": 5 }));
        assert_eq!(found, Ok(with(item, json!({ "html": "opis", "ended": "2026-12-25T02:00:00Z", "talk": talk, "older": false }))));
        assert!(Fake::new(json!({ "issue": null }), &[]).look(json!({ "what": "issue", "number": 6 })).is_err());
    }

    #[test]
    fn commits_and_one_of_them() {
        let mut stranger = saved();
        stranger["author"]["user"] = json!(null);
        stranger["statusCheckRollup"] = json!(null);
        let hub = Fake::new(json!({ "isEmpty": false, "object": { "history": page(json!([saved(), stranger]), None) } }), &[]);
        let found = hub.look(json!({ "what": "commits", "branch": "a/b", "path": "src" }));
        let second = with(saved_item(), json!({ "who": "Ada", "face": "", "ci": null }));
        assert_eq!(found, Ok(json!({ "items": [saved_item(), second], "next": null, "total": 31 })));
        assert_eq!(hub.asked.lock().unwrap()[0].1, json!({ "owner": "firma", "name": "panel", "at": "refs/heads/a/b", "after": null, "path": "src" }));
        assert!(Fake::new(json!({ "isEmpty": false, "object": null }), &[]).look(json!({ "what": "commits", "branch": "nie" })).is_err());

        let more = json!({ "additions": 4, "deletions": 2, "changedFilesIfAvailable": 3, "statusCheckRollup": tests(), "associatedPullRequests": { "nodes": [{ "number": 3, "title": "Pasek" }] } });
        let hub = Fake::new(json!({ "object": with(saved(), more) }), &[("commits/abcdef1?per_page=100", json!({ "files": changed() }))]);
        assert_eq!(hub.look(json!({ "what": "commit", "sha": "abcdef1" })), Ok(with(saved_item(), json!({
            "ci": "bad", "text": "Dłuższy opis\nw dwóch liniach", "added": 4, "removed": 2, "files": changed_shown(), "more": 0, "checks": tests_shown(),
            "pulls": [{ "number": 3, "title": "Pasek" }],
        }))));
        assert!(Fake::new(json!({ "object": null }), &[]).look(json!({ "what": "commit", "sha": "abcdef1" })).is_err());
    }

    fn started() -> Value {
        json!({
            "id": 7, "display_title": "Naprawia pasek", "name": "Testy", "head_branch": "main", "head_sha": "abcdef1", "event": "push", "status": "completed", "conclusion": "failure", "run_number": 12,
            "created_at": "2026-12-25T10:00:00Z", "run_started_at": "2026-12-25T10:00:10Z", "updated_at": "2026-12-25T10:02:10Z", "html_url": "r",
            "actor": { "login": "jan", "avatar_url": "j?v=4" }, "triggering_actor": { "login": "ada", "avatar_url": "a?v=4" },
        })
    }

    fn run_item() -> Value {
        json!({
            "id": 7, "title": "Naprawia pasek", "name": "Testy", "branch": "main", "who": "ada", "face": "a?v=4&s=64", "when": "2026-12-25T10:00:00Z", "event": "push",
            "ci": "bad", "seconds": 120, "number": 12, "url": "r",
        })
    }

    #[test]
    fn runs_come_in_pages_until_the_last_one() {
        let page = json!({ "total_count": 61, "workflow_runs": [
            started(),
            with(started(), json!({ "status": "in_progress", "conclusion": null })),
            with(started(), json!({ "conclusion": "cancelled" })),
        ] });
        let hub = Fake::new(json!(null), &[("actions/runs?per_page=30&page=1", page.clone()), ("actions/runs?per_page=30&page=3", page)]);
        let busy = with(run_item(), json!({ "ci": "busy", "seconds": null }));
        let items = json!([run_item(), busy, with(run_item(), json!({ "ci": null }))]);
        assert_eq!(hub.look(json!({ "what": "runs" })), Ok(json!({ "items": items, "next": "2", "total": 61 })));
        assert_eq!(hub.look(json!({ "what": "runs", "after": "3" })).unwrap()["next"], json!(null));
        assert!(hub.look(json!({ "what": "runs", "after": "1&a=b" })).is_err());
    }

    #[test]
    fn disabled_actions_give_an_empty_list() {
        assert_eq!(Fake::new(json!({ "id": "1" }), &[]).look(json!({ "what": "runs" })), Ok(json!({ "items": [], "next": null, "total": null })));
        assert_eq!(Fake::default().look(json!({ "what": "runs" })), Err(Trouble::gone()));
    }

    #[test]
    fn run_shows_jobs_and_steps() {
        let step = json!({ "name": "Kompilacja", "status": "completed", "conclusion": "skipped", "started_at": "2026-12-25T10:00:10Z", "completed_at": "2026-12-25T10:00:09Z" });
        let job = json!({ "id": 8, "name": "windows", "status": "completed", "conclusion": "success", "started_at": "2026-12-25T10:00:10Z", "completed_at": "2026-12-25T10:01:10Z", "html_url": "j", "steps": [step] });
        let hub = Fake::new(json!(null), &[("actions/runs/7", started()), ("actions/runs/7/jobs?per_page=100", json!({ "jobs": [job] }))]);
        let jobs = json!([{ "id": 8, "name": "windows", "ci": "good", "when": "2026-12-25T10:00:10Z", "seconds": 60, "url": "j", "steps": [{ "name": "Kompilacja", "ci": "skipped", "seconds": null }] }]);
        assert_eq!(hub.look(json!({ "what": "run", "id": 7 })), Ok(with(run_item(), json!({ "sha": "abcdef1", "jobs": jobs }))));
        assert_eq!(hub.look(json!({ "what": "run", "id": 1 })), Err(Trouble::gone()));
    }

    #[test]
    fn log_is_plain_text() {
        let log = "\u{feff}2026-12-25T10:00:00.1234567Z \u{1b}[36;1mcargo test\u{1b}[0m\r\n2026-12-25T10:00:01.1234567Z \r\n2026-12-25T10:00:02.1234567Z   \u{1b}]8;;https://a.b\u{1b}\\ok\u{1b}]8;;\u{7}!\n2026-12-25 bez zmian";
        let hub = Fake { pages: vec![("actions/jobs/8/logs", log.into())], ..Fake::default() };
        assert_eq!(hub.look(json!({ "what": "log", "job": 8 })), Ok(json!({ "text": "cargo test\n\n  ok!\n2026-12-25 bez zmian", "cut": false })));
        // Trwający test nie ma jeszcze logu.
        assert!(matches!(hub.look(json!({ "what": "log", "job": 9 })), Err(Trouble::Other(told)) if told.contains("logu")));
    }

    #[test]
    fn only_the_end_of_a_long_log_stays() {
        let lines = |count: usize| (1..=count).map(|line| line.to_string()).collect::<Vec<_>>().join("\n");
        assert_eq!(tail(&lines(LINES)), (lines(LINES), false));
        let (text, cut) = tail(&lines(LINES + 1));
        assert!(cut && text.starts_with("2\n") && text.ends_with(&format!("\n{}", LINES + 1)));
        let (text, cut) = tail(&vec!["ą".repeat(LINE); 200].join("\n"));
        assert!(cut && !text.is_empty() && text.len() <= TEXT);
        assert_eq!(tail(""), (String::new(), false));
    }

    #[test]
    fn releases_carry_their_files() {
        let asked = json!({
            "tagName": "v2", "name": "", "descriptionHTML": "<p>Nowe</p>", "createdAt": "2026-12-24T10:00:00Z", "publishedAt": null, "isDraft": true, "isPrerelease": false, "isLatest": false, "url": "w",
            "author": ada(), "releaseAssets": { "nodes": [{ "name": "a.exe", "size": 9, "downloadCount": 2, "downloadUrl": "d" }] },
        });
        let hub = Fake::new(json!({ "list": page(json!([asked]), Some("dalej")) }), &[]);
        let item = json!({
            "tag": "v2", "name": "v2", "html": "<p>Nowe</p>", "who": "ada", "face": "a.png", "when": "2026-12-24T10:00:00Z", "draft": true, "pre": false, "latest": false, "url": "w",
            "assets": [{ "name": "a.exe", "size": 9, "downloads": 2, "url": "d" }],
        });
        assert_eq!(hub.look(json!({ "what": "releases" })), Ok(json!({ "items": [item], "next": "dalej", "total": 31 })));
    }

    #[test]
    fn strange_names_never_reach_github() {
        let hub = Fake::new(root(json!(null)), &[]);
        for repo in ["panel", "", "/", "firma/", "firma/..", "../panel", "firma/panel/issues", "firma/pa nel", "firma/panel?a", "firma/{repo}", "firma/ą"] {
            assert!(hub.look(json!({ "what": "runs", "repo": repo })).is_err(), "{repo}");
        }
        for sha in ["", "abcdef", "ABCDEF1", "abcdefg", "abcdef1/..", "HEAD~1234", &"a".repeat(41)] {
            assert!(hub.look(json!({ "what": "commit", "sha": sha })).is_err(), "{sha}");
        }
        for path in ["..", "a/../b", "./a", "/a", "a/", "a//b", "a\nb", "a\0"] {
            assert!(hub.look(json!({ "what": "files", "path": path })).is_err(), "{path}");
        }
        for branch in ["", "..", "a..b", "a/../b", "a b", "a:b", "a^", "a~1", "a@{1}", "/a", "a/", "a\u{7}", "a?b", "a*", "a[b", "a\\b"] {
            assert!(hub.look(json!({ "what": "files", "branch": branch })).is_err(), "{branch}");
            assert!(hub.look(json!({ "what": "commits", "branch": branch })).is_err(), "{branch}");
        }
        assert_eq!(hub.calls(), 0);
        for wrong in [json!({ "what": "delete" }), json!({ "what": "pulls", "state": "all" }), json!({ "what": "log", "job": "1/../2" }), json!({ "what": "pull", "number": -1 })] {
            assert!(serde_json::from_value::<Look>(with(json!({ "repo": "firma/panel" }), wrong.clone())).is_err(), "{wrong}");
        }
    }

    #[test]
    fn addresses_are_encoded() {
        assert_eq!(encode("src/do zrobienia#1?.ą"), "src/do%20zrobienia%231%3F.%C4%85");
        assert_eq!(encode("{owner}%&+a-_.~"), "%7Bowner%7D%25%26%2Ba-_.~");
        for (bytes, text) in [("", ""), ("a", "YQ=="), ("ab", "YWI="), ("abc", "YWJj"), ("ą?>~", "xIU/Pn4=")] {
            assert_eq!(base64(bytes.as_bytes()), text);
        }
    }

    /// Czyta publiczne repozytorium przez prawdziwe `gh`: literówka w polu wychodzi tylko tak.
    /// `cargo test -p github -- --ignored --nocapture`
    #[test]
    #[ignore = "potrzebuje sieci i zalogowanego gh"]
    fn real_github_answers_every_question() {
        let gh = Gh::find().unwrap();
        let ask = |look: Value| {
            let look = with(json!({ "repo": "cli/cli" }), look);
            let since = Instant::now();
            let found = super::look(&gh, &about(look.clone())).unwrap_or_else(|trouble| panic!("{look}: {trouble:?}"));
            println!("{:>5} ms {:>8} B {look}", since.elapsed().as_millis(), found.to_string().len());
            found
        };
        // Każde z tych pól ma coś w sobie: niepusty tekst, liczbę, listę.
        let full = |found: &Value, fields: &str| {
            for field in fields.split(' ') {
                let empty = match &found[field] {
                    Value::Null => true,
                    Value::String(text) => text.is_empty(),
                    Value::Array(items) => items.is_empty(),
                    _ => false,
                };
                assert!(!empty, "{field} jest puste: {}", start(&found.to_string(), 600));
            }
        };
        let items = |look: Value, count: usize| {
            let found = ask(look);
            assert_eq!(found["items"].as_array().unwrap().len(), count);
            full(&found, "next total");
            found
        };
        let top = ask(json!({ "what": "files" }));
        full(&top, "branch branches url entries");
        assert_eq!(top["branches"][0], "trunk");
        full(&ask(json!({ "what": "files", "branch": "trunk", "path": "README.md" })), "size text html url");
        full(&ask(json!({ "what": "files", "path": "go.mod" })), "size text url");
        let picture = json!({ "what": "files", "repo": "github/explore", "branch": "main", "path": "topics/git/git.png" });
        full(&ask(picture), "size binary image");

        let mut talked = json!(null);
        for state in ["open", "merged", "closed"] {
            let found = items(json!({ "what": "pulls", "state": state }), 30);
            full(&found["items"][0], "number title when state from into url");
            let next = items(json!({ "what": "pulls", "state": state, "after": found["next"] }), 30);
            assert_ne!(found["items"][0]["number"], next["items"][0]["number"]);
            if state == "merged" {
                let all = found["items"].as_array().unwrap().iter();
                talked = all.max_by_key(|pull| (!pull["ci"].is_null(), pull["comments"].as_u64())).unwrap()["number"].clone();
            }
        }
        let pull = ask(json!({ "what": "pull", "number": talked }));
        full(&pull, "ended ender commits talk files checks");
        assert!(pull["checks"].as_array().unwrap().iter().any(|check| check["job"].is_u64()));
        full(&pull["talk"][0], "who face when url");
        let pull = ask(json!({ "what": "pull", "number": 9000 }));
        full(&pull, "number title who face when state html ended ender commits files url");
        for state in ["open", "closed"] {
            let found = items(json!({ "what": "issues", "state": state }), 30);
            let talked = found["items"].as_array().unwrap().iter().max_by_key(|issue| issue["comments"].as_u64()).unwrap();
            full(&ask(json!({ "what": "issue", "number": talked["number"] })), "number title when state html talk url");
        }
        let commits = items(json!({ "what": "commits", "path": "README.md" }), 30);
        items(json!({ "what": "commits", "branch": "trunk", "after": commits["next"] }), 30);
        full(&commits["items"][0], "sha title who when url");
        full(&ask(json!({ "what": "commit", "sha": commits["items"][0]["sha"] })), "sha title who when url added removed files");

        let runs = items(json!({ "what": "runs" }), 30);
        items(json!({ "what": "runs", "after": runs["next"] }), 30);
        let good = runs["items"].as_array().unwrap().iter().find(|run| run["ci"] == "good").unwrap();
        full(good, "id title name branch who face when event ci seconds number url");
        // Nieudane mają w logach najwięcej kolorów, a na pierwszej stronie rzadko jakieś są.
        let failed = gh.read("repos/cli/cli/actions/runs?status=failure&per_page=20", JSON).unwrap().unwrap();
        let failed: Value = serde_json::from_slice(&failed).unwrap();
        // Przebieg może się nie udać, zanim ruszy choć jeden job, więc szukamy takiego z jobami.
        let mut failed = failed["workflow_runs"].as_array().unwrap().iter().map(|run| ask(json!({ "what": "run", "id": run["id"] })));
        let failed = failed.find(|run| run["jobs"].as_array().unwrap().iter().any(|job| job["ci"] == "bad")).unwrap();
        for (run, ci) in [(ask(json!({ "what": "run", "id": good["id"] })), "good"), (failed, "bad")] {
            full(&run, "sha jobs");
            assert_eq!(run["ci"], ci);
            let job = run["jobs"].as_array().unwrap().iter().find(|job| job["ci"] == ci).unwrap();
            full(job, "id name ci when url steps");
            let log = ask(json!({ "what": "log", "job": job["id"] }));
            full(&log, "text");
            let text = log["text"].as_str().unwrap();
            assert!(!text.contains('\u{1b}') && !text.lines().any(|line| line.starts_with("20") && line.contains("Z ")));
        }

        let releases = items(json!({ "what": "releases" }), 10);
        full(&releases["items"][0], "tag name html who when url assets");
        // Zgłoszenia wyłączone, repozytorium nieistniejące.
        assert_eq!(ask(json!({ "what": "issues", "repo": "torvalds/linux", "state": "open" }))["items"], json!([]));
        for what in ["files", "runs", "releases"] {
            let missing = super::look(&gh, &about(json!({ "what": what, "repo": "cli/nie-ma-takiego-repozytorium" })));
            assert_eq!(missing, Err(Trouble::gone()), "{what}");
        }
    }
}
