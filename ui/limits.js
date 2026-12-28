/** Okienko z limitami każdego konta: ile zostało, kiedy się odnowi i co zrobić, gdy nie ma liczb. */
import { el, invoke, label, listen, onOpen } from "./common.js";
import { gear } from "./gear.js";
import { createInstall, TERMS } from "./install.js";
import { logo } from "./limits-ring.js";
import { MAKERS, moment, owner, remaining, renewal, SIGN, spans, tone, why } from "./limits-words.js";
import { t } from "./words.js";

const $ = (id) => document.getElementById(id);
$("sign").innerHTML = `<svg viewBox="0 0 20 20" aria-hidden="true">${SIGN}</svg>`;

let view = null;
const install = createInstall(() => draw());
const boxes = new Map(); // konto → jego karta i wiersze, żeby paski mogły płynnie urosnąć

function boxOf({ id, kind }) {
  if (!boxes.has(id)) {
    const node = el("article", "source", { innerHTML: `<header>${logo(kind)}<span><b></b><small></small></span><span class="plan"></span></header><div></div><p role="status"></p>` });
    node.append(install.progress(kind), install.button(kind));
    node.querySelector("b").textContent = MAKERS[kind][0];
    node.dataset.kind = kind;
    boxes.set(id, { node, rows: new Map() });
  }
  return boxes.get(id);
}

function row(rows, key) {
  if (!rows.has(key)) {
    const node = el("div", "limit meter");
    node.innerHTML = `<div><b></b><span>${t("zostało", "left")}<strong></strong></span></div><i role="progressbar" aria-valuemin="0" aria-valuemax="100"></i><small></small>`;
    rows.set(key, node);
  }
  return rows.get(key);
}

function limit(rows, name, window, usage, now) {
  const node = row(rows, name);
  const value = remaining(window, now);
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

/** `taken`: programy, które mają już guzik na którejś z pokazanych kart. */
function card(source, now, taken) {
  const { usage, trouble, kind } = source;
  const { node, rows } = boxOf(source);
  const [head, list, note, going, get] = node.children;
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
  // Program jest jeden dla wszystkich kont, więc guzik stoi raz: przy pierwszym pokazanym, któremu się przyda.
  install.dress(get, kind, { stale: trouble === "unclear" });
  get.hidden ||= taken.has(kind) || (trouble !== "missing" && install.step(kind) === "install");
  const here = !get.hidden || (install.state(kind) === "done" && !taken.has(kind)); // po udanej instalacji guzika już nie ma
  if (here) taken.add(kind);
  if (here) delete going.dataset.off;
  else going.dataset.off = "yes";
  if (!get.hidden && trouble === "missing" && !install.state(kind)) note.textContent += ` ${TERMS}`;
  return node;
}

let going = null; // postęp przy jedynym programie, którego brakuje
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
  const taken = new Set();
  fill($("list"), there.map((source) => card(source, now, taken)));
  $("empty").hidden = !alone;
  $("empty").classList.toggle("done", Boolean(alone) && install.state(alone.kind) === "done"); // „Brak programu” już nie jest prawdą
  if (alone) [$("empty").querySelector("b").textContent, $("empty").querySelector("p").textContent] = why(alone);
  if (alone) {
    install.dress($("get"), alone.kind);
    if (going?.dataset.kind !== alone.kind) {
      going?.remove();
      going = install.progress(alone.kind);
      going.dataset.kind = alone.kind;
      $("get").before(going);
    }
    $("terms").textContent = $("get").hidden || install.state(alone.kind) ? "" : TERMS;
  }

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
$("get").addEventListener("click", () => install.start((view.sources.find(({ id }) => id === view.about) ?? view.sources[0]).kind));
gear($("setup"), "limits");
addEventListener("keydown", ({ key }) => key === "Escape" && invoke("close_popup"));

let told = false; // zdarzenie jest nowsze od pierwszego odczytu
await listen("limits", ({ payload }) => {
  told = true;
  view = payload;
  draw();
});
install.ask();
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
  install.ask();
  install.check();
});
