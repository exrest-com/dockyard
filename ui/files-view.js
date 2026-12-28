/** Widoki: kafelki i siatka Dockyard, ikony, lista, kolumny i galeria. Każdy to układ dla files-pane.js i wygląd pozycji. */
import { el } from "./common.js";
import { t } from "./words.js";
import { facts, fillMeter, icon, MEDIA, meter, paint } from "./files-art.js";
import { open, rename, startNaming } from "./files-acts.js";
import { createInfo } from "./files-info.js";
import { createPane } from "./files-pane.js";
import { chain, choose, driveOf, entriesOf, go, isDrives, isKnown, listing, load, mode, moves, orderOf, pick, scroll, setOrder, shown, state, tell, trouble, up, upper, watch } from "./files-state.js";
import { BIN, bytes, COMPUTER, ending, group, length, letterOf, nameOf, RECENT, roomOf, same, things, whenShort } from "./files-words.js";

const main = document.getElementById("main");
const calm = matchMedia("(prefers-reduced-motion: reduce)");

/* ---- układy ---- */

const HEAD = 30;
/** Rzędy po tyle samo pozycji. */
function lay(plan, { from, to }, { columns, height, gap, left, width, deep = height }) {
  const wide = (width - gap * (columns - 1)) / columns;
  for (let i = from; i < to; i += columns) {
    const end = Math.min(to, i + columns);
    for (let k = i; k < end; k++) plan.rects[k] = { x: left + (k - i) * (wide + gap), y: plan.length, w: wide, h: deep, row: plan.rows.length };
    plan.rows.push({ at: plan.length, size: height, from: i, to: end });
    plan.length += height + gap;
  }
}
const fit = (width, least, gap) => Math.max(1, Math.floor((width + gap) / (least + gap)));

/** Foldery osobno, a pliki przy kolejności po dacie w grupach po dniach. */
function parts(entries) {
  const files = entries.findIndex((entry) => !entry.folder);
  const cut = files < 0 ? entries.length : files;
  const list = cut ? [{ title: isDrives() ? t("Dyski", "Drives") : t("Foldery", "Folders"), from: 0, to: cut, tiles: true }] : [];
  if (cut === entries.length) return list;
  if (orderOf().sort !== "changed") return [...list, { title: cut ? t("Pliki", "Files") : "", from: cut, to: entries.length }];
  const now = new Date();
  for (let i = cut; i < entries.length; i++) {
    const title = group(entries[i].changed, now);
    if (list.at(-1)?.title === title && !list.at(-1).tiles) list.at(-1).to = i + 1;
    else list.push({ title, from: i, to: i + 1 });
  }
  return list;
}

const PLANS = {
  grid(entries, width) {
    const plan = { length: 0, rows: [], rects: [] };
    const room = { left: 4, width: width - 8, gap: 8 };
    for (const part of parts(entries)) {
      if (part.title) {
        const size = plan.length ? HEAD + 10 : HEAD;
        plan.rows.push({ at: plan.length + size - HEAD, size: HEAD, title: part.title });
        plan.length += size;
      } else plan.length += 8;
      if (part.tiles && isDrives()) lay(plan, part, { ...room, columns: fit(room.width, 250, 8), height: 82 });
      else if (part.tiles) lay(plan, part, { ...room, columns: fit(room.width, 196, 8), height: 60 });
      else lay(plan, part, { ...room, columns: fit(room.width, 150, 8), height: 164 });
    }
    plan.length += 8;
    return plan;
  },
  icons(entries, width) {
    const plan = { length: 14, rows: [], rects: [] };
    lay(plan, { from: 0, to: entries.length }, { left: 14, width: width - 28, gap: 6, columns: fit(width - 28, isDrives() ? 150 : 116, 6), height: isDrives() ? 170 : 132 });
    plan.length += 14;
    return plan;
  },
  list(entries, width) {
    const plan = { length: 4, rows: [], rects: [], single: true };
    lay(plan, { from: 0, to: entries.length }, { left: 6, width: width - 12, gap: 1, columns: 1, height: state.look === "tiles" ? 37 : 29 });
    plan.length += 10;
    return plan;
  },
  columns(entries, width) {
    const plan = { length: 8, rows: [], rects: [], single: true };
    lay(plan, { from: 0, to: entries.length }, { left: 8, width: width - 16, gap: 1, columns: 1, height: 29 });
    plan.length += 8;
    return plan;
  },
  gallery(entries) {
    const plan = { wide: true, length: 12, rows: [], rects: [] };
    entries.forEach((_, i) => {
      plan.rects.push({ x: plan.length, y: 10, w: 78, h: 66, row: i });
      plan.rows.push({ at: plan.length, size: 78, from: i, to: i + 1 });
      plan.length += 84;
    });
    plan.length += 6;
    return plan;
  },
};

/* ---- pozycje ---- */

const ART = {
  tile: { large: 46, small: 46 }, card: { large: 256, small: 64 }, icons: { large: 160, small: 64 },
  row: { large: 48, small: 22 }, gallery: { large: 128, small: 40 },
};

/** Dysk na liście dysków. Zostaje nim także w kolumnie, gdy otwarty jest już folder na nim. */
const driveAt = (entry) => (entry.folder && entry.path.length === 3 ? driveOf(entry.path) : null);

/** Miejsce na dysku pod jego nazwą: tekst i pasek. */
function fillRoom(node, drive, kind) {
  const { words, low } = roomOf(drive);
  let bar = node.querySelector(".meter");
  const small = node.querySelector("small") ?? node.appendChild(el("small", "")); // lista bywa szybsza od wiadomości, że to dysk
  if (!bar) small.before((bar = meter(drive)));
  fillMeter(bar, drive);
  small.textContent = low ? [t("Mało miejsca", "Low on space"), words].join(kind === "tile" ? ", " : "\n") : words;
}

/** Czego lista nie wie, dopisuje się samo: ile rzeczy jest w folderze i jak długie jest nagranie. */
function complete(node, entry, small) {
  small.textContent = bytes(entry.size);
  if (state.path === BIN || !(entry.folder || MEDIA.has(ending(entry)))) return;
  node.stops.push(facts(entry, (info) => {
    if (!info) return;
    if (entry.folder && info.items !== null) small.textContent = info.items ? things(info.items) : t("Pusty", "Empty");
    else if (info.duration) small.textContent = length(info.duration);
  }));
}

function make(kind, entry) {
  const node = el("div", `it ${kind}`, { role: "option", draggable: true });
  node.stops = [];
  const [art, name] = [el("span", "art"), el("b", "name")];
  node.append(art);
  if (kind === "tile" || kind === "card") {
    const small = el("small", "");
    if (kind === "tile") {
      const words = el("span", "words");
      words.append(name, small);
      node.append(words);
    } else node.append(name, small);
  } else if (kind === "row") {
    node.append(name, el("small", "date"), el("small", entry.place === null ? "kind" : "kind spot"), el("small", "size"));
  } else if (kind !== "gallery") node.append(name);
  if (kind === "icons" && driveAt(entry)) node.append(el("small", ""));
  if (kind === "line" && entry.folder) node.insertAdjacentHTML("beforeend", icon("next"));
  return node;
}

function fill(node, kind, entry) {
  const drive = driveAt(entry);
  const key = `${entry.name}|${entry.changed}|${entry.size}|${entry.kind}|${drive ? JSON.stringify(drive) : ""}`;
  if (node.key === key) return;
  node.key = key;
  for (const stop of node.stops.splice(0)) stop();
  node.stops.push(paint(node.firstChild, entry, ART[kind] ?? ART.row, drive));
  if (kind === "gallery") node.ariaLabel = entry.name;
  node.title = drive ? roomOf(drive).hint : entry.place ? `${entry.name}\n${entry.place}` : entry.name;
  const name = node.querySelector(".name");
  if (name && !name.querySelector("input")) name.textContent = entry.name;
  if (name && drive) name.dataset.letter = letterOf(drive);
  node.classList.toggle("scarce", Boolean(drive && roomOf(drive).low));
  if (drive && (kind === "tile" || kind === "icons")) fillRoom(node, drive, kind);
  else if (kind === "tile" || kind === "card") complete(node, entry, node.querySelector("small"));
  if (kind !== "row") return;
  const [date, sort, size] = node.querySelectorAll("small");
  date.textContent = drive ? bytes(drive.free) : whenShort(entry.changed);
  sort.textContent = entry.place === null ? entry.kind : nameOf(entry.place);
  size.textContent = bytes(drive ? drive.total : entry.size);
}

/** Stan pozycji: zaznaczona, wycięta, otwarta w następnej kolumnie, z polem na nową nazwę. */
function mark(node, entry, view) {
  const mine = view.path === state.path;
  node.ariaSelected = String(mine && state.selected.has(entry.path));
  node.classList.toggle("cursor", mine && state.cursor === entry.path);
  node.classList.toggle("past", view.next === entry.path && !(mine && state.selected.has(entry.path)));
  node.classList.toggle("cut", state.cut.has(entry.path));
  node.classList.toggle("dim", entry.hidden);
  const { naming } = state;
  const name = node.querySelector(".name");
  const field = name?.querySelector("input");
  if (naming?.path === entry.path && mine && name) {
    if (!field) name.replaceChildren(nameField(naming, entry));
  } else if (field) name.textContent = entry.name;
}

let moving = false; // przebudowa widoku zabiera polu fokus, a to nie znaczy, że nazwa jest gotowa
function nameField(naming, entry) {
  const field = el("input", "", { type: "text", value: naming.text, ariaLabel: t(`Nowa nazwa: ${entry.name}`, `New name: ${entry.name}`), spellcheck: false, autocomplete: "off", draggable: false });
  field.addEventListener("input", () => (naming.text = field.value));
  field.addEventListener("select", () => ([naming.from, naming.to] = [field.selectionStart, field.selectionEnd]));
  field.addEventListener("keydown", (event) => {
    event.stopPropagation();
    if (event.key !== "Enter" && event.key !== "Escape") return;
    event.preventDefault();
    end(event.key === "Enter", true);
  });
  field.addEventListener("blur", () => !moving && document.hasFocus() && end(true));
  for (const name of ["pointerdown", "click", "dblclick", "contextmenu"]) field.addEventListener(name, (event) => event.stopPropagation());
  const end = (save, stay = false) => {
    if (state.naming !== naming) return;
    state.naming = null;
    const last = active();
    tell("naming");
    if (stay) last?.pane.roll.focus({ preventScroll: true });
    if (save) rename(entry, field.value.trim(), stay);
  };
  queueMicrotask(() => {
    field.focus({ preventScroll: true });
    field.setSelectionRange(naming.from, naming.to);
  });
  return field;
}

/* ---- widok jednego folderu ---- */

const LABELS = { name: t("Nazwa", "Name"), changed: t("Data", "Date"), kind: t("Rodzaj", "Type"), size: t("Rozmiar", "Size") };

let made = 0; // każda pozycja ma swój numer, bo wskazuje na nią aria-activedescendant

function createView(path, kind) {
  const node = el("section", `view ${kind}`);
  const view = { path, kind, node, next: null, pane: null, heads: null };
  if (kind === "list") node.append((view.heads = el("div", "heads", { role: "group", ariaLabel: t("Kolejność", "Order") })));
  const roll = el("div", "roll", { tabIndex: 0, role: "listbox", ariaMultiSelectable: "true" });
  roll.drop = () => view.path;
  const note = (view.note = el("div", "note", { hidden: true, role: "status" }));
  node.append(roll, note);
  const look = (entry) => (kind === "grid" ? (entry.folder ? "tile" : "card") : { list: "row", columns: "line" }[kind] ?? kind);
  view.pane = createPane(roll, {
    plan: PLANS[kind],
    make(entry) {
      const item = make(look(entry), entry);
      item.id = `it-${++made}`;
      return item;
    },
    update(item, entry) {
      item.entry = entry;
      item.drop = entry.folder && view.path !== BIN ? () => entry.path : null;
      fill(item, look(entry), entry);
      mark(item, entry, view);
    },
    drop: (item) => item.stops.forEach((stop) => stop()),
  });
  mouse(view, roll);
  return view;
}

/** Nagłówki listy: kliknięcie układa po tej kolumnie, drugie odwraca kolejność. */
function drawHeads(view) {
  const { sort, down } = orderOf();
  const placed = view.pane.entries[0]?.place != null;
  const drives = isDrives();
  const key = `${sort} ${down} ${placed} ${drives}`;
  if (view.heads.key === key) return;
  view.heads.key = key;
  const focused = [...view.heads.children].indexOf(document.activeElement);
  view.heads.replaceChildren(...["name", "changed", "kind", "size"].map((id) => {
    const text = id === "kind" && placed ? t("Miejsce", "Place") : drives && id === "changed" ? t("Wolne miejsce", "Free space") : LABELS[id];
    const sorts = sort === id && !drives; // dyski stoją zawsze po literach
    const button = el("button", `${id} ${sorts ? (down ? "down" : "up") : ""}`, { textContent: text, disabled: drives || (id === "kind" && placed) });
    button.ariaLabel = sorts ? `${text}, ${down ? t("malejąco", "descending") : t("rosnąco", "ascending")}` : text;
    button.addEventListener("click", () => setOrder(id));
    return button;
  }));
  view.heads.children[focused]?.focus();
}

/* ---- mysz ---- */

let naming = 0;
export const calmName = () => clearTimeout(naming);
addEventListener("keydown", calmName, { capture: true });

/** Zmiana nazwy po drugim kliknięciu, o ile do tego czasu nic innego nie zostało wybrane. */
function nameSoon({ path }) {
  const since = moves();
  naming = setTimeout(() => since === moves() && state.selected.has(path) && startNaming(path), 550);
}

function mouse(view, roll) {
  const at = (event) => event.target.closest?.(".it");
  const indexOf = (item) => view.pane.entries.indexOf(item.entry);
  let late = null; // klik w zaznaczoną pozycję zmienia wybór dopiero po puszczeniu, bo może to być początek przeciągania

  roll.addEventListener("pointerdown", (event) => {
    calmName();
    const item = at(event);
    const { ctrlKey: ctrl, shiftKey: shift, button } = event;
    if (button > 2) return;
    late = null;
    if (!item) {
      if (event.offsetX > roll.clientWidth && event.target === roll) return; // pasek przewijania
      enter(view, ctrl || shift ? null : []);
      if (button === 0) lasso(view, roll, event);
      return;
    }
    const chosen = view.path === state.path && state.selected.has(item.entry.path);
    if (button === 2) {
      if (!chosen) enter(view, [item.entry.path]);
      return;
    }
    if (button !== 0) return;
    if (view.path !== state.path) return enter(view, [item.entry.path]);
    if (chosen && !shift) late = { item, ctrl, alone: state.selected.size === 1 };
    else pick(view.pane.entries, indexOf(item), { ctrl, shift });
  });
  roll.addEventListener("click", (event) => {
    const item = at(event);
    if (!item || late?.item !== item || event.detail > 1) return;
    pick(view.pane.entries, indexOf(item), { ctrl: late.ctrl });
    // Drugi klik w nazwę to zmiana nazwy, o ile nie jest to początek dwukliku.
    if (late.alone && !late.ctrl && event.target.closest(".name")) nameSoon(item.entry);
  });
  roll.addEventListener("dblclick", (event) => {
    calmName();
    const item = at(event);
    if (item && !event.ctrlKey && !event.shiftKey) open([item.entry]);
  });
}

/** Klik w kolumnie obok przenosi tam klawiaturę i wybór. */
function enter(view, select) {
  view.pane.roll.focus({ preventScroll: true });
  if (view.path === state.path) return select && choose(select);
  go(view.path, { select: select ?? [], root: state.root });
}

/** Zaznaczanie prostokątem; przy krawędzi lista sama się przewija. */
function lasso(view, roll, first) {
  if (!view.pane.entries.length) return;
  const box = el("div", "lasso");
  const kept = first.ctrlKey || first.shiftKey ? [...state.selected] : [];
  const spot = (x, y) => {
    const frame = roll.getBoundingClientRect();
    return [x - frame.left + roll.scrollLeft, y - frame.top + roll.scrollTop];
  };
  const [x0, y0] = spot(first.clientX, first.clientY);
  let [last, timer, before] = [first, 0, ""];
  const draw = () => {
    const [x, y] = spot(last.clientX, last.clientY);
    const [left, top, right, bottom] = [Math.min(x0, x), Math.min(y0, y), Math.max(x0, x), Math.max(y0, y)];
    if (!box.isConnected) {
      if (right - left < 5 && bottom - top < 5) return;
      roll.firstChild.append(box);
    }
    const [w, h] = [roll.scrollWidth, Math.max(roll.scrollHeight, roll.clientHeight)];
    Object.assign(box.style, { translate: `${Math.max(0, left)}px ${Math.max(0, top)}px`, width: `${Math.min(w, right) - Math.max(0, left)}px`, height: `${Math.min(h, bottom) - Math.max(0, top)}px` });
    const paths = [...new Set([...kept, ...view.pane.inside(left, top, right, bottom).map((entry) => entry.path)])];
    if (paths.join("|") === before) return;
    before = paths.join("|");
    choose(paths);
  };
  const push = () => {
    const by = edge(roll, last.clientX, last.clientY);
    if (by[0] || by[1]) {
      roll.scrollBy(...by);
      draw();
    }
    timer = requestAnimationFrame(push);
  };
  const move = (event) => {
    last = event;
    draw();
  };
  const stop = () => {
    cancelAnimationFrame(timer);
    box.remove();
    removeEventListener("pointermove", move);
    for (const name of ["pointerup", "pointercancel", "blur"]) removeEventListener(name, stop);
  };
  addEventListener("pointermove", move);
  for (const name of ["pointerup", "pointercancel", "blur"]) addEventListener(name, stop);
  timer = requestAnimationFrame(push);
}

/** O ile przewinąć listę, gdy wskaźnik jest przy jej krawędzi: [w bok, w dół]. */
export function edge(roll, x, y) {
  const { left, top, right, bottom } = roll.getBoundingClientRect();
  const by = (at, low, high) => (at < low + 34 ? Math.max(-18, (at - low - 34) / 3) : at > high - 34 ? Math.min(18, (at - high + 34) / 3) : 0);
  return roll.scrollWidth > roll.clientWidth ? [by(x, left, right), 0] : [0, by(y, top, bottom)];
}

/* ---- układanie całości ---- */

let views = [];
let shape = "";
let info = null; // podgląd obok kolumn albo nad galerią
export const active = () => views.find((view) => same(view.path, state.path)) ?? null;

const EMPTY = { [BIN]: t("Kosz jest pusty.", "The Recycle Bin is empty."), [RECENT]: t("Nie ma tu jeszcze żadnych plików.", "There are no files here yet."), [COMPUTER]: t("Nie widać żadnych dysków.", "No drives are visible.") };

/** Zdanie zamiast listy: wczytywanie, kłopot albo pusty folder. */
function drawNote(view) {
  const hunting = state.find && view.path === state.path;
  const wrong = hunting ? state.find.trouble : trouble(view.path);
  const empty = !view.pane.entries.length;
  view.note.hidden = !wrong && !empty;
  view.pane.roll.classList.toggle("bare", Boolean(wrong));
  if (view.note.hidden) return;
  const [text, button, action] = hunting && !wrong
    ? [state.find.done ? t("Nic takiego tu nie ma.", "Nothing like that is here.") : t("Szukam…", "Searching…")]
    : wrong
      ? view.path === COMPUTER ? [wrong, t("Spróbuj ponownie", "Try again"), () => load(view.path).then(() => tell("list"))] : [wrong, t("Wróć wyżej", "Go up"), climb]
      : !listing(view.path)
        ? [t("Wczytuję…", "Loading…")]
        : [listing(view.path).entries.length ? t("Są tu tylko ukryte pliki.", "There are only hidden files here.") : EMPTY[view.path] ?? t("Ten folder jest pusty.", "This folder is empty.")];
  const key = `${text}|${button}`;
  if (view.note.key === key) return;
  view.note.key = key;
  view.note.replaceChildren(el("p", "", { textContent: text }));
  if (!button) return;
  const act = el("button", "main", { textContent: button });
  act.addEventListener("click", action);
  view.note.append(act);
}

/** Wyżej, aż do folderu, który istnieje. */
async function climb() {
  const since = moves();
  let path = upper();
  while (path && path !== COMPUTER) {
    const folder = await load(path);
    if (!folder.trouble) break;
    path = upper(path);
  }
  if (since === moves()) go(path ?? COMPUTER);
}

const spread = (first) => `${state.look} ${mode()} ${state.find ? "find" : ""} ${mode() === "columns" ? state.root.toLowerCase() : first}`;

/** Uzgadnia ekran ze stanem. Woła się po każdej zmianie, a to, co się nie zmieniło, zostaje na miejscu. */
function arrange(fresh) {
  if (!state.path) return;
  const kind = mode();
  const paths = shown();
  const next = spread(paths[0].toLowerCase());
  moving = true;
  const hadFocus = !document.activeElement || document.activeElement === document.body || main.contains(document.activeElement);
  if (next !== shape) {
    for (const view of views) view.pane.close();
    views = [];
    info?.close();
    info = null;
    main.replaceChildren();
    main.className = `as-${kind}`;
    if (kind === "columns" || kind === "gallery") {
      info = createInfo(kind === "gallery" ? "stage" : "see");
      main.append(info.node);
    }
    if (!calm.matches) main.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 140, easing: "ease-out" });
    shape = next;
  }
  // Kolumny, których już nie ma, znikają; reszta zostaje razem z przewinięciem.
  views = views.filter((view) => {
    if (paths.some((path) => same(path, view.path))) return true;
    view.pane.close();
    view.node.remove();
    return false;
  });
  const added = [];
  paths.forEach((path, i) => {
    let view = views.find((each) => same(each.path, path));
    if (!view) {
      view = createView(path, kind);
      views.push(view);
      added.push(view);
      if (kind === "gallery") main.append(view.node);
      else main.insertBefore(view.node, info?.node ?? null);
    }
    view.next = paths[i + 1] ?? null;
    view.pane.roll.ariaLabel = state.find ? t(`Wyniki szukania: ${state.find.query}`, `Search results: ${state.find.query}`) : listing(path)?.name ?? path;
    if (!isKnown(path) && !same(path, state.path)) load(path).then(() => tell("list"));
  });
  views.sort((a, b) => paths.findIndex((path) => same(path, a.path)) - paths.findIndex((path) => same(path, b.path)));
  // Wcześniejsze kolumny bywają znane później niż otwarty folder.
  if (kind === "columns") views.reduceRight((after, { node }) => (node.nextSibling === after || main.insertBefore(node, after), node), info.node);
  const landing = isKnown(state.path) ? scroll.wanted : null;
  if (landing) scroll.wanted = null;
  for (const view of views) {
    const mine = same(view.path, state.path);
    const entries = entriesOf(view.path);
    if (view.pane.entries !== entries || fresh || landing) view.pane.show(entries, mine ? landing?.at ?? null : null);
    else view.pane.draw();
    if (view.heads) drawHeads(view);
    drawNote(view);
    pointAt(view, mine);
  }
  if (state.cursor && (landing ? landing.at === null : fresh)) reveal();
  if (info) info.show(subject(kind));
  if (kind === "columns" && (added.length || fresh)) slide();
  if (hadFocus && fresh) active()?.pane.roll.focus({ preventScroll: true });
  moving = false;
  watch();
}

/** Podgląd obok: zaznaczony plik, a w galerii cokolwiek, na czym stoi klawiatura. */
function subject(kind) {
  const entries = entriesOf().filter((entry) => state.selected.has(entry.path));
  if (kind === "gallery") return entries.length ? entries : entriesOf().slice(0, 1);
  return entries.length === 1 && entries[0].folder ? [] : entries;
}

/** Ostatnia kolumna i podgląd mają być widoczne; wcześniejsze chowają się z lewej. */
function slide() {
  main.scrollTo({ left: main.scrollWidth, behavior: calm.matches ? "auto" : "smooth" });
}

function pointAt(view, mine) {
  const node = mine && state.cursor ? view.pane.node(state.cursor) : null;
  if (node) view.pane.roll.setAttribute("aria-activedescendant", node.id);
  else view.pane.roll.removeAttribute("aria-activedescendant");
}

export function reveal() {
  const view = active();
  const index = view ? view.pane.entries.findIndex((entry) => entry.path === state.cursor) : -1;
  if (index < 0) return;
  view.pane.reveal(index);
  pointAt(view, true);
}

scroll.read = () => active()?.pane.where() ?? 0;

export function draw(what) {
  if (what === "places" && !isDrives()) return;
  if (what === "naming" || what === "cut" || (what === "choice" && mode() !== "columns")) {
    moving = what === "naming";
    for (const view of views) {
      view.pane.draw();
      pointAt(view, same(view.path, state.path));
    }
    moving = false;
    if (what === "choice" && info) info.show(subject(mode()));
    return;
  }
  arrange(what === "place" || what === "look");
}

/** Strzałki, Home, End i strony. W kolumnach w prawo wchodzi się do folderu, a w lewo z niego wychodzi. */
export function press(key, { ctrl, shift }) {
  const view = active();
  if (!view) return;
  const { entries } = view.pane;
  const index = entries.findIndex((entry) => entry.path === state.cursor);
  if (mode() === "columns" && key === "ArrowRight") {
    const inside = chain().at(-1);
    if (!same(inside, state.path) && isKnown(inside)) go(inside, { select: entriesOf(inside).slice(0, 1).map((entry) => entry.path), root: state.root });
    return;
  }
  if (mode() === "columns" && key === "ArrowLeft") return void (!same(state.path, state.root) && up());
  const to = view.pane.step(index, key);
  if (to === null) return;
  if (ctrl && !shift) {
    state.cursor = entries[to].path;
    tell("choice");
  } else pick(entries, to, { shift });
  reveal();
}
