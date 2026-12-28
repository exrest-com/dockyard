import { el, invoke, onOpen, warms } from "./common.js";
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

/* ---- zanim się coś wpisze ---- */

function letterOf({ name }) {
  const first = name.trim().charAt(0).toUpperCase();
  return /\p{L}/u.test(first) ? first : "#";
}

function showHome() {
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

$("center").addEventListener("click", () => invoke("open_popup", { name: "center" }));
warms($("center"), "center");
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
async function refresh() {
  const data = await Promise.all([loadApps(), invoke("recent_files")]);
  const now = JSON.stringify(data);
  if (now === known) return; // przerysowanie tego samego przerwałoby wejście kafelków
  known = now;
  [apps, recent] = data;
  if (!search.value.trim()) showHome();
}

showHome();
refresh();
onOpen(() => {
  arm(null);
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
