/** Lista pozycji do otwarcia: ikony, zaznaczenie i strzałki. Wspólna dla Startu i wyszukiwarki. */
import { el, iconFor, invoke } from "./common.js";

export const open = ({ target }) => invoke("open_from_popup", { target });

export function createList(content) {
  const items = new WeakMap(); // przycisk → pozycja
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

  const run = (item) => (item.run ? item.run() : open(item));

  function entry(item) {
    const node = el("button", "entry", { tabIndex: -1, title: item.place ? item.target : item.name });
    const icon = el("span", "icon");
    node.append(icon, el("span", "name", { textContent: item.name }));
    if (item.place) node.append(el("small", "", { textContent: item.place }));
    items.set(node, item);
    if (item.drawing) icon.innerHTML = item.drawing;
    else lazy.observe(node);
    node.addEventListener("click", () => run(item));
    node.addEventListener("pointermove", () => {
      chosen = true;
      select(node);
    });
    if (!item.fixed) node.addEventListener("contextmenu", () => {
      invoke("entry_menu", { item: { name: item.name, target: item.target } });
    });
    return node;
  }

  function section(title, className, list) {
    if (!list.length) return [];
    const box = el("div", className);
    box.append(...list.map(entry));
    [...box.children].forEach((node, n) => node.style.setProperty("--n", n)); // kolejność wejścia
    return [el("h2", "", { textContent: title }), box];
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
    content.replaceChildren(...nodes);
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
