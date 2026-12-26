/** Okienko z limitami Claude: ile poszło, kiedy się odnowi i co zrobić, gdy nie ma liczb. */
import { el, invoke, label, listen, onOpen } from "./common.js";
import { moment, renewal, SAND, TROUBLES, used } from "./limits-words.js";
import { t } from "./words.js";

const $ = (id) => document.getElementById(id);
$("sign").innerHTML = SAND;

let view = null;
const rows = new Map(); // nazwa limitu → wiersz, żeby pasek mógł płynnie urosnąć

function row(name) {
  if (!rows.has(name)) {
    const node = el("div", "limit meter");
    node.innerHTML = `<div><b></b><span>${t("zużyte", "used")}<strong></strong></span></div><i role="progressbar" aria-valuemin="0" aria-valuemax="100"></i><small></small>`;
    node.querySelector("b").textContent = name;
    node.querySelector("i").ariaLabel = name;
    rows.set(name, node);
  }
  return rows.get(name);
}

function limit(name, window, { warning, critical }, now) {
  const node = row(name);
  const value = used(window, now);
  const known = value !== null;
  node.querySelector("strong").textContent = known ? `${Math.round(value)}%` : "–";
  node.querySelector("small").textContent = renewal(window, now);
  if (known) node.querySelector("i").ariaValueNow = Math.round(value);
  else node.querySelector("i").removeAttribute("aria-valuenow");
  node.classList.toggle("unknown", !known);
  node.classList.toggle("warm", known && value >= warning && value < critical);
  node.classList.toggle("hot", known && value >= critical);
  node.style.setProperty("--part", value ?? 0);
  return node;
}

function draw() {
  if (!view) return;
  const { usage, trouble, seen, busy } = view;
  const now = new Date();
  document.body.classList.toggle("busy", busy);
  $("plan").hidden = !usage?.plan;
  $("plan").textContent = usage?.plan ?? "";

  $("list").hidden = !usage;
  if (usage) {
    const all = [[t("5 godzin", "5 hours"), usage.session], [t("Tydzień", "Week"), usage.week], ...usage.models.map((model) => [t(`Tydzień, tylko ${model.name}`, `Week, ${model.name} only`), model])];
    const list = all.map(([name, window]) => limit(name, window, usage, now));
    if (list.length !== $("list").childElementCount || list.some((node, index) => $("list").children[index] !== node)) $("list").replaceChildren(...list);
  }

  $("empty").hidden = Boolean(usage);
  const [title, text] = trouble ? TROUBLES[trouble] : [t("Sprawdzam limity…", "Checking the limits…"), t("To potrwa kilka sekund.", "This will take a few seconds.")];
  $("empty").querySelector("b").textContent = title;
  $("empty").querySelector("p").textContent = text;
  $("get").hidden = trouble !== "missing";

  $("trouble").hidden = !(usage && trouble);
  $("trouble").textContent = usage && trouble ? `${title}. ${text}` : "";
  $("seen").textContent = busy ? t("Sprawdzam…", "Checking…") : !seen ? "" : now / 1000 - seen < 60 ? t("Sprawdzono przed chwilą", "Checked just now") : `${t("Sprawdzono", "Checked")} ${moment(seen, now)}`;
  $("check").disabled = busy;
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

$("check").addEventListener("click", () => invoke("limits_check", { now: true }));
$("get").addEventListener("click", () => invoke("open_from_popup", { target: "https://claude.com/product/claude-code" }));
addEventListener("keydown", ({ key }) => key === "Escape" && invoke("close_popup"));

let told = false; // zdarzenie jest nowsze od pierwszego odczytu
await listen("limits", ({ payload }) => {
  told = true;
  view = payload;
  draw();
});
const first = await invoke("limits_state");
if (!told) view = first;
draw();

let timer = 0; // „za 2 godz. 5 min” się starzeje, ale tylko wtedy, gdy ktoś patrzy
await listen("close", () => clearInterval(timer), { target: { kind: "AnyLabel", label } });
onOpen(() => {
  clearTimeout(settled);
  settled = 0;
  fit();
  draw();
  clearInterval(timer);
  timer = setInterval(draw, 20_000);
  invoke("limits_check", { now: false });
});
