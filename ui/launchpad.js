/** Launchpad: siatka programów na cały ekran, ze stronami, folderami i szukaniem. Rachunki na kolejności są w launchpad-order.js. */
import { t } from "./words.js";
import { el, invoke, label, listen, onOpen } from "./common.js";
import { loadApps } from "./find.js";
import { bare, edit, join, keep, move, program, pull, settle, tidy } from "./launchpad-order.js";
import { arrange, createGrid } from "./launchpad-grid.js";
import { best } from "./match.js";

const $ = (id) => document.getElementById(id);
const [search, grid, dots, note, title, panel, inside] = ["search", "grid", "dots", "note", "title", "panel", "inside"].map($);
const root = document.body;
const clamp = (value, low, high) => Math.min(Math.max(value, low), high);
const calm = matchMedia("(prefers-reduced-motion: reduce)");

let apps = new Map(); // cel → program
let slots = []; // kolejność na stronie
let full = []; // kolejność, którą zna program: także z programami, których teraz nie ma
let draft = null; // kolejność w trakcie przeciągania
let found = null; // wyniki szukania zamiast kolejności
let folder = null; // `key` otwartego folderu
let page = 0;
let current = null; // `key` zaznaczonej pozycji
let edges = { top: 0, bottom: 0, left: 0, right: 0 }; // miejsce na pasek i dok
let shape = null; // wymiary siatki
let inner = null; // wymiary siatki w folderze

const now = () => draft ?? slots;
const listed = () => found ?? now();
const opened = () => now().find(({ key }) => key === folder);
const contents = () => opened().items.map(program);
const pages = () => Math.max(1, Math.ceil(listed().length / shape.per));

/* ---- wymiary ---- */

const space = () => ({ width: innerWidth, height: innerHeight, ...edges });
const mesh = createGrid({ measure: (grid) => arrange(space(), grid), apply: regrid, say: (text) => text && say(text) });

function measure() {
  shape = arrange(space(), mesh.grid);
  const { icon, slot } = shape;
  const sizes = { ...edges, icon, slot, font: clamp(icon * 0.15, 13, 15) };
  for (const [name, size] of Object.entries(sizes)) root.style.setProperty(`--${name}`, `${size}px`);
}

let anchor = null; // pozycja, która ma zostać na ekranie, choćby siatka zmieniała się wiele razy z rzędu

/** Nowa siatka. Kolejność jest jedną listą, więc zmienia się tylko podział na strony. */
function regrid() {
  if (!shape || innerWidth < 2) return; // schowane okno policzy ją przy powrocie
  drop(false);
  anchor ??= current && !folder ? current : listed()[page * shape.per]?.key;
  measure();
  if (folder) measureInner();
  page = Math.max(0, Math.floor(listed().findIndex(({ key }) => key === anchor) / shape.per));
  paint(true);
}

const ROOM = 26; // odstęp siatki od brzegu folderu
function measureInner() {
  const count = opened().items.length;
  const cols = Math.min(shape.cols, clamp(count, 3, clamp(shape.cols - 2, 3, 5)));
  const cell = { width: Math.min(shape.cell.width, shape.icon * 1.4 + 70), height: shape.cell.height };
  inner = { ...shape, cols, cell, per: Infinity, left: ROOM, top: ROOM, slot: Math.min(cell.width - 12, shape.slot) };
  const tallest = innerHeight - edges.top - edges.bottom - 200; // bez pola szukania, nazwy folderu i brzegów
  const [rows, most] = [Math.ceil(count / cols), Math.max(1, Math.min(shape.rows - 1, Math.floor(tallest / cell.height - 0.4)))];
  inside.style.height = `${rows * cell.height + 2 * ROOM}px`;
  panel.style.width = `${cols * cell.width + 2 * ROOM}px`;
  panel.style.height = `${(rows > most ? most + 0.4 : rows) * cell.height + 2 * ROOM}px`; // ucięty rząd mówi, że jest co przewinąć
  Object.assign(inner, { x: $("folder").offsetLeft + panel.offsetLeft, y: $("folder").offsetTop + panel.offsetTop });
  panel.style.setProperty("--at-x", `${-inner.x}px`);
  panel.style.setProperty("--at-y", `${-inner.y}px`);
}

/** Gdzie na swojej stronie stoi pozycja o tym numerze: środek ikony. */
function centre({ cols, per, left, top, cell, icon }, index) {
  const at = index % per;
  return {
    x: left + ((at % cols) + 0.5) * cell.width,
    y: top + Math.floor(at / cols) * cell.height + (cell.height - icon - 28) / 2 + icon / 2,
  };
}

/** Środek ikony na ekranie. */
function onScreen(key) {
  if (folder) {
    const { x, y } = centre(inner, contents().findIndex((slot) => slot.key === key));
    return { x: x + inner.x, y: y + inner.y - panel.scrollTop };
  }
  const index = listed().findIndex((slot) => slot.key === key);
  const { x, y } = centre(shape, index);
  return { x: x + (Math.floor(index / shape.per) - page) * innerWidth, y };
}

/* ---- ikony ---- */

const pictures = new Map(); // cel → Promise<string | null>
const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function load(target) {
  for (const wait of [0, 700, 3000]) {
    await pause(wait);
    try {
      return await invoke("big_icon", { target });
    } catch {}
  }
  pictures.delete(target); // następnym razem spróbujemy znowu
  return null;
}

/** Litera, którą zastąpi obrazek, gdy strona z tą ikoną będzie blisko. */
function art(target) {
  const box = el("span", "icon letter", { textContent: apps.get(target).name.trim().charAt(0).toUpperCase() });
  box.dataset.waits = target;
  return box;
}

function dress(node) {
  for (const box of node.querySelectorAll("[data-waits]")) {
    const target = box.dataset.waits;
    delete box.dataset.waits;
    if (!pictures.has(target)) pictures.set(target, load(target));
    pictures.get(target).then((src) => {
      if (!src) return void (box.dataset.waits = target);
      box.classList.remove("letter");
      box.replaceChildren(el("img", "", { src, alt: "", draggable: false }));
    });
  }
}

const nodes = new Map(); // key → element
let made = 0;
function create({ key, items }) {
  const name = el("span", "name");
  const node = el("div", "slot", { id: `slot-${++made}`, role: "option", ariaSelected: "false" });
  node.append(items ? el("span", "icon group") : art(key), name);
  // Prawdziwe kliknięcia łapie puszczenie przycisku; tu trafiają te od czytnika ekranu.
  node.addEventListener("click", ({ detail }) => detail || run(node.entry));
  node.addEventListener("contextmenu", () => {
    if (!drag && !node.entry.items) invoke("entry_menu", { item: { name: name.textContent, target: key } });
  });
  node.addEventListener("pointerenter", () => (node.title = name.scrollWidth > name.clientWidth ? name.textContent : ""));
  nodes.set(key, node);
  return node;
}

function update(node, slot) {
  const name = slot.items ? slot.name : apps.get(slot.target).name;
  if (node.entry?.items === slot.items && node.lastChild.textContent === name) return;
  node.entry = slot;
  node.ariaLabel = slot.items ? t(`Folder ${name}, programy: ${slot.items.length}`, `Folder ${name}, programs: ${slot.items.length}`) : name;
  node.lastChild.textContent = name;
  if (slot.items) node.firstChild.replaceChildren(...slot.items.slice(0, 9).map(art));
}

/* ---- rysowanie ---- */

/** Ustawia pozycje w siatce. Zostawia istniejące elementy, żeby mogły się przesunąć, a nie przeskoczyć. */
function fill(box, list, size, slide) {
  box.classList.toggle("slide", slide);
  const wanted = new Set(list.map(({ key }) => key));
  for (const node of [...box.children]) {
    if (wanted.has(node.entry.key)) continue;
    node.remove();
    if (node.entry.items) nodes.delete(node.entry.key);
  }
  list.forEach((slot, index) => {
    const node = nodes.get(slot.key) ?? create(slot);
    update(node, slot);
    const { x, y } = centre(size, index);
    const left = x + (size === shape ? Math.floor(index / size.per) * innerWidth : 0);
    node.style.transform = `translate(${left}px, ${y}px)`; // środek ikony; resztę odsuwa arkusz
    node.classList.toggle("lifted", slot.key === drag?.key);
    const next = box.children[index] ?? null;
    // `moveBefore` nie przerywa ruchu elementu, który już tu jest.
    if (next !== node) box[node.parentNode === box && box.moveBefore ? "moveBefore" : "insertBefore"](node, next);
  });
}

function paint(slide = false) {
  if (!shape) measure();
  fill(grid, listed(), shape, slide);
  if (folder) {
    inside.style.setProperty("--slot", `${inner.slot}px`);
    fill(inside, contents(), inner, slide);
    contents().forEach(({ key }) => dress(nodes.get(key)));
  }
  const count = pages();
  if (dots.childElementCount !== count) {
    dots.replaceChildren(...Array.from({ length: count }, (_, index) => {
      const dot = el("button", "", { ariaLabel: t(`Strona ${index + 1} z ${count}`, `Page ${index + 1} of ${count}`) });
      dot.addEventListener("click", () => turn(index - page));
      return dot;
    }));
  }
  dots.hidden = count === 1;
  if (!problem) note.textContent = !apps.size ? t("Wczytuję programy…", "Loading programs…") : found?.length === 0 ? t("Nic nie znaleziono", "Nothing found") : "";
  goTo(page);
}

let problem = 0;
function say(text) {
  clearTimeout(problem);
  note.classList.add("low");
  note.textContent = text;
  problem = setTimeout(() => {
    problem = 0;
    note.classList.remove("low");
    paint();
  }, 4000);
}

/* ---- strony i zaznaczenie ---- */

function goTo(to, jump = false) {
  page = clamp(to, 0, pages() - 1);
  if (jump) grid.classList.add("held");
  grid.style.transform = `translateX(${-page * innerWidth}px)`;
  if (jump) {
    grid.offsetWidth; // bez tego przeglądarka połączyłaby oba kroki i jednak przesunęła stronę
    grid.classList.remove("held");
  }
  [...dots.children].forEach((dot, index) => (dot.ariaCurrent = index === page ? "page" : null));
  for (const { key } of listed().slice(Math.max(0, page - 1) * shape.per, (page + 2) * shape.per)) dress(nodes.get(key));
}

/** Przejście na inną stronę przez człowieka: zaznaczenie nie może zostać tam, gdzie go nie widać. */
function turn(by) {
  const before = page;
  anchor = null;
  goTo(page + by);
  if (page === before) return;
  select(found ? found[page * shape.per].key : null);
  if (drag) aim();
}

function select(key) {
  anchor = null;
  const old = nodes.get(current);
  old?.classList.remove("current");
  if (old) old.ariaSelected = "false";
  current = key ?? null;
  const node = nodes.get(current);
  node?.classList.add("current");
  if (node) node.ariaSelected = "true";
  search.setAttribute("aria-activedescendant", node?.id ?? "");
  if (folder) node?.scrollIntoView({ block: "nearest" });
}

/** Strzałki: w bok także na sąsiednią stronę, w dół i w górę po tej samej. */
function step(dx, dy) {
  const list = folder ? contents() : listed();
  const { cols, rows, per } = folder ? inner : shape;
  const from = list.findIndex(({ key }) => key === current);
  if (from < 0) return select(list[folder ? 0 : page * per]?.key);
  const last = list.length - 1;
  const at = from % per;
  let first = from - at; // początek strony
  let col = (at % cols) + dx;
  const row = Math.floor(at / cols) + dy;
  const turned = col < 0 || col === cols;
  if (turned) {
    first += dx * (folder ? cols : per); // w folderze jest jedna strona, więc zaznaczenie przechodzi do sąsiedniego rzędu
    col = dx > 0 ? 0 : cols - 1;
  }
  const line = first + row * cols;
  if (row < 0 || (!folder && row === rows) || line < 0) return;
  if (line > last && (folder || !turned || first > last)) return;
  const to = Math.min(line + col, last);
  if (!folder) goTo(Math.floor(to / per));
  select(list[to].key);
}

/* ---- otwieranie i foldery ---- */

const TWICE = 400; // drugie kliknięcie dwukliku nie może otworzyć tego, co się właśnie pokazało
let ready = 0;

function run(slot) {
  ready = performance.now() + TWICE;
  if (slot.items) return unfold(slot.key);
  invoke("open_from_popup", { target: slot.target }).catch((reason) => say(t(`Nie udało się otworzyć „${apps.get(slot.target).name}”: ${reason}`, `“${apps.get(slot.target).name}” could not be opened: ${reason}`)));
}

const glide = (node, frames, duration) =>
  node.animate(frames, { duration: calm.matches ? 0 : duration, easing: "cubic-bezier(.22, 1, .36, 1)", fill: "both" });

/** Panel wyrasta z ikony folderu i do niej wraca. */
function fold(key, out) {
  const from = onScreen(key);
  return () => {
    const [x, y] = [from.x - inner.x - panel.offsetWidth / 2, from.y - inner.y - panel.offsetHeight / 2];
    const small = { opacity: 0, transform: `translate(${x}px, ${y}px) scale(.2)` };
    const full = { opacity: 1, transform: "none" };
    glide(title, out ? { opacity: 0 } : { opacity: [0, 1] }, 200);
    return glide(panel, out ? [full, small] : [small, full], out ? 220 : 340);
  };
}

function unfold(key) {
  tune(false);
  const grow = fold(key, false);
  folder = key;
  $("folder").hidden = false;
  $("folder").ariaLabel = `Folder ${opened().name}`;
  title.value = opened().name;
  root.classList.add("behind");
  measureInner();
  panel.scrollTop = 0;
  select(null);
  paint();
  grow();
}

function shut(jump = false) {
  if (!folder) return;
  rename();
  if (document.activeElement === title) search.focus();
  const key = folder;
  folder = null;
  root.classList.remove("behind");
  select(null);
  if (jump) $("folder").hidden = true;
  else fold(key, true)().finished.then(() => folder || ($("folder").hidden = true), () => {});
  if (late && !drag) adopt();
}

function rename() {
  const slot = opened();
  const name = title.value.trim();
  if (slot && name && name !== slot.name) commit(edit(slots, folder, { name }));
  else if (slot) title.value = slot.name;
}
title.addEventListener("blur", rename);

/* ---- układ: zapis i odczyt ---- */

let changes = 0;
let known = "";
let late = null; // świeża lista, która przyszła w trakcie przeciągania albo przy otwartym folderze

function commit(next) {
  const before = JSON.stringify(bare(slots));
  slots = tidy(next);
  paint(true);
  const seen = bare(slots);
  if (JSON.stringify(seen) === before) return;
  changes++;
  full = keep(full, seen);
  if (late) late.saved = full;
  invoke("launchpad_save", { slots: full }).catch(() => say(t("Nie udało się zapisać układu.", "The layout could not be saved.")));
}

function adopt() {
  const { list, saved } = late;
  late = null;
  const told = JSON.stringify([list, saved]);
  if (told === known) return; // przerysowanie tego samego zgubiłoby zaznaczenie
  known = told;
  full = saved;
  apps = new Map(list.map((app) => [app.target, app]));
  const next = settle(saved, [...apps.values()]);
  if (JSON.stringify(bare(next)) !== JSON.stringify(bare(slots))) slots = next;
  if (found) seek();
  else paint();
}

/** Układ i lista programów. Pusta lista to za mało, żeby uznać, że programów nie ma. */
async function refresh() {
  const mark = changes;
  try {
    const [state, list] = await Promise.all([mesh.ask(invoke("launchpad_state")), loadApps()]);
    const { top, bottom, left = 0, right = 0 } = state;
    if (top !== edges.top || bottom !== edges.bottom || left !== edges.left || right !== edges.right) {
      edges = { top, bottom, left, right };
      resize();
    }
    if (!list.length) return void (document.documentElement.classList.contains("asleep") || setTimeout(refresh, 5000));
    late = { list, saved: mark === changes ? state.slots : full };
    if (!drag && !folder) adopt();
  } catch (reason) {
    console.error(reason);
    say(t("Nie udało się wczytać programów.", "The programs could not be loaded."));
  }
}

function resize() {
  if (innerWidth < 2) return; // schowane okno ma jeden piksel (src/spare.rs), a ikony mają zostać na miejscach
  drop(false);
  shut(true);
  measure();
  mesh.draw();
  paint();
  goTo(page, true);
}
addEventListener("resize", resize);

/* ---- wielkość ikon i siatka ---- */

const [adjust, tuner] = [$("adjust"), $("tune")];
tuner.append(mesh.node);
const tuning = () => adjust.ariaExpanded === "true";

/** Panel z kontrolkami: pod przyciskiem albo tam, gdzie kliknięto. Siatka pod nim zmienia się od razu. */
function tune(on, at = null, keys = false) {
  if (!on && !tuning()) return;
  adjust.ariaExpanded = String(on);
  if (!on) {
    if (tuner.contains(document.activeElement)) search.focus();
    glide(tuner, { opacity: 0, transform: "scale(.96)" }, 130).finished.then(() => tuning() || (tuner.hidden = true), () => {});
    return;
  }
  drop(false);
  shut();
  mesh.draw();
  tuner.hidden = false;
  const { left, right, bottom } = adjust.getBoundingClientRect();
  const { x, y } = at ?? { x: (left + right - tuner.offsetWidth) / 2, y: bottom + 10 };
  const place = { x: clamp(x, edges.left + 12, innerWidth - edges.right - tuner.offsetWidth - 12), y: clamp(y, edges.top + 12, innerHeight - edges.bottom - tuner.offsetHeight - 12) };
  tuner.style.left = `${place.x}px`;
  tuner.style.top = `${place.y}px`;
  tuner.style.setProperty("--at-x", `${-place.x}px`);
  tuner.style.setProperty("--at-y", `${-place.y}px`);
  tuner.style.transformOrigin = at ? `${at.x - place.x}px ${at.y - place.y}px` : "50% 0";
  glide(tuner, { opacity: [0, 1], transform: ["scale(.92)", "none"] }, 240);
  if (keys) mesh.focus();
  else tuner.focus(); // po kliknięciu suwak nie musi się wyróżniać, a Tab i tak do niego prowadzi
}
adjust.addEventListener("click", ({ detail }) => tune(!tuning(), null, !detail));

addEventListener("contextmenu", ({ target, clientX: x, clientY: y }) => {
  if (drag || folder || target.closest("#field, #dots, #adjust, #tune")) return;
  if (target.closest(".slot")) return tune(false); // ikona ma własne menu
  tune(true, { x, y });
});

/* ---- przeciąganie ---- */

const DWELL = 130; // tyle trzeba postać, żeby ikony się rozsunęły; po drodze na inną ikonę jeszcze nie
let hold = null; // wciśnięty przycisk: { slot, x, y, at, moved }
let drag = null; // { key, target, ghost, grab, x, y, to, onto, side, … }

const outside = ({ x, y }) => x < inner.x - 12 || y < inner.y - 12 || x > inner.x + panel.offsetWidth + 12 || y > inner.y + panel.offsetHeight + 12;

function lift({ slot, x, y }) {
  const at = onScreen(slot.key);
  const ghost = el("div", "", { id: "ghost" });
  ghost.append(nodes.get(slot.key).firstChild.cloneNode(true));
  root.append(ghost);
  select(null);
  drag = { key: slot.key, target: slot.target, ghost, grab: { x: x - at.x, y: y - at.y }, x, y, to: null, onto: null, side: 0 };
  draft = slots;
  nodes.get(slot.key).classList.add("lifted");
}

const ghostAt = ({ x, y }) => `translate(${x - shape.icon / 2}px, ${y - shape.icon / 2}px)`;
const middle = () => ({ x: drag.x - drag.grab.x, y: drag.y - drag.grab.y });

/** Co jest pod ikoną: miejsce, w które się wsunie, albo ikona, z którą utworzy folder. */
function aim() {
  drag.ghost.style.transform = ghostAt(middle());
  const { x, y } = middle();
  if (folder) {
    const out = outside(drag);
    if (!out) drag.leave = clearTimeout(drag.leave);
    else drag.leave ??= setTimeout(takeOut, 280);
    if (out) return plan(null, null);
    return look(inner, contents(), x - inner.x, y - inner.y + panel.scrollTop, 0);
  }
  const { left, right } = edges;
  const brim = Math.min((shape.left - left) * 0.7, innerWidth * 0.1);
  creep(drag.x < left + brim ? -1 : drag.x > innerWidth - right - brim ? 1 : 0);
  look(shape, now(), x, y, page * shape.per);
}

function look({ left, top, cols, rows, cell, icon }, list, x, y, first) {
  const [col, row] = [Math.floor((x - left) / cell.width), Math.floor((y - top) / cell.height)];
  if (col < 0 || col >= cols || row < 0 || (!folder && row >= rows)) return plan(null, null);
  const index = first + row * cols + col;
  const from = list.findIndex(({ key }) => key === drag.key);
  const over = list[index];
  if (!over) return plan(list.length - 1, null, from);
  if (over.key === drag.key) return plan(null, null);
  const spot = centre(folder ? inner : shape, index);
  if (!folder && drag.target && Math.hypot(x - spot.x, y - spot.y) < icon * 0.4) return plan(null, over.key);
  plan(index - (index > from) + (x > spot.x), null, from);
}

function plan(to, onto, from) {
  if (onto !== drag.onto) {
    nodes.get(drag.onto)?.classList.remove("onto");
    nodes.get(onto)?.classList.add("onto");
    drag.onto = onto;
    drag.ghost.classList.toggle("near", Boolean(onto));
  }
  if (to === from) to = null;
  if (to === drag.to) return;
  clearTimeout(drag.wait);
  drag.to = to;
  if (to !== null) drag.wait = setTimeout(part, DWELL);
}

/** Ikony rozsuwają się i robią miejsce przeciąganej. */
function part() {
  const { to, key } = drag;
  const list = folder ? opened().items : now();
  const from = folder ? list.indexOf(key) : list.findIndex((slot) => slot.key === key);
  const next = move(list, from, to);
  drag.to = null;
  draft = folder ? edit(now(), folder, { items: next }) : next;
  paint(true);
}

/** Ikona przytrzymana przy krawędzi zmienia stronę, a potem następne. */
function creep(side) {
  if (side === drag.side) return;
  clearTimeout(drag.edge);
  drag.side = side;
  const next = () => {
    drag.edge = setTimeout(next, 900);
    turn(side);
  };
  if (side) drag.edge = setTimeout(next, 550);
}

/** Ikona wyciągnięta z folderu: folder się zamyka, a ona wędruje dalej po siatce. */
function takeOut() {
  clearTimeout(drag.leave);
  plan(null, null);
  const from = folder;
  shut();
  draft = pull(now(), from, drag.target);
  paint(true);
  aim();
}

/** Koniec przeciągania. Bez `released` wszystko wraca na miejsce. */
function drop(released) {
  const swiped = hold?.swipe;
  hold = null;
  if (swiped) return swipeEnd(swiped, released);
  if (!drag) return;
  if (released && folder && outside(drag)) takeOut();
  if (released && drag.to !== null) part();
  const { key, ghost, onto } = drag;
  const from = middle();
  for (const timer of ["leave", "wait", "edge"]) clearTimeout(drag[timer]);
  nodes.get(onto)?.classList.remove("onto");
  const next = !released ? slots : onto ? join(draft, key, onto) : draft;
  drag = draft = null;
  commit(next);

  // Upuszczona ikona dolatuje na miejsce, a do folderu wpada, malejąc.
  const home = folder ? key : now().find((slot) => slot.key === key || slot.items?.includes(key)).key;
  const into = home !== key;
  const node = nodes.get(key);
  if (!into) node.classList.add("lifted");
  ghost.firstChild.style.transform = "none";
  glide(ghost, [
    { transform: `${ghostAt(from)} scale(1.12)`, opacity: 1 },
    { transform: `${ghostAt(onScreen(home))} scale(${into ? 0.25 : 1})`, opacity: into ? 0 : 1 },
  ], into ? 200 : 260).finished.finally(() => {
    ghost.remove();
    if (drag?.key !== key) node.classList.remove("lifted");
  });
  if (late && !folder) adopt();
}

function swipeEnd({ by, speed }, released) {
  grid.classList.remove("held");
  const far = Math.abs(by) > innerWidth * 0.12 || Math.abs(speed) > 0.6;
  if (released && far && Math.sign(speed || by) === Math.sign(by)) turn(-Math.sign(by));
  goTo(page);
}

/** Przeciąganie tła: strona idzie za kursorem, a za ostatnią stawia opór. */
function swipe({ clientX, timeStamp }) {
  const by = clientX - hold.x;
  const { by: before = 0, at = timeStamp - 16 } = hold.swipe ?? {};
  const speed = (by - before) / Math.max(timeStamp - at, 1);
  hold.swipe = { by, at: timeStamp, speed };
  const end = by > 0 ? page === 0 : page === pages() - 1;
  grid.classList.add("held");
  grid.style.transform = `translateX(${-page * innerWidth + (end ? by * 0.25 : by)}px)`;
}

// Fokus zostaje w polu szukania, cokolwiek się kliknie.
addEventListener("mousedown", (event) => event.target.closest("input, #field, #tune") || event.preventDefault());

addEventListener("pointerdown", (event) => {
  if (event.button || !event.isPrimary || event.target.closest("#dots, #title, #adjust, #tune")) return;
  const aside = tuning(); // kliknięcie obok panelu tylko go zamyka
  tune(false);
  if (aside || event.target.closest("#field")) return;
  if (document.activeElement === title) {
    search.focus();
    if (!event.target.closest(".slot")) return; // to kliknięcie kończy tylko zmianę nazwy
  }
  if (performance.now() < ready) return;
  hold = { slot: event.target.closest(".slot")?.entry, panel: event.target.closest("#panel"), x: event.clientX, y: event.clientY, at: event.timeStamp, moved: false };
});

addEventListener("pointermove", (event) => {
  if (!hold) return;
  if (!event.buttons) return drop(false);
  const { clientX: x, clientY: y } = event;
  if (!hold.moved) {
    if (Math.hypot(x - hold.x, y - hold.y) < 8) return;
    hold.moved = true;
    root.setPointerCapture(event.pointerId);
    // Palcem ikonę trzeba najpierw przytrzymać, bo inaczej nie dałoby się przewinąć strony.
    if (hold.slot && !found && !(event.pointerType === "touch" && event.timeStamp - hold.at < 300)) lift(hold);
  }
  if (drag) {
    Object.assign(drag, { x, y });
    aim();
  } else if (!folder) swipe(event);
});

addEventListener("pointerup", () => {
  if (!hold) return;
  const { slot, moved, panel: within } = hold;
  if (moved) return drop(true);
  hold = null;
  if (slot) run(slot);
  else if (!folder) invoke("close_popup");
  else if (!within) shut();
});
addEventListener("pointercancel", () => drop(false));
addEventListener("blur", () => drop(false));

/* ---- kółko i touchpad ---- */

const wheel = { at: 0, last: 0, sum: 0, turned: 0 };

/** Jeden ruch to jedna strona. Touchpad wysyła po nim jeszcze długo coraz mniejsze kroki, więc nowy ruch poznajemy
 *  po przerwie, zmianie kierunku albo po tym, że kroki znów urosły. */
addEventListener("wheel", (event) => {
  if (folder && !event.ctrlKey) return;
  event.preventDefault();
  if (event.target.closest("#tune")) return;
  const by = Math.abs(event.deltaX) > Math.abs(event.deltaY) ? event.deltaX : event.deltaY;
  if (event.ctrlKey || !by) return;
  const { timeStamp: at } = event;
  const grew = at - wheel.turned > 300 && Math.abs(by) > Math.abs(wheel.last) * 1.7 + 12;
  if (at - wheel.at > 160 || by * wheel.last < 0 || grew) Object.assign(wheel, { sum: 0, turned: 0 });
  Object.assign(wheel, { at, last: by, sum: wheel.sum + by });
  if (wheel.turned || Math.abs(wheel.sum) < 30) return;
  wheel.turned = at;
  turn(Math.sign(by));
}, { passive: false });

/* ---- szukanie i klawisze ---- */

function seek() {
  drop(false);
  shut(true);
  tune(false);
  const query = search.value.trim();
  found = query ? best([...apps.values()], query).map(({ target }) => program(target)) : null;
  select(null);
  paint();
  goTo(0, true);
  select(found?.[0]?.key);
}
search.addEventListener("input", seek);

const arrows = { ArrowUp: [0, -1], ArrowDown: [0, 1], ArrowLeft: [-1, 0], ArrowRight: [1, 0] };

function escape() {
  if (hold?.moved) return drop(false);
  if (document.activeElement === title) {
    title.value = opened().name;
    return search.focus();
  }
  if (tuning()) return tune(false);
  if (folder) {
    const key = folder;
    shut();
    return select(key);
  }
  if (!search.value) return invoke("close_popup");
  search.value = "";
  seek();
}

addEventListener("keydown", (event) => {
  const { key, shiftKey, ctrlKey } = event;
  const { activeElement } = document;
  if (key === "Escape") return escape();
  if (activeElement === title) return void (key === "Enter" && search.focus());
  if (hold?.moved) return;
  if (activeElement.closest("#adjust, #tune")) {
    if (key.length > 1 || key === " " || ctrlKey) return; // to klawisze kontrolek, a litera znaczy szukanie
    tune(false);
    return search.focus();
  }
  if (arrows[key] && !shiftKey && !ctrlKey) {
    event.preventDefault();
    step(...arrows[key]);
  } else if (key === "PageUp" || key === "PageDown") {
    event.preventDefault();
    if (!folder) turn(key === "PageUp" ? -1 : 1);
  } else if (key === "Enter" && activeElement.parentNode !== dots) {
    const node = nodes.get(current);
    if (!node || event.repeat) return;
    run(node.entry);
    if (folder) select(contents()[0].key);
  } else if (activeElement === root || (key.length === 1 && key !== " ")) search.focus();
});

/* ---- otwarcie ---- */

paint();
refresh();
listen("close", () => {
  drop(false);
  tune(false);
  mesh.flush();
}, { target: { kind: "AnyLabel", label } });
onOpen(() => {
  ready = 0;
  tuner.hidden = true;
  search.value = "";
  seek();
  search.focus();
  refresh();
}, {
  from: () => (calm.matches ? "none" : "scale(1.09)"),
  to: () => (calm.matches ? "none" : "scale(1.05)"),
});
