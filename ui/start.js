import { el, invoke, onOpen, warms } from "./common.js";
import { follow, loadApps } from "./find.js";
import { control, createList, open } from "./list.js";

const $ = (id) => document.getElementById(id);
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
    ...list.section("Często używane", "tiles", frequent),
    ...list.section("Ostatnie pliki", "rows columns", recent.slice(0, 6).map(({ place, ...file }) => file)),
    el("h2", "title", { textContent: apps.length ? "Wszystkie aplikacje" : "Wczytuję aplikacje…" }),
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
    ...list.section("Wynik", "rows", groups.sums),
    ...list.section("Aplikacje", "rows", groups.apps),
    ...list.section("Ustawienia", "rows", groups.pages),
    ...list.section("Pliki i foldery", "rows", groups.files),
    ...list.section("Więcej", "rows", groups.more),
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
  if (armed) armed.dataset.tip = `${button.dataset.ask} Kliknij jeszcze raz.`;
  $("armed").textContent = button ? `${button.dataset.ask} Kliknij jeszcze raz.` : "";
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
  document.body.classList.add("fresh");
  setTimeout(() => document.body.classList.remove("fresh"), 900); // późniejsze odświeżenia już bez wejścia
  showHome();
  content.scrollTop = 0;
  search.focus();
  refresh();
  showUser(); // zdjęcie konta mogło się zmienić
});
