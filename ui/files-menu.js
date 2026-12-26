/** Menu pod prawym przyciskiem i pod przyciskiem kolejności. */
import { el, invoke } from "./common.js";
import { t } from "./words.js";
import { canPut, clipboard, copy, copyPath, empty, erase, newFolder, open, openWith, paste, pin, properties, restore, revealOutside, share, showPlace, startNaming, toggleHidden, trash, undo } from "./files-acts.js";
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

const VIEWS = { grid: t("Siatka", "Grid"), icons: t("Ikony", "Icons"), list: t("Lista", "List"), columns: t("Kolumny", "Columns"), gallery: t("Galeria", "Gallery") };
export const viewsOf = (look) => (look === "tiles" ? ["grid", "list"] : ["icons", "list", "columns", "gallery"]).map((id) => ({ id, text: VIEWS[id] }));
const SORTS = [["name", t("Nazwa", "Name")], ["changed", t("Data", "Date")], ["kind", t("Rodzaj", "Type")], ["size", t("Rozmiar", "Size")]];

export function sortItems() {
  const { sort, down } = orderOf();
  return [
    ...SORTS.map(([id, text]) => ({ text, on: sort === id, run: () => sort !== id && setOrder(id) })),
    null,
    { text: t("Rosnąco", "Ascending"), on: Boolean(sort) && !down, off: !sort, run: () => setOrder(sort, false) },
    { text: t("Malejąco", "Descending"), on: Boolean(sort) && down, off: !sort, run: () => setOrder(sort, true) },
    null,
    { text: t("Ukryte pliki", "Hidden files"), hint: "Ctrl+H", on: state.options.hidden, run: toggleHidden },
    ...(state.look === "tiles" ? [{ text: t("Panel szczegółów", "Details panel"), hint: "Alt+P", on: state.options.side, run: () => setOptions({ side: !state.options.side }) }] : []),
  ];
}

const viewItems = () => [
  ...viewsOf(state.look).map(({ id, text }) => ({ text, on: state.options[state.look] === id, run: () => setOptions({ [state.look]: id }) })),
  null,
  ...sortItems(),
];

/** Czy to już leży na półce, dowiadujemy się z programu, więc pozycja dopisuje się chwilę później. */
function pinItem(thing) {
  return { text: t("Dodaj do półki", "Add to shelf"), run: () => pin(thing, true), learn: async (item, name) => {
    if (!(await invoke("files_pinned", { path: thing.path }).catch(() => false))) return;
    name.textContent = item.text = t("Zdejmij z półki", "Take off the shelf");
    item.run = () => pin(thing, false);
  } };
}

function pasteItem(to) {
  return { text: t("Wklej", "Paste"), hint: "Ctrl+V", run: () => paste(to), learn: async (_, name) => {
    if (!(await clipboard())?.paths.length) name.parentNode.disabled = true;
  } };
}

function forEntries(entries) {
  const [first] = entries;
  const alone = entries.length === 1;
  const paths = entries.map((entry) => entry.path);
  if (state.path === BIN) return [{ text: t("Przywróć", "Restore"), run: () => restore(entries) }, { text: t("Usuń na zawsze…", "Delete permanently…"), hint: "Delete", run: () => erase(entries) }, null, { text: t("Właściwości", "Properties"), hint: "Alt+Enter", run: () => properties(paths) }];
  if (isDrives()) {
    return [{ text: t("Otwórz", "Open"), hint: "Enter", run: () => open(entries) }, null, { text: t("Kopiuj ścieżkę", "Copy path"), run: () => copyPath(paths) }, alone && pinItem(first), { text: t("Pokaż w Eksploratorze Windows", "Show in File Explorer"), run: () => revealOutside(first.path) }, null, { text: t("Właściwości", "Properties"), hint: "Alt+Enter", run: () => properties(paths) }].filter((item) => item !== false);
  }
  return [
    { text: t("Otwórz", "Open"), hint: "Enter", run: () => open(entries) },
    alone && !first.folder && { text: t("Otwórz za pomocą…", "Open with…"), run: () => openWith(first) },
    alone && first.place && { text: t("Pokaż w folderze", "Show in folder"), run: () => showPlace(first) },
    null,
    { text: t("Wytnij", "Cut"), hint: "Ctrl+X", run: () => copy(entries, true) },
    { text: t("Kopiuj", "Copy"), hint: "Ctrl+C", run: () => copy(entries) },
    alone && first.folder && pasteItem(first.path),
    { text: t("Kopiuj ścieżkę", "Copy path"), run: () => copyPath(paths) },
    null,
    alone && { text: t("Zmień nazwę", "Rename"), hint: "F2", run: () => startNaming(first.path) },
    alone && pinItem(first),
    entries.some((entry) => !entry.folder) && { text: t("Udostępnij…", "Share…"), run: () => share(entries) },
    { text: t("Do kosza", "Move to Recycle Bin"), hint: "Delete", run: () => trash(entries) },
    null,
    alone && { text: t("Pokaż w Eksploratorze Windows", "Show in File Explorer"), run: () => revealOutside(first.path) },
    { text: t("Właściwości", "Properties"), hint: "Alt+Enter", run: () => properties(paths) },
  ].filter((item) => item !== false);
}

function forPlace() {
  const place = listing();
  const real = place && !isSpecial(state.path);
  return [
    state.path === BIN && { text: t("Opróżnij Kosz…", "Empty Recycle Bin…"), off: !place?.entries.length, run: empty },
    state.path === BIN && null,
    canPut() && { text: t("Nowy folder", "New folder"), hint: "Ctrl+Shift+N", run: newFolder },
    canPut() && pasteItem(state.path),
    { text: t("Cofnij", "Undo"), hint: "Ctrl+Z", run: undo },
    null,
    { text: t("Widok i sortowanie", "View and sorting"), sub: viewItems() },
    { text: t("Zaznacz wszystko", "Select all"), hint: "Ctrl+A", off: !entriesOf().length, run: () => choose(entriesOf().map((entry) => entry.path)) },
    { text: t("Odśwież", "Refresh"), hint: "F5", run: () => refresh() },
    null,
    real && { text: t("Kopiuj ścieżkę", "Copy path"), run: () => copyPath([state.path]) },
    real && pinItem(place),
    real && { text: t("Pokaż w Eksploratorze Windows", "Show in File Explorer"), run: () => revealOutside(state.path) },
    real && { text: t("Właściwości", "Properties"), run: () => properties([state.path]) },
  ].filter((item) => item !== false && item !== undefined);
}

/** Miejsce z panelu bocznego albo okruszek. */
export function forShortcut(thing) {
  const real = !isSpecial(thing.path);
  return [{ text: t("Otwórz", "Open"), run: () => go(thing.path, { root: thing.path }) }, ...(real ? [pinItem(thing), { text: t("Pokaż w Eksploratorze Windows", "Show in File Explorer"), run: () => revealOutside(thing.path) }, null, { text: t("Właściwości", "Properties"), run: () => properties([thing.path]) }] : [])];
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
