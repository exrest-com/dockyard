/** Lista pozycji do otwarcia: ikony, zaznaczenie i strzałki. Wspólna dla Startu i wyszukiwarki. */
import { el, iconFor, invoke } from "./common.js";

/** Wstawia tylko to, co nowe albo na złym miejscu. `moveBefore` przenosi bez przerywania ruchu. */
function fill(box, list) {
  const wanted = new Set(list);
  for (const node of [...box.childNodes]) if (!wanted.has(node)) node.remove();
  list.forEach((node, index) => {
    const next = box.childNodes[index] ?? null;
    if (next === node) return;
    if (box.moveBefore && node.isConnected) box.moveBefore(node, next);
    else box.insertBefore(node, next);
  });
}

export const open = ({ target }) => invoke("open_from_popup", { target });

export function createList(content) {
  const items = new WeakMap(); // przycisk → pozycja
  const kept = new Map(); // działy z ekranu: rodzaj i nagłówek → { head, box, nodes }
  let current = null;
  let chosen = false; // zaznaczenie wskazał człowiek, a nie program

  // Ikony wczytujemy dopiero, gdy pozycja pojawi się na ekranie.
  const lazy = new IntersectionObserver((entries) => {
    for (const { isIntersecting, target: node } of entries) {
      if (!isIntersecting) continue;
      lazy.unobserve(node);
      const { target, icon = target, name } = items.get(node);
      node.firstChild.replaceWith(iconFor({ target: icon, name }));
    }
  }, { root: content, rootMargin: "200px" });

  /** Grupa programów: do czterech małych ikon zamiast jednej. */
  function bunch(icon, list) {
    icon.classList.add("bunch");
    icon.append(...list.slice(0, 4).map(iconFor));
  }

  const run = (item) => (item.run ? item.run() : open(item));

  function create(item) {
    const node = el("button", "entry", { tabIndex: -1 });
    const icon = el("span", "icon");
    node.append(icon, el("span", "name"), el("small"));
    if (item.drawing) icon.innerHTML = item.drawing;
    else if (item.bunch) bunch(icon, item.bunch);
    else lazy.observe(node);
    node.addEventListener("click", () => run(items.get(node)));
    node.addEventListener("pointermove", () => {
      chosen = true;
      select(node);
    });
    node.addEventListener("contextmenu", () => {
      const { name, target, fixed } = items.get(node);
      if (!fixed) invoke("entry_menu", { item: { name, target } });
    });
    return node;
  }

  function dress(node, item) {
    items.set(node, item);
    const [, name, place] = node.children;
    node.title = item.place ? item.target : item.name;
    node.classList.toggle("runs", Boolean(item.runs));
    if (name.textContent !== item.name) name.textContent = item.name;
    if (place.textContent !== (item.place ?? "")) place.textContent = item.place ?? "";
    place.hidden = !item.place;
  }

  /** Dział z tym samym nagłówkiem zachowuje swoje przyciski. Nowe zaczęłyby wejście od początku i wczytywały ikony jeszcze raz. */
  function section(title, className, list) {
    if (!list.length) return [];
    const key = `${className}\n${title}`;
    if (!kept.has(key)) kept.set(key, { head: el("h2", "", { textContent: title }), box: el("div", className), nodes: new Map() });
    const one = kept.get(key);
    const nodes = new Map();
    list.forEach((item, n) => {
      const id = `${item.target}\n${item.icon ?? ""}`;
      const old = nodes.has(id) ? null : one.nodes.get(id);
      const node = old ?? create(item);
      dress(node, item);
      if (!old || !node.getAnimations().length) node.style.setProperty("--n", n); // kolejność wejścia; trwającego nie zmieniamy
      nodes.set(nodes.has(id) ? `${id}\n${n}` : id, node);
    });
    one.nodes = nodes;
    fill(one.box, [...nodes.values()]);
    return [one.head, one.box];
  }

  function select(node, scroll = false) {
    current?.classList.remove("current");
    current = node ?? null;
    current?.classList.add("current");
    const { opens } = items.get(current) ?? {};
    if (opens) invoke("warm_popup", { name: opens });
    if (scroll) current?.scrollIntoView({ block: "nearest" });
  }

  const entries = () => [...content.querySelectorAll(".entry")];

  /** Podmienia zawartość. `first` wybiera zaznaczenie, o ile człowiek nie wskazał już czegoś sam. */
  function show(nodes, first) {
    const before = chosen && items.get(current)?.target; // dochodzące pliki tego nie zmienią
    fill(content, nodes);
    for (const [key, { box }] of kept) if (!box.isConnected) kept.delete(key);
    const all = entries();
    select(all.find((node) => items.get(node).target === before) ?? (first ? first(all) : null));
  }

  /** Najbliższa pozycja w podanym kierunku; działa tak samo w kafelkach, kolumnach i na liście. */
  function move(dx, dy) {
    chosen = true;
    const nodes = entries();
    if (!nodes.length) return;
    if (!current) return select(nodes[0], true);
    const from = current.getBoundingClientRect();
    const distance = (node) => {
      const to = node.getBoundingClientRect();
      const [x, y] = [to.left - from.left, to.top - from.top];
      const ahead = dx ? x * dx : y * dy;
      if (ahead < 2 || (dx && Math.abs(y) > 2)) return Infinity;
      return dx ? ahead : ahead * 1000 + Math.abs(x);
    };
    const next = nodes.reduce((a, b) => (distance(b) < distance(a) ? b : a));
    if (distance(next) < Infinity) select(next, true);
  }

  return {
    section,
    show,
    move,
    /** Nowe zapytanie: poprzednie wskazanie przestaje się liczyć. */
    forget: () => (chosen = false),
    runCurrent: () => current && run(items.get(current)),
  };
}

const arrows = { ArrowUp: [0, -1], ArrowDown: [0, 1], ArrowLeft: [-1, 0], ArrowRight: [1, 0] };

/** Klawiatura pola nad listą: strzałki, Enter i Esc, który najpierw czyści pole, a potem zamyka. */
export function control(input, list) {
  addEventListener("keydown", (event) => {
    const arrow = arrows[event.key];
    if (event.key === "Escape") {
      if (!input.value) return invoke("close_popup");
      input.value = "";
      input.dispatchEvent(new Event("input"));
    } else if (event.key === "Enter" && document.activeElement === input) {
      list.runCurrent();
    } else if (arrow && !(arrow[0] && input.value)) { // w tekście strzałki w bok przesuwają kursor
      event.preventDefault();
      list.move(...arrow);
    }
  });
}
