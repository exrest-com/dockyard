/** Siatka Launchpada: rachunek, z którego powstaje, i kontrolki, którymi się ją zmienia. Te same są w Launchpadzie i w centrum.
 *  Siatka to `{ icon, cols, rows }`, a `null` znaczy „automatycznie”. Granice pilnuje też program (src/launchpad.rs). */
import { t } from "./words.js";
import { el, invoke, listen } from "./common.js";

const LIMITS = { icon: [48, 128], cols: [3, 12], rows: [2, 8] };
const LARGEST = 88; // największa ikona, jaką siatka dobiera sama
const SMALLEST = 40; // do tylu maleje ikona, żeby się zmieścić
const clamp = (value, low, high) => Math.min(Math.max(value, low), high);
const even = (value) => 2 * Math.floor(value / 2);

/** Układa siatkę na ekranie `{ width, height, top, bottom, left, right }`; cztery ostatnie to miejsce zajęte przy krawędziach. Wybrana wielkość ikon zostaje, dopóki się mieszczą. */
export function arrange({ width, height: tall, top, bottom, left = 0, right = 0 }, { icon: wish, cols, rows }) {
  const [head, foot] = [top + 92, bottom + 54]; // pole szukania i kropki stron
  const wide = width - left - right;
  const [usable, height] = [wide * 0.86, tall - head - foot];
  // Duże ikony potrzebują miejsca, więc siatka dobierana sama ma ich wtedy mniej.
  const across = clamp(cols ?? clamp(Math.floor(usable / Math.max(140, (wish ?? 0) + 56)), 1, 7), 1, Math.max(1, Math.floor(usable / (SMALLEST + 22))));
  const down = clamp(rows ?? clamp(Math.floor(height / Math.max(122, (wish ?? 0) + 52)), 1, 5), 1, Math.max(1, Math.floor(height / (SMALLEST + 44))));
  const room = { width: usable / across, height: height / down };
  const usual = Math.min(room.height * 0.52, room.width * 0.5, LARGEST);
  const icon = even(Math.max(SMALLEST, Math.min(wish ?? usual, room.height - 44, room.width - 22)));
  // Odstępy rosną z ikoną i z ekranem, ale w granicach: nie ma ani zbitej kupki na środku, ani rozsypanych ikon.
  const cell = {
    width: Math.min(room.width, clamp(room.width * 0.72, icon * 1.4 + 90, icon * 1.6 + 130)),
    height: Math.min(room.height, clamp(room.height * 0.76, icon * 1.3 + 62, icon * 1.3 + 92)),
  };
  return {
    cols: across, rows: down, icon, cell, per: across * down,
    left: left + (wide - across * cell.width) / 2,
    top: head + (height - down * cell.height) / 2,
    slot: Math.min(cell.width - 12, icon + 76),
  };
}

export const same = (a, b) => ["icon", "cols", "rows"].every((name) => (a[name] ?? null) === (b[name] ?? null));

const REST = 220; // najczęściej co tyle zapis w trakcie przesuwania suwaka
let made = 0;

/** Kontrolki. `measure(grid)` mówi, co z siatki wyjdzie na ekranie, `apply(grid)` pokazuje ją od razu, a `say(text)` zgłasza kłopot. */
export function createGrid({ measure, apply, say }) {
  let grid = { icon: null, cols: null, rows: null };
  let kept = grid; // to, co ma zapisane program

  /* ---- zapis ---- */

  // W drodze jest najwyżej jedno polecenie, a kolejne ruchy czekają. Liczy się ostatni z nich.
  let wanted = null;
  let busy = false;
  let timer = 0;
  let turns = 0; // odpowiedź sprzed ostatniej zmiany już jej nie cofnie

  function change(more) {
    const next = { ...grid, ...more };
    if (same(next, grid)) return;
    turns += 1;
    wanted = next;
    timer ||= setTimeout(push, REST);
    take(next);
  }

  async function push() {
    clearTimeout(timer);
    timer = 0;
    if (busy || !wanted) return;
    busy = true;
    const sent = wanted;
    wanted = null;
    try {
      kept = await invoke("launchpad_grid", { grid: sent });
      say("");
    } catch (reason) {
      say(t(`Nie udało się zapisać siatki: ${reason}`, `The grid could not be saved: ${reason}`));
      if (!wanted) take(kept);
    }
    busy = false;
    if (wanted) timer ||= setTimeout(push, REST);
  }

  function take(next) {
    const other = !same(next, grid);
    grid = next;
    if (other) apply(grid);
    draw();
  }

  /** Stan od programu. W trakcie zmieniania tutaj czeka, bo za chwilę i tak zapisze się ta zmiana. */
  function show(told) {
    kept = { icon: told?.icon ?? null, cols: told?.cols ?? null, rows: told?.rows ?? null };
    if (!wanted && !busy) take(kept);
  }
  listen("launchpad-grid", ({ payload }) => {
    turns += 1;
    show(payload);
  });

  /* ---- kontrolki ---- */

  const row = (text, ...controls) => {
    const box = el("div", "line");
    box.append(el("b", "", { textContent: text }), ...controls);
    return box;
  };

  const range = el("input", "", { type: "range", min: LIMITS.icon[0], max: LIMITS.icon[1], step: 2, ariaLabel: t("Wielkość ikon", "Icon size") });
  const value = el("output", "", { ariaHidden: "true" });
  range.addEventListener("input", () => change({ icon: range.valueAsNumber }));

  function choice(text, name) {
    const [low, high] = LIMITS[name];
    const group = `mesh-${++made}`;
    const picks = [null, ...Array.from({ length: high - low + 1 }, (_, index) => low + index)].map((count) => {
      const input = el("input", "", { type: "radio", name: group, ariaLabel: count === null ? t("Automatycznie", "Automatic") : String(count) });
      input.addEventListener("change", () => change({ [name]: count }));
      const box = el("label", "", { textContent: count ?? "Auto" });
      box.prepend(input);
      return { count, input, box };
    });
    const box = el("div", "counts", { role: "radiogroup", ariaLabel: text });
    box.append(...picks.map((pick) => pick.box));
    return { line: row(text, box), draw: () => picks.forEach(({ count, input }) => (input.checked = count === grid[name])) };
  }
  const [cols, rows] = [choice(t("Kolumny", "Columns"), "cols"), choice(t("Wiersze", "Rows"), "rows")];

  const outcome = el("small");
  const reset = el("button", "", { type: "button", textContent: t("Przywróć automatyczne", "Back to automatic") });
  reset.addEventListener("click", () => {
    change({ icon: null, cols: null, rows: null });
    range.focus(); // przycisk zaraz zniknie
  });
  const foot = el("div", "outcome");
  foot.append(outcome, reset);

  const node = el("div", "mesh");
  node.append(row(t("Wielkość ikon", "Icon size"), range, value), cols.line, rows.line, foot);

  function draw() {
    const { icon, cols: across, rows: down } = measure(grid);
    const size = grid.icon ?? icon;
    const [low, high] = LIMITS.icon;
    if (range.valueAsNumber !== size) range.value = size;
    range.style.setProperty("--at", (clamp(size, low, high) - low) / (high - low));
    value.textContent = grid.icon === null ? "Auto" : `${size} px`;
    range.ariaValueText = grid.icon === null ? `${t("automatycznie", "automatic")}, ${icon} px` : `${size} px`;
    cols.draw();
    rows.draw();
    const tight = icon < size || across < (grid.cols ?? 0) || down < (grid.rows ?? 0);
    outcome.textContent = t(`${tight ? "Zmieści się" : "Na stronie"} ${across} × ${down}, ikony ${icon} px`, `${tight ? "Fits" : "On a page"} ${across} × ${down}, icons ${icon} px`);
    reset.hidden = same(grid, {});
  }

  return {
    node,
    draw,
    show,
    /** Pyta program o stan. `answer` to obietnica z polem `grid`. */
    async ask(answer) {
      const mine = turns;
      const told = await answer;
      if (mine === turns) show(told.grid);
      return told;
    },
    /** Strona się chowa: to, co czeka, zapisuje się od razu. */
    flush: push,
    focus: () => range.focus(),
    get grid() {
      return grid;
    },
  };
}
