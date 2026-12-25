import { el, forgetIcon, iconFor, invoke, label as windowName, listen, onFiles, onLook, onShift } from "./common.js";

const root = document.documentElement;
const shelf = document.getElementById("shelf");
const list = document.getElementById("items");
const divider = document.getElementById("divider");
const hint = document.getElementById("hint");
const label = document.getElementById("label");
const here = { target: { kind: "AnyLabel", label: windowName } }; // zdarzenia tylko dla tej półki
const still = matchMedia("(prefers-reduced-motion: reduce)");

const pinned = new Map(); // cel → węzeł przypiętego skrótu
const running = new Map(); // cel → węzeł uruchomionego programu, którego nie ma wśród skrótów
let items = []; // przypięte skróty
let groups = []; // uruchomione programy
let style = null; // styl programu: dock.icon i dock.zoom
let docked = false; // półka jest dokiem i pokazuje też uruchomione programy
let near = null; // element pod kursorem
let drag = null; // { node, icon, startX, startY, moved, leaving, x, y }
let problemTimer = 0;
let loaded = false; // pierwsze wczytanie listy odbywa się bez animacji
let slot = null; // miejsce na upuszczany plik
let leaveTimer = 0; // odliczanie do zamknięcia tego miejsca
let cursor = null; // kursor w układzie listy; null, gdy nic nie powiększamy
let frame = 0;
let extra = 0; // dodatkowy margines po bokach, bo powiększone ikony wychodzą poza listę

const SIDE = 90; // margines okna po bokach (src/dock.rs)
const PULL = 26; // o ile pikseli nad półkę trzeba wyciągnąć ikonę, żeby ją zdjąć
const SPREAD = 2; // od ilu odstępów ikon w bok powiększenie gaśnie
const CAP = 170; // najwięcej, o ile półka urośnie łącznie; po połowie z każdej strony mieści się w bocznym marginesie

const apps = () => [...list.querySelectorAll(".app")];
const pinNodes = () => [...list.querySelectorAll('.app[data-kind="pin"]')];
const runNodes = () => [...list.querySelectorAll('.app[data-kind="run"]')];

/* ---- programy uruchomione i przypięte ---- */

/** Czy przypięty skrót stoi za tym programem (ta sama ścieżka albo jeden z jego innych celów). */
function stands(item, group) {
  const target = group.target.toLowerCase();
  return item.target.toLowerCase() === target || (item.also ?? []).includes(target);
}

const runningOf = (item) => groups.find((group) => stands(item, group)) ?? null;
const looseGroups = () => groups.filter((group) => !items.some((item) => stands(item, group)));

/* ---- podpis nad ikoną i komunikaty ---- */

function showLabel(text, anchor) {
  label.textContent = text;
  label.classList.add("shown");
  placeLabel(anchor);
}

/** Podpis stoi nad ikoną; w doku ikona może być powiększona, więc liczymy od jej obecnego miejsca. */
function placeLabel(anchor) {
  const box = anchor.getBoundingClientRect();
  const half = label.offsetWidth / 2;
  const center = Math.min(Math.max(box.left + box.width / 2, half + 2), innerWidth - half - 2);
  label.style.left = `${Math.round(center - half)}px`;
  const top = docked ? box.top : shelf.getBoundingClientRect().top;
  label.style.bottom = `${Math.round(innerHeight - top + 6)}px`;
}

function setNear(node) {
  if (near === node) return;
  near?.classList.remove("near");
  near = node;
  near?.classList.add("near");
  if (label.classList.contains("problem")) return;
  if (near) showLabel(near.dataset.name, near);
  else label.classList.remove("shown");
}

function showProblem(text) {
  clearTimeout(problemTimer);
  label.classList.add("problem");
  showLabel(text, shelf);
  problemTimer = setTimeout(() => label.classList.remove("problem", "shown"), 5000);
}

/* ---- powiększanie w doku ---- */

/** Kursor nad półką; x liczymy od lewej krawędzi listy, bo tam leżą ikony w spoczynku. */
function aim(x) {
  if (!docked && cursor === null) return;
  cursor = docked && x !== null && !still.matches ? x : null;
  if (!frame) frame = requestAnimationFrame(tick);
}

/** Każda klatka: ikony dążą do swojego powiększenia, a sąsiednie odsuwają się, żeby się nie nakładały. */
function tick() {
  frame = 0;
  const row = apps();
  if (!row.length) return;
  const zoom = style?.dock.zoom ?? 1;
  // Pozycje w spoczynku: przesunięcia transformacjami nie zmieniają offsetLeft, a margines półki przesuwa wszystko razem.
  const rest = row.map((node) => ({ left: node.offsetLeft - list.offsetLeft, width: node.offsetWidth }));
  const goal = rest.map(({ left, width }) => {
    if (cursor === null) return 1;
    const distance = Math.abs(left + width / 2 - cursor) / (width + 2);
    return 1 + ((zoom - 1) * (1 + Math.cos((Math.PI * Math.min(distance, SPREAD)) / SPREAD))) / 2;
  });
  const wanted = goal.reduce((sum, size, i) => sum + rest[i].width * (size - 1), 0);
  if (wanted > CAP) goal.forEach((size, i) => (goal[i] = 1 + ((size - 1) * CAP) / wanted));

  let moving = false;
  row.forEach((node, i) => {
    const now = node.size ?? 1;
    let next = now + (goal[i] - now) * 0.35;
    if (Math.abs(goal[i] - next) < 0.002) next = goal[i];
    moving ||= next !== goal[i];
    node.size = next;
  });

  const grown = row.reduce((sum, node, i) => sum + rest[i].width * (node.size - 1), 0);
  let at = rest[0].left - grown / 2; // lewa krawędź widocznego rzędu
  let before = 0; // szerokość poprzedniej ikony po powiększeniu
  row.forEach((node, i) => {
    const width = rest[i].width * node.size;
    if (i) {
      const end = at + before; // koniec poprzedniej ikony po powiększeniu
      at = end + rest[i].left - (rest[i - 1].left + rest[i - 1].width);
      if (node.previousElementSibling === divider) {
        // Kreska stoi między ikonami, więc jedzie za środkiem tego odstępu.
        const middle = (rest[i - 1].left + rest[i - 1].width + rest[i].left) / 2;
        const moved = (end + at) / 2 - middle;
        divider.style.translate = moved ? `${moved}px 0` : "";
      }
    }
    const shift = at + width / 2 - (rest[i].left + rest[i].width / 2);
    node.style.translate = shift ? `${shift}px 0` : "";
    node.style.scale = node.size === 1 ? "" : `${node.size}`;
    before = width;
  });

  const pad = grown / 2;
  if (Math.abs(pad - extra) > 0.01) {
    extra = pad;
    shelf.style.paddingInline = pad ? `${5 + pad}px` : "";
  }
  if (near && label.classList.contains("shown") && !label.classList.contains("problem")) placeLabel(near);
  if (moving) frame = requestAnimationFrame(tick);
}

/* ---- ruch ---- */

/** Uruchamia animację CSS od nowa i sprząta po niej klasę. */
function play(node, name) {
  node.classList.remove(name);
  void node.offsetWidth;
  node.classList.add(name);
  setTimeout(() => node.classList.remove(name), 900);
}

/** Położenie ikony w spoczynku, bez transformacji. */
const spot = (node) => (docked ? { left: node.offsetLeft - list.offsetLeft, top: node.offsetTop } : node.getBoundingClientRect());

/** Zmienia układ ikon tak, żeby przesunęły się płynnie, zamiast przeskoczyć (technika FLIP). */
function glide(change) {
  const before = new Map([...list.children].map((node) => [node, spot(node)]));
  change();
  if (still.matches) return;
  for (const node of list.children) {
    const old = before.get(node);
    if (!old || node === drag?.node) continue; // przeciągana ikona idzie za kursorem
    const now = spot(node);
    const [dx, dy] = [old.left - now.left, old.top - now.top];
    if (!dx && !dy) continue;
    node.animate([{ transform: `translate(${dx}px, ${dy}px)` }, { transform: "none" }],
      { duration: 220, easing: "cubic-bezier(.2, .8, .2, 1)" });
  }
}

/** Sąsiedzi podskakują od miejsca lądowania na boki, jak fala po wrzuceniu kamienia. */
function ripple(from) {
  const row = apps();
  const start = row.indexOf(from);
  row.forEach((node, index) => {
    const far = Math.abs(index - start);
    if (!far || far > 5) return;
    node.animate([{ transform: "none" }, { transform: `translateY(${-9 / far}px)` }, { transform: "none" }],
      { duration: 320, delay: 230 + far * 45, easing: "ease-out" });
  });
}

/* ---- pliki przeciągane z pulpitu ---- */

/** Położenie ikony w układzie. Pomija trwające animacje, przez które ikony zamieniałyby się w kółko. */
function place(node) {
  const left = shelf.getBoundingClientRect().left + shelf.clientLeft + node.offsetLeft;
  return { left, right: left + node.offsetWidth, middle: left + node.offsetWidth / 2 };
}

/** Pozycja wśród przypiętych skrótów, na którą wskazuje kursor. */
function dropIndex(x) {
  const nodes = pinNodes();
  const index = nodes.findIndex((node) => x < place(node).middle);
  return index < 0 ? nodes.length : index;
}

function moveSlot({ x }) {
  if (!slot) return;
  const next = pinNodes()[dropIndex(x)] ?? divider;
  if (slot.nextElementSibling === next && slot.isConnected) return;
  glide(() => list.insertBefore(slot, next));
}

function openSlot({ paths, x }) {
  clearTimeout(leaveTimer);
  if (slot?.dataset.path === paths[0]) return moveSlot({ x }); // plik tylko na chwilę wyszedł poza pole
  closeSlot();
  setNear(null);
  root.classList.add("dropping");
  slot = el("div", "slot");
  slot.dataset.path = paths[0];
  slot.append(iconFor({ target: paths[0], name: paths[0].split("\\").at(-1) }));
  moveSlot({ x });
  void slot.offsetWidth;
  slot.classList.add("open");
}

function closeSlot() {
  root.classList.remove("dropping");
  if (!slot) return;
  const old = slot;
  slot = null;
  old.classList.remove("open");
  setTimeout(() => old.remove(), 200);
}

async function dropFiles({ paths, x }) {
  clearTimeout(leaveTimer);
  const index = dropIndex(x);
  root.classList.remove("dropping");
  try {
    // Te pozycje już tu były, więc zamiast dodawać, podskakują.
    const present = await invoke("add_paths", { paths, index });
    for (const target of present) if (pinned.has(target)) play(pinned.get(target), "launched");
  } catch (reason) {
    showProblem(String(reason));
  }
  closeSlot();
}

/* ---- ikony ---- */

/** Ikona przypiętego skrótu (`pin`) albo uruchomionego programu, który nie jest przypięty (`run`). */
function createNode(type, { name, target }) {
  const button = el("button", "app");
  button.dataset.kind = type;
  button.dataset.target = target;
  button.append(iconFor({ target, name }), el("span", "dot"));
  button.addEventListener("contextmenu", (event) => {
    event.stopPropagation();
    menu(button);
  });
  button.addEventListener("pointerenter", () => hover(button));
  button.addEventListener("pointerdown", (event) => {
    if (event.button !== 0) return;
    const icon = button.querySelector(".icon");
    drag = { node: button, icon, startX: event.clientX, startY: event.clientY, moved: false, leaving: false, x: event.clientX, y: event.clientY };
    // Capture na liście, nie na ikonie: przestawienie ikony w DOM odebrałoby jej capture.
    list.setPointerCapture(event.pointerId);
  });
  return button;
}

/** Ustawia to, co pokazuje ikona: nazwę i, w doku, program, który za nią stoi. */
function update(node, name, group) {
  node.dataset.name = name;
  node.ariaLabel = name;
  node.group = group;
  node.classList.toggle("running", Boolean(group));
  node.classList.toggle("active", Boolean(group?.active));
}

function hover(node) {
  if (node.group) invoke("hover_app", { target: node.group.target, area: areaOf(node) });
}

function menu(node) {
  const group = node.group;
  if (group) {
    const item = node.dataset.kind === "pin" ? node.dataset.target : null;
    return invoke("app_menu", { target: group.target, item });
  }
  invoke("show_menu", { target: node.dataset.target });
}

/** Prostokąt ikony na stronie; program ustawia nad nim podgląd okien. */
function areaOf(node) {
  const { x, y, width, height } = node.getBoundingClientRect();
  return { x, y, width, height };
}

/** Kliknięcie: uruchomiony program przełącza się, a nieuruchomiony otwiera tak jak dotąd. */
function activate(node) {
  if (node.group) return invoke("click_app", { target: node.group.target, area: areaOf(node) });
  return launch(node);
}

async function launch(node) {
  play(node, "launched");
  try {
    await invoke("launch", { target: node.dataset.target });
  } catch (reason) {
    showProblem(`Nie udało się otworzyć „${node.dataset.name}”: ${reason}`);
  }
}

function moveDragged(event) {
  if (event.buttons === 0) return endDrag(false);
  const { clientX: x, clientY: y } = event;
  if (!drag.moved && Math.hypot(x - drag.startX, y - drag.startY) < 8) return;
  const { node, icon } = drag;
  drag.x = x;
  drag.y = y;
  if (!drag.moved) {
    drag.moved = true;
    setNear(null);
    aim(null);
    node.classList.add("dragged");
  }

  const pinnedOne = node.dataset.kind === "pin";
  const leaving = pinnedOne && y < shelf.getBoundingClientRect().top - PULL;
  if (leaving !== drag.leaving) {
    drag.leaving = leaving;
    node.classList.toggle("leaving", leaving);
    if (leaving) showLabel("Puść, żeby zdjąć z półki", shelf);
    else label.classList.remove("shown");
  }
  if (pinnedOne && !leaving) {
    const over = pinNodes().find((other) => {
      const { left, right } = place(other);
      return other !== node && x > left && x < right;
    });
    if (over) {
      const forward = node.compareDocumentPosition(over) & Node.DOCUMENT_POSITION_FOLLOWING;
      glide(() => over[forward ? "after" : "before"](node));
    }
  }
  const home = node.getBoundingClientRect();
  const [dx, dy] = [x - home.left - home.width / 2, y - home.top - home.height / 2];
  icon.style.transform = `translate(${dx}px, ${dy}px) scale(1.12)`;
}

/** Uruchomiony program upuszczony przed ostatnim przypiętym skrótem (albo wyciągnięty w górę, gdy nic nie jest przypięte). */
function pinSpot(x, y) {
  const last = pinNodes().at(-1);
  return last ? x < place(last).right + 8 : y < shelf.getBoundingClientRect().top - PULL;
}

async function pinRun(node, x) {
  const { group } = node;
  node.classList.remove("dragged");
  node.querySelector(".icon").style.transform = "";
  const order = pinNodes().map((child) => child.dataset.target);
  order.splice(dropIndex(x), 0, group.target);
  try {
    await invoke("toggle_app", { item: { name: group.name, target: group.target } });
    await invoke("reorder", { targets: order });
  } catch (reason) {
    showProblem(String(reason));
  }
}

async function endDrag(released) {
  if (!drag) return;
  const { node, icon, moved, leaving, x, y } = drag;
  drag = null;
  if (!moved) {
    if (released) activate(node);
    return;
  }
  if (node.dataset.kind === "run") {
    if (released && pinSpot(x, y)) return pinRun(node, x);
    node.classList.remove("dragged");
    icon.style.transform = "";
    return arrange();
  }
  const from = icon.style.transform;
  label.classList.remove("shown");
  if (leaving && released) {
    // Ikona znika w miejscu puszczenia, dopiero potem usuwamy ją z listy.
    const puff = [{ transform: from, opacity: 0.75 }, { transform: `${from} scale(.2)`, opacity: 0 }];
    await icon.animate(puff, { duration: 180, easing: "ease-in", fill: "forwards" }).finished;
    const item = { target: node.dataset.target, name: node.dataset.name };
    invoke("toggle_app", { item }).catch(showProblem);
    return;
  }
  node.classList.remove("dragged", "leaving");
  icon.style.transform = "";
  icon.animate([{ transform: from }, { transform: "none" }], { duration: 220, easing: "cubic-bezier(.2, .8, .2, 1)" });
  const targets = pinNodes().map((child) => child.dataset.target);
  items = targets.map((target) => items.find((item) => item.target === target)).filter(Boolean); // zanim program potwierdzi nową kolejność
  arrange();
  invoke("reorder", { targets }).catch(showProblem);
}

/* ---- układ ---- */

/** Ikony przypięte, kreska, a po niej uruchomione programy, które nie są przypięte. */
function arrange(fresh = []) {
  const shown = docked ? looseGroups() : [];
  const kept = new Set(items.map((item) => item.target));
  for (const [target, node] of pinned) {
    if (kept.has(target)) continue;
    node.remove();
    pinned.delete(target);
  }
  const wanted = new Set(shown.map((group) => group.target));
  for (const [target, node] of running) {
    if (wanted.has(target)) continue;
    node.remove();
    running.delete(target);
  }

  glide(() => {
    // Nowa ikona zajmuje dokładnie to miejsce, które zrobiła dla niej luka.
    if (fresh.length && slot) {
      slot.remove();
      slot = null;
    }
    const pins = items.map((item) => {
      if (!pinned.has(item.target)) pinned.set(item.target, createNode("pin", item));
      const node = pinned.get(item.target);
      update(node, item.name, docked ? runningOf(item) : null);
      return node;
    });
    const runs = shown.map((group) => {
      if (!running.has(group.target)) running.set(group.target, createNode("run", { name: group.name, target: group.target }));
      const node = running.get(group.target);
      update(node, group.name, group);
      return node;
    });
    divider.hidden = !(pins.length && runs.length);
    const order = [...pins, divider, ...runs];
    let at = list.firstElementChild;
    for (const node of order) {
      while (at?.classList.contains("slot")) at = at.nextElementSibling; // miejsce na plik zostaje tam, gdzie jest
      if (at === node) at = at.nextElementSibling;
      else list.insertBefore(node, at);
    }
    root.classList.toggle("empty", !pins.length && !runs.length);
  });
  for (const { target } of fresh) play(pinned.get(target), "landed");
  if (fresh.length) {
    play(shelf, "caught");
    ripple(pinned.get(fresh[0].target));
  }
  fit();
  if (loaded) reportLayout();
}

/** W doku ikony nie zawijają się do drugiego rzędu, tylko się kurczą, aż wszystkie zmieszczą się na ekranie (najmniej 24 px). */
function fit() {
  list.style.maxWidth = docked ? "" : `${screen.availWidth - 320}px`;
  let icon = style?.dock.icon ?? 32;
  const count = pinned.size + running.size;
  if (docked && count) {
    const room = screen.availWidth - 2 * SIDE - 20 - 9; // 20: padding półki, 9: kreska z odstępami
    const fitting = Math.floor((room - 2 * (count - 1)) / count) - 14;
    icon = Math.max(24, Math.min(icon, fitting));
  }
  shelf.style.setProperty("--icon", `${icon}px`);
}

/** Rozmiar półki w spoczynku, bez powiększenia. */
function reportLayout() {
  invoke("set_layout", { width: shelf.offsetWidth - 2 * extra, height: shelf.offsetHeight });
}

function showItems(next) {
  const fresh = next.filter((item) => loaded && !pinned.has(item.target));
  const kept = new Set(next.map((item) => item.target));
  for (const target of pinned.keys()) if (!kept.has(target)) forgetIcon(target);
  items = next;
  loaded = true;
  arrange(fresh);
}

/* ---- zdarzenia ---- */

hint.addEventListener("click", () => invoke("open_popup", { name: "picker" }));
addEventListener("contextmenu", () => invoke("show_menu", { target: null }));
addEventListener("pointermove", (event) => {
  if (drag) return moveDragged(event);
  setNear(event.target.closest?.(".app") ?? null);
  aim(event.clientX - list.getBoundingClientRect().left);
});
addEventListener("pointerup", () => endDrag(true));
addEventListener("pointercancel", () => endDrag(false));
root.addEventListener("pointerleave", () => {
  setNear(null);
  aim(null);
});

await listen("dock", ({ payload }) => {
  root.dataset.mode = payload.mode;
  if (!payload.over) {
    setNear(null);
    aim(null);
  }
}, here);
invoke("dock_ready");
await listen("items", ({ payload }) => showItems(payload));
await listen("groups", ({ payload }) => {
  groups = payload ?? [];
  if (docked && !drag?.moved) arrange(); // w trakcie przeciągania ikony wróciłyby na stare miejsca; odświeży je `endDrag`
});
await listen("problem", ({ payload }) => showProblem(payload), here);
await onFiles({ enter: openSlot, over: moveSlot, leave: () => (leaveTimer = setTimeout(closeSlot, 140)), drop: dropFiles });
onLook(({ style: next, docked: on }) => {
  style = next;
  docked = on;
  shelf.style.setProperty("--zoom", next.dock.zoom);
  arrange();
});
/** Po zmianie układu ikony wyrastają od środka ku bokom. Okno doku rusza chwilę po pasku, stąd dodatkowe czekanie. */
onShift(() => {
  const nodes = apps();
  nodes.forEach((node, index) => node.style.setProperty("--late", `${Math.round(60 + Math.abs(index - (nodes.length - 1) / 2) * 28)}ms`));
}, 70);
showItems(await invoke("items"));
groups = (await invoke("groups").catch(() => [])) ?? [];
arrange();
