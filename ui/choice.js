/** Nasza lista rozwijana zamiast `<select>`, którego listę Windows rysuje po swojemu (wygląd w choice.css).
 *
 *  const voice = choice({ label: t("Głos", "Voice"), onpick: (value) => … });
 *  voice.fill([{ value: "a", name: "Ada", icon: "<svg …>", about: "spokojny" }]);   // ta sama lista nic nie zmienia
 *  voice.value = "a";                                                               // jak w `<select>`, bez zdarzenia
 *
 *  To zwykły przycisk, więc `hidden`, `disabled`, `focus()` i zdarzenie `change` (także z `target.value`) działają jak w `<select>`.
 *  `icon` to nasz własny znak SVG, adres obrazka albo funkcja, która za każdym razem oddaje nowy element, np. `() => iconFor(program)`. */
import { el } from "./common.js";
import { locale } from "./words.js";

const ARROW = '<svg class="choice-arrow" viewBox="0 0 20 20" aria-hidden="true"><path d="m6 8 4 4 4-4"/></svg>';
const TICK = '<svg class="choice-tick" viewBox="0 0 20 20" aria-hidden="true"><path d="m4.5 10.5 3.6 3.6 7.4-8"/></svg>';
/** Odstęp od przycisku i od brzegu okienka. */
const [GAP, EDGE] = [6, 8];
const HIGHEST = 320;
/** Tyle trwa pisanie jednej nazwy: dwie litery szybko po sobie to początek słowa, a nie dwa skoki. */
const TYPING = 700;

let count = 0;
let close = () => {}; // otwarta jest najwyżej jedna lista na stronie

/** Lista zero albo jednego elementu, żeby dało się ją po prostu wkleić do `append`. `room`: bez znaku zostaje puste miejsce. */
function picture(icon, room = false) {
  if (!icon && !room) return [];
  const box = el("span", "choice-picture");
  if (!icon) return [box];
  if (typeof icon === "function") box.append(icon());
  else if (icon.startsWith("<")) box.innerHTML = icon;
  else box.append(el("img", "", { src: icon, alt: "", draggable: false }));
  return [box];
}

export function choice({ label, onpick = () => {} }) {
  const id = `choice-${(count += 1)}`;
  const node = el("button", "choice-button", { type: "button", role: "combobox", ariaLabel: label, ariaHasPopup: "listbox", ariaExpanded: "false", innerHTML: `<span class="choice-now"></span>${ARROW}` });
  const list = el("div", "choice-list glass", { id, role: "listbox", ariaLabel: label, popover: "manual" });

  let [items, key, now, active, open] = [[], "", "", -1, false];
  let [typed, since] = ["", 0];
  const at = (value) => items.findIndex((item) => item.value === value);

  function draw() {
    const item = items[at(now)];
    node.firstElementChild.replaceChildren(...picture(item?.icon), el("span", "choice-name", { textContent: item?.name ?? "" }));
    [...list.children].forEach((row, index) => (row.ariaSelected = String(items[index].value === now)));
  }

  function build() {
    const room = items.some(({ icon }) => icon); // nazwy stoją równo, także przy tych bez znaku
    list.replaceChildren(...items.map(({ name, icon, about }, index) => {
      const row = el("div", "", { id: `${id}-${index}`, role: "option", innerHTML: TICK });
      const words = el("span", "choice-words");
      words.append(el("span", "choice-name", { textContent: name }), ...(about ? [el("small", "", { textContent: about })] : []));
      row.append(...picture(icon, room), words);
      return row;
    }));
  }

  function mark(index, scroll = true) {
    list.children[active]?.classList.remove("choice-active");
    active = Math.max(-1, Math.min(items.length - 1, index));
    const row = list.children[active];
    row?.classList.add("choice-active");
    if (row) node.setAttribute("aria-activedescendant", row.id);
    else node.removeAttribute("aria-activedescendant");
    if (row && scroll) row.scrollIntoView({ block: "nearest" });
  }

  /** Staje pod przyciskiem, a gdy nie ma tam miejsca, nad nim. Nie wychodzi poza kartę, bo reszta okna jest przezroczysta i bywa przycięta. */
  function place() {
    const [button, card] = [node.getBoundingClientRect(), document.body.getBoundingClientRect()];
    const box = { left: Math.max(0, card.left) + EDGE, right: Math.min(innerWidth, card.right) - EDGE, top: Math.max(0, card.top) + EDGE, bottom: Math.min(innerHeight, card.bottom) - EDGE };
    Object.assign(list.style, { left: "0", top: "0", minWidth: `${Math.min(button.width, box.right - box.left)}px`, maxWidth: `${Math.min(360, box.right - box.left)}px`, maxHeight: "none" });
    const [width, height] = [list.offsetWidth, Math.min(list.offsetHeight, HIGHEST)];
    const [below, above] = [box.bottom - button.bottom - GAP, button.top - GAP - box.top];
    const up = height > below && above > below;
    // Przycisk zasłonięty do połowy przez przewijanie nie ma obok siebie miejsca; lista zostaje wtedy w karcie.
    const tall = Math.min(height, Math.max(up ? above : below, 80));
    const left = button.left + width > box.right ? button.right - width : button.left;
    const top = up ? button.top - GAP - tall : button.bottom + GAP;
    list.classList.toggle("up", up);
    Object.assign(list.style, {
      left: `${Math.max(box.left, Math.min(left, box.right - width))}px`,
      top: `${Math.max(box.top, Math.min(top, box.bottom - tall))}px`,
      maxHeight: `${tall}px`,
    });
  }

  let quit = null; // zdejmuje wszystko, czego lista słucha, póki jest otwarta
  function hide() {
    if (!open) return;
    open = false;
    close = () => {};
    quit.abort();
    list.remove(); // zamknięta nie zostawia śladu na stronie
    node.ariaExpanded = "false";
    for (const name of ["aria-controls", "aria-activedescendant"]) node.removeAttribute(name);
  }

  function show() {
    if (open || node.disabled || !items.length) return;
    close();
    [open, close, typed] = [true, hide, ""];
    build();
    draw();
    document.body.append(list);
    list.showPopover();
    place();
    node.ariaExpanded = "true";
    node.setAttribute("aria-controls", id);
    mark(Math.max(0, at(now)));
    quit = new AbortController();
    const how = { signal: quit.signal, capture: true, passive: true };
    addEventListener("pointerdown", ({ target }) => !list.contains(target) && !node.contains(target) && hide(), how);
    addEventListener("scroll", ({ target }) => target !== list && hide(), how);
    for (const name of ["resize", "blur", "popup-close"]) addEventListener(name, ({ target }) => target === window && hide(), how);
    node.addEventListener("focusout", hide, how);
    // Wiersz z przyciskiem mógł powstać od nowa albo się schować.
    const watch = new MutationObserver(() => (!node.isConnected || !node.offsetWidth || node.disabled) && hide());
    watch.observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ["hidden", "disabled"] });
    quit.signal.addEventListener("abort", () => watch.disconnect());
  }

  function pick(index) {
    const item = items[index];
    hide();
    if (!item || item.value === now) return;
    now = item.value;
    draw();
    onpick(now);
    node.dispatchEvent(new Event("change", { bubbles: true }));
  }

  /** Następna nazwa, która tak się zaczyna. Ta sama litera kilka razy chodzi po kolejnych. */
  function type(letter) {
    const time = performance.now();
    typed = time - since > TYPING ? letter : typed + letter;
    since = time;
    const low = (text) => text.toLocaleLowerCase(locale);
    const wanted = low([...typed].every((each) => each === typed[0]) ? typed[0] : typed);
    const start = wanted.length === 1 ? active + 1 : Math.max(0, active);
    for (let step = 0; step < items.length; step++) {
      const index = (start + step) % items.length;
      if (low(items[index].name).startsWith(wanted)) return mark(index);
    }
  }

  const PAGE = 8;
  const MOVES = { ArrowDown: () => active + 1, ArrowUp: () => active - 1, PageDown: () => active + PAGE, PageUp: () => active - PAGE, Home: () => 0, End: () => items.length - 1 };
  node.addEventListener("keydown", (event) => {
    const { key: pressed, ctrlKey, altKey, metaKey } = event;
    if (ctrlKey || metaKey || node.disabled) return;
    const letter = pressed.length === 1 && !altKey && (pressed !== " " || (open && typed && performance.now() - since < TYPING));
    if (!open) {
      if (letter) show(), type(pressed);
      else if (["Enter", " ", "ArrowDown", "ArrowUp"].includes(pressed)) show();
      else if (pressed === "Home" || pressed === "End") show(), mark(MOVES[pressed]());
      else return;
    } else if (letter) type(pressed);
    else if (pressed === "Escape") hide();
    else if (pressed === "Enter" || pressed === " " || (altKey && pressed === "ArrowUp")) pick(active);
    else if (pressed === "Tab") return pick(active); // przechodzi dalej jak zwykle
    else if (MOVES[pressed]) mark(Math.max(0, MOVES[pressed]()));
    else return;
    // Ten klawisz był dla listy, a nie dla okienka: Escape zamknąłby je całe.
    event.preventDefault();
    event.stopPropagation();
  });
  node.addEventListener("click", (event) => {
    event.preventDefault(); // w wierszu, który jest etykietą, kliknięcie poszłoby też do niego
    if (open) hide();
    else node.focus(), show();
  });

  const rowOf = ({ target }) => [...list.children].indexOf(target.closest("[role=option]"));
  list.addEventListener("pointerdown", (event) => event.preventDefault()); // klawiatura zostaje przy przycisku
  list.addEventListener("pointermove", (event) => rowOf(event) >= 0 && rowOf(event) !== active && mark(rowOf(event), false));
  list.addEventListener("click", (event) => rowOf(event) >= 0 && pick(rowOf(event)));

  /** Nowa zawartość. Gdy zniknęło to, co wybrane, wybrane jest pierwsze, tak jak w `<select>`. */
  node.fill = (next) => {
    const fresh = JSON.stringify(next, (_, value) => (typeof value === "function" ? "f" : value));
    if (fresh === key) return;
    [key, items] = [fresh, next.map((item) => ({ ...item }))];
    if (at(now) < 0) now = items[0]?.value ?? "";
    if (!items.length) hide();
    if (open) {
      const kept = active;
      build();
      place();
      mark(Math.min(kept, items.length - 1));
    }
    draw();
  };
  Object.defineProperties(node, {
    value: {
      get: () => now,
      set: (value) => {
        const next = at(value) < 0 ? "" : value;
        if (next === now) return;
        now = next;
        draw();
      },
    },
    /** To, co na liście: `[{ value, text }]`, jak w `<select>`. */
    options: { get: () => items.map(({ value, name }) => ({ value, text: name })) },
  });
  return node;
}
