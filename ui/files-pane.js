/** Lista, która rysuje tylko to, co widać. Układ (`plan`) zna miejsce każdej pozycji, a węzły powstają dopiero przy przewijaniu. */
import { el } from "./common.js";

/** Pierwszy rząd, który kończy się za `at`. */
function firstAfter(rows, at) {
  let [low, high] = [0, rows.length];
  while (low < high) {
    const middle = (low + high) >> 1;
    if (rows[middle].at + rows[middle].size > at) high = middle;
    else low = middle + 1;
  }
  return low;
}

/** `plan(entries, width, height)` → { wide, length, rows: [{ at, size, from, to, title }], rects: [{ x, y, w, h, row }] }.
 *  `make(entry)` tworzy węzeł, `update(node, entry, index)` go odświeża, `drop(node)` żegna. */
export function createPane(roll, { plan, make, update, drop }) {
  const deep = roll.appendChild(el("div", "deep"));
  const nodes = new Map(); // ścieżka → węzeł
  const titles = new Map(); // rząd → nagłówek
  let entries = [];
  let places = plan([], 0, 0);
  let room = "";
  let frame = 0;

  const along = () => (places.wide ? "scrollLeft" : "scrollTop");
  const view = () => (places.wide ? roll.clientWidth : roll.clientHeight);

  function measure() {
    room = `${roll.clientWidth} ${roll.clientHeight}`;
    places = plan(entries, roll.clientWidth, roll.clientHeight);
    deep.style.width = places.wide ? `${places.length}px` : "";
    deep.style.height = places.wide ? "" : `${places.length}px`;
  }

  function draw() {
    cancelAnimationFrame(frame);
    frame = 0;
    const start = roll[along()];
    const spare = Math.min(view() / 2, 400);
    const seen = new Map();
    const heads = new Set();
    for (let i = firstAfter(places.rows, start - spare); i < places.rows.length && places.rows[i].at < start + view() + spare; i++) {
      const row = places.rows[i];
      if (row.title) {
        heads.add(row);
        if (titles.has(row)) continue;
        const title = el("h2", "", { textContent: row.title, role: "presentation" });
        title.style.translate = `0 ${row.at}px`;
        titles.set(row, title);
        deep.append(title);
      } else for (let index = row.from; index < row.to; index++) seen.set(entries[index].path, index);
    }
    for (const [row, title] of titles) {
      if (heads.has(row)) continue;
      title.remove();
      titles.delete(row);
    }
    for (const [path, node] of nodes) {
      if (seen.has(path)) continue;
      // Pole z nową nazwą nie może zniknąć pod palcami, dopóki plik istnieje.
      if (node.contains(document.activeElement) && entries.some((entry) => entry.path === path)) continue;
      drop(node);
      node.remove();
      nodes.delete(path);
    }
    for (const [path, index] of seen) put(path, index);
  }

  function put(path, index) {
    let node = nodes.get(path);
    const { x, y, w, h } = places.rects[index];
    if (!node) {
      nodes.set(path, (node = make(entries[index])));
      node.setAttribute("aria-setsize", entries.length);
    }
    const place = `${x}px ${y}px`;
    if (node.style.translate !== place) node.style.translate = place;
    if (node.w !== w || node.h !== h) {
      [node.w, node.h] = [w, h];
      node.style.width = `${w}px`;
      node.style.height = `${h}px`;
    }
    node.setAttribute("aria-posinset", index + 1);
    update(node, entries[index], index);
    if (!node.isConnected) deep.append(node);
  }

  const later = () => (frame ||= requestAnimationFrame(draw));
  roll.addEventListener("scroll", later, { passive: true });
  const size = new ResizeObserver(() => {
    if (room === `${roll.clientWidth} ${roll.clientHeight}`) return;
    pinned(measure);
    draw();
  });
  size.observe(roll);

  /** Zmienia układ tak, żeby pierwsza widoczna pozycja została na swoim miejscu. */
  function pinned(change) {
    const start = roll[along()];
    const row = start > 0 && places.rows[firstAfter(places.rows, start)];
    const old = row && !row.title ? { path: entries[row.from].path, off: row.at - start } : null;
    change();
    const index = old ? entries.findIndex((entry) => entry.path === old.path) : -1;
    if (index >= 0) roll[along()] = places.rows[places.rects[index].row].at - old.off;
  }

  return {
    roll,
    get entries() {
      return entries;
    },
    get rects() {
      return places.rects;
    },
    /** `at` to przewinięcie po „wstecz”; bez niego lista zostaje tam, gdzie była. */
    show(next, at = null) {
      for (const title of titles.values()) title.remove();
      titles.clear();
      pinned(() => {
        entries = next;
        measure();
      });
      for (const node of nodes.values()) node.setAttribute("aria-setsize", entries.length);
      if (at !== null) roll[along()] = at;
      draw();
    },
    draw,
    node: (path) => nodes.get(path),
    nodes: () => nodes.values(),
    where: () => roll[along()],
    reveal(index) {
      const rect = places.rects[index];
      if (!rect) return;
      const row = places.rows[rect.row];
      const [start, end] = [row.at - (places.rows[rect.row - 1]?.title ? places.rows[rect.row - 1].size : 6), row.at + row.size + 6];
      if (start < roll[along()]) roll[along()] = start;
      else if (end > roll[along()] + view()) roll[along()] = end - view();
      draw();
    },
    /** Dokąd prowadzi strzałka z pozycji `index`; `null`, gdy w tę stronę nic nie ma. */
    step(index, key) {
      const last = entries.length - 1;
      if (last < 0) return null;
      if (key === "Home") return 0;
      if (key === "End") return last;
      if (index < 0) return 0;
      const { rows, rects, wide } = places;
      const { x, w, row } = rects[index];
      const alone = rows[row].to - rows[row].from === 1 && places.single;
      if (key === "ArrowLeft" || key === "ArrowRight") return alone && !wide ? null : Math.min(last, Math.max(0, index + (key === "ArrowLeft" ? -1 : 1)));
      if (wide) return null;
      const side = key === "ArrowUp" || key === "PageUp" ? -1 : 1;
      const far = key.startsWith("Page") ? view() * 0.9 : 0;
      let to = row;
      for (let i = row + side; rows[i]; i += side) {
        if (rows[i].title) continue;
        if (far && to !== row && Math.abs(rows[i].at - rows[row].at) > far) break;
        to = i;
        if (!far) break;
      }
      if (to === row) return index;
      let best = rows[to].from;
      const middle = (at) => rects[at].x + rects[at].w / 2;
      for (let i = best; i < rows[to].to; i++) if (Math.abs(middle(i) - x - w / 2) < Math.abs(middle(best) - x - w / 2)) best = i;
      return best;
    },
    /** Pozycje dotknięte prostokątem, we współrzędnych całej listy. */
    inside(left, top, right, bottom) {
      return entries.filter((_, index) => {
        const { x, y, w, h } = places.rects[index];
        return x < right && x + w > left && y < bottom && y + h > top;
      });
    },
    close() {
      cancelAnimationFrame(frame);
      size.disconnect();
      for (const node of nodes.values()) drop(node);
      nodes.clear();
    },
  };
}
