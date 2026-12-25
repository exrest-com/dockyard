import { el, forgetIcon, iconFor, invoke, listen, onFiles, reconcile } from "./common.js";

const root = document.documentElement;
const shelf = document.getElementById("shelf");
const list = document.getElementById("items");
const hint = document.getElementById("hint");
const label = document.getElementById("label");
const nodes = new Map();
let near = null; // element pod kursorem
let drag = null; // { node, icon, startX, startY, moved, leaving }
let problemTimer = 0;
let loaded = false; // pierwsze wczytanie listy odbywa się bez animacji

/* ---- podpis nad ikoną i komunikaty ---- */

function showLabel(text, anchor) {
  label.textContent = text;
  label.classList.add("shown");
  const box = anchor.getBoundingClientRect();
  const half = label.offsetWidth / 2;
  const center = Math.min(Math.max(box.left + box.width / 2, half + 2), innerWidth - half - 2);
  label.style.left = `${Math.round(center - half)}px`;
  label.style.bottom = `${Math.round(innerHeight - shelf.getBoundingClientRect().top + 6)}px`;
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

/* ---- ruch ---- */

/** Uruchamia animację CSS od nowa i sprząta po niej klasę. */
function play(node, name) {
  node.classList.remove(name);
  void node.offsetWidth;
  node.classList.add(name);
  setTimeout(() => node.classList.remove(name), 900);
}

/** Zmienia układ ikon tak, żeby przesunęły się płynnie, zamiast przeskoczyć (technika FLIP). */
function glide(change) {
  const before = new Map([...list.children].map((node) => [node, node.getBoundingClientRect()]));
  change();
  if (matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  for (const node of list.children) {
    const old = before.get(node);
    if (!old || node === drag?.node) continue; // przeciągana ikona idzie za kursorem
    const now = node.getBoundingClientRect();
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

let slot = null; // miejsce na upuszczany plik
let leaveTimer = 0; // odliczanie do zamknięcia tego miejsca

const apps = () => [...list.querySelectorAll(".app")];

/** Położenie ikony w układzie. Pomija trwające animacje, przez które ikony zamieniałyby się w kółko. */
function place(node) {
  const left = shelf.getBoundingClientRect().left + shelf.clientLeft + node.offsetLeft;
  return { left, right: left + node.offsetWidth, middle: left + node.offsetWidth / 2 };
}

/** Pozycja na półce, na którą wskazuje kursor. */
function dropIndex(x) {
  const index = apps().findIndex((node) => x < place(node).middle);
  return index < 0 ? apps().length : index;
}

function moveSlot({ x }) {
  if (!slot) return;
  const next = apps()[dropIndex(x)] ?? null;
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
    for (const target of present) if (nodes.has(target)) play(nodes.get(target), "launched");
  } catch (reason) {
    showProblem(String(reason));
  }
  closeSlot();
}

/* ---- ikony ---- */

function createItem(item) {
  const button = el("button", "app");
  button.dataset.target = item.target;
  button.append(iconFor(item));
  button.addEventListener("contextmenu", (event) => {
    event.stopPropagation();
    invoke("show_menu", { target: item.target });
  });
  button.addEventListener("pointerdown", (event) => {
    if (event.button !== 0) return;
    const icon = button.querySelector(".icon");
    drag = { node: button, icon, startX: event.clientX, startY: event.clientY, moved: false, leaving: false };
    // Capture na liście, nie na ikonie: przestawienie ikony w DOM odebrałoby jej capture.
    list.setPointerCapture(event.pointerId);
  });
  return button;
}

async function launch(node) {
  play(node, "launched");
  try {
    await invoke("launch", { target: node.dataset.target });
  } catch (reason) {
    showProblem(`Nie udało się otworzyć „${node.dataset.name}”: ${reason}`);
  }
}

const PULL = 26; // o ile pikseli nad półkę trzeba wyciągnąć ikonę, żeby ją zdjąć

function moveDragged(event) {
  if (event.buttons === 0) return endDrag(false);
  const { clientX: x, clientY: y } = event;
  if (!drag.moved && Math.hypot(x - drag.startX, y - drag.startY) < 8) return;
  const { node, icon } = drag;
  if (!drag.moved) {
    drag.moved = true;
    setNear(null);
    node.classList.add("dragged");
  }

  const leaving = y < shelf.getBoundingClientRect().top - PULL;
  if (leaving !== drag.leaving) {
    drag.leaving = leaving;
    node.classList.toggle("leaving", leaving);
    if (leaving) showLabel("Puść, żeby zdjąć z półki", shelf);
    else label.classList.remove("shown");
  }
  if (!leaving) {
    const over = apps().find((other) => {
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

async function endDrag(released) {
  if (!drag) return;
  const { node, icon, moved, leaving } = drag;
  drag = null;
  if (!moved) {
    if (released) launch(node);
    return;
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
  const targets = apps().map((child) => child.dataset.target);
  invoke("reorder", { targets }).catch(showProblem);
}

function showItems(items) {
  root.classList.toggle("empty", items.length === 0);
  const fresh = items.filter((item) => loaded && !nodes.has(item.target));
  const kept = new Set(items.map((item) => item.target));
  for (const target of nodes.keys()) if (!kept.has(target)) forgetIcon(target);
  glide(() => {
    // Nowa ikona zajmuje dokładnie to miejsce, które zrobiła dla niej luka.
    if (fresh.length && slot) {
      slot.remove();
      slot = null;
    }
    reconcile(list, nodes, items, createItem, (node, { name }) => {
      node.dataset.name = name;
      node.ariaLabel = name;
    });
  });
  for (const { target } of fresh) play(nodes.get(target), "landed");
  if (fresh.length) {
    play(shelf, "caught");
    ripple(nodes.get(fresh[0].target));
  }
  loaded = true;
  // Przy bardzo wielu skrótach półka zawija się do drugiego rzędu.
  list.style.maxWidth = `${screen.availWidth - 320}px`;
  invoke("set_layout", { width: shelf.offsetWidth, height: shelf.offsetHeight });
}

/* ---- zdarzenia ---- */

hint.addEventListener("click", () => invoke("open_popup", { name: "picker" }));
addEventListener("contextmenu", () => invoke("show_menu", { target: null }));
addEventListener("pointermove", (event) => {
  if (drag) moveDragged(event);
  else setNear(event.target.closest?.(".app") ?? null);
});
addEventListener("pointerup", () => endDrag(true));
addEventListener("pointercancel", () => endDrag(false));
root.addEventListener("pointerleave", () => setNear(null));

await listen("dock", ({ payload }) => {
  root.dataset.mode = payload.mode;
  if (!payload.over) setNear(null);
});
invoke("dock_ready");
await listen("items", ({ payload }) => showItems(payload));
await listen("problem", ({ payload }) => showProblem(payload));
await onFiles({ enter: openSlot, over: moveSlot, leave: () => (leaveTimer = setTimeout(closeSlot, 140)), drop: dropFiles });
showItems(await invoke("items"));
