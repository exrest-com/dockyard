import { ago, count, day, face, GITHUB, sentence, SIGNS, TESTS, what } from "./changes.js";
import { el, invoke, listen, onOpen } from "./common.js";

const $ = (id) => document.getElementById(id);
const ALL = ""; // wszystkie konta naraz
const clock = new Intl.DateTimeFormat("pl", { hour: "2-digit", minute: "2-digit" });

let view = { now: null, trouble: null, unread: [] };
let owner = ALL;
let tab = "changes";
let inside = null; // otwarte repozytorium: { name, near, trouble }
let marks = new Set(); // co jest nowe od ostatniego zajrzenia; zostaje oznaczone do zamknięcia okienka
let drawn = "";
let waiting = 0; // jak długo jeszcze czekać na odświeżenie
const faces = new Map(); // obrazki kont zostają, żeby przy przerysowaniu nie mignęły literą

const ownerOf = (repo) => repo.split("/")[0];
const shortName = (repo) => repo.slice(repo.indexOf("/") + 1);
const words = () => $("search").value.toLowerCase().split(/\s+/).filter(Boolean);
const matches = (text, wanted) => wanted.every((word) => text.toLowerCase().includes(word));
const open = (url) => invoke("github_open", { url }).catch((reason) => console.error(reason));

/* ---- kłopoty ---- */

const TROUBLES = {
  missing: ["Do czytania zmian potrzebny jest bezpłatny program GitHub CLI.\nPo zainstalowaniu zaloguj się w nim, a zmiany pojawią się same.", "Otwórz stronę programu", () => open("https://cli.github.com/")],
  signedOut: ["GitHub CLI nie jest zalogowany.\nLogowanie otworzy się w osobnym oknie i w przeglądarce.", "Zaloguj się", () => invoke("github_sign_in").catch(showTrouble)],
  offline: ["Brak połączenia z GitHubem. Spróbuję znowu za chwilę.", "Spróbuj teraz", refresh],
};
const about = (trouble) => TROUBLES[trouble.kind] ?? [trouble.message, "Spróbuj ponownie", refresh];

function showTrouble(trouble) {
  view.trouble = trouble;
  draw();
}

function showEmpty(text, button, action) {
  $("empty").hidden = !text;
  $("content").hidden = Boolean(text);
  $("note").textContent = text ?? "";
  $("fix").hidden = !button;
  $("fix").textContent = button ?? "";
  $("fix").onclick = action ?? null;
}

/* ---- wiersze ---- */

function row(className, action) {
  const button = el("button", `row ${className}`);
  button.addEventListener("click", action);
  return button;
}

function repoName(name, whole) {
  const title = el("b", "");
  if (whole) title.append(el("span", "own", { textContent: `${ownerOf(name)}/` }));
  title.append(shortName(name));
  return title;
}

function changeRow(change) {
  const node = row(marks.has(change.id) ? "new" : "", () => open(change.url));
  const body = el("span", "body");
  const place = inside ? [] : [owner === ALL ? change.repo : shortName(change.repo)];
  body.append(
    el("span", "", { textContent: change.title }),
    el("small", "", { textContent: [...place, what(change), change.who].filter(Boolean).join(" · ") }),
  );
  const when = new Date(change.when);
  node.append(
    el("span", `sign ${change.kind}`, { innerHTML: SIGNS[change.kind] }),
    body,
    el("time", "", { textContent: clock.format(when), title: when.toLocaleString("pl") }),
  );
  node.title = sentence(change);
  return node;
}

function changeRows(changes) {
  const nodes = [];
  let last = "";
  for (const change of changes) {
    const title = day(change.when);
    if (title !== last) nodes.push(el("h2", "", { textContent: title }));
    last = title;
    nodes.push(changeRow(change));
  }
  return nodes;
}

const LOCK = '<svg class="lock" viewBox="0 0 20 20" aria-label="Prywatne"><rect x="4.5" y="9" width="11" height="8" rx="2"/><path d="M7 9V6.5a3 3 0 0 1 6 0V9"/></svg>';

function repoRow(repo) {
  const node = row("", () => enter(repo.name));
  const changes = view.now.changes.filter((change) => change.repo === repo.name);
  const fresh = changes.filter((change) => marks.has(change.id)).length;
  const body = el("span", "body");
  const title = repoName(repo.name, owner === ALL);
  if (repo.private) title.insertAdjacentHTML("beforeend", LOCK);
  body.append(title, el("small", "", { textContent: repo.archived ? "Zarchiwizowane" : changes.length ? sentence(changes[0]) : repo.about || "Dawno bez zmian" }));
  node.title = [repo.name, repo.about].filter(Boolean).join("\n");
  node.append(el("span", `tests ${repo.ci ?? ""}`, { title: TESTS[repo.ci] ?? "Bez testów" }), body);
  if (fresh) node.append(el("span", "count", { textContent: fresh, title: count(fresh, "nowa zmiana", "nowe zmiany", "nowych zmian") }));
  if (repo.open) node.append(el("span", "chip", { textContent: `${repo.open} PR`, title: `Czeka ${count(repo.open, "prośba", "prośby", "próśb")} o scalenie` }));
  node.append(el("time", "", { textContent: ago(repo.pushed), title: `Ostatnio wysłane ${new Date(repo.pushed).toLocaleString("pl")}` }));
  return node;
}

function pullRow(pull) {
  const node = row("", () => open(pull.url));
  const body = el("span", "body");
  body.append(
    el("span", "", { textContent: pull.title }),
    el("small", "", { textContent: [`#${pull.number}`, pull.who, ago(pull.when)].filter(Boolean).join(" · ") }),
  );
  node.append(el("span", "sign opened", { innerHTML: SIGNS.opened }), body);
  if (pull.draft) node.append(el("span", "chip", { textContent: "szkic" }));
  if (pull.approved !== null) node.append(el("span", `chip ${pull.approved ? "good" : "bad"}`, { textContent: pull.approved ? "zaakceptowany" : "do poprawy" }));
  if (pull.ci) node.append(el("span", `tests ${pull.ci}`, { title: TESTS[pull.ci] }));
  node.title = pull.title;
  return node;
}

/* ---- widoki ---- */

function drawOwners() {
  const { owners, changes } = view.now;
  const fresh = (login) => changes.filter((change) => marks.has(change.id) && (login === ALL || ownerOf(change.repo) === login)).length;
  const button = (login, name, picture) => {
    const node = el("button", "", { title: login || name });
    node.ariaCurrent = String(login === owner);
    node.append(picture, el("span", "name", { textContent: name }));
    if (fresh(login)) node.append(el("span", "count", { textContent: fresh(login) }));
    node.addEventListener("click", () => {
      owner = login;
      leave();
    });
    return node;
  };
  const everything = el("span", "face", { innerHTML: GITHUB });
  $("owners").replaceChildren(
    button(ALL, "Wszystko", everything),
    ...owners.map(({ login, name, avatar }) => {
      if (!faces.has(login)) faces.set(login, face(login, avatar));
      return button(login, name, faces.get(login));
    }),
  );
}

function drawHeader() {
  const { me, owners, repos } = view.now;
  const repo = inside && repos.find((each) => each.name === inside.name);
  const account = owners.find((each) => each.login === owner);
  const own = repos.filter((each) => owner === ALL || each.owner === owner);
  $("back").hidden = !inside;
  $("title").textContent = inside ? shortName(inside.name) : account?.name ?? "Wszystko";
  const state = inside?.near?.ci ?? repo?.ci;
  $("about").textContent = inside
    ? [ownerOf(inside.name), inside.near?.branch, TESTS[state], repo?.about].filter(Boolean).join(" · ")
    : [account ? account.login : `Konto ${me.login}`, count(own.length, "repozytorium", "repozytoria", "repozytoriów")].join(" · ");
  $("about").title = repo?.about ?? "";
  $("visit").onclick = () => open(repo?.url ?? `https://github.com/${encodeURIComponent(account?.login ?? me.login)}`);
  for (const button of $("tabs").children) button.ariaSelected = String(button.dataset.tab === tab);
  $("search").placeholder = inside ? "Szukaj w tym repozytorium" : tab === "changes" ? "Szukaj w zmianach" : "Szukaj repozytorium";
}

function drawInside(wanted) {
  const { near, trouble } = inside;
  const known = view.now.changes.filter((change) => change.repo === inside.name && change.kind !== "opened");
  const fits = (change) => matches(`${sentence(change)} ${change.who}`, wanted);
  const nodes = [];
  if (trouble) nodes.push(el("p", "wrong", { textContent: about(trouble)[0] }));
  const pulls = near?.pulls.filter((pull) => matches(`#${pull.number} ${pull.title} ${pull.who}`, wanted)) ?? [];
  if (pulls.length) nodes.push(el("h2", "", { textContent: `Czeka na scalenie: ${near.pulls.length === 25 ? "25 najnowszych" : pulls.length}` }), ...pulls.map(pullRow));
  nodes.push(...changeRows((near?.changes ?? known).filter(fits)));
  if (!near && !trouble) nodes.push(...Array.from({ length: known.length ? 1 : 5 }, () => el("div", "wait")));
  return nodes;
}

function draw() {
  const { now, trouble } = view;
  document.body.classList.toggle("inside", Boolean(inside));
  $("tools").hidden = $("owners").hidden = !now;
  for (const id of ["visit", "refresh"]) $(id).hidden = !now;
  $("trouble").hidden = !(now && trouble);
  if (!now) {
    $("title").textContent = "GitHub";
    $("about").textContent = "";
    $("back").hidden = true;
    if (trouble) return showEmpty(...about(trouble));
    showEmpty();
    return $("content").replaceChildren(...Array.from({ length: 8 }, () => el("div", "wait")));
  }
  if (trouble) {
    const [text, button, action] = about(trouble);
    $("trouble-text").textContent = text.replace("\n", " ");
    $("trouble-fix").textContent = button;
    $("trouble-fix").onclick = action;
  }
  drawOwners();
  drawHeader();
  drawContent();
}

function drawContent() {
  const { now } = view;
  if (!now) return;
  const wanted = words();
  let nodes;
  if (inside) {
    nodes = drawInside(wanted);
  } else if (tab === "changes") {
    const mine = now.changes.filter((change) => owner === ALL || ownerOf(change.repo) === owner);
    nodes = changeRows(mine.filter((change) => matches(`${change.repo} ${sentence(change)} ${change.who}`, wanted)));
  } else {
    const mine = now.repos.filter((repo) => owner === ALL || repo.owner === owner);
    nodes = mine.filter((repo) => matches(`${repo.name} ${repo.about}`, wanted)).map(repoRow);
  }
  $("content").replaceChildren(...nodes);
  if (nodes.length) showEmpty();
  else showEmpty(wanted.length ? "Nic nie pasuje do szukanych słów." : "Nic tu ostatnio nie weszło.");
}

/* ---- ruch ---- */

function leave() {
  inside = null;
  moved();
}

/** Inne miejsce w okienku. Kliknięty przycisk zniknął przy przerysowaniu, więc pisanie trafia do szukania. */
function moved() {
  $("search").value = "";
  draw();
  $("content").scrollTop = 0;
  $("search").focus();
}

async function enter(name) {
  const place = (inside = { name, near: null, trouble: null });
  moved();
  await look(place);
}

/** Pytanie o jedno repozytorium trwa około sekundy, a człowiek mógł już przejść gdzie indziej. */
async function look(place) {
  try {
    place.near = await invoke("github_repo", { name: place.name });
    place.trouble = null;
  } catch (trouble) {
    place.trouble = trouble;
  }
  if (inside === place) draw();
}

function refresh() {
  document.body.classList.add("busy");
  clearTimeout(waiting);
  waiting = setTimeout(() => document.body.classList.remove("busy"), 35_000); // gdyby odpowiedź nie przyszła
  invoke("github_refresh");
  if (inside) look(inside);
}

function show(next) {
  const text = JSON.stringify([next.now, next.trouble]);
  for (const id of next.unread) marks.add(id);
  if (next.unread.length) invoke("github_seen");
  view = next;
  if (text === drawn && !next.unread.length) return; // przerysowanie tego samego gubiłoby zaznaczenie
  drawn = text;
  const at = $("content").scrollTop;
  draw();
  $("content").scrollTop = at;
  const here = ({ id, repo }) => repo === inside?.name && next.unread.includes(id);
  if (next.now?.changes.some(here)) look(inside);
}

for (const button of $("tabs").children) {
  button.addEventListener("click", () => {
    tab = button.dataset.tab;
    draw();
    $("content").scrollTop = 0;
  });
}
$("search").addEventListener("input", drawContent);
$("back").addEventListener("click", leave);
$("refresh").addEventListener("click", refresh);
addEventListener("keydown", ({ key }) => {
  if (key !== "Escape") return;
  if (inside) leave();
  else invoke("close_popup");
});

draw();
await listen("github", ({ payload }) => {
  document.body.classList.remove("busy");
  show(payload);
});
onOpen(async () => {
  // Okienko staje nad prostokątem na pasku, więc tapeta za szkłem przesuwa się razem z nim.
  invoke("popup_left").then((left) => document.body.style.setProperty("--at-x", `${-left - 8}px`));
  marks = new Set();
  drawn = "";
  [owner, tab, inside] = [ALL, "changes", null];
  $("search").value = "";
  $("content").scrollTop = 0;
  show(await invoke("github_state"));
  $("search").focus();
});
