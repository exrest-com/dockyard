/** Limity na pasku: każde konto to para złączonych pierścieni z logo, a obok liczby i to, co ktoś włączył w Centrum. */
import { el, invoke, listen } from "./common.js";
import { rings } from "./limits-ring.js";
import { brief, MAKERS, renewal, SIGN, spans, tone, used, why } from "./limits-words.js";
import { t } from "./words.js";

const WINDOWS = ["session", "week"];

/** Jedno konto. Cały widget to jeden przycisk, więc w środku są tylko obrazki i napisy. */
function gauge(kind) {
  const node = el("span", "account", { ariaHidden: "true" });
  const ring = rings(kind);
  const info = el("span", "info");
  const name = el("em", "who");
  const lines = Object.fromEntries(WINDOWS.map((key) => [key, el("span", "line", { innerHTML: "<i></i><b></b><time></time>" })]));
  info.append(...Object.values(lines));
  node.append(ring.node, name, info);
  return { node, ring, name, lines, info };
}

/** Kogo pokazać. Konto bez liczb zajmuje miejsce tylko wtedy, gdy ktoś je wybrał albo nie ma nic lepszego. */
export function visible(sources) {
  const on = sources.filter(({ on }) => on);
  const good = on.filter(({ usage, chosen }) => usage || chosen);
  return good.length ? good : on.slice(0, 1);
}

/** `resized` woła, gdy zmieniły się podpisy, a z nimi szerokość. */
export function createLimits(box, resized) {
  const gauges = new Map(); // konto → jego elementy
  let view = null;
  let shape = null;

  function draw() {
    if (!view) return;
    const { sources, options } = view;
    const now = new Date();
    const list = visible(sources);
    for (const source of list) if (!gauges.has(source.id)) gauges.set(source.id, gauge(source.kind));
    const nodes = list.map(({ id }) => gauges.get(id).node);
    if (!nodes.length) box.innerHTML = `<svg class="sign" viewBox="0 0 20 20" aria-hidden="true">${SIGN}</svg>`;
    else if (nodes.length !== box.childElementCount || nodes.some((node, index) => box.children[index] !== node)) box.replaceChildren(...nodes);
    for (const id of gauges.keys()) if (!list.some((source) => source.id === id)) gauges.delete(id);
    box.classList.toggle("brand", options.brand);

    const title = [t("Limity", "Limits")];
    let [first, most] = [null, -1];
    for (const source of list) {
      const { id, kind, usage, trouble, busy } = source;
      const { node, ring, name, lines, info } = gauges.get(id);
      const names = spans(usage);
      let peak = 0;
      title.push("", `${MAKERS[kind][0]}${source.who ? `, ${source.who}` : ""}`);
      for (const key of WINDOWS) {
        const value = used(usage?.[key], now);
        const level = tone(value, usage);
        const whole = value === null ? null : Math.round(value);
        ring.set(key, value, level);
        peak = Math.max(peak, value ?? 0);
        const [tag, number, time] = lines[key].children;
        // Przy wyczerpanym limicie najważniejsze jest to, kiedy wróci, więc termin stoi zamiast nazwy.
        const resets = value !== null && usage[key].resets;
        const late = level === "hot" && resets && !options.reset;
        lines[key].className = `line ${level}`;
        tag.textContent = late ? brief(resets, now) : names[key].short;
        number.textContent = whole === null ? "–" : `${whole}%`;
        number.hidden = !options.percent;
        time.textContent = options.reset && resets ? brief(resets, now) : "";
        time.hidden = !time.textContent;
        // Okno, którego plan nie ma, nie zajmuje wiersza.
        lines[key].hidden = Boolean(usage && kind !== "claude" && !usage[key]);
        if (usage && !lines[key].hidden) title.push(`${names[key].full}: ${whole === null ? t("nie wiadomo", "unknown") : `${whole}%`}. ${renewal(usage[key], now)}`);
      }
      info.hidden = !options.percent && !options.reset;
      name.hidden = !options.name;
      name.textContent = source.who?.split("@")[0] ?? MAKERS[kind][0];
      node.classList.toggle("stale", Boolean(usage && trouble));
      if (trouble) title.push(why(source)[0]);
      else if (!usage) title.push(busy ? t("Sprawdzam…", "Checking…") : t("Jeszcze nie sprawdzone", "Not checked yet"));
      if (peak > most) [first, most] = [node, peak];
    }
    // Gdy miejsca starcza na jedno konto, zostaje to, którego limit skończy się najwcześniej.
    for (const node of nodes) node.classList.toggle("rest", node !== first);
    if (!list.length) title.push(t("Wybierz konta w Centrum Dockyard, w dziale Widgety.", "Choose accounts in Dockyard Center, in the Widgets section."));

    const text = title.join("\n");
    if (box.title !== text) [box.title, box.ariaLabel] = [text, title.filter(Boolean).join(". ")];
    const next = shapeOf(box);
    if (next !== shape) {
      shape = next;
      resized();
    }
  }

  let told = false; // zdarzenie jest nowsze od pierwszego odczytu
  const take = (next) => {
    view = next;
    draw();
  };
  listen("limits", ({ payload }) => {
    told = true;
    take(payload);
  }).then(() => invoke("limits_state")).then((first) => told || take(first), (reason) => console.error(reason));
  return { draw };
}

/** Od czego zależy szerokość. Z procentów liczy się tylko to, ile mają znaków: na niskim pasku nie mają stałego miejsca. */
export const shapeOf = (box) => `${box.childElementCount} ` + [...box.querySelectorAll(".account")].map(({ children: [, name, info] }) => [name.hidden || name.textContent, info.hidden || [...info.children].map((line) => line.hidden || [...line.children].map((one) => one.hidden || (one.localName === "b" ? one.textContent.length : one.textContent)).join("/")).join("|")].join(":")).join(" ");
