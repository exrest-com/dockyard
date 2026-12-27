/** Centrum Dockyard: działy w menu z boku. Prawie wszystkie mają nad sobą podgląd pulpitu na żywo, a wentylatory krzywe.
 *  Ta sama strona jest w okienku i w zwykłym, dużym oknie. */
import { orb } from "./agent.js";
import { GITHUB } from "./changes.js";
import { createAccounts } from "./center-accounts.js";
import { createCalendars } from "./center-calendars.js";
import { createLinks } from "./center-links.js";
import { createLimitsLook } from "./center-limits.js";
import { createTabs } from "./center-tabs.js";
import { createWeather } from "./center-weather.js";
import { choice } from "./choice.js";
import { createPad } from "./center-launchpad.js";
import { createStyles } from "./center-look.js";
import { el, invoke, label, listen, onOpen, warms } from "./common.js";
import { createHeat } from "./heat.js";
import { CONSENT, createInstall, TERMS } from "./install.js";
import { rings } from "./limits-ring.js";
import { SIGN } from "./limits-words.js";
import { createFaces } from "./center-faces.js";
import { createServer } from "./center-openbot.js";
import { HOW, SIGN as BOT } from "./openbot-words.js";
import { BELL } from "./notices-words.js";
import { AERI_SWITCH, NOTE, paintCover } from "./player.js";
import { beside, degrees, describe, useUnit } from "./sky.js";
import { locale, t } from "./words.js";

const $ = (id) => document.getElementById(id);
const stage = $("stage");
const big = label === "center-window"; // zwykłe, duże okno
const ours = { target: { kind: "AnyLabel", label } }; // zdarzenia tylko dla tego okna
document.documentElement.classList.toggle("big", big);
const draw = (path) => `<svg viewBox="0 0 20 20" aria-hidden="true">${path}</svg>`;

/** Nazwy części są też w src/center.rs. `needs` to część, bez której przełącznik na razie nic nie zmienia. */
const PARTS = {
  bar: { name: t("Pasek", "Bar"), on: t("Zamiast paska Windows", "Instead of the Windows bar"), off: t("Działa pasek Windows", "The Windows bar works"), icon: '<rect x="2.5" y="4" width="15" height="12" rx="2.2"/><path d="M5.5 13h2M9 13h2M12.5 13h2"/>' },
  shelf: { name: t("Półka", "Shelf"), on: t("Skróty zawsze pod ręką", "Shortcuts always at hand"), off: t("Schowana", "Hidden"), icon: '<path d="M3 15.5h14"/><rect x="4" y="8.5" width="4.4" height="4.4" rx="1.2"/><rect x="11.6" y="8.5" width="4.4" height="4.4" rx="1.2"/>' },
  always: { name: t("Półka na wierzchu", "Shelf on top"), on: t("Nie chowa się pod oknami", "Stays above windows"), off: t("Chowa się pod oknami", "Hides under windows"), needs: "shelf", icon: '<rect x="3" y="3.5" width="11" height="8.5" rx="1.8"/><rect x="6.5" y="9.5" width="10.5" height="7" rx="1.8" fill="currentColor" stroke="none"/>' },
  trash: { name: t("Kosz", "Recycle Bin"), on: t("Na prawym końcu półki", "At the right end of the shelf"), off: t("Nie ma go na półce", "Not on the shelf"), needs: "shelf", icon: '<path d="M4 5.8h12M8 5.6V4.2c0-.6.4-1 1-1h2c.6 0 1 .4 1 1v1.4M5.6 6l.7 9.3c.1.9.7 1.5 1.6 1.5h4.2c.9 0 1.5-.6 1.6-1.5l.7-9.3M8.5 8.8l.2 5M11.5 8.8l-.2 5"/>' },
  start: { name: t("Start", "Start"), on: t("Menu od Dockyard", "Dockyard's menu"), off: t("Menu z Windows", "Windows menu"), needs: "bar", icon: '<rect x="3.5" y="3.5" width="5.4" height="5.4" rx="1.5"/><rect x="11.1" y="3.5" width="5.4" height="5.4" rx="1.5"/><rect x="3.5" y="11.1" width="5.4" height="5.4" rx="1.5"/><rect x="11.1" y="11.1" width="5.4" height="5.4" rx="1.5"/>' },
  search: { name: t("Szukajka", "Search"), on: t("Szukanie od Dockyard", "Searching from Dockyard"), off: t("Szukanie z Windows", "Searching from Windows"), needs: "bar", icon: '<circle cx="8.8" cy="8.8" r="5.3"/><path d="m12.8 12.8 4 4"/>' },
  quick: { name: t("Centrum sterowania", "Control center"), on: t("Dźwięk, mikrofon, sieć", "Sound, microphone, network"), off: t("Panel z Windows", "Windows panel"), needs: "bar", icon: '<path d="M3.5 6.5h7M15 6.5h1.5M3.5 13.5H5M9.5 13.5h7"/><circle cx="12.7" cy="6.5" r="2.2"/><circle cx="7.2" cy="13.5" r="2.2"/>' },
  calendar: { name: t("Kalendarz", "Calendar"), on: t("Miesiąc pod zegarem", "Month under the clock"), off: t("Kalendarz z Windows", "Windows calendar"), needs: "bar", icon: '<rect x="3.2" y="4.5" width="13.6" height="12" rx="2.2"/><path d="M3.2 8.5h13.6M7 3v3M13 3v3"/>' },
  launchpad: { name: t("Launchpad", "Launchpad"), on: t("Siatka programów w stylu macOS", "Grid of programs in the macOS style"), off: t("Wyłączony", "Off"), needs: "bar", icon: '<g class="dots"><rect x="3.4" y="3.4" width="3.4" height="3.4" rx="1"/><rect x="8.3" y="3.4" width="3.4" height="3.4" rx="1"/><rect x="13.2" y="3.4" width="3.4" height="3.4" rx="1"/><rect x="3.4" y="8.3" width="3.4" height="3.4" rx="1"/><rect x="8.3" y="8.3" width="3.4" height="3.4" rx="1"/><rect x="13.2" y="8.3" width="3.4" height="3.4" rx="1"/><rect x="3.4" y="13.2" width="3.4" height="3.4" rx="1"/><rect x="8.3" y="13.2" width="3.4" height="3.4" rx="1"/><rect x="13.2" y="13.2" width="3.4" height="3.4" rx="1"/></g>' },
  winkey: { name: t("Klawisz Windows", "Windows key"), on: t("Otwiera menu od Dockyard", "Opens Dockyard's menu"), off: t("Otwiera menu z Windows", "Opens the Windows menu"), needs: "bar", icon: '<rect x="3" y="3" width="14" height="14" rx="3.2"/><path d="M7 7h2.4v2.4H7zM10.9 7h2.4v2.4h-2.4zM7 10.9h2.4v2.4H7zM10.9 10.9h2.4v2.4h-2.4z"/>' },
  files: { name: t("Pliki", "Files"), on: t("Foldery w oknie Dockyard", "Folders in a Dockyard window"), off: t("Foldery w Eksploratorze", "Folders in File Explorer"), icon: '<path d="M3 6.2c0-1 .8-1.7 1.7-1.7h3l1.7 2h5.9c1 0 1.7.8 1.7 1.7v5.6c0 1-.8 1.7-1.7 1.7H4.7c-1 0-1.7-.8-1.7-1.7Z"/><path d="M3 9.3h14"/>' },
  fileskey: { name: t("Klawisze Win+E", "Win+E keys"), on: t("Otwierają Pliki", "Open Files"), off: t("Otwierają Eksplorator", "Open File Explorer"), needs: "files", icon: '<rect x="2.5" y="5" width="15" height="10" rx="2.2"/><path d="M5.5 8h.1M8.5 8h.1M11.5 8h.1M14.5 8h.1M7 12h6"/>' },
  preview: { name: t("Podgląd okien", "Window previews"), on: t("Miniatury przy pasku", "Thumbnails by the bar"), off: t("Bez miniatur", "No thumbnails"), needs: "bar", icon: '<rect x="2.8" y="4.5" width="6.6" height="7" rx="1.5"/><rect x="10.8" y="4.5" width="6.6" height="7" rx="1.5"/><path d="M7 15.5h6"/>' },
  weather: { name: t("Pogoda", "Weather"), on: t("Widoczna na pasku", "Shown on the bar"), off: t("Schowana", "Hidden"), needs: "bar", icon: '<path d="M6 15.5h8a3.3 3.3 0 0 0 .4-6.5 4.7 4.7 0 0 0-9-.8A3.7 3.7 0 0 0 6 15.5Z"/>' },
  music: { name: t("Muzyka", "Music"), on: t("Utwór i sterowanie", "Track and controls"), off: t("Schowana", "Hidden"), needs: "bar", icon: '<path d="M7.6 14.4V5.6l7-1.6v8.6"/><circle cx="5.7" cy="14.4" r="1.9"/><circle cx="12.7" cy="12.6" r="1.9"/>' },
  github: { name: t("GitHub", "GitHub"), on: t("Zmiany w repozytoriach", "Changes in repositories"), off: t("Schowany", "Hidden"), needs: "bar", icon: '<circle cx="6" cy="5" r="1.9"/><circle cx="6" cy="15" r="1.9"/><circle cx="14" cy="7" r="1.9"/><path d="M6 6.9v6.2M14 8.9c0 2.6-3.6 2.4-7.4 4"/>' },
  meters: { name: t("Obciążenie", "Load"), on: t("Procesor, pamięć, dysk", "Processor, memory, disk"), off: t("W ukrytych ikonach", "In hidden icons"), needs: "bar", icon: '<path d="M4.6 15a7 7 0 1 1 10.8 0"/><path d="m10 11 3-3.4"/>' },
  limits: { name: t("Limity", "Limits"), on: t("Claude, Codex i Gemini", "Claude, Codex and Gemini"), off: t("Schowane", "Hidden"), needs: "bar", icon: SIGN },
  openbot: { name: t("OpenBot", "OpenBot"), on: t("Agenci i ich zadania", "Agents and their routines"), off: t("Schowany", "Hidden"), needs: "bar", icon: BOT },
  notices: { name: t("Powiadomienia", "Notifications"), on: t("Dzwonek przy zegarze", "A bell next to the clock"), off: t("Bez dzwonka", "No bell"), needs: "bar", icon: BELL },
  assistant: { name: t("Asystent", "Assistant"), on: t("Rozmowa i sterowanie", "Talk and control"), off: t("Nie słucha i nie działa", "Not listening or working"), icon: '<path d="M10 3c.6 4.2 2.8 6.4 7 7-4.2.6-6.4 2.8-7 7-.6-4.2-2.8-6.4-7-7 4.2-.6 6.4-2.8 7-7Z"/>' },
  autostart: { name: t("Autostart", "Start with Windows"), on: t("Rusza razem z Windows", "Starts with Windows"), off: t("Uruchamiasz ręcznie", "You start it yourself"), icon: '<path d="M10 3v6.5"/><path d="M6 5.4a6 6 0 1 0 8 0"/>' },
};
let state = {}; // nazwa części → czy włączona
const say = (text) => ($("note").textContent = text);
const heat = createHeat(say);
const pad = createPad({ say, on: (part) => state[part] !== false });
const styles = createStyles({ stage, say, on: (part) => state[part] !== false, flip, icon: (part) => PARTS[part]?.icon, grows: big, tell: () => tell() });

/** Menu z boku. Nowy dział to nowy wpis: `page` buduje jego treść, `stage` pokazuje nad nią podgląd pulpitu,
 *  `start` i `stop` mówią, od kiedy do kiedy ktoś na niego patrzy, a `leave`, że poszedł do innego działu.
 *  `load` doczytuje to, czego nie warto trzymać, zanim ktoś tu zajrzy.
 *  Kolejność działów zna też src/center.rs. */
const SECTIONS = [
  { name: t("Wygląd", "Look"), stage: true, keys: true, page: () => styles.nodes, stop: styles.stop, icon: '<path d="M10 3a7 7 0 1 0 0 14c1.4 0 1.9-.9 1.5-1.9-.5-1.3.2-2.4 1.6-2.4h1.5c1.5 0 2.4-1 2.4-2.6C17 6.1 13.9 3 10 3Z"/><circle class="dot" cx="6.7" cy="9.8" r="1.1"/><circle class="dot" cx="9.3" cy="6.5" r="1.1"/><circle class="dot" cx="13" cy="7.5" r="1.1"/>' },
  { name: t("Nakładki", "Overlays"), stage: true, page: overlays, start: () => pad.ask(), icon: '<rect x="2.8" y="3.5" width="14.4" height="13" rx="2.4"/><path d="M6 13.3h8"/>' },
  { name: t("Widgety", "Widgets"), stage: true, page: widgets, start: lookAround, icon: '<rect x="3" y="3" width="6" height="8" rx="1.7"/><rect x="11" y="3" width="6" height="4.6" rx="1.7"/><rect x="3" y="13" width="6" height="4" rx="1.7"/><rect x="11" y="9.6" width="6" height="7.4" rx="1.7"/>' },
  { name: t("Połączenia", "Connections"), stage: true, page: connections, start: () => [calendars, links].forEach((part) => part.ask()), icon: '<path d="M8.400 11.600a3.300 3.300 0 0 0 4.700 0l2.500-2.500a3.300 3.300 0 0 0-4.700-4.700l-1.300 1.300"/><path d="M11.600 8.400a3.300 3.300 0 0 0-4.700 0l-2.500 2.500a3.300 3.300 0 0 0 4.700 4.700l1.300-1.300"/>' },
  { name: t("Wentylatory", "Fans"), page: () => heat.nodes, start: heat.start, stop: heat.stop, icon: '<circle cx="10" cy="10" r="1.6"/><path d="M10 8.4c-1.6-1.7-1.7-5 .6-5.3 2.500-.3 2.800 3.300.9 5.600M11.400 10.800c2.300-.5 5.100 1.100 4.200 3.200-1 2.300-4.300.8-5.300-2M8.600 10.800c-.7 2.200-3.500 3.900-4.900 2.100-1.500-2 1.400-4.100 4.300-3.500"/>' },
  { name: t("Asystent", "Assistant"), page: assistant, load: meet, start: () => meet().then((mind) => mind.start()), stop: () => mind?.then((mind) => mind.stop()), leave: () => mind?.then((mind) => mind.leave()), icon: PARTS.assistant.icon },
  { name: t("Program", "Program"), stage: true, page: program, start: () => heard(), icon: PARTS.autostart.icon },
];

let hot = ""; // część, na którą wskazuje mysz

/* ---- przełączniki ---- */

const cards = new Map();

/** Etykieta klika pierwszy guzik, jaki w sobie znajdzie, a w wierszu bywa ich więcej. Ma przestawiać przełącznik. */
let switches = 0;
function names(box, input) {
  input.id ||= `switch-${(switches += 1)}`;
  box.htmlFor = input.id;
}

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
  names(box, input);
  watch(box, key);
  cards.set(key, box);
  return box;
}

/** Wiersz ustawień. `control` to przełącznik, lista albo przycisk; bez niego klika się cały wiersz. */
function row(name, about, icon, control) {
  const flips = control?.type === "checkbox";
  const box = el(!control ? "button" : flips ? "label" : "div", "card");
  box.innerHTML = draw(icon);
  const text = el("span");
  text.append(el("b", "", { textContent: name }), el("small", "", { textContent: about }));
  box.append(text, ...(control ? [control] : []));
  if (flips) names(box, control);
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

// Zamknięcie wymaga drugiego kliknięcia, a dwuklik to za mało, żeby zdążyć przeczytać pytanie.
const READ = 700; // ms
let asked = 0;
const leave = row(t("Zamknij Dockyard", "Close Dockyard"), t("Wraca pasek Windows", "The Windows bar comes back"), '<path d="m6 6 8 8M14 6l-8 8"/>');
leave.addEventListener("click", () => {
  if (!asked) return doubt(true);
  if (performance.now() - asked > READ) invoke("quit").catch((reason) => ($("note").textContent = String(reason)));
});
leave.addEventListener("blur", () => doubt(false));
leave.addEventListener("pointerleave", () => doubt(false));
function doubt(on) {
  asked = on ? performance.now() : 0;
  leave.classList.toggle("sure", on);
  leave.querySelector("small").textContent = on ? t("Na pewno? Kliknij jeszcze raz", "Are you sure? Click again") : t("Wraca pasek Windows", "The Windows bar comes back");
}

/** Mały przycisk na karcie, obok przełącznika. */
function extra(key, title, icon, run) {
  const button = el("button", "extra", { title, ariaLabel: title, innerHTML: draw(icon) });
  button.addEventListener("click", run);
  cards.get(key).lastChild.before(button);
  return button;
}

/* ---- działy ---- */

/** Karty pod wspólnym tytułem. */
function group(title, nodes, look = "cards") {
  const [box, rows] = [el("section", "group"), el("div", look)];
  rows.append(...nodes);
  box.append(el("h2", "", { textContent: title }), rows);
  return box;
}

function overlays() {
  const tab = (id, name, parts, ...nodes) => {
    const rows = el("div", "panel");
    rows.append(...parts.slice(1).map(card));
    return { id, part: parts[0], name, icon: PARTS[parts[0]].icon, nodes: [card(parts[0]), ...(parts.length > 1 ? [rows] : []), ...nodes] };
  };
  const grid = el("div", "panel");
  grid.append(pad.node);
  layers = createTabs([
    tab("bar", PARTS.bar.name, ["bar", "preview"]),
    tab("shelf", PARTS.shelf.name, ["shelf", "always", "trash"]),
    tab("start", PARTS.start.name, ["start", "winkey"]),
    tab("search", PARTS.search.name, ["search"]),
    tab("quick", t("Sterowanie", "Controls"), ["quick"]),
    tab("calendar", PARTS.calendar.name, ["calendar"]),
    tab("launchpad", PARTS.launchpad.name, ["launchpad"], grid),
    tab("files", PARTS.files.name, ["files", "fileskey"]),
  ], { label: t("Nakładki", "Overlays"), hover: point });
  add = extra("shelf", t("Dodaj aplikację do półki", "Add an app to the shelf"), '<path d="M10 4v12M4 10h12"/>', () => invoke("open_popup", { name: "picker" }));
  warms(add, "picker");
  split = extra("shelf", t("Dodaj separator do półki", "Add a separator to the shelf"), '<path d="M10 3.5v13"/><rect x="2.8" y="7.3" width="4" height="5.4" rx="1.2"/><rect x="13.2" y="7.3" width="4" height="5.4" rx="1.2"/>', () =>
    invoke("add_gap", { after: null }).then(() => ask("items")).then(pinned).catch((reason) => say(String(reason))));
  return [layers.node];
}

const tip = el("p", "tip");
const others = option(t("Pokazuj muzykę z innych aplikacji", "Show music from other apps"));
const player = choice({ label: t("Gdzie otwierać YouTube Music", "Where to open YouTube Music") });
const playerRow = row("YouTube Music", t("Gdzie ma się otwierać", "Where it opens"), '<rect x="2.8" y="4.5" width="14.4" height="11" rx="2.6"/><path d="m8.5 7.8 3.8 2.2-3.8 2.2Z"/>', player);

playerRow.hidden = true;
/** Gdzie zalogować się na konto, jeśli to nieoczywiste. */
const HINTS = {
  aeri: `${t("Do konta zalogujesz się w ustawieniach Aeri.", "Sign in to your account in the Aeri settings.")} ${AERI_SWITCH}`,
  own: t("Do konta Google zalogujesz się tylko w przeglądarce.", "Sign in to your Google account only in the browser."),
};
const playerHint = el("p", "terms");
const aeriHint = el("p", "terms", { textContent: `${t("Aeri to lekki, darmowy odtwarzacz YouTube Music. Pobierzemy go z GitHuba jego autorów.", "Aeri is a light, free YouTube Music player. It comes from its makers' GitHub.")} ${CONSENT}` });

/** Brakujące i starsze programy: guziki stoją przy kontach, przy odtwarzaczu i przy OpenBocie. */
const install = createInstall(() => {
  fetching();
  people.dress();
});
const aeri = install.button("aeri");
const people = createAccounts({ row, option, say, install });
player.before(aeri);
const openbotRow = row("OpenBot", "", PARTS.openbot.icon, install.button("openbot"));
playerRow.append(install.progress("aeri"));
openbotRow.append(install.progress("openbot"));
/** Czytnik ekranu powtarza każdą zmianę, więc tego samego nie piszemy drugi raz. */
const write = (node, text) => node.textContent !== text && (node.textContent = text);
let looked = null; // kiedy wiadomo, ile wierszy tu będzie
let played = null;
function lookAround() {
  const programs = install.ask();
  programs.then(install.check);
  const limits = limitState.ask();
  people.ask();
  bots.ask();
  noteState.ask();
  bellState.ask();
  limits.then(() => state.limits && invoke("limits_check", { now: false }));
  looked = Promise.all([programs, limits]);
}
const botTip = el("p", "tip", { textContent: HOW });
const bots = createServer({ row, say, changed: (host) => (botTip.hidden = Boolean(host)) }); // z serwerem ustawienia tego komputera nic nie zmieniają
const looks = group(t("Wygląd agentów", "How the agents look"), [], "whole");
const faces = createFaces({ say, changed: (some) => (looks.hidden = !some) });
looks.append(faces.node);
const botNotes = option(t("Karteczki od agentów", "Notes from agents"));
const noteState = follow("openbot_notices_state", (on) => ([botNotes.disabled, botNotes.checked] = [on === null, Boolean(on)]));
botNotes.addEventListener("change", () => noteState.change("openbot_notices_set", { on: botNotes.checked }));
listen("openbot-notices", () => noteState.ask()); // drugie Centrum
const noteRow = row(t("Karteczki od agentów", "Notes from agents"), t("Gdy agent odpowie, skończy pracę albo czeka na Ciebie", "When an agent answers, finishes or needs you"), '<path d="M4 5.500a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2h-3.500L7 16.500v-3H6a2 2 0 0 1-2-2z"/><path d="M7.300 7.300h5.400M7.300 10h3.400"/>', botNotes);
const bellNumber = option(t("Liczba zamiast kropki", "A number instead of the dot"));
const bellState = follow("notices_sign", (sign) => ([bellNumber.disabled, bellNumber.checked] = [!sign, Boolean(sign?.number)]));
bellNumber.addEventListener("change", () => bellState.change("notices_number", { on: bellNumber.checked }));
listen("notices-sign", ({ payload }) => bellState.tell(payload)); // drugie Centrum
const bellRow = row(t("Liczba zamiast kropki", "A number instead of the dot"), t("Ile powiadomień przyszło, odkąd ostatnio je oglądano", "How many have come since they were last looked at"), '<circle cx="10" cy="10" r="7"/><path d="M8.300 7.800 10.200 6.500v7M8.300 13.500h3.800"/>', bellNumber);
const botTerms = el("p", "terms", { textContent: TERMS });
function fetching() {
  install.dress(aeri, "aeri");
  playerRow.hidden = player.options.length < 2 && aeri.hidden && !install.state("aeri");
  player.hidden = player.options.length < 2;
  write(playerRow.querySelector("small"), player.hidden && player.options.length ? `${t("Teraz", "Now")}: ${player.options[0].text}` : t("Gdzie ma się otwierać", "Where it opens"));
  playerHint.textContent = HINTS[player.value] ?? "";
  playerHint.hidden = playerRow.hidden || !playerHint.textContent;
  aeriHint.hidden = aeri.hidden;
  const get = openbotRow.querySelector("button");
  install.dress(get, "openbot", { brief: true });
  openbotRow.hidden = get.hidden && !install.state("openbot"); // po instalacji widać jeszcze, że się udało
  write(openbotRow.querySelector("small"), install.step("openbot") === "install" ? t("Nie ma na tym komputerze", "Not on this computer") : t("Jest na tym komputerze", "On this computer"));
  botTerms.hidden = get.hidden;
}

/** Przełącznik, który czeka na prawdziwy stan. */
function option(name) {
  const input = el("input", "", { type: "checkbox", ariaLabel: name, disabled: true });
  input.setAttribute("role", "switch");
  return input;
}

/** Trzyma na ekranie to, co odpowiada polecenie `name`. Odpowiedź sprzed ostatniego wyboru już go nie cofnie.
 *  `tell` podaje stan, który program przysłał sam. */
function follow(name, show) {
  let turn = 0;
  async function ask() {
    const mine = (turn += 1);
    const data = await invoke(name).catch(() => null);
    if (mine === turn) show(data);
    return data;
  }
  async function change(command, args) {
    const mine = (turn += 1);
    let trouble = "";
    await invoke(command, args).catch((reason) => (trouble = String(reason)));
    $("note").textContent = trouble;
    if (mine === turn) await ask();
  }
  function tell(data) {
    turn += 1;
    show(data);
  }
  return { ask, change, tell };
}

const sky = createWeather({ row, group, option, say });
const musicState = follow("music_state", (music) => {
  others.disabled = !music;
  others.checked = Boolean(music?.others);
  const places = music?.places ?? [];
  player.fill(places.map(({ id, name }) => ({ value: id, name })));
  player.value = music?.place ?? "";
  fetching();
});
others.addEventListener("change", () => musicState.change("music_others", { on: others.checked }));
player.addEventListener("change", () => musicState.change("music_place", { place: player.value }));

/* ---- aktualizacja ---- */

const renew = el("button", "act");
const about = el("button", "act", { textContent: t("Co nowego", "What's new") });
const fault = el("small", "fault");
const notes = el("div", "notes");
const renewRow = row(t("Aktualizacja", "Update"), "", '<path d="M10 3.5v8.7M6.4 8.8l3.6 3.6 3.6-3.6M4 16h12"/>', renew);
renew.before(about);
renewRow.append(fault, notes);
fault.setAttribute("role", "status");
renewRow.hidden = notes.hidden = true;

let edition = null; // stan z src/update.rs
let waiting = false; // kliknięte, a odpowiedzi jeszcze nie ma
let since = 0; // od kiedy przycisk znaczy to, co teraz
let told = ""; // o której wersji jest rozwinięty opis
const release = follow("update_state", (now) => {
  edition = now;
  renewal();
});

function renewal() {
  const { version, available: news, checked, busy, trouble } = edition ?? {};
  renewRow.hidden = !version;
  renewRow.classList.toggle("busy", Boolean(busy));
  renewRow.style.setProperty("--part", busy ? busy.done / (busy.total || 1) : 0);
  renewRow.querySelector("small").textContent = busy
    ? busy.done < busy.total ? `${t("Pobieram…", "Downloading…")} ${Math.floor((100 * busy.done) / busy.total)}%` : t("Uruchamiam nową wersję…", "Starting the new version…")
    : news ? t(`Czeka wersja ${news.version}`, `Version ${news.version} is waiting`) : waiting ? t("Sprawdzam…", "Checking…") : t(`Masz ${checked && !trouble ? "najnowszą " : ""}wersję ${version}`, `You have ${checked && !trouble ? "the latest " : ""}version ${version}`);
  const name = news ? t("Zaktualizuj", "Update") : t("Sprawdź", "Check");
  if (renew.textContent !== name) {
    renew.textContent = name;
    since = performance.now();
  }
  renew.classList.toggle("main", Boolean(news));
  renew.disabled = waiting;
  renew.hidden = Boolean(busy);
  about.hidden = Boolean(busy);
  fault.textContent = trouble ?? "";
  fault.hidden = !trouble || waiting || Boolean(busy);
  about.ariaExpanded = String(!notes.hidden);
  if (!notes.hidden && told !== `${version} ${news?.version}`) story();
  const { tab } = [...pages].find(([section]) => section.page === program)[1];
  tab.classList.toggle("news", Boolean(news));
  tab.title = news ? t("Czeka nowa wersja", "New version waiting") : "";
}

renew.addEventListener("click", async () => {
  // „Sprawdź” mogło się przed chwilą zmienić w „Zaktualizuj” pod palcem.
  if (waiting || performance.now() - since < READ) return;
  waiting = true;
  renewal();
  await release.change(edition.available ? "update_install" : "update_check");
  waiting = false;
  renewal();
});
about.addEventListener("click", () => {
  notes.hidden = !notes.hidden;
  renewal();
});

/** Opisy wczytują się dopiero, gdy ktoś chce je zobaczyć. */
async function story() {
  const { version, available } = edition;
  told = `${version} ${available?.version}`;
  const { tell } = await import("./center-news.js");
  await tell(notes, available, version);
}

/** Pierwsze otwarcie po aktualizacji: od razu widać, co weszło. */
function welcome() {
  visit(SECTIONS.find(({ page }) => page === program));
  notes.hidden = false;
  if (edition) renewal();
}

/* ---- limity ---- */

const limitsLook = createLimitsLook({ row, option, change: (change) => limitState.change("limits_option", { change }) });

const limitState = follow("limits_state", (view) => {
  limitsLook.show(view?.options);
  bits.get("limits").classList.toggle("apart", Boolean(view?.options.apart));
  people.show(view);
});

/** Dokąd prowadzi zębatka z okienka i guzik z Połączeń: kafelek i to, co podświetlić. Nazwy zębatek zna też `Widget` w src/center.rs. */
const SPOTS = {
  calendar: () => [calendars.spot()],
  github: () => [cards.get("github")],
  music: () => [sound],
  limits: () => [limitsLook.cards, limitsLook.panel],
  openbot: () => [openbotRow.hidden || bots.joined() ? bots.node.firstChild : openbotRow],
  notices: () => [bellRow],
};
let sound; // ustawienia muzyki

/** Program zostawił w notatce, czyje ustawienia pokazać. Bierze je strona, na którą ktoś już patrzy. */
async function arrive() {
  if (![widgets, connections].includes(shown.page)) return;
  const at = (await invoke("left_note"))?.at;
  if (!Object.hasOwn(SPOTS, at ?? "")) return;
  invoke("leave_note", { note: { at: null } });
  lead(at);
}

/** Otwiera stronę widgetu albo kalendarza i pokazuje na niej właściwe miejsce. */
async function lead(at) {
  const [page, tabs] = at === "calendar" ? [connections, links] : [widgets, pieces];
  visit(SECTIONS.find((section) => section.page === page));
  tabs.open(at);
  // Wiersze nad tym miejscem dopiero przybywają. Szukanie programów bywa długie, więc nie czekamy bez końca.
  await Promise.race([Promise.all([looked, played]), new Promise((done) => setTimeout(done, 700))]);
  if (!open || shown.page !== page) return;
  const nodes = SPOTS[at]();
  const box = nodes[0].closest(".tab-page");
  box.tabIndex = -1;
  box.focus({ preventScroll: true });
  nodes[0].scrollIntoView({ block: "center" });
  for (const node of nodes) node.classList.add("called");
  setTimeout(() => nodes.forEach((node) => node.classList.remove("called")), 1800);
}

/** Które zegary widać na pasku. Nazwy są też w src/load.rs. */
const GAUGES = {
  cpu: [t("Procesor", "Processor"), t("Jak mocno pracuje", "How hard it works"), '<rect x="5" y="5" width="10" height="10" rx="2"/><path d="M8 2.500V5M12 2.500V5M8 15v2.500M12 15v2.500M2.500 8H5M2.500 12H5M15 8h2.500M15 12h2.500"/>'],
  memory: [t("Pamięć", "Memory"), t("Ile jest zajęte", "How much is taken"), '<rect x="2.500" y="6" width="15" height="7.500" rx="1.600"/><path d="M6 9v1.600M10 9v1.600M14 9v1.600M5.500 13.500v2M10 13.500v2M14.500 13.500v2"/>'],
  disk: [t("Dysk", "Disk"), t("Ile jest zajęte", "How much is taken"), '<rect x="3" y="4" width="14" height="12" rx="2.400"/><path d="M3 11.500h14M13.500 13.800h.1"/>'],
  cpu_heat: [t("Temperatura procesora", "Processor temperature"), t("Gdy da się ją odczytać", "When it can be read"), '<path d="M8 11.400V4.800a2 2 0 1 1 4 0v6.600a3.300 3.300 0 1 1-4 0Z"/><path d="M10 8v5"/>'],
  gpu_heat: [t("Temperatura karty", "Card temperature"), t("Karta graficzna", "Graphics card"), '<path d="M8 11.400V4.800a2 2 0 1 1 4 0v6.600a3.300 3.300 0 1 1-4 0Z"/><path d="M10 8v5"/>'],
};
const gauges = Object.fromEntries(Object.entries(GAUGES).map(([key, [name]]) => [key, option(name)]));
for (const [gauge, input] of Object.entries(gauges)) input.addEventListener("change", () => gaugeState.change("gauges_set", { gauge, on: input.checked }));
const gaugeState = follow("gauges_state", (now) => {
  for (const [key, input] of Object.entries(gauges)) [input.disabled, input.checked] = [!now, Boolean(now?.[key])];
  [...bits.get("meters").querySelectorAll("svg")].forEach((node, index) => (node.style.display = now?.[["cpu", "memory", "disk"][index]] === false ? "none" : ""));
});

const settings = (title, rows) => group(title, rows, "panel");
let pieces, layers; // kafelki obu działów

/** Każdy widget ma własną stronę: przełącznik, a pod nim jego ustawienia. */
function widgets() {
  const side = group(t("Konta na pasku", "Accounts on the bar"), [people.node], "whole");
  const look = el("section", "group");
  look.append(el("h2", "", { textContent: t("Co widać", "What is shown") }), limitsLook.panel);
  const pair = el("div", "pair");
  pair.append(look, side);
  sound = el("div", "panel");
  sound.append(playerRow, row(t("Inne aplikacje", "Other apps"), t("Muzyka też z przeglądarek", "Music from browsers too"), PARTS.music.icon, others));
  const tab = (part, ...nodes) => ({ id: part, part, name: PARTS[part].name, icon: PARTS[part].icon, nodes: [card(part), ...nodes] });
  pieces = createTabs([
    tab("weather", sky.node),
    tab("music", sound, playerHint, aeriHint),
    tab("limits", limitsLook.sample, limitsLook.cards, pair),
    tab("meters", settings(t("Które zegary widać", "Which gauges are shown"), Object.entries(GAUGES).map(([key, [name, about, icon]]) => row(name, about, icon, gauges[key])))),
    tab("github", el("p", "tip", { textContent: t("Konto, organizacje i przypięte repozytoria ustawisz w oknie GitHuba: kliknij widget, a potem powiększ okienko.", "The account, organizations and pinned repositories are set in the GitHub window: click the widget, then enlarge the pop-up.") })),
    tab("openbot", openbotRow, botTerms, group(t("Agenci z serwera", "Agents from a server"), [bots.node], "whole"), botTip, settings(t("Powiadomienia", "Notifications"), [noteRow]), looks),
    tab("notices", settings(t("Na dzwonku", "On the bell"), [bellRow]), el("p", "tip", { textContent: t("Okienko otwiera też guzik w kalendarzu, także bez dzwonka. Treść powiadomień widać tylko w nim i Dockyard nigdzie jej nie zapisuje. Wyskakujące dymki dalej pokazuje Windows.", "The button in the calendar opens the pop-up too, even without the bell. Only the pop-up shows what notifications say, and Dockyard saves it nowhere. Windows still shows its own banners.") })),
  ], { label: t("Widgety", "Widgets"), hover: point });
  return [pieces.node];
}

let calendars, links;

function connections() {
  calendars = createCalendars({ row, option, say, turnOn: (part) => flip(part, true), changed: (some) => links?.mark("calendar", some) });
  links = createLinks({ row, icons: (part) => PARTS[part].icon, calendar: calendars.node, go: lead, hover: point });
  return [links.node];
}

/** Zmiana wczytuje wszystkie strony od nowa, także tę. */
const tongue = choice({ label: t("Język", "Language") });
tongue.fill([[t("Jak w Windows", "Same as Windows"), "system"], ["Polski", "pl"], ["English", "en"]].map(([name, value]) => ({ name, value })));
tongue.addEventListener("change", () => invoke("language_set", { language: tongue.value }).catch((reason) => {
  say(String(reason));
  heard();
}));
const heard = () => ask("language_state").then((now) => now && (tongue.value = now.chosen));

function program() {
  const language = row(t("Język", "Language"), t("Cały program, razem z asystentem", "The whole program, with the assistant"), '<circle cx="10" cy="10" r="7"/><path d="M3 10h14M10 3c2.400 2 3.200 4.400 3.200 7s-.8 5-3.200 7c-2.400-2-3.200-4.400-3.200-7s.8-5 3.200-7Z"/>', tongue);
  return [group(t("Działanie", "Running"), [card("autostart"), language, renewRow, leave])];
}

/* ---- asystent ---- */

let mind = null; // obietnica reszty działu: wczytuje się dopiero, gdy ktoś do niego zajrzy

/** Od razu jest sam przełącznik. Ustawienia włączonego asystenta dokłada center-assistant.js. */
function assistant() {
  const box = el("div");
  const switches = group(t("Działanie", "Running"), [card("assistant")]);
  switches.append(tip);
  box.append(switches);
  return [box];
}

function meet() {
  mind ??= import("./center-assistant.js").then(async ({ createAssistant }) => {
    const mind = await createAssistant({ row, group, say, ours, on: () => Boolean(state.assistant) });
    tip.parentNode.after(mind.node);
    return mind;
  });
  return mind;
}

let add, split;
let shown = null; // otwarty dział
let open = false; // czy okno jest na ekranie
const pages = new Map();
for (const section of SECTIONS) {
  const tab = el("button", "section");
  tab.innerHTML = draw(section.icon);
  tab.append(el("span", "", { textContent: section.name }));
  tab.addEventListener("click", () => visit(section));
  $("sections").append(tab);
  const page = el("div", "page");
  page.append(...section.page());
  pages.set(section, { tab, page });
}

function visit(section) {
  if (section === shown) return;
  shown?.stop?.();
  shown?.leave?.();
  shown = section;
  for (const [one, { tab }] of pages) tab.ariaCurrent = one === section ? "page" : null;
  $("title").textContent = section.name;
  stage.hidden = !section.stage;
  styles.byKeys(Boolean(section.keys));
  $("page").replaceChildren(pages.get(section).page);
  $("page").scrollTop = 0;
  $("note").textContent = "";
  doubt(false);
  point("");
  section.load?.();
  if (open) section.start?.();
  invoke("leave_note", { note: { section: SECTIONS.indexOf(section) } }); // nieużywane centrum znika z pamięci, a ma wrócić w to samo miejsce
}

/* ---- podgląd pulpitu ---- */

const bits = new Map([...stage.querySelectorAll("[data-part]")].map((node) => [node.dataset.part, node]));
for (const [key, node] of bits) {
  node.addEventListener("click", (event) => {
    event.stopPropagation(); // otwarte programy mogą leżeć na półce
    if (!(event.detail && styles.dropped()) && !event.target.closest(".brim")) flip(key, !state[key]);
  });
  watch(node, key);
}
bits.get("assistant").append(orb());
const ring = (part) => `<svg viewBox="0 0 20 20" style="--part:${part}"><circle cx="10" cy="10" r="8"/><circle cx="10" cy="10" r="8" pathLength="100"/></svg>`;
bits.get("meters").innerHTML = [34, 62, 48].map(ring).join("");
for (const [kind, session, week] of [["codex", 26, 48], ["claude", 44, 62]]) { // brzegi do ciągnięcia już tam są
  const both = rings(kind);
  both.set("session", session);
  both.set("week", week);
  bits.get("limits").prepend(both.node);
}
bits.get("openbot").insertAdjacentHTML("afterbegin", draw(BOT));
bits.get("notices").innerHTML = draw(BELL);
$("cover").innerHTML = NOTE;
$("hub").innerHTML = GITHUB;
stage.querySelector(".start .squares").append(...Array.from({ length: 15 }, () => el("i")));
stage.querySelector(".calendar .squares").append(...Array.from({ length: 35 }, (_, i) => el("i", i === 17 ? "today" : "")));

/** Wskazana karta podświetla swoje miejsce na pulpicie i odwrotnie. */
function watch(node, key) {
  node.addEventListener("pointerenter", () => point(key));
  node.addEventListener("pointerleave", () => hot === key && point(node.parentNode?.closest("[data-part]")?.dataset.part ?? ""));
  node.addEventListener("focusin", () => point(key));
}

function point(key) {
  hot = key;
  stage.dataset.hot = hot;
  for (const map of [bits, cards]) for (const [name, node] of map) node.classList.toggle("hot", name === hot);
  styles.aim(hot);
  tell();
}

function tell() {
  const part = PARTS[hot];
  const move = styles.hint();
  if (part && !move?.keys) {
    const useless = part.needs && !state[part.needs];
    $("caption").textContent = useless ? `${part.name}: ${t("najpierw włącz", "turn on first")} ${{ bar: t("pasek", "the bar"), shelf: t("półkę", "the shelf"), files: t("Pliki", "Files") }[part.needs]}` : `${part.name}: ${lower(state[hot] ? part.on : part.off)}${move ? `. ${upper(move.text)}` : ""}`;
  } else if (move) {
    $("caption").textContent = `${move.name}: ${move.text}`;
  } else if (state.bar === false && state.shelf === false) {
    $("caption").textContent = t("Pasek i półka są wyłączone. Centrum wróci, gdy uruchomisz Dockyard jeszcze raz.", "The bar and the shelf are off. The center comes back when you start Dockyard again.");
  } else if (state.bar === false && shown?.keys) {
    $("caption").textContent = t("Pasek jest wyłączony. Włączysz go w dziale Nakładki.", "The bar is off. Turn it on in the Overlays section.");
  } else {
    $("caption").textContent = t("Kliknij, żeby włączyć albo wyłączyć. Złap i przesuń, żeby przestawić.", "Click to turn on or off. Grab and drag to move.");
  }
}
const lower = (text) => text.charAt(0).toLowerCase() + text.slice(1);
const upper = (text) => text.charAt(0).toUpperCase() + text.slice(1);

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
  tip.textContent = state.assistant
    ? t("Treść okien, na których pracuje asystent, trafia do Claude. Zamknij te, których nie chcesz pokazywać.", "What is in the windows the assistant works in goes to Claude. Close the ones you do not want to show.")
    : t("Po włączeniu wybierzesz tu jego konto, model i głos.", "Once it is on, you choose its account, model and voice here.");
  mind?.then((mind) => mind.refresh());
  add.hidden = split.hidden = !state.shelf;
  pieces.mark(state);
  layers.mark(state);
  calendars.lacks(["bar", "calendar"].find((part) => state[part] === false) ?? null);
  styles.refresh();
  pad.refresh();
  tell();
}

const ask = (name) => invoke(name).catch(() => null);
/** Na podglądzie jest to, co naprawdę widać na pasku. Czego nie ma, to zostaje ogólne. */
function dress() {
  tick();
  ask("backdrop").then((wall) => (stage.style.backgroundImage = wall?.image ? `url("${wall.image}")` : ""));
  sky.ask();
  gaugeState.ask();
  release.ask();
  outside();
  played = musicState.ask().then(play);
  ask("github_news").then(news);
  ask("items").then(pinned);
  ask("groups").then(running);
  ask("trash_state").then((bin) => styles.fill({ full: Boolean(bin?.full) }));
}

function tick() {
  const time = new Date().toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit" });
  $("time").textContent = stage.querySelector(".native time").textContent = time;
}
function outside() {
  ask("weather").then((weather) => {
    const now = weather?.data?.current;
    useUnit(weather?.options?.unit);
    $("sky").innerHTML = describe(now?.weather_code ?? 2, now?.is_day ?? 1).icon;
    const words = now ? beside(weather) : t("Pogoda", "Weather"); // puste, gdy obok stopni nic nie stoi
    $("outside").textContent = words;
    styles.fill({ weather: words });
    $("degrees").textContent = now ? degrees(now.temperature_2m) : "";
  });
}
function play(music) {
  $("track").textContent = music?.track?.title ?? t("Muzyka", "Music");
  paintCover($("cover"), music?.track?.cover);
}
const news = (now) => ($("repo").textContent = now?.latest?.repo.split("/")[1] ?? "GitHub");
const pinned = (items) => styles.fill({ items: items ?? [] });
// Bez tytułów okien: zmieniają się co chwilę, a podgląd ich nie pokazuje.
const running = (groups) => styles.fill({ groups: (groups ?? []).map(({ target, name, active }) => ({ target, name, active })) });

/** Od teraz ktoś na to patrzy: okienko się otworzyło albo duże okno wróciło na ekran. */
function wake() {
  open = true;
  // Strona powstaje też na zapas, więc dopiero teraz ktoś widzi listę zmian.
  if (left?.news) invoke("leave_note", { note: { news: false } });
  shown.start?.();
  refresh(); // autostart można zmienić też w Menedżerze zadań
  dress();
  styles.ask(); // do folderu ze stylami mogło coś trafić
  arrive();
}
function rest() {
  open = false;
  shown.stop?.();
  pad.flush();
}

/** To, co zmieniło się w drugim Centrum albo na pulpicie. Gdy nikt nie patrzy, szkoda pracy, bo `wake` i tak pyta o wszystko. */
const hear = (name, act) => listen(name, ({ payload }) => open && act(payload));

addEventListener("keydown", ({ key }) => key === "Escape" && !big && invoke("close_popup"));
$("enlarge").addEventListener("click", () => invoke("center_window", { section: SECTIONS.indexOf(shown) }).catch((reason) => say(String(reason))));
await listen("parts", ({ payload }) => {
  state = payload;
  show();
});
await listen("update", ({ payload }) => release.tell(payload), ours);
await listen("limits", ({ payload }) => limitState.tell(payload));
await listen("close", rest, ours);
await listen("center-section", ({ payload }) => {
  visit(SECTIONS[payload] ?? shown);
  if (open) arrive(); // zamknięte okienko zrobi to przy otwarciu
}, ours);
await hear("landed", () => pad.ask()); // pasek i dok stoją już w nowym miejscu, więc siatka Launchpada liczy się od nowa
await hear("place", () => {
  sky.ask();
  outside();
});
await hear("music", (music) => {
  musicState.tell(music);
  play(music);
});
async function refresh() {
  state = await invoke("center_state");
  show();
}
const left = await invoke("left_note");
if (left?.news) welcome();
else visit(SECTIONS[left?.section] ?? SECTIONS[0]);
await refresh();
if (big) await settle();
else onOpen(() => {
  $("note").textContent = "";
  doubt(false);
  point("");
  $("page").scrollTop = 0;
  greet();
  wake();
});

/** Znak Dockyard wyrasta na powitanie. */
function greet() {
  document.body.classList.add("fresh");
  setTimeout(() => document.body.classList.remove("fresh"), 900);
}

/** Duże okno stoi otwarte długo, więc podgląd sam nadąża za pulpitem. Zminimalizowane niczego nie pyta. */
async function settle() {
  const { setFrame } = await import("./center-window.js");
  setFrame(rest);
  await hear("items", pinned);
  await hear("groups", running);
  await hear("github-news", news);
  await hear("wallpaper", dress);
  await hear("trash", ({ full }) => styles.fill({ full }));
  // Okno zamyka też Alt+F4 i menu na pasku, a wtedy strona znika od razu razem z tym, co czekało na zapis.
  const keep = () => {
    [heat, styles, pad].forEach((part) => part.flush());
    mind?.then((mind) => mind.flush());
  };
  addEventListener("blur", keep);
  addEventListener("keydown", ({ key }) => key === "Alt" && keep());
  document.addEventListener("visibilitychange", () => (document.hidden ? rest() : wake()));
  addEventListener("focus", () => {
    if (!open) return;
    refresh();
    dress();
  });
  setInterval(() => open && tick(), 20000);
  greet();
  if (!document.hidden) wake();
}
