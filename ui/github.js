import { locale, t } from "./words.js";
import { caption, choices, isList, placeOf, row, start, tabOf, TABS, view as page } from "./browse.js";
import { ago, count, day, face, GITHUB, sentence, SIGNS, TESTS, what } from "./changes.js";
import { choice } from "./choice.js";
import { el, invoke, label, listen, onOpen } from "./common.js";
import { closeAccounts, drawAccount, showSigning, signIn } from "./github-account.js";
import { makeOrder } from "./github-order.js";
import { makeOwners } from "./github-owners.js";

const $ = (id) => document.getElementById(id);
const big = label === "github-window"; // ta sama strona w zwykłym, dużym oknie
const ours = { target: { kind: "AnyLabel", label } }; // zdarzenia tylko dla tego okna
const ALL = ""; // wszystkie konta naraz
const clock = new Intl.DateTimeFormat(locale, { hour: "2-digit", minute: "2-digit" });
const branch = choice({ label: t("Gałąź", "Branch"), onpick: (name) => go({ ...here().look, branch: name, path: "" }, true) });
Object.assign(branch, { id: "branch", title: t("Gałąź", "Branch"), hidden: true });
$("search").before(branch);

let view = { now: null, trouble: null, unread: [], added: [], order: [], folded: [], pins: null };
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
/** Organizacje z listy obok i te dodane ręcznie; dodanej nie ma wśród zmian, więc pytamy o nią osobno. */
const own = (login) => view.now?.owners.some((each) => each.login === login);
const isAdded = (login) => login !== ALL && !own(login);
const extra = () => (view.added ?? []).filter(({ login }) => !own(login));
/** Odpowiedź w tle dotyczy listy głównej i tego, co po lewej, więc wnętrza repozytorium nie rusza. */
const more = makeOwners(() => view.now && (here() ? drawOwners() : redraw()));

/* ---- kłopoty ---- */

const TROUBLES = {
  missing: [t("Do czytania zmian potrzebny jest bezpłatny program GitHub CLI.\nPo zainstalowaniu zaloguj się w nim, a zmiany pojawią się same.", "Reading changes needs GitHub CLI, a free program.\nInstall it and sign in, and the changes will appear by themselves."), t("Otwórz stronę programu", "Open its website"), () => open("https://cli.github.com/")],
  signedOut: [t("GitHub CLI nie jest zalogowany.\nPokażemy kod, który przepiszesz na stronie GitHuba.", "GitHub CLI is not signed in.\nWe will show a code for you to type on the GitHub website."), t("Zaloguj się", "Sign in"), signIn],
  offline: [t("Brak połączenia z GitHubem. Spróbuję znowu za chwilę.", "No connection to GitHub. Trying again in a moment."), t("Spróbuj teraz", "Try now"), refresh],
};
const about = (trouble) => TROUBLES[trouble.kind] ?? [trouble.message, t("Spróbuj ponownie", "Try again"), refresh];

function showTrouble(trouble) {
  view.trouble = trouble;
  drawn = ""; // po odświeżeniu ma zniknąć, choćby dane były te same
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
    el("time", "", { textContent: clock.format(when), title: when.toLocaleString(locale) }),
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

const LOCK = `<svg class="lock" viewBox="0 0 20 20" aria-label="${t("Prywatne", "Private")}"><rect x="4.5" y="9" width="11" height="8" rx="2"/><path d="M7 9V6.5a3 3 0 0 1 6 0V9"/></svg>`;

function repoRow(repo) {
  const node = row("", () => go(start("changes", repo.name)));
  node.dataset.repo = repo.name;
  const changes = view.now.changes.filter((change) => change.repo === repo.name);
  const fresh = changes.filter((change) => marks.has(change.id)).length;
  const body = el("span", "body");
  const title = repoName(repo.name, owner === ALL);
  if (repo.private) title.insertAdjacentHTML("beforeend", LOCK);
  body.append(title, el("small", "", { textContent: repo.archived ? t("Zarchiwizowane", "Archived") : changes.length ? sentence(changes[0]) : repo.about || t("Dawno bez zmian", "No changes for a long time") }));
  node.title = [repo.name, repo.about].filter(Boolean).join("\n");
  node.append(el("span", `tests ${repo.ci ?? ""}`, { title: TESTS[repo.ci] ?? t("Bez testów", "No checks") }), body);
  if (fresh) node.append(el("span", "count", { textContent: fresh, title: count(fresh, "nowa zmiana", "nowe zmiany", "nowych zmian", ["new change", "new changes"]) }));
  if (repo.open) node.append(el("span", "chip", { textContent: `${repo.open} PR`, title: t(`Czeka ${count(repo.open, "prośba", "prośby", "próśb")} o scalenie`, `${count(repo.open, "", "", "", ["pull request", "pull requests"])} waiting`) }));
  node.append(el("time", "", { textContent: ago(repo.pushed), title: `${t("Ostatnio wysłane", "Last pushed")} ${new Date(repo.pushed).toLocaleString(locale)}` }));
  const line = el("div", "line");
  line.append(node, pinButton(repo));
  return line;
}

const PIN = '<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M7.4 3.5h5.2M8.2 3.5v4.3l-2.4 3.5h8.4l-2.4-3.5V3.5M10 11.3v5.2"/></svg>';

function pinButton(repo) {
  const on = more.pinned(owner).some(({ name }) => name === repo.name);
  const button = el("button", "round pin", { innerHTML: PIN, title: on ? t("Odepnij", "Unpin") : t("Przypnij", "Pin"), ariaPressed: String(on) });
  button.ariaLabel = `${button.title}: ${repo.name}`;
  button.dataset.repo = repo.name;
  button.disabled = !on && !more.canPin(repo, owner);
  button.addEventListener("click", () => more.pin(repo, !on, owner).catch(showTrouble));
  return button;
}

function pullRow(pull) {
  const node = row("", () => go({ what: "pull", repo: here().look.repo, number: pull.number }));
  const body = el("span", "body");
  body.append(
    el("span", "", { textContent: pull.title }),
    el("small", "", { textContent: [`#${pull.number}`, pull.who, ago(pull.when)].filter(Boolean).join(" · ") }),
  );
  node.append(el("span", "sign opened", { innerHTML: SIGNS.opened }), body);
  if (pull.draft) node.append(el("span", "chip", { textContent: t("szkic", "draft") }));
  if (pull.approved !== null) node.append(el("span", `chip ${pull.approved ? "good" : "bad"}`, { textContent: pull.approved ? t("zaakceptowany", "approved") : t("do poprawy", "needs changes") }));
  if (pull.ci) node.append(el("span", `tests ${pull.ci}`, { title: TESTS[pull.ci] }));
  node.title = pull.title;
  return node;
}

/* ---- widoki ---- */

const SIDE_FRESH = 10 * 60_000; // przypięte zmieniają się rzadko, a pytanie to kolejne pół sekundy pracy GitHuba
const SHOWN = 6; // tyle przypiętych stoi pod organizacją; reszta jest w zakładce

/** Organizacje w kolejności ustawionej przez człowieka, a nieustawione na końcu. */
function everyone() {
  const place = ({ login }) => ((at) => (at < 0 ? Infinity : at))((view.order ?? []).indexOf(login));
  const all = [...view.now.owners, ...extra()];
  return all.map((account, at) => [place(account), at, account]).sort((a, b) => (a[0] === b[0] ? a[1] - b[1] : a[0] - b[0])).map(([, , account]) => account);
}

const order = makeOrder($("owners"), [".nail", ".owner"], (node, siblings) => {
  if (!node) return drawOwners(); // odłożone na miejsce, a w trakcie mogło przyjść coś nowego
  if (node.matches(".owner")) return arrange(siblings.map(({ dataset }) => dataset.login));
  more.arrange(node.closest(".owner").dataset.login, siblings.map(({ dataset }) => dataset.repo)).catch(showTrouble);
});

async function arrange(owners) {
  const before = view.order;
  view.order = owners;
  drawOwners();
  try {
    await invoke("github_arrange", { owners });
  } catch (trouble) {
    view.order = before;
    showTrouble(trouble);
  }
}

async function fold(login, on) {
  const before = view.folded ?? [];
  view.folded = on ? [...before, login] : before.filter((each) => each !== login);
  drawOwners();
  try {
    await invoke("github_fold", { login, on });
  } catch (trouble) {
    view.folded = before;
    showTrouble(trouble);
  }
}

/** Drugi, mały przycisk w wierszu organizacji. */
function small(className, icon, title, name, action) {
  const button = el("button", `round ${className}`, { innerHTML: icon, title, ariaLabel: `${title}: ${name}` });
  button.dataset.key = `${className} ${name}`;
  button.addEventListener("click", action);
  return button;
}

function drawOwners() {
  if (order.busy()) return; // to, co człowiek trzyma, nie może mu zniknąć spod ręki
  const { changes } = view.now;
  const fresh = (fits) => changes.filter((change) => marks.has(change.id) && fits(change.repo)).length;
  const badge = (number) => (number ? [el("span", "count", { textContent: number, title: count(number, "nowa zmiana", "nowe zmiany", "nowych zmian", ["new change", "new changes"]) })] : []);
  const inside = here()?.look.repo;
  more.pins.get("", SIDE_FRESH);
  const pinned = new Map(everyone().map(({ login }) => [login, more.pinned(login)]));
  const nailed = inside && [...pinned].some(([login, list]) => !view.folded?.includes(login) && list.slice(0, SHOWN).some(({ name }) => name === inside));

  const button = (login, name, picture, number) => {
    const node = el("button", "", { title: login ? `${login}\n${t("Przeciągnij, żeby przestawić", "Drag to move")}` : name });
    node.dataset.key = `owner ${login}`;
    node.ariaCurrent = String(login === owner && !nailed);
    node.append(picture, el("span", "name", { textContent: name }), ...badge(number));
    node.addEventListener("click", () => choose(login));
    return node;
  };
  const nail = (login, repo) => {
    const node = el("button", "nail", { title: [repo.name, TESTS[repo.ci]].filter(Boolean).join("\n") });
    Object.assign(node.dataset, { repo: repo.name, key: `nail ${login} ${repo.name}` });
    node.ariaCurrent = String(repo.name === inside);
    node.append(el("span", `tests ${repo.ci ?? ""}`), el("span", "name", { textContent: shortName(repo.name) }), ...badge(fresh((name) => name === repo.name)));
    node.addEventListener("click", () => jump(repo.name));
    return node;
  };
  const group = ({ login, name, avatar }) => {
    if (!faces.has(login)) faces.set(login, face(login, avatar));
    const list = pinned.get(login);
    const folded = view.folded?.includes(login);
    const line = el("div", "line");
    line.append(button(login, name, faces.get(login), fresh((repo) => ownerOf(repo) === login)));
    if (list.length) {
      const arrow = small("fold", FOLD, folded ? t("Pokaż przypięte", "Show pinned") : t("Zwiń przypięte", "Fold pinned"), name, () => fold(login, !folded));
      arrow.ariaExpanded = String(!folded);
      line.append(arrow);
    }
    if (isAdded(login)) line.append(small("drop", CROSS, t("Usuń z listy", "Remove from the list"), name, () => remove(login)));
    const node = el("div", "owner");
    node.dataset.login = login;
    node.append(line);
    if (list.length && !folded) {
      const nails = el("div", "nails");
      nails.append(...list.slice(0, SHOWN).map((repo) => nail(login, repo)));
      if (list.length > SHOWN) {
        const rest = el("button", "rest", { textContent: t(`Jeszcze ${list.length - SHOWN}`, `${list.length - SHOWN} more`) });
        rest.dataset.key = `rest ${login}`;
        rest.addEventListener("click", () => ((tab = "pinned"), choose(login)));
        nails.append(rest);
      }
      node.append(nails);
    }
    return node;
  };

  const [at, held] = [$("owners").scrollTop, $("owners").contains(document.activeElement) && document.activeElement.dataset.key];
  $("owners").replaceChildren(button(ALL, t("Wszystko", "Everything"), el("span", "face", { innerHTML: GITHUB }), fresh(() => true)), ...everyone().map(group), add);
  $("owners").scrollTop = at;
  if (held) [...$("owners").querySelectorAll("button")].find(({ dataset }) => dataset.key === held)?.focus({ preventScroll: true });
}

const FOLD = '<svg viewBox="0 0 20 20" aria-hidden="true"><path d="m6.5 8.5 3.5 3.5 3.5-3.5"/></svg>';
const CROSS = '<svg viewBox="0 0 20 20" aria-hidden="true"><path d="m6.5 6.5 7 7m0-7-7 7"/></svg>';

const add = el("button", "add", { title: t("Dodaj organizację albo osobę z GitHuba", "Add an organization or a person from GitHub") });
add.append(el("span", "face", { innerHTML: '<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M10 4.5v11M4.5 10h11"/></svg>' }), el("span", "name", { textContent: t("Dodaj organizację", "Add organization") }));
add.dataset.key = "add";
add.addEventListener("click", () => ($("adding").hidden ? startAdding() : stopAdding()));

function choose(login) {
  owner = login;
  if (isAdded(owner) && tab === "changes") tab = "repos";
  leave(true);
}

let adding = 0; // człowiek mógł w międzyczasie zrezygnować albo wpisać coś innego

function startAdding() {
  $("adding").hidden = false;
  $("adding-note").textContent = "";
  $("added-name").value = "";
  $("added-name").focus();
}

function stopAdding() {
  adding += 1;
  $("adding").hidden = true;
}

async function remove(login) {
  try {
    await invoke("github_remove_owner", { login });
  } catch (trouble) {
    return showTrouble(trouble);
  }
  view.added = view.added.filter((each) => each.login !== login);
  more.pins.again();
  if (owner === login) choose(ALL);
  else drawOwners();
}

$("adding").addEventListener("submit", async (event) => {
  event.preventDefault();
  const text = $("added-name").value.trim();
  if (!text) return stopAdding();
  const mine = ++adding;
  $("adding-note").textContent = t("Szukam…", "Searching…");
  try {
    const { account, repos } = await invoke("github_add_owner", { text });
    more.visits.set(account.login, { account, repos });
    if (!own(account.login) && !view.added.some(({ login }) => login === account.login)) view.added = [...view.added, account];
    more.pins.again();
    if (mine !== adding) return drawOwners();
    stopAdding();
    choose(account.login);
  } catch (reason) {
    if (mine === adding) $("adding-note").textContent = reason?.message ?? t("Brak połączenia z GitHubem.", "No connection to GitHub.");
  }
});

function drawHeader() {
  const { me, owners, repos } = view.now;
  const place = here();
  const repo = place && repos.find((each) => each.name === place.look.repo);
  const account = [...owners, ...extra()].find((each) => each.login === owner);
  const mine = reposOf(owner);
  $("back").hidden = !place;
  $("tabs").hidden = Boolean(place);
  if (place) {
    const { look, data } = place;
    const [title, about] = caption(look, data) ?? [shortName(look.repo), join(ownerOf(look.repo), data?.branch, TESTS[repo?.ci], repo?.about)];
    $("title").textContent = title;
    $("about").textContent = caption(look, data) ? join(look.repo, about) : about;
  } else {
    $("title").textContent = account?.name ?? t("Wszystko", "Everything");
    $("about").textContent = join(account ? account.login : t(`Konto ${me.login}`, `Account ${me.login}`), mine && count(mine.length, "repozytorium", "repozytoria", "repozytoriów", ["repository", "repositories"]));
  }
  $("title").title = $("title").textContent;
  document.title = place ? `${$("title").textContent} – GitHub` : "GitHub"; // nazwa dużego okna na pasku
  $("about").title = $("about").textContent;
  $("visit").onclick = () => open(address(place, repo) ?? `https://github.com/${encodeURIComponent(account?.login ?? me.login)}`);
  for (const button of $("tabs").children) button.ariaSelected = String(button.dataset.tab === tab);
  $("tabs").firstElementChild.hidden = isAdded(owner);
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
  branch.hidden = branches.length < 2;
  if (branches.length > 1) {
    const all = branches.includes(place.data.branch) ? branches : [place.data.branch, ...branches];
    branch.fill(all.map((name) => ({ value: name, name: /^[0-9a-f]{40}$/.test(name) ? `commit ${name.slice(0, 7)}` : name })));
    branch.value = place.data.branch;
  }
  const listed = !place || look.what === "changes" || (isList(look) && (look.what !== "files" || !place.data || place.data.folder));
  $("search").hidden = !listed;
  $("search").placeholder = !place ? (tab === "changes" ? t("Szukaj w zmianach", "Search changes") : t("Szukaj repozytorium", "Search repositories")) : t("Szukaj na liście", "Search the list");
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
  if (pulls.length) nodes.push(el("h2", "", { textContent: `${t("Czeka na scalenie", "Waiting to be merged")}: ${data.pulls.length === 25 ? t("25 najnowszych", "the newest 25") : pulls.length}` }), ...pulls.map(pullRow));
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
  $("tools").hidden = $("side").hidden = !now;
  drawAccount(now?.me);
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
    // Przypięte trzeba znać na obu listach: na zwykłej pinezka pokazuje, co już przypięto.
    const pins = more.pins.get();
    const pinned = tab === "pinned";
    const visit = !pinned && isAdded(owner) ? more.visits.get(owner) : null;
    const mine = pinned ? pins.data && more.pinned(owner) : reposOf(owner);
    const trouble = (pinned ? pins : visit)?.trouble;
    if (!mine && trouble) return showEmpty(about(trouble)[0], t("Spróbuj ponownie", "Try again"), () => (pinned ? more.pins.again() : more.visits.again(owner)));
    nodes = mine ? mine.filter((repo) => matches(`${repo.name} ${repo.about}`, wanted)).map(repoRow) : Array.from({ length: 6 }, () => el("div", "wait"));
  }
  $("content").replaceChildren(...nodes);
  if (nodes.length) showEmpty();
  else showEmpty(wanted.length ? t("Nic nie pasuje do szukanych słów.", "Nothing matches your search.") : NOTHING[tab]);
}

const NOTHING = {
  changes: t("Nic tu ostatnio nie weszło.", "Nothing new here lately."),
  repos: t("Nie ma tu żadnych repozytoriów.", "No repositories here."),
  pinned: t("Nic tu jeszcze nie jest przypięte.\nPinezkę ma każde repozytorium na liście „Repozytoria”.", "Nothing is pinned here yet.\nEvery repository on the “Repositories” list has a pin."),
};

/** Repozytoria właściciela; `null`, gdy o dodanym jeszcze nic nie wiadomo. */
function reposOf(login) {
  if (isAdded(login)) return more.visits.know(login)?.repos ?? null;
  return view.now.repos.filter((repo) => login === ALL || repo.owner === login);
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
  const mine = () => kept.get(key)?.asked === asked; // po zmianie konta ta odpowiedź nic już nie znaczy
  try {
    const data = await asked;
    if (mine()) keep(key, { data, at: Date.now() });
    return data;
  } catch (trouble) {
    if (mine()) kept.delete(key);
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

/** Przypięte po lewej otwiera się od razu, a „wstecz” wraca na listę, nie do poprzedniego repozytorium. */
function jump(name) {
  const back = here() ? homeAt : null;
  if (trail.length === 1 && here().look.repo === name) return;
  trail = [];
  go(start("changes", name));
  homeAt = back ?? homeAt;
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
  const held = $("content").contains(document.activeElement) && document.activeElement.dataset.repo;
  const kind = held && `button.${document.activeElement.classList[0]}`;
  const place = held && [...$("content").querySelectorAll(kind)].indexOf(document.activeElement);
  draw();
  $("content").scrollTop = at;
  if (!held) return;
  // Klawiatura zostaje przy tym samym repozytorium, a gdy zniknęło z listy, przy następnym.
  const all = [...$("content").querySelectorAll(kind)];
  (all.find(({ dataset }) => dataset.repo === held) ?? all[Math.min(place, all.length - 1)] ?? $("search")).focus({ preventScroll: true });
}

function refresh() {
  document.body.classList.add("busy");
  clearTimeout(waiting);
  waiting = setTimeout(() => document.body.classList.remove("busy"), 35_000); // gdyby odpowiedź nie przyszła
  invoke("github_refresh");
  if (here()) return look(here(), true);
  more.pins.again();
  if (isAdded(owner)) more.visits.again(owner);
}

function show(next) {
  const text = JSON.stringify([next.now, next.trouble, next.added, next.order, next.folded]);
  const before = view.now?.me.login;
  const fresh = next.unread.filter((id) => !marks.has(id));
  for (const id of fresh) marks.add(id);
  // Dodane w drugim oknie: o jego przypięte jeszcze nie pytaliśmy.
  const came = next.added?.some(({ login }) => !view.added?.some((each) => each.login === login));
  view = next;
  if (before && before !== next.now?.me.login) otherAccount();
  else if (came && more.pins.know()) more.pins.again();
  // Przypięte znane sprzed otwarcia widać od razu, a o świeższe pytamy, gdy są stare.
  if (next.pins && !more.pins.know() && !more.pins.asks()) more.pins.set("", new Map(next.pins.lists), Date.now() - next.pins.age * 1000);
  if (next.now && owner !== ALL && ![...next.now.owners, ...extra()].some(({ login }) => login === owner)) choose(ALL);
  seen();
  if (text === drawn && !fresh.length) return; // przerysowanie tego samego gubiłoby zaznaczenie
  drawn = text;
  const place = here();
  if (!place || place.look.what === "changes" || !next.now) return redraw(), freshen(fresh);
  // Tego, co człowiek właśnie czyta, nie ruszamy: zwinęłyby się pliki i zniknęło zaznaczenie.
  drawTrouble();
  drawOwners();
}

/** Nic z poprzedniego konta nie zostaje: nowe może nie mieć do tego dostępu. */
function otherAccount() {
  [owner, trail, homeAt] = [ALL, [], 0];
  marks = new Set(view.unread);
  kept.clear();
  more.clear();
  $("search").value = "";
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
$("back").addEventListener("click", () => leave());
$("refresh").addEventListener("click", refresh);
addEventListener("keydown", ({ key }) => {
  if (key !== "Escape" || closeAccounts()) return;
  if (!$("adding").hidden) stopAdding();
  else if (here()) leave();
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
/** Zmiana przypiętych w drugim oknie albo świeższa odpowiedź po naszej. */
await listen("github-pins", ({ payload }) => {
  const late = more.pins.asks(); // przepadające pytanie mogło dotyczyć kogoś, kogo tu jeszcze nie ma
  more.pins.set("", new Map(payload));
  if (late) more.pins.again();
  if (view.now) here() ? drawOwners() : redraw();
}, ours);
await listen("github-signing", ({ payload }) => showSigning(payload), ours);
/** Zamknięte okienko niczego nie trzyma w pamięci. Sprzątamy, gdy już znikło. */
let closing = 0;
await listen("close", () => {
  closing = setTimeout(() => {
    trail = [];
    kept.clear();
    more.clear();
    $("content").replaceChildren();
  }, 500);
}, ours);

/** Okienko zaczyna zawsze od listy głównej. */
async function begin() {
  clearTimeout(closing);
  marks = new Set();
  drawn = "";
  [owner, tab, trail] = [ALL, "changes", []];
  kept.clear();
  more.clear();
  closeAccounts();
  stopAdding();
  $("search").value = "";
  $("content").scrollTop = 0;
  invoke("github_signing").then(showSigning); // logowanie trwa dalej, gdy okienko jest zamknięte
  show(await invoke("github_state"));
  $("search").focus();
}

/** Duże okno zaczyna tam, gdzie człowiek był w okienku. */
async function settle() {
  invoke("github_signing").then(showSigning);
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
  button.title = button.ariaLabel = full ? t("Przywróć rozmiar", "Restore") : t("Powiększ na cały ekran", "Maximise");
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
