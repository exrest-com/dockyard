/** Tablica w dziale „Wygląd”: elementy paska w trzech częściach i te schowane. Przeciąga się je albo wybiera i ustawia przyciskami.
 *  Sama niczego nie pamięta: co gdzie stoi, mówi `see()`, a każda zmiana idzie przez `move`, `hide` i `resize` z center-look.js. */
import { el } from "./common.js";
import { t } from "./words.js";

const PARTS = [["left", t("Z lewej", "Left")], ["center", t("Na środku", "Middle")], ["right", t("Z prawej", "Right")]];
const calm = matchMedia("(prefers-reduced-motion: reduce)");
const draw = (path) => `<svg viewBox="0 0 20 20" aria-hidden="true">${path}</svg>`;
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

/** `names` i `icon(name)` opisują elementy, `edges` ich szerokości, a `picture` to szerokość samego obrazka.
 *  `more()` to dopisek do podpowiedzi. `see()` podaje nazwy w częściach i schowane, `hides(name)` mówi, czy element da się schować, a `width(name)`, jaki jest szeroki.
 *  `move(name, area, next)` stawia element przed `next`, też schowany, a `step(name, way)` przesuwa o jedno miejsce, także do sąsiedniej części.
 *  `peek(name, area, next)` pokazuje to samo na podglądzie na czas przeciągania, a `pick(name)` go tam podświetla. */
export function createBoard({ names, icon, edges, picture, see, more = () => "", hides, width, move, step, hide, show, resize, peek, pick }) {
  const node = el("div", "board");
  const lanes = {};
  const columns = PARTS.map(([area, text]) => {
    const column = el("div", "column", { role: "group", ariaLabel: text });
    column.append(el("small", "", { textContent: text, ariaHidden: "true" }), (lanes[area] = el("div", "lane")));
    lanes[area].dataset.empty = t("Upuść tutaj", "Drop here");
    column.dataset.area = area;
    return column;
  });
  const tray = el("div", "tray", { role: "group", ariaLabel: t("Schowane", "Hidden") });
  const about = el("small", "", { textContent: t("Schowane", "Hidden") });
  tray.dataset.area = "hidden";
  tray.append(about, (lanes.hidden = el("div", "lane")));
  lanes.hidden.dataset.empty = t("Nic. Przeciągnij tu to, czego nie chcesz na pasku.", "Nothing. Drag here what you do not want on the bar.");
  const table = el("div", "columns");
  table.append(...columns);

  const chips = new Map(Object.entries(names).map(([name, text]) => {
    const chip = el("button", "chip", { type: "button", title: text, innerHTML: draw(icon(name)) });
    chip.append(el("span", "", { textContent: text }));
    chip.dataset.chip = name;
    return [name, chip];
  }));

  let chosen = "";
  let keyed = false; // ostatnio rządziła klawiatura, więc podpowiedź mówi o klawiszach
  let held = null;
  let seen = null; // co stoi na tablicy

  const where = (name) => Object.keys(seen ?? {}).find((area) => seen[area].includes(name));

  /* ---- ustawienia wybranego ---- */

  const button = (text, look, run) => {
    const made = el("button", look, { type: "button", textContent: text });
    made.addEventListener("click", () => made.ariaDisabled !== "true" && run());
    return made;
  };
  const arrow = (text, path, way) => Object.assign(button("", "round", () => step(chosen, way)), { innerHTML: draw(path), title: text, ariaLabel: text });
  const tune = el("div", "tune", { role: "group" });
  const tip = el("small");
  const spots = PARTS.map(([area, text]) => Object.assign(button(text, "quiet", () => area !== where(chosen) && move(chosen, area, area === "right" ? seen.right[0] : null)), { area }));
  const spot = el("div", "chips", { role: "group", ariaLabel: t("Część paska", "Part of the bar") });
  spot.append(...spots);
  const [sooner, later] = [arrow(t("Wcześniej", "Earlier"), '<path d="M12 5.500 7.500 10l4.500 4.500"/>', -1), arrow(t("Później", "Later"), '<path d="M8 5.500l4.500 4.500L8 14.500"/>', 1)];
  const way = el("div", "way");
  way.append(sooner, later);
  const range = el("input", "", { type: "range", step: 1, ariaLabel: t("Szerokość", "Width") });
  const output = el("output");
  const fit = button(t("Dopasuj", "Fit"), "quiet", () => resize(chosen, null));
  const bare = button(t("Sam obrazek", "Picture only"), "quiet", () => resize(chosen, picture));
  range.addEventListener("input", () => resize(chosen, range.valueAsNumber));
  const wide = el("div", "wide");
  wide.append(range, output, fit, bare);
  const away = button("", "quiet away", () => (where(chosen) === "hidden" ? show : hide)(chosen));
  tune.append(tip, spot, way, wide, away);

  /** Asystenta nie da się tylko schować: jego przełącznik wyłącza go całego. */
  const verb = (hidden) => (chosen === "assistant" ? (hidden ? t("Włącz", "Turn on") : t("Wyłącz", "Turn off")) : hidden ? t("Pokaż", "Show") : t("Schowaj", "Hide"));

  function tell() {
    const area = where(chosen);
    if (!area) chosen = "";
    for (const [name, chip] of chips) chip.ariaPressed = String(name === chosen);
    pick(chosen);
    for (const one of [spot, way, wide, away]) one.hidden = !chosen;
    tip.hidden = Boolean(chosen);
    tip.textContent = keyed
      ? t("Strzałki przesuwają element, z Shiftem zmieniają szerokość, a Delete go chowa.", "Arrow keys move a piece, Shift changes its width and Delete hides it.")
      : t("Przeciągnij element w inne miejsce albo kliknij, żeby go ustawić.", "Drag a piece to another place, or click it to set it up.");
    tip.textContent = `${tip.textContent} ${more()}`.trim();
    if (!chosen) return;
    tune.ariaLabel = names[chosen];
    const hidden = area === "hidden";
    for (const one of spots) one.ariaPressed = String(one.area === area);
    way.hidden = hidden;
    sooner.ariaDisabled = String(hidden || seen[area][0] === chosen);
    later.ariaDisabled = String(hidden || seen[area].at(-1) === chosen);
    away.hidden = !hides(chosen);
    away.textContent = verb(hidden);
    wide.hidden = hidden || !edges[chosen];
    if (wide.hidden) return;
    const { value, auto } = width(chosen);
    const [low, high] = edges[chosen];
    Object.assign(range, { min: low, max: high });
    if (range.valueAsNumber !== value) range.value = value;
    range.style.setProperty("--at", (range.valueAsNumber - low) / (high - low));
    output.textContent = range.ariaValueText = `${value} px`;
    fit.ariaPressed = String(auto);
    bare.hidden = chosen === "weather";
    bare.ariaPressed = String(!auto && value === picture);
  }

  function choose(name) {
    chosen = name === chosen ? "" : name;
    tell();
  }

  /* ---- rozmieszczenie ---- */

  /** Wykonuje zmianę, a elementy, które przez nią stanęły gdzie indziej, dojeżdżają na miejsce. */
  function glide(change) {
    const spot = (chip) => [chip.offsetLeft, chip.offsetTop];
    const before = new Map([...chips.values()].filter((chip) => chip.isConnected && chip.offsetParent).map((chip) => [chip, spot(chip)]));
    change();
    if (calm.matches) return;
    for (const [chip, [x, y]] of before) {
      if (!chip.isConnected) continue;
      const [left, top] = spot(chip);
      if (left !== x || top !== y) chip.animate([{ transform: `translate(${x - left}px, ${y - top}px)` }, { transform: "none" }], { duration: 220, easing: "cubic-bezier(.22, 1, .36, 1)" });
    }
  }

  /** Stawia element przed `next`, nie gubiąc skupienia. */
  function seat(lane, chip, next = null) {
    if (chip.parentNode === lane && chip.nextElementSibling === next) return;
    const focused = document.activeElement === chip;
    lane.moveBefore && chip.isConnected ? lane.moveBefore(chip, next) : lane.insertBefore(chip, next);
    if (focused && document.activeElement !== chip) chip.focus();
  }

  function read() {
    const now = see();
    if (!same(now, seen)) {
      if (held) finish(); // ktoś inny przestawił pasek w trakcie przeciągania
      seen = now;
      lay();
    }
    tell();
  }

  function lay() {
    glide(() => {
      for (const [area, lane] of Object.entries(lanes)) {
        let next = null;
        for (const name of [...seen[area]].reverse()) {
          seat(lane, chips.get(name), next);
          next = chips.get(name);
        }
      }
      const standing = Object.values(seen).flat();
      for (const [name, chip] of chips) if (!standing.includes(name)) chip.remove();
    });
  }

  /* ---- przeciąganie ---- */

  let dropped = false; // puszczenie po przeciągnięciu to nie kliknięcie
  node.addEventListener("pointerdown", (event) => {
    dropped = false;
    const chip = event.target.closest(".chip");
    if (held || event.button || !chip) return;
    keyed = false;
    held = { chip, name: chip.dataset.chip, id: event.pointerId, from: [event.clientX, event.clientY] };
  });

  node.addEventListener("pointermove", (event) => {
    if (held?.id !== event.pointerId) return;
    if (!event.buttons) return finish();
    const by = [event.clientX - held.from[0], event.clientY - held.from[1]];
    if (!held.ghost && Math.hypot(...by) < 4) return;
    if (!held.ghost) lift();
    const { left, top } = node.getBoundingClientRect();
    held.ghost.style.translate = `${by[0]}px ${by[1]}px`;
    aim(event.clientX - left, event.clientY - top);
  });

  function lift() {
    const { chip, name, id } = held;
    const ghost = (held.ghost = chip.cloneNode(true));
    Object.assign(ghost, { tabIndex: -1, ariaHidden: "true", className: "chip ghost" });
    Object.assign(ghost.style, { left: `${chip.offsetLeft}px`, top: `${chip.offsetTop}px` });
    delete ghost.dataset.chip;
    held.start = where(name);
    held.home = held.at = { area: held.start, next: chip.nextElementSibling?.dataset.chip ?? null };
    node.append(ghost);
    node.setPointerCapture(id); // tablica, a nie element: ten w trakcie zmienia miejsce
    node.classList.add("moving");
    node.classList.toggle("firm", !hides(name));
    if (name === "assistant") about.textContent = t("Schowane. Asystent też się wyłączy.", "Hidden. The assistant will turn off too.");
    chip.classList.add("slot");
    mark(held.start);
  }

  const mark = (area) => [...columns, tray].forEach((one) => one.classList.toggle("aim", one.dataset.area === area));

  /** Część wybiera miejsce kursora, a kolejność najbliższa szczelina. Liczy się układ bez trwających ruchów, więc nic nie miga. */
  function aim(x, y) {
    const { name, chip } = held;
    let at = held.home;
    if (y >= tray.offsetTop - 5) {
      if (hides(name)) at = held.start === "hidden" ? held.home : { area: "hidden", next: null };
    } else {
      const column = columns.find((one) => x < one.offsetLeft + one.offsetWidth + 4) ?? columns.at(-1);
      const others = [...lanes[column.dataset.area].children].filter((one) => one !== chip);
      const next = others.find((one) => y < one.offsetTop || (y <= one.offsetTop + one.offsetHeight + 5 && x < one.offsetLeft + one.offsetWidth / 2));
      at = { area: column.dataset.area, next: next?.dataset.chip ?? null };
    }
    if (same(at, held.at)) return;
    held.at = at;
    mark(at.area);
    glide(() => seat(lanes[at.area], chip, at.next ? chips.get(at.next) : null));
    peek(name, at.area, at.next);
  }

  /** Puszcza element. Bez `keep` wszystko wraca na miejsce i nic nie idzie do programu. */
  function finish(keep = false) {
    const { chip, name, ghost, at, home, id } = held;
    held = null;
    if (!ghost) return;
    dropped = true;
    ghost.remove();
    chip.classList.remove("slot");
    node.classList.remove("moving", "firm");
    about.textContent = t("Schowane", "Hidden");
    mark("");
    if (node.hasPointerCapture(id)) node.releasePointerCapture(id);
    peek("");
    if (!keep || same(at, home)) return lay();
    if (at.area === "hidden") hide(name);
    else move(name, at.area, at.next);
  }
  node.addEventListener("pointerup", ({ pointerId }) => held?.id === pointerId && finish(true));
  for (const name of ["pointercancel", "lostpointercapture"]) node.addEventListener(name, ({ pointerId }) => held?.id === pointerId && finish());

  /* ---- kliknięcia i klawisze ---- */

  node.addEventListener("click", (event) => {
    const chip = event.target.closest(".chip");
    if (chip && !(event.detail && dropped)) choose(chip.dataset.chip);
  });

  node.addEventListener("keydown", (event) => {
    if (event.ctrlKey || event.altKey || held) return;
    const name = event.target.dataset.chip;
    // Ustawienia wybranego stoją za wszystkimi elementami, więc Tab przechodzi do nich od razu, a z powrotem tak samo.
    if (event.key === "Tab" && chosen && (event.shiftKey ? event.target === spots[0] : name === chosen)) {
      event.preventDefault();
      return (event.shiftKey ? chips.get(chosen) : spots[0]).focus();
    }
    if (!name) return;
    const by = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
    const hidden = where(name) === "hidden";
    if (by && !hidden) step(name, by, event.shiftKey);
    // Asystent wyłącza się wtedy cały, więc chowa go tylko przycisk, który to mówi.
    else if (event.key === "Delete" && hides(name) && !hidden && name !== "assistant") hide(name);
    else return;
    event.preventDefault();
  });

  node.addEventListener("focusin", ({ target }) => {
    if (!target.matches(".chip:focus-visible") || keyed) return;
    keyed = true;
    tell();
  });

  node.append(table, tray, tune);
  return {
    node,
    read,
    /** Czy ktoś właśnie coś przeciąga. */
    busy: () => Boolean(held?.ghost),
    cancel: () => held && finish(),
    stop() {
      if (held) finish();
      chosen = "";
      keyed = false;
      if (seen) tell();
    },
  };
}
