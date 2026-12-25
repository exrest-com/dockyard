/** Menu pod prawym przyciskiem i pod przyciskiem kolejności. */
import { el, invoke } from "./common.js";
import { canPut, clipboard, copy, copyPath, newFolder, open, openWith, paste, pin, properties, restore, revealOutside, share, showPlace, startNaming, toggleHidden, trash, undo } from "./files-acts.js";
import { icon } from "./files-art.js";
import { choose, chosen, entriesOf, go, isDrives, listing, orderOf, refresh, setOptions, setOrder, state } from "./files-state.js";
import { BIN, isSpecial } from "./files-words.js";

/* ---- samo menu ---- */

let stack = []; // otwarte menu, najgłębsze ostatnie
let from = null;
export const isMenu = () => stack.length > 0;

export function closeMenu(depth = 0) {
  const inside = stack.some((menu) => menu.contains(document.activeElement));
  for (const menu of stack.splice(depth)) menu.remove();
  if (!depth && inside) from?.focus({ preventScroll: true });
}

/** `items`: { text, run, hint, off, on, sub } albo `null` jako kreska. `on` (true lub false) daje pozycję z ptaszkiem. */
function build(items, depth) {
  const menu = el("div", "menu glass", { role: "menu", tabIndex: -1 });
  const ticks = items.some((item) => item?.on !== undefined);
  let line = false;
  for (const item of items) {
    if (!item) {
      line = menu.childElementCount > 0;
      continue;
    }
    if (line) menu.append(el("hr", ""));
    line = false;
    const node = el("button", "", { role: item.on === undefined ? "menuitem" : "menuitemcheckbox", tabIndex: -1, disabled: Boolean(item.off) });
    if (ticks) node.insertAdjacentHTML("beforeend", `<span class="tick">${item.on ? icon("tick") : ""}</span>`);
    if (item.on !== undefined) node.ariaChecked = String(item.on);
    node.append(el("span", "words", { textContent: item.text }));
    if (item.hint) node.append(el("kbd", "", { textContent: item.hint }));
    if (item.sub) {
      node.ariaHasPopup = "menu";
      node.insertAdjacentHTML("beforeend", icon("next"));
    }
    node.item = item;
    const unfold = (focus) => {
      closeMenu(depth + 1);
      if (!item.sub) return;
      const box = node.getBoundingClientRect();
      place(build(item.sub, depth + 1), box.right - 4, box.top - 6, box.left + 4);
      if (focus) step(stack.at(-1), 1);
    };
    node.addEventListener("pointerenter", () => {
      node.focus({ preventScroll: true });
      unfold(false);
    });
    node.addEventListener("click", () => {
      if (item.sub) return unfold(true);
      closeMenu();
      item.run();
    });
    node.unfold = unfold;
    menu.append(node);
  }
  menu.addEventListener("keydown", (event) => {
    event.stopPropagation();
    keys(event, menu, depth);
  });
  return menu;
}

/** Menu nie wychodzi poza okno; podmenu bez miejsca z prawej otwiera się w lewo od `flip`. */
function place(menu, x, y, flip = null) {
  document.body.append(menu);
  stack.push(menu);
  const { offsetWidth: w, offsetHeight: h } = menu;
  const left = x + w > innerWidth - 6 ? (flip ?? x) - w : x;
  menu.style.translate = `${Math.max(6, Math.min(left, innerWidth - w - 6))}px ${Math.max(6, Math.min(y, innerHeight - h - 6))}px`;
}

function step(menu, by, at = [...menu.children].indexOf(document.activeElement)) {
  const all = [...menu.children];
  for (let i = 1; i <= all.length; i++) {
    const node = all[(at + by * i + all.length * 2) % all.length];
    if (node.item && !node.disabled) return node.focus({ preventScroll: true });
  }
}

function keys(event, menu, depth) {
  const { key } = event;
  const now = document.activeElement;
  if (event.repeat && (key === "Enter" || key === " ")) return event.preventDefault();
  if (key === "ArrowDown") step(menu, 1);
  else if (key === "ArrowUp") step(menu, -1, menu.contains(now) && now !== menu ? undefined : 0);
  else if (key === "Home") step(menu, 1, -1);
  else if (key === "End") step(menu, -1, 0);
  else if (key === "ArrowRight" && now.item?.sub) now.unfold(true);
  else if (key === "ArrowLeft" && depth) {
    const parent = [...stack[depth - 1].children].find((node) => node.item?.sub);
    closeMenu(depth);
    parent?.focus({ preventScroll: true });
  } else if (key === "Escape" || key === "Tab") closeMenu();
  else if (key.length === 1 && key !== " ") {
    const all = [...menu.children].filter((node) => node.item && !node.disabled && node.item.text.toLowerCase().startsWith(key.toLowerCase()));
    all[(all.indexOf(now) + 1) % all.length]?.focus({ preventScroll: true });
    return;
  } else return; // Enter i spacja klikają same
  event.preventDefault();
}

function openMenu(items, x, y) {
  if (!isMenu()) from = document.activeElement;
  closeMenu();
  const menu = build(items, 0);
  place(menu, x, y);
  menu.focus({ preventScroll: true });
  return menu;
}

addEventListener("pointerdown", (event) => isMenu() && !stack.some((menu) => menu.contains(event.target)) && closeMenu(), { capture: true });
addEventListener("blur", () => closeMenu());
addEventListener("resize", () => closeMenu());
addEventListener("wheel", (event) => isMenu() && !stack.some((menu) => menu.contains(event.target)) && closeMenu(), { capture: true, passive: true });

/* ---- co w nim jest ---- */

const VIEWS = { grid: "Siatka", icons: "Ikony", list: "Lista", columns: "Kolumny", gallery: "Galeria" };
export const viewsOf = (look) => (look === "tiles" ? ["grid", "list"] : ["icons", "list", "columns", "gallery"]).map((id) => ({ id, text: VIEWS[id] }));
const SORTS = [["name", "Nazwa"], ["changed", "Data"], ["kind", "Rodzaj"], ["size", "Rozmiar"]];

export function sortItems() {
  const { sort, down } = orderOf();
  return [
    ...SORTS.map(([id, text]) => ({ text, on: sort === id, run: () => sort !== id && setOrder(id) })),
    null,
    { text: "Rosnąco", on: Boolean(sort) && !down, off: !sort, run: () => setOrder(sort, false) },
    { text: "Malejąco", on: Boolean(sort) && down, off: !sort, run: () => setOrder(sort, true) },
    null,
    { text: "Ukryte pliki", hint: "Ctrl+H", on: state.options.hidden, run: toggleHidden },
    ...(state.look === "tiles" ? [{ text: "Panel szczegółów", hint: "Alt+P", on: state.options.side, run: () => setOptions({ side: !state.options.side }) }] : []),
  ];
}

const viewItems = () => [
  ...viewsOf(state.look).map(({ id, text }) => ({ text, on: state.options[state.look] === id, run: () => setOptions({ [state.look]: id }) })),
  null,
  ...sortItems(),
];

/** Czy to już leży na półce, dowiadujemy się z programu, więc pozycja dopisuje się chwilę później. */
function pinItem(thing) {
  return { text: "Dodaj do półki", run: () => pin(thing, true), learn: async (item, name) => {
    if (!(await invoke("files_pinned", { path: thing.path }).catch(() => false))) return;
    name.textContent = item.text = "Zdejmij z półki";
    item.run = () => pin(thing, false);
  } };
}

function pasteItem(to) {
  return { text: "Wklej", hint: "Ctrl+V", run: () => paste(to), learn: async (_, name) => {
    if (!(await clipboard())?.paths.length) name.parentNode.disabled = true;
  } };
}

function forEntries(entries) {
  const [first] = entries;
  const alone = entries.length === 1;
  const paths = entries.map((entry) => entry.path);
  if (state.path === BIN) return [{ text: "Przywróć", run: () => restore(entries) }, null, { text: "Właściwości", hint: "Alt+Enter", run: () => properties(paths) }];
  if (isDrives()) {
    return [{ text: "Otwórz", hint: "Enter", run: () => open(entries) }, null, { text: "Kopiuj ścieżkę", run: () => copyPath(paths) }, alone && pinItem(first), { text: "Pokaż w Eksploratorze Windows", run: () => revealOutside(first.path) }, null, { text: "Właściwości", hint: "Alt+Enter", run: () => properties(paths) }].filter((item) => item !== false);
  }
  return [
    { text: "Otwórz", hint: "Enter", run: () => open(entries) },
    alone && !first.folder && { text: "Otwórz za pomocą…", run: () => openWith(first) },
    alone && first.place && { text: "Pokaż w folderze", run: () => showPlace(first) },
    null,
    { text: "Wytnij", hint: "Ctrl+X", run: () => copy(entries, true) },
    { text: "Kopiuj", hint: "Ctrl+C", run: () => copy(entries) },
    alone && first.folder && pasteItem(first.path),
    { text: "Kopiuj ścieżkę", run: () => copyPath(paths) },
    null,
    alone && { text: "Zmień nazwę", hint: "F2", run: () => startNaming(first.path) },
    alone && pinItem(first),
    entries.some((entry) => !entry.folder) && { text: "Udostępnij…", run: () => share(entries) },
    { text: "Do kosza", hint: "Delete", run: () => trash(entries) },
    null,
    alone && { text: "Pokaż w Eksploratorze Windows", run: () => revealOutside(first.path) },
    { text: "Właściwości", hint: "Alt+Enter", run: () => properties(paths) },
  ].filter((item) => item !== false);
}

function forPlace() {
  const place = listing();
  const real = place && !isSpecial(state.path);
  return [
    canPut() && { text: "Nowy folder", hint: "Ctrl+Shift+N", run: newFolder },
    canPut() && pasteItem(state.path),
    { text: "Cofnij", hint: "Ctrl+Z", run: undo },
    null,
    { text: "Widok i sortowanie", sub: viewItems() },
    { text: "Zaznacz wszystko", hint: "Ctrl+A", off: !entriesOf().length, run: () => choose(entriesOf().map((entry) => entry.path)) },
    { text: "Odśwież", hint: "F5", run: () => refresh() },
    null,
    real && { text: "Kopiuj ścieżkę", run: () => copyPath([state.path]) },
    real && pinItem(place),
    real && { text: "Pokaż w Eksploratorze Windows", run: () => revealOutside(state.path) },
    real && { text: "Właściwości", run: () => properties([state.path]) },
  ].filter((item) => item !== false && item !== undefined);
}

/** Miejsce z panelu bocznego albo okruszek. */
export function forShortcut(thing) {
  const real = !isSpecial(thing.path);
  return [{ text: "Otwórz", run: () => go(thing.path, { root: thing.path }) }, ...(real ? [pinItem(thing), { text: "Pokaż w Eksploratorze Windows", run: () => revealOutside(thing.path) }, null, { text: "Właściwości", run: () => properties([thing.path]) }] : [])];
}

export function showMenu(items, x, y) {
  const menu = openMenu(items, x, y);
  for (const node of menu.children) node.item?.learn?.(node.item, node.querySelector(".words"));
}

/** Dla zaznaczonych, a gdy nic nie jest zaznaczone, dla folderu. */
export function menuAt(x, y) {
  const entries = chosen();
  showMenu(entries.length ? forEntries(entries) : forPlace(), x, y);
}
