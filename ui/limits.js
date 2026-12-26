/** Okienko z limitami każdego konta: ile poszło, kiedy się odnowi i co zrobić, gdy nie ma liczb. */
import { el, invoke, label, listen, onOpen } from "./common.js";
import { logo } from "./limits-ring.js";
import { MAKERS, moment, owner, renewal, SIGN, spans, tone, used, why } from "./limits-words.js";
import { t } from "./words.js";

const $ = (id) => document.getElementById(id);
$("sign").innerHTML = `<svg viewBox="0 0 20 20" aria-hidden="true">${SIGN}</svg>`;

let view = null;
const boxes = new Map(); // konto → jego karta i wiersze, żeby paski mogły płynnie urosnąć

function boxOf({ id, kind }) {
  if (!boxes.has(id)) {
    const node = el("article", "source", { innerHTML: `<header>${logo(kind)}<span><b></b><small></small></span><span class="plan"></span></header><div></div><p role="status"></p>` });
    node.querySelector("b").textContent = MAKERS[kind][0];
    node.dataset.kind = kind;
    boxes.set(id, { node, rows: new Map() });
  }
  return boxes.get(id);
}

function row(rows, key) {
  if (!rows.has(key)) {
    const node = el("div", "limit meter");
    node.innerHTML = `<div><b></b><span>${t("zużyte", "used")}<strong></strong></span></div><i role="progressbar" aria-valuemin="0" aria-valuemax="100"></i><small></small>`;
    rows.set(key, node);
  }
  return rows.get(key);
}

function limit(rows, name, window, usage, now) {
  const node = row(rows, name);
  const value = used(window, now);
  const known = value !== null;
  const bar = node.querySelector("i");
  node.querySelector("b").textContent = bar.ariaLabel = name;
  node.querySelector("strong").textContent = known ? `${Math.round(value)}%` : "–";
  node.querySelector("small").textContent = renewal(window, now);
  if (known) bar.ariaValueNow = Math.round(value);
  else bar.removeAttribute("aria-valuenow");
  node.className = `limit meter ${tone(value, usage)} ${known ? "" : "unknown"}`;
  node.style.setProperty("--part", value ?? 0);
  return node;
}

/** Podmienia tylko wtedy, gdy coś przybyło albo ubyło, bo inaczej paski rosłyby od zera. */
function fill(box, list) {
  if (list.length !== box.childElementCount || list.some((node, index) => box.children[index] !== node)) box.replaceChildren(...list);
}

function card(source, now) {
  const { usage, trouble, kind } = source;
  const { node, rows } = boxOf(source);
  const [head, list, note] = node.children;
  head.querySelector("small").textContent = owner(source);
  head.lastElementChild.hidden = !usage?.plan;
  head.lastElementChild.textContent = usage?.plan ?? "";
  const names = spans(usage);
  // Claude zawsze ma oba okna, więc brak jednego to brak odpowiedzi. U innych zależy to od planu.
  const main = ["session", "week"].filter((key) => usage && (kind === "claude" || usage[key])).map((key) => [names[key].full, usage[key]]);
  const models = (usage?.models ?? []).map((model) => [kind === "claude" ? t(`Tydzień, tylko ${model.name}`, `Week, ${model.name} only`) : model.name, model]);
  fill(list, [...main, ...models].map(([name, window]) => limit(rows, name, window, usage, now)));
  note.hidden = Boolean(usage && !trouble);
  note.textContent = trouble ? why(source).join(". ").replace("?.", "?") : usage ? "" : t("Sprawdzam limity…", "Checking the limits…");
  return node;
}

function draw() {
  if (!view) return;
  const now = new Date();
  const one = view.sources.filter(({ id }) => id === view.about);
  const sources = one.length ? one : view.sources;
  // Program, którego nie ma, nie zajmuje miejsca. Chyba że nie ma żadnego.
  const there = sources.filter(({ trouble, chosen, on }) => trouble !== "missing" || (chosen && on));
  const alone = there.length ? null : sources[0];
  const busy = sources.some((source) => source.busy);
  document.body.classList.toggle("busy", busy);
  document.body.classList.toggle("brand", view.options.brand);

  $("list").hidden = Boolean(alone);
  fill($("list"), there.map((source) => card(source, now)));
  $("empty").hidden = !alone;
  if (alone) [$("empty").querySelector("b").textContent, $("empty").querySelector("p").textContent] = why(alone);
  $("get").hidden = alone?.kind !== "claude"; // przycisk prowadzi do Claude Code

  // Najstarsza z pokazanych odpowiedzi, żeby żadna liczba nie udawała świeższej.
  const seen = Math.min(...there.filter(({ usage }) => usage).map(({ seen }) => seen));
  $("seen").textContent = busy ? t("Sprawdzam…", "Checking…") : !Number.isFinite(seen) ? "" : now / 1000 - seen < 60 ? t("Sprawdzono przed chwilą", "Checked just now") : `${t("Sprawdzono", "Checked")} ${moment(seen, now)}`;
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
$("setup").addEventListener("click", () => invoke("limits_settings"));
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
