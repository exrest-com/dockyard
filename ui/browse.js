/** Repozytorium w okienku: kod, pull requesty, zgłoszenia, commity, testy i wydania. Dane daje crates/github/src/browse.rs. */
import { ago, count, face, SIGNS, TESTS } from "./changes.js";
import { changes, log, source } from "./code.js";
import { el } from "./common.js";
import { markup } from "./markup.js";
import { locale, t } from "./words.js";

const draw = (inside) => `<svg viewBox="0 0 20 20" aria-hidden="true">${inside}</svg>`;
const ICONS = {
  folder: draw('<path d="M3 6.2A1.7 1.7 0 0 1 4.7 4.5h3l1.8 2h5.8A1.7 1.7 0 0 1 17 8.2v5.6a1.7 1.7 0 0 1-1.7 1.7H4.7A1.7 1.7 0 0 1 3 13.8Z"/>'),
  file: draw('<path d="M5.5 3h5.8L15 6.7V16a1 1 0 0 1-1 1H5.5a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1ZM11 3v4h4"/>'),
  issue: draw('<circle cx="10" cy="10" r="6.6"/><circle cx="10" cy="10" r="1.2" fill="currentColor"/>'),
  done: draw('<circle cx="10" cy="10" r="6.6"/><path d="m7 10.2 2.1 2.1 4-4.3"/>'),
  closed: draw('<circle cx="10" cy="10" r="6.6"/><path d="m7.8 7.8 4.4 4.4m0-4.4-4.4 4.4"/>'),
  skipped: draw('<circle cx="10" cy="10" r="6.6"/><path d="M7 10h6"/>'),
  busy: draw('<path d="M10 3.4a6.6 6.6 0 1 0 6.6 6.6"/>'),
  asset: draw('<path d="M10 3.5v8.5m-3.4-3.2L10 12.2l3.4-3.4M4 15.8h12"/>'),
};

export const TABS = { changes: t("Zmiany", "Changes"), files: t("Kod", "Code"), pulls: t("Pull requesty", "Pull requests"), issues: t("Zgłoszenia", "Issues"), commits: t("Commity", "Commits"), runs: t("Testy", "Checks"), releases: t("Wydania", "Releases") };
/** Zakładka, w której leży to, na co patrzymy. */
export const tabOf = ({ what }) => ({ pull: "pulls", issue: "issues", commit: "commits", run: "runs", log: "runs" })[what] ?? what;
export const isList = ({ what }) => what in TABS;

const STATES = { pulls: { open: t("Otwarte", "Open"), merged: t("Weszły", "Merged"), closed: t("Odrzucone", "Closed") }, issues: { open: t("Otwarte", "Open"), closed: t("Zamknięte", "Closed") } };

/** Od czego zaczyna się zakładka. */
export const start = (tab, repo) => ({ what: tab, repo, ...(STATES[tab] ? { state: "open" } : {}), ...(tab === "files" ? { path: "" } : {}) });

/** Gdzie w okienku jest ta zmiana. */
export function placeOf({ id, kind, repo, number, count: n }) {
  if (kind === "merged" || kind === "opened") return { what: "pull", repo, number };
  if (kind === "release") return start("releases", repo);
  return kind === "commit" && n > 1 ? start("commits", repo) : { what: "commit", repo, sha: id.split(":")[1] };
}

const seconds = (n) => (n === null || n === undefined ? "" : n < 60 ? `${n} s` : n < 3600 ? `${Math.floor(n / 60)} min ${n % 60} s` : `${Math.floor(n / 3600)} ${t("godz.", "h")} ${Math.floor((n % 3600) / 60)} min`);
const size = (n) => (n < 1024 ? `${n} B` : n < 1024 ** 2 ? `${Math.round(n / 1024)} KB` : `${(n / 1024 ** 2).toLocaleString(locale, { maximumFractionDigits: 1 })} MB`);
const join = (...parts) => parts.filter(Boolean).join(" · ");
const RESULT = { good: t("przeszedł", "passed"), bad: t("nie przeszedł", "failed"), busy: t("trwa", "running"), skipped: t("pominięty", "skipped") };
const PULL = { open: t("Czeka na scalenie", "Waiting to be merged"), draft: t("Szkic", "Draft"), merged: t("Weszło", "Merged"), closed: t("Odrzucony", "Closed") };
const EVENTS = { push: t("wysłanie", "push"), pull_request: "pull request", schedule: t("harmonogram", "schedule"), workflow_dispatch: t("ręcznie", "by hand"), release: t("wydanie", "release") };

/* ---- klocki ---- */

export function row(className, action) {
  const button = el("button", `row ${className}`);
  button.addEventListener("click", action);
  return button;
}

function line(sign, kind, title, about, action) {
  const node = row("", action);
  const body = el("span", "body");
  body.append(el("span", "", { textContent: title, title }), el("small", "", { textContent: about }));
  node.append(el("span", `sign ${kind}`, { innerHTML: sign }), body);
  return node;
}

const time = (when) => el("time", "", { textContent: ago(when), title: when ? new Date(when).toLocaleString(locale) : "" });
const heading = (text) => el("h2", "", { textContent: text });
const quiet = (text) => el("p", "quiet", { textContent: text });
const dot = (ci) => el("span", `tests ${ci}`, { title: TESTS[ci] ?? t("Testy pominięte", "Checks skipped") });

function label({ name, color }) {
  const chip = el("span", "chip label", { textContent: name });
  if (/^[0-9a-f]{6}$/i.test(color)) chip.style.setProperty("--hue", `#${color}`);
  return chip;
}

function push(node, text, action) {
  const button = el("button", "push", { textContent: text });
  button.addEventListener("click", action);
  node.append(button);
  return button;
}

/** Miejsce, z którego jest treść, dla odnośników i obrazków w niej. */
const from = (tools, path = "", branch = null) => ({ ...tools, path, branch, picture: (file) => tools.picture(file, branch) });
const written = (html, place) => (html?.trim() ? markup(html, place) : quiet(t("Bez opisu.", "No description.")));

/* ---- pull requesty i zgłoszenia ---- */

const PULL_SIGN = { open: SIGNS.opened, draft: SIGNS.opened, merged: SIGNS.merged, closed: ICONS.closed };
const PULL_KIND = { open: "opened", draft: "", merged: "merged", closed: "broken" };

function pullRow(pull, tools) {
  const about = join(`#${pull.number}`, pull.who, pull.comments ? count(pull.comments, "komentarz", "komentarze", "komentarzy", ["comment", "comments"]) : "");
  const node = line(PULL_SIGN[pull.state], PULL_KIND[pull.state], pull.title, about, () => tools.go({ what: "pull", repo: tools.repo, number: pull.number }));
  node.append(...pull.labels.slice(0, 2).map(label));
  if (pull.state === "draft") node.append(el("span", "chip", { textContent: t("szkic", "draft") }));
  if (pull.approved !== null) node.append(el("span", `chip ${pull.approved ? "good" : "bad"}`, { textContent: pull.approved ? t("zaakceptowany", "approved") : t("do poprawy", "needs changes") }));
  if (pull.ci) node.append(dot(pull.ci));
  node.append(time(pull.when));
  return node;
}

function issueRow(issue, tools) {
  const open = issue.state === "open";
  const about = join(`#${issue.number}`, issue.who, issue.comments ? count(issue.comments, "komentarz", "komentarze", "komentarzy", ["comment", "comments"]) : "");
  const node = line(open ? ICONS.issue : ICONS.done, open ? "fixed" : "merged", issue.title, about, () => tools.go({ what: "issue", repo: tools.repo, number: issue.number }));
  node.append(...issue.labels.slice(0, 3).map(label), time(issue.when));
  return node;
}

function say({ who, face: picture, when, html, kind, verdict, path, line: at, solved }, tools) {
  const box = el("article", `say ${verdict ?? ""}`);
  const head = el("header", "");
  const did = verdict ? { approved: t("akceptuje zmiany", "approves the changes"), changes: t("prosi o poprawki", "asks for changes") }[verdict] : kind === "line" ? `${path}${at ? t(`, wiersz ${at}`, `, line ${at}`) : ""}` : "";
  head.append(face(who || "?", picture), el("b", "", { textContent: who }), el("small", "", { textContent: did, title: did }));
  if (solved) head.append(el("span", "chip good", { textContent: t("załatwione", "resolved") }));
  head.append(time(when));
  box.append(head);
  if (html?.trim()) box.append(markup(html, from(tools)));
  return box;
}

const conversation = (item, tools) => [
  say({ ...item, kind: "comment", verdict: null, html: item.html?.trim() ? item.html : t("<p><em>Bez opisu.</em></p>", "<p><em>No description.</em></p>") }, tools),
  ...(item.older ? [quiet(t("Starsze wypowiedzi są na GitHubie. Tutaj jest ostatnie sto.", "Older comments are on GitHub. Here are the last hundred."))] : []),
  ...item.talk.map((one) => say(one, tools)),
];
/** GitHub daje najwyżej sto pozycji naraz. */
const limited = (list, text) => (list.length < 100 ? [] : [quiet(text)]);

export const PARTS = {
  talk: ({ talk }) => `${t("Rozmowa", "Conversation")}${talk.length ? ` ${talk.length}` : ""}`,
  files: ({ files, more }) => `${t("Pliki", "Files")} ${files.length + more}`,
  commits: ({ commits }) => `${t("Commity", "Commits")} ${commits.length}`,
  checks: ({ checks }) => `${t("Testy", "Checks")} ${checks.length}`,
};

function pullPage(pull, tools) {
  const part = tools.part ?? "talk";
  if (part === "files") return files(pull, tools, pull.commits.at(-1)?.sha ?? pull.from);
  if (part === "commits") return [...limited(pull.commits, t("To ostatnie sto commitów. Całość jest na GitHubie.", "These are the last hundred commits. All of them are on GitHub.")), ...pull.commits.map((commit) => commitRow(commit, tools))];
  if (part === "checks") return checks(pull.checks, tools);
  const facts = el("div", "facts");
  facts.append(el("span", `chip ${pull.state === "merged" ? "violet" : pull.state === "closed" ? "bad" : ""}`, { textContent: PULL[pull.state] }), ...pull.labels.map(label));
  if (pull.ci) facts.append(dot(pull.ci), el("small", "", { textContent: TESTS[pull.ci] }));
  facts.append(el("small", "", { textContent: `${pull.from} → ${pull.into}` }), el("b", "plus", { textContent: `+${pull.added}` }), el("b", "minus", { textContent: `−${pull.removed}` }));
  const ended = pull.ended ? [quiet(join(pull.state === "merged" ? t("Scalone", "Merged") : t("Zamknięte bez scalenia", "Closed without merging"), pull.ender, new Date(pull.ended).toLocaleString(locale)))] : [];
  return [facts, ...conversation(pull, tools), ...ended];
}

function issuePage(issue, tools) {
  const facts = el("div", "facts");
  facts.append(el("span", `chip ${issue.state === "open" ? "good" : "violet"}`, { textContent: issue.state === "open" ? t("Otwarte", "Open") : t("Zamknięte", "Closed") }), ...issue.labels.map(label));
  return [facts, ...conversation(issue, tools)];
}

/* ---- commity i testy ---- */

function commitRow(commit, tools) {
  const node = line("", "", commit.title, join(commit.sha.slice(0, 7), commit.who), () => tools.go({ what: "commit", repo: tools.repo, sha: commit.sha }));
  node.firstChild.replaceWith(face(commit.who || "?", commit.face));
  if (commit.ci) node.append(dot(commit.ci));
  node.append(time(commit.when));
  return node;
}

function files(item, tools, branch) {
  const open = (path) => tools.go({ what: "files", repo: tools.repo, branch, path });
  const nodes = changes(item.files, item.kind === "gone" ? null : open);
  if (item.more) nodes.push(quiet(t(`Jeszcze ${count(item.more, "plik", "pliki", "plików")}. Całość jest na GitHubie.`, `${count(item.more, "", "", "", ["more file", "more files"])}. All of them are on GitHub.`)));
  return nodes.length ? nodes : [quiet(t("Żaden plik się nie zmienił.", "No files changed."))];
}

const CHECK = { good: [ICONS.done, "fixed"], bad: [ICONS.closed, "broken"], busy: [ICONS.busy, "release busy-sign"], skipped: [ICONS.skipped, ""] };

function checks(list, tools) {
  if (!list.length) return [quiet(t("Ten commit nie ma testów.", "This commit has no checks."))];
  const rows = list.map((check) => {
    const [sign, kind] = CHECK[check.ci ?? "skipped"];
    const action = check.job ? () => tools.go({ what: "log", repo: tools.repo, job: check.job, title: check.name, url: check.url }) : () => tools.open(check.url);
    const node = line(sign, kind, check.name, join(RESULT[check.ci] ?? "", check.about), action);
    node.disabled = !check.job && !check.url.startsWith("https://"); // innych adresów program nie otwiera
    node.append(el("time", "", { textContent: seconds(check.seconds) }));
    return node;
  });
  return [...rows, ...limited(list, t("To pierwsze sto testów. Reszta jest na GitHubie.", "These are the first hundred checks. The rest is on GitHub."))];
}

function commitPage(commit, tools) {
  const nodes = [];
  if (commit.text?.trim()) nodes.push(el("p", "message", { textContent: commit.text.trim() }));
  const facts = el("div", "facts");
  facts.append(face(commit.who || "?", commit.face), el("small", "", { textContent: join(commit.who, new Date(commit.when).toLocaleString(locale)) }), el("b", "plus", { textContent: `+${commit.added}` }), el("b", "minus", { textContent: `−${commit.removed}` }));
  for (const pull of commit.pulls) push(facts, `#${pull.number}`, () => tools.go({ what: "pull", repo: tools.repo, number: pull.number })).title = pull.title;
  nodes.push(facts);
  if (commit.checks.length) {
    const box = el("details", "fold", { open: commit.ci === "bad" });
    box.append(el("summary", "", { textContent: join(`${t("Testy", "Checks")}: ${commit.checks.length}`, TESTS[commit.ci]) }), ...checks(commit.checks, tools));
    nodes.push(box);
  }
  return [...nodes, heading(count(commit.files.length + commit.more, "plik", "pliki", "plików", ["file", "files"])), ...files(commit, tools, commit.sha)];
}

function runRow(run, tools) {
  const [sign, kind] = CHECK[run.ci ?? "skipped"];
  const node = line(sign, kind, run.title, join(run.name, run.branch, EVENTS[run.event] ?? run.event, run.who), () => tools.go({ what: "run", repo: tools.repo, id: run.id }));
  node.append(el("small", "", { textContent: seconds(run.seconds) }), time(run.when));
  return node;
}

function runPage(run, tools) {
  const facts = el("div", "facts");
  facts.append(el("span", `chip ${{ good: "good", bad: "bad" }[run.ci] ?? ""}`, { textContent: { good: t("Przeszły", "Passed"), bad: t("Nie przeszły", "Failed"), busy: t("Trwają", "Running") }[run.ci] ?? t("Bez wyniku", "No result") }));
  facts.append(el("small", "", { textContent: join(run.name, run.branch, seconds(run.seconds), run.who) }));
  push(facts, run.sha.slice(0, 7), () => tools.go({ what: "commit", repo: tools.repo, sha: run.sha })).title = t("Pokaż commit", "Show the commit");
  const jobs = run.jobs.map((job) => {
    const box = el("details", "job", { open: job.ci === "bad" || run.jobs.length === 1 });
    const head = el("summary", "");
    const [sign, kind] = CHECK[job.ci ?? "skipped"];
    head.append(el("span", `sign ${kind}`, { innerHTML: sign }), el("b", "path", { textContent: job.name }), el("small", "", { textContent: seconds(job.seconds) }));
    if (job.ci === "good" || job.ci === "bad") {
      push(head, "Log", (event) => {
        event.preventDefault();
        tools.go({ what: "log", repo: tools.repo, job: job.id, title: job.name, url: job.url });
      });
    }
    box.append(head);
    for (const step of job.steps) {
      const item = el("div", "step");
      item.append(dot(step.ci ?? "skipped"), el("span", "path", { textContent: step.name }), el("small", "", { textContent: seconds(step.seconds) }));
      box.append(item);
    }
    return box;
  });
  return [facts, ...(jobs.length ? jobs : [quiet(t("GitHub nie podał szczegółów tego przebiegu.", "GitHub gave no details of this run."))]), ...limited(jobs, t("To pierwsze sto zadań. Reszta jest na GitHubie.", "These are the first hundred jobs. The rest is on GitHub."))];
}

function logPage({ text, cut }) {
  const nodes = cut ? [quiet(t("To koniec logu. Całość jest na GitHubie.", "This is the end of the log. All of it is on GitHub."))] : [];
  const body = log(text);
  nodes.push(body);
  // Kto otwiera log, zwykle szuka błędu, a ten jest na końcu.
  requestAnimationFrame(() => (body.querySelector(".bad") ?? body.lastChild)?.scrollIntoView({ block: "center" }));
  return nodes;
}

/* ---- kod i wydania ---- */

function crumbs({ path, branch }, tools) {
  const box = el("div", "crumbs");
  const parts = path ? path.split("/") : [];
  const go = (to) => () => tools.go({ what: "files", repo: tools.repo, branch: branch || null, path: to });
  push(box, tools.repo.split("/")[1], go(""));
  parts.forEach((part, at) => {
    box.append("/");
    if (at < parts.length - 1) push(box, part, go(parts.slice(0, at + 1).join("/")));
    else box.append(el("b", "", { textContent: part }));
  });
  return box;
}

function folder(data, tools) {
  const rows = data.entries.filter(({ name }) => tools.fits(name)).map((entry) => {
    const node = row("thin", () => tools.go({ what: "files", repo: tools.repo, branch: data.branch, path: entry.path }));
    node.append(el("span", entry.folder ? "kind folder" : "kind", { innerHTML: entry.folder ? ICONS.folder : ICONS.file }), el("span", "path", { textContent: entry.name }));
    if (entry.size !== null) node.append(el("small", "", { textContent: size(entry.size) }));
    return node;
  });
  if (!data.entries.length) return [crumbs(data, tools), quiet(t("Pusto tutaj.", "Nothing here."))];
  const nodes = [...(data.path ? [crumbs(data, tools)] : []), ...rows];
  const readme = data.entries.find(({ name, folder: inner }) => !inner && /^readme(\.(md|markdown|txt))?$/i.test(name));
  if (readme && tools.fits("")) {
    const box = el("section", "readme");
    nodes.push(box);
    tools.read(readme.path, data.branch).then((file) => {
      if (file.html) box.append(markup(file.html, from(tools, file.path, data.branch)));
      else if (file.text) box.append(el("pre", "message", { textContent: file.text }));
    }, () => box.remove());
  }
  return nodes;
}

function file(data, tools) {
  const head = el("div", "facts");
  const body = el("section", data.html ? "readme" : "");
  const show = (raw) => {
    if (data.image && !raw) body.replaceChildren(el("img", "picture", { src: data.image, alt: data.path }));
    else if (data.html && !raw) body.replaceChildren(markup(data.html, from(tools, data.path, data.branch)));
    else if (data.text !== null) body.replaceChildren(source(data.text, data.path));
    else body.replaceChildren(quiet(t("Tego pliku nie da się pokazać jako tekst.", "This file cannot be shown as text.")));
    body.className = data.html && !raw ? "readme" : "";
  };
  head.append(el("small", "", { textContent: join(size(data.size ?? 0), data.text !== null ? count(data.text.split("\n").length, "wiersz", "wiersze", "wierszy", ["line", "lines"]) : "") }));
  if ((data.html || data.image) && data.text !== null) {
    let raw = false;
    const button = push(head, t("Pokaż źródło", "Show source"), () => {
      raw = !raw;
      button.textContent = raw ? t("Pokaż gotowe", "Show rendered") : t("Pokaż źródło", "Show source");
      show(raw);
    });
  }
  if (data.text !== null) {
    const copy = push(head, t("Kopiuj", "Copy"), async () => {
      await navigator.clipboard.writeText(data.text);
      copy.textContent = t("Skopiowane", "Copied");
      setTimeout(() => (copy.textContent = t("Kopiuj", "Copy")), 1500);
    });
  }
  push(head, t("Historia", "History"), () => tools.go({ what: "commits", repo: tools.repo, branch: data.branch, path: data.path }));
  show(false);
  return [crumbs(data, tools), head, ...(data.cut ? [quiet(t("Plik jest długi, więc to tylko początek. Całość jest na GitHubie.", "The file is long, so this is only the start. All of it is on GitHub."))] : []), body];
}

function release(item, tools) {
  const box = el("article", "say");
  const head = el("header", "");
  head.append(el("span", "sign release", { innerHTML: SIGNS.release }), el("b", "", { textContent: item.name || item.tag }), el("small", "", { textContent: join(item.name && item.name !== item.tag ? item.tag : "", item.who) }));
  if (item.latest) head.append(el("span", "chip good", { textContent: t("najnowsze", "latest") }));
  if (item.pre) head.append(el("span", "chip", { textContent: t("wstępne", "pre-release") }));
  if (item.draft) head.append(el("span", "chip", { textContent: t("szkic", "draft") }));
  head.append(time(item.when));
  box.append(head, written(item.html, from(tools, "", item.tag)));
  for (const asset of item.assets) {
    const node = row("thin", () => tools.open(asset.url));
    node.title = t("Pobierz w przeglądarce", "Download in the browser");
    node.append(el("span", "kind", { innerHTML: ICONS.asset }), el("span", "path", { textContent: asset.name }), el("small", "", { textContent: join(size(asset.size), count(asset.downloads, "pobranie", "pobrania", "pobrań", ["download", "downloads"])) }));
    box.append(node);
  }
  return box;
}

/* ---- całość ---- */

const LISTS = {
  pulls: [pullRow, ({ number, title, who }) => `#${number} ${title} ${who}`, { open: t("Żaden pull request nie czeka.", "No pull requests are waiting."), merged: t("Nic jeszcze nie weszło.", "Nothing has been merged yet."), closed: t("Nic nie odrzucono.", "Nothing was closed.") }],
  issues: [issueRow, ({ number, title, who }) => `#${number} ${title} ${who}`, { open: t("Nie ma otwartych zgłoszeń.", "No open issues."), closed: t("Nie ma zamkniętych zgłoszeń.", "No closed issues.") }],
  commits: [commitRow, ({ sha, title, who }) => `${sha} ${title} ${who}`, t("Nie ma tu żadnych commitów.", "No commits here.")],
  runs: [runRow, ({ title, name, branch, who }) => `${title} ${name} ${branch} ${who}`, t("To repozytorium nie ma testów na GitHubie.", "This repository has no checks on GitHub.")],
  releases: [release, ({ tag, name }) => `${tag} ${name}`, t("Nie ma jeszcze żadnego wydania.", "No releases yet.")],
};
const PAGES = { pull: pullPage, issue: issuePage, commit: commitPage, run: runPage, log: logPage };

/** Treść miejsca. `tools`: { repo, part, go, open, picture, read, more, fits }. */
export function view(look, data, tools) {
  if (look.what === "files") return data.folder ? folder(data, tools) : file(data, tools);
  if (PAGES[look.what]) return PAGES[look.what](data, tools);
  const [make, words, empty] = LISTS[look.what];
  const nodes = data.items.filter((item) => tools.fits(words(item))).map((item) => make(item, tools));
  if (look.path) nodes.unshift(quiet(t(`Historia pliku ${look.path}`, `History of ${look.path}`)));
  if (!data.items.length) return [quiet(empty[look.state] ?? empty)];
  if (!nodes.length) nodes.push(quiet(t("Nic nie pasuje do szukanych słów.", "Nothing matches your search.")));
  if (data.next) {
    const button = push(nodes[nodes.push(el("div", "more")) - 1], t("Pokaż więcej", "Show more"), async () => {
      button.disabled = true;
      button.textContent = t("Wczytuję…", "Loading…");
      // Po udanej próbie lista rysuje się od nowa, razem z przyciskiem.
      const failed = await tools.more().then(() => false, () => true);
      if (failed) button.textContent = t("Nie udało się. Spróbuj jeszcze raz", "It did not work. Try again");
      button.disabled = false;
    });
  }
  return nodes;
}

/** Tytuł i podpis miejsca. */
export function caption(look, data) {
  const { what } = look;
  if (what === "pull") return [data?.title ?? `Pull request #${look.number}`, data ? join(`#${data.number}`, PULL[data.state], data.who, ago(data.when)) : ""];
  if (what === "issue") return [data?.title ?? `${t("Zgłoszenie", "Issue")} #${look.number}`, data ? join(`#${data.number}`, data.who, ago(data.when)) : ""];
  if (what === "commit") return [data?.title ?? `Commit ${look.sha.slice(0, 7)}`, data ? join(data.sha.slice(0, 7), data.who, ago(data.when), TESTS[data.ci]) : ""];
  if (what === "run") return [data?.title ?? t("Testy", "Checks"), data ? join(data.name, `#${data.number}`, ago(data.when)) : ""];
  if (what === "log") return [look.title, t("Log testu", "Log of a check")];
  return null;
}

/** Wybór nad listą: { nazwa: podpis }, albo `null`. */
export const choices = (look, data) => (look.what === "pull" ? data && Object.fromEntries(Object.entries(PARTS).map(([key, name]) => [key, name(data)])) : STATES[look.what] ?? null);
