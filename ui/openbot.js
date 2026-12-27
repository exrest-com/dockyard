/** Okienko OpenBota: czy działa, co planują jego agenci i co zrobić, gdy ich nie widać. */
import { el, invoke, label, listen, onOpen } from "./common.js";
import { gear } from "./gear.js";
import { createInstall, TERMS } from "./install.js";
import { moment } from "./limits-words.js";
import { faceOf, lively } from "./openbot-faces.js";
import { byUrgency, crew, doing, isSure, plans, SIGN, status } from "./openbot-words.js";
import { plural, t } from "./words.js";

const $ = (id) => document.getElementById(id);
const HOME = "https://github.com/openbot-hub/openbot";
$("sign").innerHTML = `<svg viewBox="0 0 20 20" aria-hidden="true">${SIGN}</svg>`;

let view = null;
const install = createInstall(() => draw());

/** Nazwy ustawień są takie jak w OpenBocie; on też ma polską wersję. */
const HOW = t(
  "Jeśli chcesz widzieć tu agentów i ich zadania, otwórz w OpenBocie ustawienia agenta, dział „Dostęp”, i włącz „Lokalne skrypty”. Po angielsku to „Permissions” i „Local scripts”.",
  "If you want to see agents and their routines here, open the agent's settings in OpenBot, go to Permissions and turn on Local scripts.",
);
const RISK = t(
  "Zanim to włączysz: od tej chwili temu agentowi może wydawać polecenia każdy program uruchomiony na Twoim koncie na tym komputerze, nie tylko Dockyard. Wybór należy do Ciebie, a bez tego widget nadal pokazuje, czy OpenBot działa.",
  "Before you turn it on: from then on every program running under your account on this computer can give orders to that agent, not only Dockyard. The choice is yours, and without it the widget still shows whether OpenBot is running.",
);

/** Dlaczego nie ma agentów: krótko, co można zrobić i o czym trzeba wiedzieć. */
function why({ installed, running, scripts, agents, trouble }) {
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

function card(agent, first, now) {
  const { name, active, paused, unsure } = agent;
  const box = el("article", "agent");
  const head = el("header");
  head.append(faceOf(agent), el("b", "", { textContent: name, title: name }), el("em", agent.status ?? "", { textContent: doing(agent, now) }));
  box.append(head);
  active.forEach((routine, index) => {
    const row = el("div", first && !index && routine.next ? "first" : "");
    row.append(el("span", "", { textContent: routine.name, title: routine.name }), el("time", "", { textContent: routine.next ? moment(routine.next, now) : "" }));
    box.append(row);
  });
  const rest = paused ? `${paused} ${plural(paused, ["wstrzymane zadanie", "wstrzymane zadania", "wstrzymanych zadań"], ["paused routine", "paused routines"])}` : active.length ? "" : t("Nie ma zaplanowanych zadań", "No routines planned");
  if (unsure) box.append(el("small", "", { textContent: t("Nie udało się sprawdzić godzin", "The times could not be checked") }));
  if (rest) box.append(el("small", "", { textContent: rest }));
  return box;
}

const move = lively($("list"));
let open = false;
let drawn = "";
function draw() {
  if (!view) return;
  const now = new Date();
  const list = plans(view, now);
  document.body.classList.toggle("running", view.running);
  $("state").textContent = [status(view), list.length && crew(list.length)].filter(Boolean).join(", ");
  $("version").hidden = !view.version;
  $("version").textContent = view.version ?? "";

  $("list").hidden = !list.length;
  // Wyróżniony jest najbliższy termin, a na górze stoją ci, co czekają albo pracują.
  const nearest = isSure(list) ? list[0] : null;
  const cards = byUrgency(list).map((agent) => card(agent, agent === nearest, now));
  const next = cards.map(({ outerHTML }) => outerHTML).join("");
  if (next !== drawn) $("list").replaceChildren(...cards); // inaczej lista wracałaby na początek pod palcem
  drawn = next;
  move(open);

  $("some").hidden = !list.length;
  $("older").hidden = !list.length || Boolean(view.trouble) || list.some((agent) => agent.status);
  const reason = why(view);
  $("why").hidden = !reason;
  const [title, text] = $("why").children;
  [title.textContent, text.textContent, $("risk").textContent] = [reason?.[0] ?? "", reason?.[1] ?? "", reason?.[2] ?? ""];
  if (view.installed) $("get").hidden = true;
  else install.dress($("get"), "openbot");
  $("terms").textContent = install.trouble("openbot") || ($("get").hidden ? "" : TERMS);
  $("main").hidden = false;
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
addEventListener("keydown", ({ key }) => key === "Escape" && invoke("close_popup"));

let told = false; // zdarzenie jest nowsze od pierwszego odczytu
await listen("openbot", ({ payload }) => {
  told = true;
  view = payload;
  draw();
});
install.ask();
const first = await invoke("openbot_state");
if (!told) view = first;
draw();

let timer = 0; // terminy mijają, ale tylko wtedy, gdy ktoś patrzy
await listen("close", () => {
  open = false;
  move(false);
  clearInterval(timer);
}, { target: { kind: "AnyLabel", label } });
onOpen(() => {
  open = true;
  clearTimeout(settled);
  settled = 0;
  fit();
  draw();
  clearInterval(timer);
  timer = setInterval(draw, 20_000);
  invoke("openbot_check");
  install.ask();
});
