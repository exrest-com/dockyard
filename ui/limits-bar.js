/** Limity Claude na pasku: dwa zegary jak przy obciążeniu, okno pięciu godzin i tydzień. */
import { invoke, listen } from "./common.js";
import { brief, renewal, SAND, TROUBLES, used } from "./limits-words.js";
import { meter } from "./meters.js";

const NAMES = [["session", "5 godz.", "Okno 5 godzin"], ["week", "Tydzień", "Tydzień"]];

/** `resized` woła, gdy zmienił się podpis, a z nim szerokość. */
export function createLimits(box, resized) {
  box.innerHTML = SAND;
  // Cały widget to jeden przycisk, więc zegary w środku są tylko obrazkami.
  const gauges = NAMES.map(([key, name, full]) => ({ key, name, full, ...meter(name, { calm: true, tag: "span" }) }));
  for (const { node } of gauges) {
    node.ariaHidden = "true";
    box.append(node);
  }

  let view = null;
  function draw() {
    if (!view) return;
    const { usage, trouble, busy } = view;
    const now = new Date();
    const values = gauges.map(({ key }) => used(usage?.[key], now));
    let moved = false;
    gauges.forEach(({ key, name, node, set, miss }, index) => {
      const [value, tag] = [values[index], node.lastElementChild];
      set(value === null ? null : Math.round(value), "", usage && [usage.warning, usage.critical]);
      if (value === null) miss();
      // Przy wyczerpanym limicie ważniejsze od nazwy jest to, kiedy wróci.
      const resets = value !== null && value >= usage.critical && usage[key].resets;
      const text = resets ? brief(resets, now) : name;
      if (tag.textContent !== text) [tag.textContent, moved] = [text, true];
    });
    // Gdy miejsca starcza na jeden zegar, zostaje ten, którego limit skończy się wcześniej.
    gauges.forEach(({ node }, index) => node.classList.toggle("rest", index === (values[1] > values[0] ? 0 : 1)));
    box.classList.toggle("stale", Boolean(usage && trouble));

    const lines = usage
      ? gauges.map(({ key, full }, index) => `${full}: ${values[index] === null ? "nie wiadomo" : `${Math.round(values[index])}%`}. ${renewal(usage[key], now)}`)
      : [trouble ? TROUBLES[trouble][0] : busy ? "Sprawdzam…" : "Jeszcze nie sprawdzone"];
    if (usage && trouble) lines.push(TROUBLES[trouble][0]);
    const title = ["Limity Claude", ...lines].join("\n");
    if (box.title !== title) [box.title, box.ariaLabel] = [title, title.replaceAll("\n", ". ")];
    if (moved) resized();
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
