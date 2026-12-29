import { el, invoke, onLook, onOpen, stands } from "./common.js";
import { english, t } from "./words.js";
import { follow, loadApps } from "./find.js";
import { control, createList, open } from "./list.js";

const $ = (id) => document.getElementById(id);
for (const node of document.querySelectorAll("[data-en-tip]")) if (english) node.dataset.tip = node.dataset.enTip;
const ask = (button) => (english ? button.dataset.enAsk : button.dataset.ask);
const search = $("search");
const content = $("content");
const list = createList(content);

let apps = [];
let recent = [];
let island = false; // Start wyrósł z pigułki (start-island.css)
let running = []; // otwarte programy
let folders = []; // grupy, które człowiek ułożył w Launchpadzie
let inside = null; // otwarta grupa

/* ---- zanim się coś wpisze ---- */

function letterOf({ name }) {
  const first = name.trim().charAt(0).toUpperCase();
  return /\p{L}/u.test(first) ? first : "#";
}

const back = el("button", "back");
back.innerHTML = '<svg viewBox="0 0 20 20" aria-hidden="true"><path d="m12 5-5 5 5 5"/></svg><span></span>';
back.addEventListener("click", () => enterFolder(null));
function enterFolder(key) {
  inside = key;
  showHome();
  content.scrollTop = 0;
  if (key) enter();
}

/** W wyspie wszystko jest kafelkami, a otwarte programy mają kropkę. */
function showIsland() {
  const alive = (app) => ({ ...app, runs: running.some((group) => stands(app, group)) });
  const known = new Map(apps.map((app) => [app.target, app]));
  // Launchpad nazywa każdą nową grupę tak samo, a program jest tylko w jednej, więc to on ją rozróżnia.
  const groups = folders.map(({ name, items }) => ({ name, key: items[0], list: items.flatMap((target) => known.get(target) ?? []) })).filter(({ list }) => list.length > 1);
  const open = groups.find(({ key }) => key === inside);
  if (open) {
    back.lastElementChild.textContent = open.name;
    return list.show([back, ...list.section("", "tiles", open.list.map(alive)).slice(1)]);
  }
  inside = null;
  const bunches = groups.map(({ name, key, list }) => ({ name, target: `group:${key}:${name}:${list.slice(0, 4).map(({ target }) => target)}`, bunch: list, fixed: true, runs: list.some((app) => alive(app).runs), run: () => enterFolder(key) }));
  const frequent = apps.filter((app) => app.used).sort((a, b) => b.used - a.used).slice(0, Math.max(7, 14 - bunches.length));
  list.show([
    ...list.section(t("Często używane", "Often used"), "tiles", [...frequent.map(alive), ...bunches]),
    ...list.section(t("Ostatnie pliki", "Recent files"), "rows columns", recent.slice(0, 4).map(({ place, ...file }) => file)),
    ...(apps.length ? list.section(t("Wszystkie aplikacje", "All apps"), "tiles", apps.map(alive)) : [el("h2", "title", { textContent: t("Wczytuję aplikacje…", "Loading apps…") })]),
  ]);
}

function showHome() {
  if (island) return showIsland();
  const frequent = apps.filter((app) => app.used).sort((a, b) => b.used - a.used).slice(0, 12);
  const letters = [...Map.groupBy(apps, letterOf)];
  const groups = letters.map(([letter, some]) => list.section(letter, "rows columns", some));
  list.show([
    ...list.section(t("Często używane", "Often used"), "tiles", frequent),
    ...list.section(t("Ostatnie pliki", "Recent files"), "rows columns", recent.slice(0, 6).map(({ place, ...file }) => file)),
    el("h2", "title", { textContent: apps.length ? t("Wszystkie aplikacje", "All apps") : t("Wczytuję aplikacje…", "Loading apps…") }),
    ...groups.flat(),
  ]);
  $("letters").replaceChildren(...letters.map(([letter], index) => {
    const button = el("button", "", { textContent: letter, tabIndex: -1 });
    button.addEventListener("click", () => {
      const { top } = groups[index][0].getBoundingClientRect();
      content.scrollBy({ top: top - content.getBoundingClientRect().top - 6, behavior: "smooth" });
    });
    return button;
  }));
}

/* ---- wyniki ---- */

follow(search, (query, groups, fresh) => {
  $("letters").hidden = Boolean(query);
  if (!query) return showHome();
  if (fresh) list.forget();
  list.show([
    ...list.section(t("Wynik", "Result"), "rows", groups.sums),
    ...list.section(t("Aplikacje", "Apps"), "rows", groups.apps),
    ...list.section(t("Ustawienia", "Settings"), "rows", groups.pages),
    ...list.section(t("Pliki i foldery", "Files and folders"), "rows", groups.files),
    ...list.section(t("Więcej", "More"), "rows", groups.more),
  ], ([first]) => first);
  if (fresh) content.scrollTop = 0;
});
control(search, list);

/* ---- boczny panel ---- */

for (const button of document.querySelectorAll("[data-open]")) {
  button.addEventListener("click", () => open({ target: button.dataset.open }));
}

// Wyłączenie i ponowne uruchomienie wymagają drugiego, osobnego kliknięcia: dwuklik
// i przytrzymany Enter to za mało, bo pytania nikt nie zdążyłby przeczytać.
const READ = 700; // ms
let armed = null;
let armedAt = 0;
function arm(button) {
  if (armed) armed.dataset.tip = armed.ariaLabel;
  armed?.classList.remove("armed");
  armed = button;
  armedAt = performance.now();
  armed?.classList.add("armed");
  if (armed) armed.dataset.tip = `${ask(button)} ${t("Kliknij jeszcze raz.", "Click again.")}`;
  $("armed").textContent = button ? `${ask(button)} ${t("Kliknij jeszcze raz.", "Click again.")}` : "";
}
for (const button of document.querySelectorAll("[data-power]")) {
  button.addEventListener("click", () => {
    if (button.dataset.ask) {
      if (armed !== button) return arm(button);
      if (performance.now() - armedAt < READ) return void (armedAt = performance.now());
    }
    arm(null);
    invoke("power", { action: button.dataset.power });
  });
  button.addEventListener("blur", () => armed === button && arm(null));
}

/* ---- dane ---- */

async function showUser() {
  const { name, picture } = await invoke("user");
  $("user").textContent = name;
  if (picture) $("face").replaceChildren(el("img", "", { src: picture, alt: "", draggable: false }));
  else $("face").textContent = name.charAt(0).toUpperCase();
}
showUser();

/** Kafelki wchodzą raz przy każdym otwarciu, a to, co dojdzie później, już bez ruchu. */
let entering = 0;
function enter() {
  clearTimeout(entering);
  document.body.classList.remove("fresh");
  document.body.offsetWidth; // otwarcie zaraz po zamknięciu zaczyna ruch od nowa
  document.body.classList.add("fresh");
  entering = setTimeout(() => document.body.classList.remove("fresh"), 900);
}

let known = "";
let turn = 0;
async function refresh() {
  const mine = (turn += 1);
  const data = await Promise.all([loadApps(), invoke("recent_files"), ...(island ? [invoke("groups"), invoke("launchpad_state")] : [])]);
  if (mine !== turn) return; // po zmianie stylu pytamy o co innego, a starsza odpowiedź bywa wolniejsza
  running = (data[2] ?? []).map(({ target }) => ({ target })); // tytuły okien zmieniają się co chwilę, a tu ich nie widać
  folders = (data[3]?.slots ?? []).filter(({ items }) => items);
  const now = JSON.stringify([data.slice(0, 2), running, folders]);
  if (now === known) return; // przerysowanie tego samego przerwałoby wejście kafelków
  known = now;
  [apps, recent] = data;
  if (!search.value.trim()) showHome();
}

/** Same ikony potrzebują podpisu w dymku, a obok widocznego podpisu dymek byłby drugim takim samym. */
const links = [...document.querySelectorAll("nav > [data-open]")].map((button) => [button, button.title, (button.ariaLabel ?? button.textContent).trim()]);
onLook(({ style }) => {
  if (island === Boolean(style.bar.island)) return;
  island = !island;
  for (const [button, title, name] of links) [button.title, button.ariaLabel] = island ? [name, name] : [title, button.id ? name : null];
  known = "";
  showHome();
  refresh();
});

showHome();
refresh();
onOpen(() => {
  arm(null);
  inside = null;
  search.value = "";
  $("letters").hidden = false;
  list.forget();
  showHome();
  enter();
  content.scrollTop = 0;
  search.focus();
  refresh();
  showUser(); // zdjęcie konta mogło się zmienić
});
