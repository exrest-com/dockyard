/**
 * Limity na pasku: każde konto to para złączonych pierścieni z logo, a obok liczby i to, co ktoś włączył w Centrum.
 * Konta stoją osobno, każde we własnym polu z własnym dymkiem i okienkiem, albo razem w jednym.
 */
import { el, invoke, listen } from "./common.js";
import { rings } from "./limits-ring.js";
import { brief, MAKERS, remaining, renewal, SIGN, spans, tone, why } from "./limits-words.js";
import { t } from "./words.js";

const WINDOWS = ["session", "week"];

/** Jedno konto. Leży w przycisku, więc w środku są tylko obrazki i napisy. */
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

function fill(box, list) {
  if (list.length !== box.childElementCount || list.some((node, index) => box.children[index] !== node)) box.replaceChildren(...list);
}

const say = (isle, lines) => {
  const text = lines.join("\n");
  if (isle.title !== text) [isle.title, isle.ariaLabel] = [text, lines.filter(Boolean).join(". ")];
};

/** `resized` woła, gdy zmieniły się podpisy, a z nimi szerokość, a `ready`, gdy o każdym koncie już coś wiadomo. `opens` podpina pod pole okienko o jednym koncie albo o wszystkich. */
export function createLimits(box, resized, opens, ready) {
  const field = (id) => {
    const isle = el("button", "limits-isle island glass");
    opens(isle, id);
    return isle;
  };
  const gauges = new Map(); // konto → jego elementy
  const whole = field(null);
  let view = null;
  let shape = null;

  function draw() {
    if (!view) return;
    const { sources, options } = view;
    const now = new Date();
    const list = visible(sources);
    for (const source of list) if (!gauges.has(source.id)) gauges.set(source.id, { ...gauge(source.kind), isle: field(source.id) });
    const nodes = list.map(({ id }) => gauges.get(id).node);
    const apart = options.apart && nodes.length > 0;
    if (apart) for (const { id } of list) fill(gauges.get(id).isle, [gauges.get(id).node]);
    else if (nodes.length) fill(whole, nodes);
    else whole.innerHTML = `<svg class="sign" viewBox="0 0 20 20" aria-hidden="true">${SIGN}</svg>`;
    fill(box, apart ? list.map(({ id }) => gauges.get(id).isle) : [whole]);
    for (const id of gauges.keys()) if (!list.some((source) => source.id === id)) gauges.delete(id);
    box.classList.toggle("brand", options.brand);
    Object.assign(box.dataset, { detail: options.detail, windows: options.windows, size: options.size });
    const numbers = options.detail !== "rings";

    const title = [t("Limity", "Limits")];
    let [first, least] = [null, 101];
    for (const source of list) {
      const { id, kind, usage, trouble, busy } = source;
      const { node, ring, name, lines, info } = gauges.get(id);
      const names = spans(usage);
      // Niektóre plany mają tylko jeden limit. Wtedy widać go zawsze, bo pusty pierścień wygląda jak zużyty.
      const only = kind !== "claude" && WINDOWS.filter((key) => usage?.[key]);
      const shows = only?.length === 1 ? only[0] : options.windows;
      const seen = (key) => shows === "both" || shows === key;
      node.dataset.shows = shows;
      let low = 100;
      const about = [`${MAKERS[kind][0]}${source.who ? `, ${source.who}` : ""}`];
      for (const key of WINDOWS) {
        const value = remaining(usage?.[key], now);
        const level = tone(value, usage);
        const whole = value === null ? null : Math.round(value);
        ring.set(key, value, level);
        if (seen(key)) low = Math.min(low, value ?? 100);
        const [tag, number, time] = lines[key].children;
        // Przy wyczerpanym limicie najważniejsze jest to, kiedy wróci, więc termin stoi zamiast nazwy.
        const resets = value !== null && usage[key].resets;
        const late = level === "hot" && resets && !options.reset;
        lines[key].className = `line ${level}`;
        tag.textContent = late ? brief(resets, now) : names[key].short;
        number.innerHTML = whole === null ? "–" : `${whole}<small>%</small>`;
        time.textContent = options.reset && resets ? brief(resets, now) : "";
        time.hidden = !time.textContent;
        // Okno, którego plan nie ma, nie zajmuje wiersza. Dymek mówi też o tym, którego ktoś nie chce na pasku.
        const lacks = Boolean(usage && kind !== "claude" && !usage[key]);
        lines[key].hidden = lacks || !seen(key);
        if (usage && !lacks) about.push(`${names[key].full}: ${whole === null ? t("nie wiadomo", "unknown") : t(`zostało ${whole}%`, `${whole}% left`)}. ${renewal(usage[key], now)}`);
      }
      // Bez programu nie będzie też liczb, więc nie trzymamy na nie miejsca.
      info.hidden = trouble === "missing" || !numbers;
      name.hidden = !options.name || !numbers;
      name.textContent = source.who?.split("@")[0] ?? MAKERS[kind][0];
      node.classList.toggle("stale", Boolean(usage && trouble));
      if (trouble) about.push(why(source)[0]);
      else if (!usage) about.push(busy ? t("Sprawdzam…", "Checking…") : t("Jeszcze nie sprawdzone", "Not checked yet"));
      if (apart) say(gauges.get(id).isle, about);
      else title.push("", ...about);
      if (low < least) [first, least] = [id, low];
    }
    // Gdy miejsca starcza na jedno konto, zostaje to, którego limit skończy się najwcześniej.
    for (const { id } of list) {
      const { isle, node } = gauges.get(id);
      isle.classList.toggle("rest", id !== first);
      node.classList.toggle("rest", !apart && id !== first);
    }
    if (!list.length) title.push(t("Wybierz konta w Centrum Dockyard, w dziale Widgety.", "Choose accounts in Dockyard Center, in the Widgets section."));
    if (!apart) say(whole, title);

    // Inne konto na wierzchu ma własne szkło, więc trzeba je na nowo zgrać z pulpitem.
    const next = [shapeOf(box), first, ...list.map(({ id }) => id)].join(" ");
    if (next !== shape) {
      shape = next;
      resized();
    }
  }

  let told = false; // zdarzenie jest nowsze od pierwszego odczytu
  const take = (next) => {
    view = next;
    draw();
    if (view?.sources.every(({ on, usage, trouble }) => !on || usage || trouble)) ready();
  };
  listen("limits", ({ payload }) => {
    told = true;
    take(payload);
  }).then(() => invoke("limits_state")).then((first) => told || take(first), (reason) => console.error(reason));
  return { draw };
}

/** Od czego zależy szerokość. Z procentów liczy się tylko to, ile mają znaków: na niskim pasku nie mają stałego miejsca. */
export const shapeOf = (box) => `${box.dataset.detail} ${box.dataset.windows} ${box.dataset.size} ${box.childElementCount} ${box.querySelectorAll(".account").length} ` + [...box.querySelectorAll(".account")].map(({ children: [, name, info] }) => [name.hidden || name.textContent, info.hidden || [...info.children].map((line) => line.hidden || [...line.children].map((one) => one.hidden || (one.localName === "b" ? one.textContent.length : one.textContent)).join("/")).join("|")].join(":")).join(" ");
