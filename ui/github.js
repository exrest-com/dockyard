import { caption, choices, isList, placeOf, row, start, tabOf, TABS, view as page } from "./browse.js";
import { ago, count, day, face, GITHUB, sentence, SIGNS, TESTS, what } from "./changes.js";
import { el, invoke, label, listen, onOpen } from "./common.js";

const $ = (id) => document.getElementById(id);
const big = label === "github-window"; // ta sama strona w zwykłym, dużym oknie
const ours = { target: { kind: "AnyLabel", label } }; // zdarzenia tylko dla tego okna
const ALL = ""; // wszystkie konta naraz
const clock = new Intl.DateTimeFormat("pl", { hour: "2-digit", minute: "2-digit" });

let view = { now: null, trouble: null, unread: [] };
let owner = ALL;
let tab = "changes";
// Droga od listy do tego, na co patrzymy; pusta to lista główna. Miejsce: { look, data, trouble, part, at, nodes, pictures }.
let trail = [];
let homeAt = 0; // dokąd była przewinięta lista główna
const kept = new Map(); // co już przeczytano, dopóki okienko jest otwarte
let marks = new Set(); // co jest nowe od ostatniego zajrzenia; zostaje oznaczone do zamknięcia okienka
let drawn = "";
let waiting = 0; // jak długo jeszcze czekać na odświeżenie
const faces = new Map(); // obrazki kont zostają, żeby przy przerysowaniu nie mignęły literą

const ownerOf = (repo) => repo.split("/")[0];
const shortName = (repo) => repo.slice(repo.indexOf("/") + 1);
const words = () => $("search").value.toLowerCase().split(/\s+/).filter(Boolean);
const matches = (text, wanted) => wanted.every((word) => text.toLowerCase().includes(word));
const open = (url) => invoke("github_open", { url }).catch((reason) => console.error(reason));
const here = () => trail.at(-1) ?? null;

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

function repoName(name, whole) {
  const title = el("b", "");
  if (whole) title.append(el("span", "own", { textContent: `${ownerOf(name)}/` }));
  title.append(shortName(name));
  return title;
}

function changeRow(change) {
  const node = row(marks.has(change.id) ? "new" : "", () => go(placeOf(change)));
  const body = el("span", "body");
  const place = here() ? [] : [owner === ALL ? change.repo : shortName(change.repo)];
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
  const node = row("", () => go(start("changes", repo.name)));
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
  const node = row("", () => go({ what: "pull", repo: here().look.repo, number: pull.number }));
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
      leave(true);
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
  const place = here();
  const repo = place && repos.find((each) => each.name === place.look.repo);
  const account = owners.find((each) => each.login === owner);
  const own = repos.filter((each) => owner === ALL || each.owner === owner);
  $("back").hidden = !place;
  $("tabs").hidden = Boolean(place);
  if (place) {
    const { look, data } = place;
    const [title, about] = caption(look, data) ?? [shortName(look.repo), join(ownerOf(look.repo), data?.branch, TESTS[repo?.ci], repo?.about)];
    $("title").textContent = title;
    $("about").textContent = caption(look, data) ? join(look.repo, about) : about;
  } else {
    $("title").textContent = account?.name ?? "Wszystko";
    $("about").textContent = join(account ? account.login : `Konto ${me.login}`, count(own.length, "repozytorium", "repozytoria", "repozytoriów"));
  }
  $("title").title = $("title").textContent;
  document.title = place ? `${$("title").textContent} – GitHub` : "GitHub"; // nazwa dużego okna na pasku
  $("about").title = $("about").textContent;
  $("visit").onclick = () => open(address(place, repo) ?? `https://github.com/${encodeURIComponent(account?.login ?? me.login)}`);
  for (const button of $("tabs").children) button.ariaSelected = String(button.dataset.tab === tab);
  drawTools(place);
}

const join = (...parts) => parts.filter(Boolean).join(" · ");
const PAGES = { changes: "", files: "", pulls: "/pulls", issues: "/issues", commits: "/commits", runs: "/actions", releases: "/releases" };

/** To samo miejsce na stronie GitHuba. */
function address(place, repo) {
  if (!place) return null;
  const { look, data } = place;
  return data?.url ?? look.url ?? `${repo?.url ?? `https://github.com/${look.repo}`}${PAGES[look.what] ?? ""}`;
}

/** Zakładki repozytorium, wybór nad listą, gałąź i szukanie. */
function drawTools(place) {
  const look = place?.look;
  $("sections").hidden = !place;
  if (place) $("sections").replaceChildren(...Object.entries(TABS).map(([key, name]) => tabButton(name, key === tabOf(look), () => go(start(key, look.repo), true))));
  const options = place && choices(look, place.data);
  $("choice").hidden = !options;
  if (options) {
    const now = look.what === "pull" ? place.part ?? "talk" : look.state;
    $("choice").replaceChildren(...Object.entries(options).map(([key, name]) => tabButton(name, key === now, () => {
      if (look.what !== "pull") return go({ ...look, state: key }, true);
      place.part = key;
      draw();
      $("content").scrollTop = 0;
    })));
  }
  const branches = look?.what === "files" ? place.data?.branches ?? [] : [];
  $("branch").hidden = branches.length < 2;
  if (branches.length > 1) {
    const all = branches.includes(place.data.branch) ? branches : [place.data.branch, ...branches];
    $("branch").replaceChildren(...all.map((name) => el("option", "", { value: name, textContent: /^[0-9a-f]{40}$/.test(name) ? `commit ${name.slice(0, 7)}` : name, selected: name === place.data.branch })));
  }
  const listed = !place || look.what === "changes" || (isList(look) && (look.what !== "files" || !place.data || place.data.folder));
  $("search").hidden = !listed;
  $("search").placeholder = !place ? (tab === "changes" ? "Szukaj w zmianach" : "Szukaj repozytorium") : "Szukaj na liście";
}

function tabButton(name, on, action) {
  const button = el("button", "", { textContent: name, ariaSelected: String(on) });
  button.setAttribute("role", "tab");
  button.addEventListener("click", action);
  return button;
}

/** Ostatnie zmiany w repozytorium i to, co czeka na scalenie. */
function drawChanges({ look, data }, wanted) {
  const known = view.now.changes.filter((change) => change.repo === look.repo && change.kind !== "opened");
  const fits = (change) => matches(`${sentence(change)} ${change.who}`, wanted);
  const nodes = [];
  const pulls = data?.pulls.filter((pull) => matches(`#${pull.number} ${pull.title} ${pull.who}`, wanted)) ?? [];
  if (pulls.length) nodes.push(el("h2", "", { textContent: `Czeka na scalenie: ${data.pulls.length === 25 ? "25 najnowszych" : pulls.length}` }), ...pulls.map(pullRow));
  nodes.push(...changeRows((data?.changes ?? known).filter(fits)));
  return nodes;
}

function drawInside(place, wanted) {
  const { look, data, trouble } = place;
  const nodes = trouble ? [el("p", "wrong", { textContent: about(trouble)[0] })] : [];
  if (look.what === "changes") nodes.push(...drawChanges(place, wanted));
  else if (data) nodes.push(...page(look, data, toolsFor(place, wanted)));
  if (!data && !trouble) nodes.push(...Array.from({ length: nodes.length ? 1 : 6 }, () => el("div", "wait")));
  return nodes;
}

/** Obrazek z repozytorium to osobne pytanie do GitHuba. W długiej rozmowie bywają ich setki. */
const PICTURES = 24;
const AT_ONCE = 3;
let loading = 0;
const queue = [];

/** Robi najwyżej kilka rzeczy naraz; reszta czeka na swoją kolej. */
async function inTurn(load) {
  if (loading === AT_ONCE) await new Promise((next) => queue.push(next));
  else loading += 1;
  try {
    return await load();
  } finally {
    if (queue.length) queue.shift()(); // miejsce przechodzi na następnego
    else loading -= 1;
  }
}

const named = ({ id, sha, number, tag }) => id ?? sha ?? number ?? tag;

function toolsFor(place, wanted) {
  const { repo } = place.look;
  const read = (path, branch) => ask({ what: "files", repo, branch, path });
  return {
    repo,
    part: place.part,
    go,
    open,
    read,
    picture: (path, branch) => {
      const key = JSON.stringify([path, branch]);
      place.pictures ??= new Map();
      if (!place.pictures.has(key)) {
        if (place.pictures.size === PICTURES) return Promise.resolve(null);
        const load = () => (trail.includes(place) ? invoke("github_look", { look: { what: "files", repo, branch, path } }) : null);
        place.pictures.set(key, inTurn(load).then((file) => file?.image ?? null));
      }
      return place.pictures.get(key);
    },
    fits: (text) => matches(text, wanted),
    more: async () => {
      const { data, look } = place;
      const next = await invoke("github_look", { look: { ...look, after: data.next } });
      // Gdy w międzyczasie coś doszło, koniec poprzedniej strony wraca na początku następnej.
      const known = new Set(data.items.map(named));
      const items = [...data.items, ...next.items.filter((item) => !known.has(named(item)))];
      [place.data, place.trouble, place.nodes] = [{ ...next, items }, null, null];
      keep(JSON.stringify(look), { data: place.data, at: Date.now() });
      if (here() === place) redraw();
    },
  };
}

function draw() {
  const { now, trouble } = view;
  document.body.classList.toggle("inside", Boolean(here()));
  $("tools").hidden = $("owners").hidden = !now;
  for (const id of ["visit", "refresh"]) $(id).hidden = !now;
  $("enlarge").hidden = !now || big;
  drawTrouble();
  if (!now) {
    $("title").textContent = "GitHub";
    $("about").textContent = "";
    $("back").hidden = true;
    if (trouble) return showEmpty(...about(trouble));
    showEmpty();
    return $("content").replaceChildren(...Array.from({ length: 8 }, () => el("div", "wait")));
  }
  drawOwners();
  drawHeader();
  drawContent();
}

/** Kłopot nad danymi, które już są. */
function drawTrouble() {
  const { now, trouble } = view;
  $("trouble").hidden = !(now && trouble);
  if (!now || !trouble) return;
  const [text, button, action] = about(trouble);
  $("trouble-text").textContent = text.replace("\n", " ");
  $("trouble-fix").textContent = button;
  $("trouble-fix").onclick = action;
}

function drawContent() {
  const { now } = view;
  if (!now) return;
  const wanted = words();
  let nodes;
  if (here()) {
    nodes = here().nodes ?? drawInside(here(), wanted);
    here().nodes = null;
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

/** Dane młodsze niż tyle są dość świeże, żeby nie pytać drugi raz. */
const FRESH = 60_000;

/** Odpowiedzi bywają duże, więc najdawniejsze wypadają. */
const KEPT = 40;

function keep(key, answer) {
  kept.delete(key); // nowa odpowiedź idzie na koniec
  kept.set(key, answer);
  if (kept.size > KEPT) kept.delete(kept.keys().next().value);
}

/** Pytanie do GitHuba trwa około sekundy, więc odpowiedzi pamiętamy do zamknięcia okienka. */
async function ask(look, again = false) {
  const key = JSON.stringify(look);
  const old = kept.get(key);
  if (old?.data && !again && Date.now() - old.at < FRESH) return old.data;
  if (old?.asked) return old.asked;
  const asked = look.what === "changes" ? invoke("github_repo", { name: look.repo }) : invoke("github_look", { look });
  keep(key, { ...old, asked });
  try {
    const data = await asked;
    keep(key, { data, at: Date.now() });
    return data;
  } catch (trouble) {
    kept.delete(key);
    throw trouble;
  }
}

/** Człowiek mógł już przejść gdzie indziej, zanim przyszła odpowiedź. */
async function look(place, again) {
  try {
    const data = await ask(place.look, again);
    if (data === place.data && !place.trouble) return;
    [place.data, place.trouble] = [data, null];
  } catch (trouble) {
    place.trouble = trouble;
  }
  place.nodes = null;
  if (here() === place) redraw();
}

/** Przechodzi w głąb; `instead` zamienia to, na co patrzymy, bo to tylko inna zakładka albo filtr. */
function go(next, instead = false) {
  const now = here();
  // Po powrocie pole szukania jest puste, więc miejsce na przefiltrowanej liście nic już nie znaczy.
  const at = words().length ? 0 : $("content").scrollTop;
  if (now) {
    now.at = at;
    // Rozwinięte pliki, README i wczytane obrazki czekają na powrót. Zmiany odświeżają się same.
    if (now.look.what !== "changes" && !words().length) now.nodes = [...$("content").childNodes];
  } else homeAt = at;
  const place = { look: next, data: kept.get(JSON.stringify(next))?.data ?? null, trouble: null, at: 0 };
  trail = instead ? [...trail.slice(0, -1), place] : [...trail, place];
  moved();
  look(place);
}

function leave(home = false) {
  trail = home === true ? [] : trail.slice(0, -1);
  const place = here();
  moved(place ? place.at : home === true ? 0 : homeAt);
  // Reszta zostaje taka, jaka była: nowa odpowiedź ucięłaby wczytaną listę. Świeże dane daje „Odśwież”.
  if (place && (!place.data || place.look.what === "changes")) look(place);
}

/** Inne miejsce w okienku. Kliknięty przycisk zniknął przy przerysowaniu, więc pisanie trafia do szukania. */
function moved(at = 0) {
  $("search").value = "";
  draw();
  $("content").scrollTop = at;
  ($("search").hidden ? $("content") : $("search")).focus();
}

function redraw() {
  const at = $("content").scrollTop;
  draw();
  $("content").scrollTop = at;
}

function refresh() {
  document.body.classList.add("busy");
  clearTimeout(waiting);
  waiting = setTimeout(() => document.body.classList.remove("busy"), 35_000); // gdyby odpowiedź nie przyszła
  invoke("github_refresh");
  if (here()) look(here(), true);
}

function show(next) {
  const text = JSON.stringify([next.now, next.trouble]);
  const fresh = next.unread.filter((id) => !marks.has(id));
  for (const id of fresh) marks.add(id);
  view = next;
  seen();
  if (text === drawn && !fresh.length) return; // przerysowanie tego samego gubiłoby zaznaczenie
  drawn = text;
  const place = here();
  if (!place || place.look.what === "changes" || !next.now) return redraw(), freshen(fresh);
  // Tego, co człowiek właśnie czyta, nie ruszamy: zwinęłyby się pliki i zniknęło zaznaczenie.
  drawTrouble();
  drawOwners();
}

/** Coś weszło do repozytorium, na które człowiek patrzy. */
function freshen(fresh) {
  const place = here();
  const mine = ({ id, repo }) => repo === place?.look.repo && fresh.includes(id);
  if (place && view.now?.changes.some(mine)) look(place, true);
}

/** Duże okno może stać pod innymi. Dopóki człowiek do niego nie zajrzy, licznik na pasku zostaje. */
function seen() {
  if (view.unread.length && (!big || document.hasFocus())) invoke("github_seen");
}

for (const button of $("tabs").children) {
  button.addEventListener("click", () => {
    tab = button.dataset.tab;
    draw();
    $("content").scrollTop = 0;
  });
}
$("search").addEventListener("input", drawContent);
$("branch").addEventListener("change", ({ target }) => go({ ...here().look, branch: target.value, path: "" }, true));
$("back").addEventListener("click", () => leave());
$("refresh").addEventListener("click", refresh);
addEventListener("keydown", ({ key }) => {
  if (key !== "Escape") return;
  if (here()) leave();
  else if (!big) invoke("close_popup");
});
// Odświeżamy dane, a nie stronę, która zgubiłaby miejsce.
addEventListener("keydown", (event) => {
  const { key, ctrlKey, altKey } = event;
  if (key === "F5" || (ctrlKey && key.toLowerCase() === "r")) refresh();
  else if (altKey && key === "ArrowLeft") here() && leave();
  else return;
  event.preventDefault();
});
$("enlarge").addEventListener("click", () => {
  const steps = trail.map(({ look, part }) => ({ look, part }));
  if (here()) steps.at(-1).data = here().data; // już przeczytane, więc duże okno nie musi pytać drugi raz
  invoke("github_window", { place: { owner, tab, trail: steps, marks: [...marks], wanted: $("search").value, at: $("content").scrollTop } }).catch((reason) => console.error(reason));
});
addEventListener("mouseup", ({ button }) => button === 3 && here() && leave()); // „wstecz” na myszy

draw();
await listen("github", ({ payload }) => {
  document.body.classList.remove("busy");
  show(payload);
}, ours);
/** Zamknięte okienko niczego nie trzyma w pamięci. Sprzątamy, gdy już znikło. */
let closing = 0;
await listen("close", () => {
  closing = setTimeout(() => {
    trail = [];
    kept.clear();
    $("content").replaceChildren();
  }, 500);
}, ours);

/** Okienko zaczyna zawsze od listy głównej. */
async function begin() {
  clearTimeout(closing);
  // Okienko staje nad prostokątem na pasku, więc tapeta za szkłem przesuwa się razem z nim.
  invoke("popup_left").then((left) => document.body.style.setProperty("--at-x", `${-left - 8}px`));
  marks = new Set();
  drawn = "";
  [owner, tab, trail] = [ALL, "changes", []];
  kept.clear();
  $("search").value = "";
  $("content").scrollTop = 0;
  show(await invoke("github_state"));
  $("search").focus();
}

/** Duże okno zaczyna tam, gdzie człowiek był w okienku. */
async function settle() {
  const place = await invoke("github_place");
  if (place) {
    [owner, tab, homeAt] = [place.owner, place.tab, 0];
    trail = place.trail.map(({ look, part, data }) => ({ look, part, data: data ?? null, trouble: null, at: 0 }));
    if (here()?.data) keep(JSON.stringify(here().look), { data: here().data, at: Date.now() });
    marks = new Set(place.marks);
  }
  if (!drawn) show(await invoke("github_state"));
  moved();
  if (!place) return;
  $("search").value = place.wanted;
  if (place.wanted) drawContent();
  $("content").scrollTop = place.at;
  if (here()) look(here());
}

/** Belka tytułu należy tu do strony, więc jej przyciski też. */
async function frame() {
  const full = await invoke("github_maximized");
  document.body.classList.toggle("full", full);
  const button = document.querySelector('[data-button="maximize"]');
  button.title = button.ariaLabel = full ? "Przywróć rozmiar" : "Powiększ na cały ekran";
}

if (big) {
  document.documentElement.classList.add("window");
  $("frame").hidden = false;
  for (const button of $("frame").children) button.addEventListener("click", () => invoke("github_button", { button: button.dataset.button }));
  // Okno powiększa też dwuklik, przyciągnięcie do krawędzi i klawisze Windows; wszystkie zmieniają rozmiar.
  let settled = 0;
  addEventListener("resize", () => {
    clearTimeout(settled);
    settled = setTimeout(frame, 80);
  });
  frame();
  addEventListener("focus", seen);
  addEventListener("blur", () => (marks = new Set())); // to już człowiek widział
  await listen("github-place", settle, ours);
  settle();
} else onOpen(begin);
