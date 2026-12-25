/** Centrum Dockyard: każda część programu ma tu przełącznik, a podgląd pulpitu pokazuje, co on zmienia. */
import { orb } from "./agent.js";
import { GITHUB } from "./changes.js";
import { el, iconFor, invoke, listen, onOpen } from "./common.js";
import { NOTE, paintCover } from "./player.js";
import { degrees, describe } from "./sky.js";

const $ = (id) => document.getElementById(id);
const stage = $("stage");
const draw = (path) => `<svg viewBox="0 0 20 20" aria-hidden="true">${path}</svg>`;

/** Nazwy części są też w src/center.rs. `needs` to część, bez której przełącznik na razie nic nie zmienia. */
const PARTS = {
  bar: { name: "Pasek", on: "Zamiast paska Windows", off: "Działa pasek Windows", icon: '<rect x="2.5" y="4" width="15" height="12" rx="2.2"/><path d="M5.5 13h2M9 13h2M12.5 13h2"/>' },
  shelf: { name: "Półka", on: "Skróty nad paskiem", off: "Schowana", icon: '<path d="M3 15.5h14"/><rect x="4" y="8.5" width="4.4" height="4.4" rx="1.2"/><rect x="11.6" y="8.5" width="4.4" height="4.4" rx="1.2"/>' },
  always: { name: "Półka na wierzchu", on: "Nie chowa się pod oknami", off: "Chowa się pod oknami", needs: "shelf", icon: '<rect x="3" y="3.5" width="11" height="8.5" rx="1.8"/><rect x="6.5" y="9.5" width="10.5" height="7" rx="1.8" fill="currentColor" stroke="none"/>' },
  start: { name: "Start", on: "Menu od Dockyard", off: "Menu z Windows", needs: "bar", icon: '<rect x="3.5" y="3.5" width="5.4" height="5.4" rx="1.5"/><rect x="11.1" y="3.5" width="5.4" height="5.4" rx="1.5"/><rect x="3.5" y="11.1" width="5.4" height="5.4" rx="1.5"/><rect x="11.1" y="11.1" width="5.4" height="5.4" rx="1.5"/>' },
  search: { name: "Szukajka", on: "Szukanie od Dockyard", off: "Szukanie z Windows", needs: "bar", icon: '<circle cx="8.8" cy="8.8" r="5.3"/><path d="m12.8 12.8 4 4"/>' },
  quick: { name: "Centrum sterowania", on: "Dźwięk, mikrofon, sieć", off: "Panel z Windows", needs: "bar", icon: '<path d="M3.5 6.5h7M15 6.5h1.5M3.5 13.5H5M9.5 13.5h7"/><circle cx="12.7" cy="6.5" r="2.2"/><circle cx="7.2" cy="13.5" r="2.2"/>' },
  calendar: { name: "Kalendarz", on: "Miesiąc pod zegarem", off: "Kalendarz z Windows", needs: "bar", icon: '<rect x="3.2" y="4.5" width="13.6" height="12" rx="2.2"/><path d="M3.2 8.5h13.6M7 3v3M13 3v3"/>' },
  preview: { name: "Podgląd okien", on: "Miniatury nad paskiem", off: "Bez miniatur", needs: "bar", icon: '<rect x="2.8" y="4.5" width="6.6" height="7" rx="1.5"/><rect x="10.8" y="4.5" width="6.6" height="7" rx="1.5"/><path d="M7 15.5h6"/>' },
  weather: { name: "Pogoda", on: "Na pasku, z lewej", off: "Schowana", needs: "bar", icon: '<path d="M6 15.5h8a3.3 3.3 0 0 0 .4-6.5 4.7 4.7 0 0 0-9-.8A3.7 3.7 0 0 0 6 15.5Z"/>' },
  music: { name: "Muzyka", on: "Utwór i sterowanie", off: "Schowana", needs: "bar", icon: '<path d="M7.6 14.4V5.6l7-1.6v8.6"/><circle cx="5.7" cy="14.4" r="1.9"/><circle cx="12.7" cy="12.6" r="1.9"/>' },
  github: { name: "GitHub", on: "Zmiany w repozytoriach", off: "Schowany", needs: "bar", icon: '<circle cx="6" cy="5" r="1.9"/><circle cx="6" cy="15" r="1.9"/><circle cx="14" cy="7" r="1.9"/><path d="M6 6.9v6.2M14 8.9c0 2.6-3.6 2.4-7.4 4"/>' },
  meters: { name: "Obciążenie", on: "Procesor, pamięć, dysk", off: "W ukrytych ikonach", needs: "bar", icon: '<path d="M4.6 15a7 7 0 1 1 10.8 0"/><path d="m10 11 3-3.4"/>' },
  assistant: { name: "Asystent", on: "Rozmowa i sterowanie", off: "Nie słucha i nie działa", icon: '<path d="M10 3c.6 4.2 2.8 6.4 7 7-4.2.6-6.4 2.8-7 7-.6-4.2-2.8-6.4-7-7 4.2-.6 6.4-2.8 7-7Z"/>' },
  autostart: { name: "Autostart", on: "Rusza razem z Windows", off: "Uruchamiasz ręcznie", icon: '<path d="M10 3v6.5"/><path d="M6 5.4a6 6 0 1 0 8 0"/>' },
};
const GROUPS = [
  ["Nakładki", ["bar", "shelf", "always", "preview", "start", "search", "quick", "calendar"]],
  ["Widgety", ["weather", "music", "github", "meters"]],
  ["Program", ["assistant", "autostart"]],
];

let state = {}; // nazwa części → czy włączona
let hot = ""; // część, na którą wskazuje mysz

/* ---- przełączniki ---- */

const cards = new Map();

function card(key) {
  const { name, icon } = PARTS[key];
  const box = el("label", "card");
  const input = el("input", "", { type: "checkbox", ariaLabel: name });
  input.setAttribute("role", "switch");
  input.addEventListener("change", () => flip(key, input.checked));
  const text = el("span");
  text.append(el("b", "", { textContent: name }), el("small"));
  box.innerHTML = draw(icon);
  box.append(text, input);
  watch(box, key);
  cards.set(key, box);
  return box;
}

/** Karta z działaniem zamiast przełącznika. */
function action(name, about, icon, run) {
  const box = el("button", "card");
  box.innerHTML = draw(icon);
  const text = el("span");
  text.append(el("b", "", { textContent: name }), el("small", "", { textContent: about }));
  box.append(text);
  box.addEventListener("click", () => run(box, text.lastChild));
  return box;
}

async function flip(key, on) {
  state[key] = on;
  show();
  try {
    await invoke("center_set", { part: key, on });
    $("note").textContent = "";
  } catch (reason) {
    state[key] = !on;
    show();
    $("note").textContent = String(reason);
  }
}

/* ---- działania ---- */

const add = action("Dodaj do półki", "Wybierz aplikację", '<path d="M10 4v12M4 10h12"/>', () => invoke("open_popup", { name: "picker" }));

// Zamknięcie wymaga drugiego kliknięcia, a dwuklik to za mało, żeby zdążyć przeczytać pytanie.
const READ = 700; // ms
let asked = 0;
const leave = action("Zamknij Dockyard", "Wraca pasek Windows", '<path d="m6 6 8 8M14 6l-8 8"/>', (box) => {
  if (!asked) return ask(true);
  if (performance.now() - asked > READ) invoke("quit");
});
leave.addEventListener("blur", () => ask(false));
leave.addEventListener("pointerleave", () => ask(false));
function ask(on) {
  asked = on ? performance.now() : 0;
  leave.classList.toggle("sure", on);
  leave.querySelector("small").textContent = on ? "Na pewno? Kliknij jeszcze raz" : "Wraca pasek Windows";
}

for (const [title, keys] of GROUPS) {
  const row = el("div", "cards");
  row.append(...keys.map(card));
  if (title === "Program") row.append(add, leave);
  $("groups").append(el("h2", "", { textContent: title }), row);
}

const tune = el("button", "tune", { title: "Ustawienia asystenta", ariaLabel: "Ustawienia asystenta", innerHTML: draw(PARTS.quick.icon) });
tune.addEventListener("click", () => invoke("assistant_settings"));
cards.get("assistant").lastChild.before(tune);

/* ---- podgląd pulpitu ---- */

const bits = new Map([...stage.querySelectorAll("[data-part]")].map((node) => [node.dataset.part, node]));
for (const [key, node] of bits) {
  node.tabIndex = -1;
  node.addEventListener("click", () => flip(key, !state[key]));
  watch(node, key);
}
bits.get("assistant").append(orb());
bits.get("meters").innerHTML = [34, 62, 48].map((part) => `<svg viewBox="0 0 20 20" style="--part:${part}"><circle cx="10" cy="10" r="8"/><circle cx="10" cy="10" r="8" pathLength="100"/></svg>`).join("");
$("cover").innerHTML = NOTE;
$("hub").innerHTML = GITHUB;
stage.querySelector(".start .squares").append(...Array.from({ length: 15 }, () => el("i")));
stage.querySelector(".calendar .squares").append(...Array.from({ length: 35 }, (_, i) => el("i", i === 17 ? "today" : "")));

/** Wskazana karta podświetla swoje miejsce na pulpicie i odwrotnie. */
function watch(node, key) {
  node.addEventListener("pointerenter", () => point(key));
  node.addEventListener("pointerleave", () => hot === key && point(""));
  node.addEventListener("focusin", () => point(key));
}

function point(key) {
  hot = key;
  stage.dataset.hot = key;
  for (const map of [bits, cards]) for (const [name, node] of map) node.classList.toggle("hot", name === key);
  tell();
}

function tell() {
  const part = PARTS[hot];
  if (part) {
    const useless = part.needs && !state[part.needs];
    $("caption").textContent = useless ? `${part.name}: najpierw włącz ${part.needs === "bar" ? "pasek" : "półkę"}` : `${part.name}: ${lower(state[hot] ? part.on : part.off)}`;
  } else if (state.bar === false && state.shelf === false) {
    $("caption").textContent = "Pasek i półka są wyłączone. Centrum wróci, gdy uruchomisz Dockyard jeszcze raz.";
  } else {
    $("caption").textContent = "Kliknij coś na podglądzie, żeby to wyłączyć albo włączyć";
  }
}
const lower = (text) => text.charAt(0).toLowerCase() + text.slice(1);

/* ---- całość ---- */

function show() {
  for (const [key, box] of cards) {
    const { on, off, needs } = PARTS[key];
    box.querySelector("input").checked = state[key];
    box.querySelector("small").textContent = state[key] ? on : off;
    box.classList.toggle("off", !state[key] || Boolean(needs && !state[needs]));
  }
  for (const [key, node] of bits) node.classList.toggle("off", !state[key]);
  for (const key of ["start", "search", "quick", "calendar", "preview"]) stage.querySelector(`.pop.${key}`).classList.toggle("off", !state[key]);
  stage.classList.toggle("no-bar", !state.bar);
  stage.classList.toggle("always", state.always);
  stage.classList.toggle("assistant", state.assistant);
  tune.hidden = !state.assistant;
  add.disabled = !state.shelf;
  tell();
}

/** Na podglądzie jest to, co naprawdę widać na pasku. Czego nie ma, to zostaje ogólne. */
async function dress() {
  const time = new Date().toLocaleTimeString("pl", { hour: "2-digit", minute: "2-digit" });
  $("time").textContent = stage.querySelector(".native time").textContent = time;
  const ask = (name) => invoke(name).catch(() => null);
  ask("backdrop").then((wall) => (stage.style.backgroundImage = wall?.image ? `url("${wall.image}")` : ""));
  ask("weather").then((weather) => {
    const now = weather?.data?.current;
    $("sky").innerHTML = describe(now?.weather_code ?? 2, now?.is_day ?? 1).icon;
    $("degrees").textContent = now ? degrees(now.temperature_2m) : "";
  });
  ask("music_state").then((music) => {
    $("track").textContent = music?.track?.title ?? "Muzyka";
    paintCover($("cover"), music?.track?.cover);
  });
  ask("github_news").then((news) => ($("repo").textContent = news?.latest?.repo.split("/")[1] ?? "GitHub"));
  ask("items").then((items) => {
    const some = (items ?? []).slice(0, 9);
    bits.get("shelf").replaceChildren(...(some.length ? some.map(iconFor) : [el("small", "", { textContent: "Pusta półka" })]));
  });
}

addEventListener("keydown", ({ key }) => key === "Escape" && invoke("close_popup"));
await listen("parts", ({ payload }) => {
  state = payload;
  show();
});
async function refresh() {
  state = await invoke("center_state");
  show();
}
await refresh();
onOpen(() => {
  $("note").textContent = "";
  ask(false);
  point("");
  $("groups").scrollTop = 0;
  document.body.classList.add("fresh");
  setTimeout(() => document.body.classList.remove("fresh"), 900);
  refresh(); // autostart można zmienić też w Menedżerze zadań
  dress();
});
