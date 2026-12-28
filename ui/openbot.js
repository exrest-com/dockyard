/** Okienko OpenBota: czy działa, co planują jego agenci i co zrobić, gdy ich nie widać. */
import { el, invoke, label, listen, onOpen } from "./common.js";
import { gear } from "./gear.js";
import { createInstall, TERMS } from "./install.js";
import { moment } from "./limits-words.js";
import { faceOf, load, onFaces } from "./openbot-faces.js";
import { lively } from "./openbot-life.js";
import { createTalk, hint } from "./openbot-talk.js";
import { HOW, alive, byUrgency, crew, doing, isSure, plans, SIGN, status } from "./openbot-words.js";
import { locale, plural, t } from "./words.js";

const $ = (id) => document.getElementById(id);
const HOME = "https://github.com/openbot-hub/openbot";
$("sign").innerHTML = `<svg viewBox="0 0 20 20" aria-hidden="true">${SIGN}</svg>`;
/** Logo OpenBota bierzemy na żywo z programu na tym komputerze. Gdy go tu nie ma, zostaje nasz rysunek. */
let logo;
async function sign(version) {
  if (logo === version) return;
  logo = version;
  const src = version === null ? null : await invoke("openbot_icon").catch(() => null);
  if (logo !== version) return;
  $("sign").classList.toggle("logo", Boolean(src));
  $("sign").querySelector("img")?.remove();
  if (src) $("sign").append(el("img", "", { src, alt: "", draggable: false }));
}

let view = null;
const install = createInstall(() => draw());
$("terms").before(install.progress("openbot"));

const RISK = t(
  "Zanim to włączysz: od tej chwili temu agentowi może wydawać polecenia każdy program uruchomiony na Twoim koncie na tym komputerze, nie tylko Dockyard. Wybór należy do Ciebie, a bez tego widget nadal pokazuje, czy OpenBot działa.",
  "Before you turn it on: from then on every program running under your account on this computer can give orders to that agent, not only Dockyard. The choice is yours, and without it the widget still shows whether OpenBot is running.",
);

/** Dlaczego nie ma agentów: krótko, co można zrobić i o czym trzeba wiedzieć. */
function why({ installed, running, scripts, agents, trouble, server }) {
  if (server) return distant(agents, trouble);
  if (!installed) return [t("Nie ma go na tym komputerze", "It is not on this computer"), t("OpenBot to osobny program z zespołem agentów AI. Gdy go zainstalujesz, zobaczysz tu, czy działa i co jego agenci mają w planach.", "OpenBot is a separate program with a team of AI agents. Once you install it, you will see here whether it is running and what its agents have planned.")];
  if (!running) return ["", t("Jego agenci czekają, aż go uruchomisz.", "Its agents are waiting for you to start it.")];
  if (!scripts || trouble === "notAllowed") return [t("OpenBot nie pokazuje swoich agentów", "OpenBot does not show its agents"), HOW, RISK];
  switch (trouble) {
    case "noNode": return [t("Lista agentów wymaga Node.js", "The list of agents needs Node.js"), t("OpenBot podaje ją poleceniem, które działa tylko z Node.js 18 lub nowszym. Zainstaluj go ze strony nodejs.org i uruchom Dockyard jeszcze raz.", "OpenBot gives it through a command that works only with Node.js 18 or newer. Install it from nodejs.org and start Dockyard again.")];
    case "closed": return [t("OpenBot nie podaje teraz listy agentów", "OpenBot is not giving its list of agents now"), `${t("Może dopiero się uruchamia, a może żaden agent na to nie pozwala.", "It may still be starting, or no agent allows it.")} ${HOW}`, RISK];
    case "silent": return [t("OpenBot nie odpowiedział na czas", "OpenBot did not answer in time"), t("Dockyard zapyta jeszcze raz.", "Dockyard will ask again.")];
    case "unclear": return [t("Nie da się odczytać listy agentów", "The list of agents cannot be read"), t("Zaktualizuj OpenBota i Node.js. Jeśli to nie pomoże, trzeba poczekać na nowszy Dockyard.", "Update OpenBot and Node.js. If that does not help, wait for a newer Dockyard.")];
    default: return agents ? null : ["", t("Sprawdzam agentów…", "Checking the agents…")];
  }
}

/** To samo o OpenBocie na serwerze. */
function distant(agents, trouble) {
  const again = t("W ustawieniach widgetu, pod zębatką, rozłącz serwer i wklej nowy adres i klucz.", "In the widget settings, under the gear, disconnect the server and paste a new address and key.");
  switch (trouble) {
    case "refused": return [t("Serwer nie przyjmuje klucza", "The server does not accept the key"), `${t("Pewnie ktoś go unieważnił w OpenBocie.", "Someone probably revoked it in OpenBot.")} ${again}`];
    case "notAllowed": return [t("Klucz nie obejmuje już żadnego agenta", "The key no longer covers any agent"), `${t("Utwórz w OpenBocie nowe połączenie i zaznacz agentów.", "Make a new connection in OpenBot and select the agents.")} ${again}`];
    case "away": return [t("Serwer nie odpowiada", "The server does not answer"), t("Może jest wyłączony albo nie ma internetu. Dockyard zapyta jeszcze raz.", "It may be off, or there is no internet. Dockyard will ask again.")];
    case null: return agents ? null : ["", t("Łączę z serwerem…", "Connecting to the server…")];
    default: return [t("Nie da się odczytać listy agentów", "The list of agents cannot be read"), t("Sprawdź w OpenBocie, czy połączenie ma uprawnienie „Tasks”, i zaktualizuj OpenBota na serwerze.", "Check in OpenBot that the connection has the Tasks permission, and update OpenBot on the server.")];
  }
}

/** Kiedy to było, krótko: „12:40” dzisiaj, a potem „pon.” i „25 gru”. */
const short = [{ hour: "numeric", minute: "2-digit" }, { weekday: "short" }, { day: "numeric", month: "short" }].map((parts) => new Intl.DateTimeFormat(locale, parts));
function ago(seconds, now) {
  const at = new Date(seconds * 1000);
  const days = Math.round((new Date(now).setHours(0, 0, 0, 0) - new Date(at).setHours(0, 0, 0, 0)) / 86_400_000);
  return short[days <= 0 ? 0 : days < 7 ? 1 : 2].format(at);
}

function card(agent, first, now) {
  const { name, active, paused, unsure } = agent;
  // Agent z serwera przyjmuje stąd polecenia, więc cała karta jest przyciskiem.
  const box = view.server ? el("button", "agent", { type: "button" }) : el("article", "agent");
  const head = el(view.server ? "span" : "header", "head");
  const face = faceOf(agent);
  const news = unread.includes(agent.id);
  face.classList.toggle("unread", news);
  box.dataset.id = agent.id;
  head.append(face, el("b", "", { textContent: name, title: name }), el("em", agent.status ?? "", { textContent: (news ? t("nowa odpowiedź", "new answer") : doing(agent, now)) || (view.server && agent.status === "ready" ? t("wolny", "free") : "") }));
  box.append(head);
  active.forEach((routine, index) => {
    const row = el("div", first && !index && routine.next ? "first" : "");
    row.append(el("span", "", { textContent: routine.name, title: routine.name }), el("time", "", { textContent: routine.next ? moment(routine.next, now) : "" }));
    box.append(row);
  });
  const rest = paused ? `${paused} ${plural(paused, ["wstrzymane zadanie", "wstrzymane zadania", "wstrzymanych zadań"], ["paused routine", "paused routines"])}` : active.length || view.server ? "" : t("Nie ma zaplanowanych zadań", "No routines planned");
  if (unsure) box.append(el("small", "", { textContent: t("Nie udało się sprawdzić godzin", "The times could not be checked") }));
  if (rest) box.append(el("small", "", { textContent: rest }));
  const last = view.server && chats.lasts[agent.id];
  if (last) {
    const words = el("span", "", { textContent: last.by === "person" ? `${t("Ty", "You")}: ${last.text}` : last.text });
    const row = el("div", "last");
    row.append(words, el("time", "", { textContent: ago(last.at, now) }));
    box.append(row);
  }
  return box;
}

const talk = createTalk({
  find: (id) => view?.agents?.find((agent) => agent.id === id),
  closed(id) {
    draw();
    [...$("list").children].find((node) => node.dataset.id === id)?.focus({ preventScroll: true });
  },
});
$("list").addEventListener("click", ({ target }) => {
  const id = target.closest("button.agent")?.dataset.id;
  if (id) talk.open(id);
});

const move = lively($("list"));
let open = false;
let unread = [];
let chats = { allowed: null, lasts: {} }; // rozmowy z OpenBota: czy je widać i kto co ostatnio powiedział
let drawn = "";
let pressed = false;
$("list").addEventListener("pointerdown", () => (pressed = true));
for (const over of ["pointerup", "pointercancel"]) {
  addEventListener(over, () => {
    if (!pressed) return;
    pressed = false;
    setTimeout(draw); // po kliknięciu
  });
}
function draw() {
  if (!view) return;
  const now = new Date();
  const list = plans(view, now);
  document.body.classList.toggle("running", alive(view));
  sign(view.installed ? (view.version ?? "") : null);
  $("state").textContent = [status(view), list.length && crew(list.length)].filter(Boolean).join(", ");
  $("version").hidden = view.server || !view.version;
  $("version").textContent = view.version ?? "";

  $("list").hidden = !list.length;
  // Wyróżniony jest najbliższy termin, a na górze stoją ci, co czekają albo pracują.
  const nearest = isSure(list) ? list[0] : null;
  const cards = byUrgency(list).map((agent) => card(agent, agent === nearest, now));
  const next = cards.map(({ outerHTML }) => outerHTML).join("");
  // Bez zmian lista zostaje, bo inaczej wracałaby na początek pod palcem. Wciśniętego przycisku też nie wymieniamy, bo kliknięcie by przepadło.
  if (next !== drawn && !pressed) {
    const held = $("list").contains(document.activeElement) && document.activeElement.dataset.id;
    $("list").replaceChildren(...cards);
    drawn = next;
    if (held) cards.find(({ dataset }) => dataset.id === held)?.focus({ preventScroll: true });
  }
  move(open);
  if (!view.server) talk.close(); // rozłączono serwer
  talk.draw();

  $("some").hidden = view.server || !list.length;
  $("far").hidden = !view.server || !list.length || chats.allowed === false;
  $("chats").hidden = !view.server || !list.length || chats.allowed !== false;
  $("older").hidden = view.server || !list.length || Boolean(view.trouble) || list.some((agent) => agent.status);
  const reason = why(view);
  $("why").hidden = !reason;
  const [title, text] = $("why").children;
  [title.textContent, text.textContent, $("risk").textContent] = [reason?.[0] ?? "", reason?.[1] ?? "", reason?.[2] ?? ""];
  if (view.installed || view.server) $("get").hidden = true;
  else install.dress($("get"), "openbot");
  $("terms").textContent = $("get").hidden || install.state("openbot") ? "" : TERMS;
  $("main").hidden = view.server && !view.installed; // na serwer nie da się stąd wejść
  $("main").textContent = view.installed ? t("Otwórz OpenBota", "Open OpenBot") : t("Zobacz OpenBota na GitHubie", "See OpenBot on GitHub");
}

/** Program przycina okno do karty, żeby puste miejsce nad nią przepuszczało kliknięcia. */
let settled = 0;
function fit() {
  if (!settled) invoke("quick_fit", { height: null });
  clearTimeout(settled);
  settled = setTimeout(() => {
    settled = 0;
    invoke("quick_fit", { height: document.body.offsetHeight });
  }, 120);
}
new ResizeObserver(fit).observe(document.body);

$("get").addEventListener("click", () => install.start("openbot"));
gear($("setup"), "openbot");
$("main").addEventListener("click", () => (view?.installed ? invoke("openbot_open") : invoke("open_from_popup", { target: HOME })));
addEventListener("keydown", ({ key }) => key === "Escape" && !talk.escape() && invoke("close_popup"));

let told = false; // zdarzenie jest nowsze od pierwszego odczytu
await listen("openbot", ({ payload }) => {
  told = true;
  view = payload;
  draw();
});
let heard = false;
await listen("openbot-unread", ({ payload }) => {
  heard = true;
  unread = payload;
  draw();
});
let learned = false;
await listen("openbot-chats", ({ payload }) => {
  learned = true;
  chats = payload;
  draw();
});
$("chats").append(hint());
onFaces(() => {
  drawn = "";
  draw();
});
/** Pasek i karteczka otwierają okienko od razu na rozmowie. */
async function aim() {
  const id = await invoke("openbot_about");
  if (!open) return;
  if (id && view?.server) talk.open(id, true);
  else talk.close();
}
install.ask();
talk.recall((await invoke("left_note"))?.drafts);
const missed = await invoke("openbot_unread");
if (!heard) unread = missed ?? [];
const lasts = await invoke("openbot_chats");
if (!learned && lasts) chats = lasts;
const first = await invoke("openbot_state");
if (!told) view = first;
draw();

let timer = 0; // terminy mijają, ale tylko wtedy, gdy ktoś patrzy
await listen("close", () => {
  open = false;
  move(false);
  invoke("leave_note", { note: { drafts: talk.rest() } });
  clearInterval(timer);
}, { target: { kind: "AnyLabel", label } });
onOpen(() => {
  open = true;
  clearTimeout(settled);
  settled = 0;
  fit();
  draw();
  aim();
  load(); // w folderze z obrazkami mogło się coś zmienić
  clearInterval(timer);
  timer = setInterval(draw, 20_000);
  invoke("openbot_check");
  install.ask();
});
