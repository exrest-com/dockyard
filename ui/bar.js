import { el, forgetIcon, iconFor, invoke, label as windowName, listen, onFiles, onLook, onShift, stands, warms } from "./common.js";
import { trashIcon } from "./trash.js";
import { sideOf } from "./look.js";
import { t } from "./words.js";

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
let bin = { shown: false, full: false }; // Kosz: czy stoi na półce i czy coś w nim leży
let held = null; // pliki trzymane nad półką
let feeding = false; // trzymane nad samym Koszem
let extra = 0; // dodatkowy margines na obu końcach, bo powiększone ikony wychodzą poza listę
let side = "bottom"; // krawędź ekranu, przy której stoi półka

/* Kolejność ikon biegnie wzdłuż krawędzi: na dole w prawo, a z boku w dół. Nazwy tego, co się wtedy mierzy, są w `along`. */
const LYING = { cursor: "x", start: "left", end: "right", size: "width", from: "offsetLeft", long: "offsetWidth", rim: "clientLeft", pad: "paddingInline", screen: "availWidth", push: (px) => `${px}px 0` };
const UPRIGHT = { cursor: "y", start: "top", end: "bottom", size: "height", from: "offsetTop", long: "offsetHeight", rim: "clientTop", pad: "paddingBlock", screen: "availHeight", push: (px) => `0 ${px}px` };
let along = LYING;

/* W głąb ekranu, czyli w stronę od krawędzi: jak daleko od pudełka jest kursor, dokąd cofnąć go nad półkę i kierunek ruchu. */
const INWARD = {
  bottom: { far: (box, { y }) => box.top - y, onto: (box, { x, y }) => ({ x, y: Math.max(y, box.top) }), step: [0, -1] },
  left: { far: (box, { x }) => x - box.right, onto: (box, { x, y }) => ({ x: Math.min(x, box.right), y }), step: [1, 0] },
  right: { far: (box, { x }) => box.left - x, onto: (box, { x, y }) => ({ x: Math.max(x, box.left), y }), step: [-1, 0] },
};
let inward = INWARD.bottom;

const SIDE = 90; // margines okna na obu końcach półki (src/dock.rs)
const SMALLEST = { bottom: 24, left: 16, right: 16 }; // do tylu piksel maleje ikona, żeby dok się zmieścił; w pionie jest mniej miejsca
const PULL = 26; // o ile pikseli nad półkę trzeba wyciągnąć ikonę, żeby ją zdjąć
const SPREAD = 2; // od ilu odstępów ikon w bok powiększenie gaśnie
const CAP = 170; // najwięcej, o ile półka urośnie łącznie; po połowie z każdej strony mieści się w marginesie okna

/** Separator to pozycja na liście skrótów, tyle że bez programu (src/pins.rs). */
const isGap = ({ target }) => target.startsWith("dockyard:gap:");

const apps = () => [...list.querySelectorAll(".app")];
const pinNodes = () => [...list.querySelectorAll('[data-kind="pin"]')]; // razem z separatorami, bo liczą się w kolejności
const runNodes = () => [...list.querySelectorAll('.app[data-kind="run"]')];

/* ---- programy uruchomione i przypięte ---- */

const runningOf = (item) => groups.find((group) => stands(item, group)) ?? null;
const looseGroups = () => groups.filter((group) => !items.some((item) => stands(item, group)));

/* ---- podpis nad ikoną i komunikaty ---- */

function showLabel(text, anchor) {
  label.textContent = text;
  label.classList.add("shown");
  placeLabel(anchor);
}

/** Podpis stoi nad ikoną, a przy doku z boku obok niej; w doku ikona może być powiększona, więc liczymy od jej obecnego miejsca. */
function placeLabel(anchor) {
  const box = anchor.getBoundingClientRect();
  if (side !== "bottom") {
    const room = (side === "left" ? innerWidth - box.right : box.left) - 8;
    label.style.maxWidth = room < 300 ? `${Math.round(room)}px` : ""; // największe ikony zabierają podpisowi trochę miejsca
    const { offsetWidth: width, offsetHeight: height } = label;
    const left = Math.round(side === "left" ? box.right + 6 : box.left - 6 - width);
    label.style.left = `${left}px`;
    label.style.top = `${Math.round(Math.min(Math.max(box.top + (box.height - height) / 2, 2), innerHeight - height - 2))}px`;
    label.style.setProperty("--at-x", side === "left" ? `${-left}px` : `calc(100% + ${innerWidth - left - width}px)`);
    return;
  }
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

/** Kursor nad półką albo nic. Liczymy od początku listy, bo tam leżą ikony w spoczynku. */
function aim(point) {
  if (!docked && cursor === null) return;
  cursor = docked && point && !still.matches ? point[along.cursor] - list.getBoundingClientRect()[along.start] : null;
  if (!frame) frame = requestAnimationFrame(tick);
}

/** Każda klatka: ikony dążą do swojego powiększenia, a sąsiednie odsuwają się, żeby się nie nakładały. */
function tick() {
  frame = 0;
  const row = apps();
  const zoom = style?.dock.zoom ?? 1;
  // Pozycje w spoczynku: przesunięcia transformacjami nie zmieniają offsetLeft, a margines półki przesuwa wszystko razem.
  const { from, long, push: moved } = along;
  const rest = row.map((node) => ({ start: node[from] - list[from], size: node[long] }));
  const goal = rest.map(({ start, size }) => {
    if (cursor === null) return 1;
    const distance = Math.abs(start + size / 2 - cursor) / (size + 2);
    return 1 + ((zoom - 1) * (1 + Math.cos((Math.PI * Math.min(distance, SPREAD)) / SPREAD))) / 2;
  });
  const wanted = goal.reduce((sum, size, i) => sum + rest[i].size * (size - 1), 0);
  if (wanted > CAP) goal.forEach((size, i) => (goal[i] = 1 + ((size - 1) * CAP) / wanted));

  let moving = false;
  row.forEach((node, i) => {
    const now = node.size ?? 1;
    let next = now + (goal[i] - now) * 0.35;
    if (Math.abs(goal[i] - next) < 0.002) next = goal[i];
    moving ||= next !== goal[i];
    node.size = next;
  });

  const grown = row.reduce((sum, node, i) => sum + rest[i].size * (node.size - 1), 0);
  let at = row.length ? rest[0].start - grown / 2 : 0; // początek widocznego rzędu
  let before = 0; // długość poprzedniej ikony po powiększeniu
  const pushed = new Map(); // o ile odsuwa się to, co stoi tuż przed ikoną
  row.forEach((node, i) => {
    const size = rest[i].size * node.size;
    if (i) {
      const end = at + before; // koniec poprzedniej ikony po powiększeniu
      at = end + rest[i].start - (rest[i - 1].start + rest[i - 1].size);
    }
    pushed.set(node, at - rest[i].start);
    const shift = at + size / 2 - (rest[i].start + rest[i].size / 2);
    node.style.translate = shift ? moved(shift) : "";
    node.style.scale = node.size === 1 ? "" : `${node.size}`;
    before = size;
  });
  // Odstępy między ikonami nie rosną, więc kreska jedzie razem z tym, w którym stoi. Za ostatnią ikoną idzie jej koniec.
  let push = row.length ? at + before - (rest.at(-1).start + rest.at(-1).size) : 0;
  for (const node of [...list.children].reverse()) {
    if (pushed.has(node)) push = pushed.get(node);
    else if (node.matches(".line, .gap")) node.style.translate = push ? moved(push) : "";
  }

  const pad = grown / 2;
  if (Math.abs(pad - extra) > 0.01) {
    extra = pad;
    shelf.style[along.pad] = pad ? `${5 + pad}px` : "";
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
const spot = (node) => (docked ? { left: node.offsetLeft - list.offsetLeft, top: node.offsetTop - list.offsetTop } : node.getBoundingClientRect());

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
  const [x, y] = inward.step;
  const start = row.indexOf(from);
  row.forEach((node, index) => {
    const far = Math.abs(index - start);
    if (!far || far > 5) return;
    node.animate([{ transform: "none" }, { transform: `translate(${(9 * x) / far}px, ${(9 * y) / far}px)` }, { transform: "none" }],
      { duration: 320, delay: 230 + far * 45, easing: "ease-out" });
  });
}

/* ---- pliki przeciągane z pulpitu ---- */

/** Położenie ikony wzdłuż półki w układzie. Pomija trwające animacje, przez które ikony zamieniałyby się w kółko. */
function place(node) {
  const box = shelf.getBoundingClientRect();
  const { start, size, from, long, rim } = along;
  const scale = box[size] / shelf[long] || 1; // uniesiona półka jest trochę większa
  const first = box[start] + (shelf[rim] + node[from]) * scale;
  return { start: first, end: first + node[long] * scale, middle: first + (node[long] * scale) / 2 };
}

/** Czy kursor jest nad Koszem. Okno, które łapie pliki, sięga wysoko nad półkę i zasłania cudze okna, a tam nikt nie celuje w Kosz.
 *  Gdy kursor już nad nim jest (`already`), granica na końcu półki się odsuwa: luka na ikonę się zamyka i Kosz
 *  cofa się o połowę jej długości, a bez tego wracałby i uciekał w kółko. */
function overBin(point, already) {
  if (!bin.shown) return false;
  const { start, end } = place(trash);
  const [glass, own] = [shelf, trash].map((node) => node.getBoundingClientRect());
  if (Math.min(inward.far(glass, point), inward.far(own, point)) > (already ? 14 : 4)) return false;
  const y = point.y;
  if (!docked && y > glass.bottom + 8) return false; // pod półką leży pasek, a pod dokiem jest już tylko krawędź ekranu
  // Długa półka ma kilka rzędów, a Kosz stoi w ostatnim.
  if (!docked && list.offsetHeight > 2 * trash.offsetHeight && y < own.top - 2) return false;
  const at = point[along.cursor];
  return at >= start - 2 && at <= end + (already ? trash[along.long] / 2 + 14 : 6);
}

/** Trzymane pliki trafią albo do Kosza, albo w lukę między ikonami. */
function hold({ paths, x, y }) {
  clearTimeout(leaveTimer);
  held = paths ?? held;
  if (!held) return;
  feed(overBin({ x, y }, feeding));
  if (feeding) shutSlot(); // uniesiona półka zostaje uniesiona, żeby Kosz nie uciekał spod kursora
  else openSlot(held, { x, y });
}

function feed(on) {
  if (feeding === on) return;
  feeding = on;
  trash.classList.toggle("taking", on);
  if (!on) return label.classList.contains("problem") || label.classList.remove("shown");
  setNear(null);
  clearTimeout(problemTimer);
  label.classList.remove("problem");
  showLabel(t("Przenieś do Kosza", "Move to Recycle Bin"), trash);
}

/** Pliki zabrano znad półki. */
function letGo() {
  held = null;
  feed(false);
  closeSlot();
}

/** Pozycja wśród przypiętych skrótów, na którą wskazuje kursor. */
function dropIndex(point) {
  const nodes = pinNodes();
  const index = nodes.findIndex((node) => point[along.cursor] < place(node).middle);
  return index < 0 ? nodes.length : index;
}

function moveSlot(point) {
  if (!slot) return;
  const next = pinNodes()[dropIndex(point)] ?? divider;
  if (slot.nextElementSibling === next && slot.isConnected) return;
  glide(() => list.insertBefore(slot, next));
}

function openSlot(paths, point) {
  if (slot?.dataset.path === paths[0]) return moveSlot(point); // plik tylko na chwilę wyszedł poza pole
  closeSlot();
  setNear(null);
  root.classList.add("dropping");
  if (root.classList.contains("empty") && bin.shown) return; // obok Kosza stoi podpowiedź i to ona czeka na plik
  slot = el("div", "slot");
  slot.dataset.path = paths[0];
  slot.append(iconFor({ target: paths[0], name: paths[0].split("\\").at(-1) }));
  moveSlot(point);
  void slot.offsetWidth;
  // Luka otwiera się dopiero w następnej klatce. Po przeciąganiu z naszego okna zdarzenia przychodzą wszystkie naraz,
  // a człowiek celował w Kosz tam, gdzie stał przed jej otwarciem.
  const fresh = slot;
  requestAnimationFrame(() => slot === fresh && fresh.classList.add("open"));
}

function closeSlot() {
  root.classList.remove("dropping");
  shutSlot();
}

function shutSlot() {
  if (!slot) return;
  const old = slot;
  slot = null;
  old.classList.remove("open");
  setTimeout(() => old.remove(), 200);
}

async function dropFiles({ paths, x, y }) {
  clearTimeout(leaveTimer);
  const eaten = overBin({ x, y }, feeding);
  held = null;
  feed(false);
  if (eaten) return throwAway(paths);
  const index = dropIndex({ x, y });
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

/* ---- Kosz ---- */

const edge = el("div", "line"); // kreska przed Koszem
const trash = el("button", "app", { ariaLabel: t("Kosz", "Recycle Bin"), title: "" });
trash.dataset.kind = "trash";
trash.dataset.target = "shell:RecycleBinFolder";
trash.dataset.name = t("Kosz", "Recycle Bin");
trash.append(trashIcon());
trash.addEventListener("click", () => launch(trash));
trash.addEventListener("contextmenu", (event) => {
  event.stopPropagation();
  invoke("trash_menu");
});

function showBin(next) {
  const moves = next.shown !== bin.shown;
  bin = next;
  trash.querySelector(".trash").classList.toggle("full", bin.full);
  if (moves && loaded) arrange();
}

/** Przenosi pliki do Kosza. Czego nie da się tam włożyć, zostaje na miejscu, a półka mówi dlaczego. */
async function throwAway(paths) {
  closeSlot();
  play(trash, "fed");
  try {
    const { undo, stopped, skipped } = await invoke("trash_take", { paths });
    if (stopped && undo) showProblem(skipped ? undo : t(`${undo}. Reszta została pominięta.`, `${undo}. The rest was skipped.`)); // gdy zdanie już mówi, co zostało, nic nie dopisujemy
  } catch (reason) {
    showProblem(String(reason));
  }
}

/* ---- ikony ---- */

/** Ikona przypiętego skrótu (`pin`) albo uruchomionego programu, który nie jest przypięty (`run`). */
function createNode(type, { name, target }) {
  const button = el("button", "app", { title: "" }); // półka i dok mają własny podpis, więc bez dymka z tips.js
  button.dataset.kind = type;
  button.dataset.target = target;
  button.append(iconFor({ target, name }), el("span", "dot"));
  button.addEventListener("contextmenu", (event) => {
    event.stopPropagation();
    menu(button);
  });
  button.addEventListener("pointerenter", () => hover(button));
  if (target === "dockyard:files") warms(button, "files", 90); // duże okno, więc dopiero gdy kursor się zatrzyma
  button.addEventListener("pointerdown", (event) => {
    if (event.button === 0) grab(event, button, button.querySelector(".icon"));
  });
  return button;
}

function grab(event, node, icon) {
  drag = { node, icon, startX: event.clientX, startY: event.clientY, moved: false, leaving: false, x: event.clientX, y: event.clientY };
  // Capture na liście, nie na ikonie: przestawienie ikony w DOM odebrałoby jej capture.
  list.setPointerCapture(event.pointerId);
}

/** Separator: cienka kreska, ale łapie się ją też tuż obok. Nie rośnie i nie ma podpisu. */
function createGap({ target, name }) {
  const node = el("div", "gap", { role: "separator" });
  const line = el("span", "line");
  Object.assign(node.dataset, { kind: "pin", target, name });
  node.append(line);
  node.addEventListener("contextmenu", (event) => {
    event.stopPropagation();
    invoke("show_menu", { target });
  });
  node.addEventListener("pointerdown", (event) => event.button === 0 && grab(event, node, line));
  if (loaded) play(node, "landed");
  return node;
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
    showProblem(t(`Nie udało się otworzyć „${node.dataset.name}”: ${reason}`, `Could not open “${node.dataset.name}”: ${reason}`));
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
  const gap = node.matches(".gap");
  const glass = shelf.getBoundingClientRect();
  const pulled = inward.far(glass, { x, y }) > PULL;
  const binned = pinnedOne && !pulled && overBin(inward.onto(glass, { x, y }), drag.leaving);
  const leaving = pinnedOne && (binned || pulled);
  trash.classList.toggle("taking", binned);
  if (leaving !== drag.leaving) {
    drag.leaving = leaving;
    node.classList.toggle("leaving", leaving);
    if (leaving) showLabel(gap ? t("Puść, żeby usunąć separator", "Release to remove the separator") : t("Puść, żeby zdjąć z półki", "Release to take it off the shelf"), shelf);
    else label.classList.remove("shown");
  }
  if (pinnedOne && !leaving) {
    const over = pinNodes().find((other) => {
      const { start, end, middle } = place(other);
      const at = event[along.cursor];
      if (other === node || at <= start || at >= end) return false;
      if (!gap) return true;
      // Wąska kreska po zamianie z ikoną dalej jest nad nią, więc zamienia się dopiero za jej środkiem.
      return node.compareDocumentPosition(other) & Node.DOCUMENT_POSITION_FOLLOWING ? at > middle : at < middle;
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

/** Uruchomiony program upuszczony przed ostatnim przypiętym skrótem (albo wyciągnięty z półki, gdy nic nie jest przypięte). */
function pinSpot(point) {
  const last = pinNodes().at(-1);
  return last ? point[along.cursor] < place(last).end + 8 : inward.far(shelf.getBoundingClientRect(), point) > PULL;
}

async function pinRun(node, point) {
  const { group } = node;
  node.classList.remove("dragged");
  node.querySelector(".icon").style.transform = "";
  const order = pinNodes().map((child) => child.dataset.target);
  order.splice(dropIndex(point), 0, group.target);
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
  trash.classList.remove("taking");
  if (!moved) {
    if (released && !node.matches(".gap")) activate(node);
    return;
  }
  if (node.dataset.kind === "run") {
    if (released && pinSpot({ x, y })) return pinRun(node, { x, y });
    node.classList.remove("dragged");
    icon.style.transform = "";
    return arrange();
  }
  const from = icon.style.transform;
  label.classList.remove("shown");
  if (leaving && released) {
    // Ikona znika w miejscu puszczenia, dopiero potem usuwamy ją z listy.
    const puff = [{ transform: from, opacity: 0.75 }, { transform: `${from} scale(.2)`, opacity: 0 }];
    const gone = icon.animate(puff, { duration: 180, easing: "ease-in", fill: "forwards" });
    await gone.finished;
    const item = { target: node.dataset.target, name: node.dataset.name };
    invoke("toggle_app", { item }).catch((problem) => {
      showProblem(problem);
      gone.cancel(); // została na liście, więc wraca na miejsce
      node.classList.remove("dragged", "leaving");
      icon.style.transform = "";
      arrange();
    });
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

/** Ikony przypięte, kreska, a po niej uruchomione programy, które nie są przypięte. Na końcu, za swoją kreską, Kosz. */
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
      if (!pinned.has(item.target)) pinned.set(item.target, isGap(item) ? createGap(item) : createNode("pin", item));
      const node = pinned.get(item.target);
      if (!isGap(item)) update(node, item.name, docked ? runningOf(item) : null);
      return node;
    });
    const runs = shown.map((group) => {
      if (!running.has(group.target)) running.set(group.target, createNode("run", { name: group.name, target: group.target }));
      const node = running.get(group.target);
      update(node, group.name, group);
      return node;
    });
    divider.hidden = !(pins.length && runs.length);
    const order = [...pins, divider, ...runs, ...(bin.shown ? [edge, trash] : [])];
    if (!bin.shown) for (const node of [edge, trash]) node.remove();
    let at = list.firstElementChild;
    for (const node of order) {
      while (at?.classList.contains("slot")) at = at.nextElementSibling; // miejsce na plik zostaje tam, gdzie jest
      if (at === node) at = at.nextElementSibling;
      else list.insertBefore(node, at);
    }
    root.classList.toggle("empty", items.every(isGap) && !runs.length);
    root.classList.toggle("binned", bin.shown);
  });
  for (const { target } of fresh) play(pinned.get(target), "landed");
  if (fresh.length) {
    play(shelf, "caught");
    ripple(pinned.get(fresh[0].target));
  }
  fit();
  if (loaded) reportLayout();
}

/** W doku ikony nie zawijają się do drugiego rzędu, tylko się kurczą, aż wszystkie zmieszczą się na ekranie, ale do pewnej granicy. */
function fit() {
  list.style.maxWidth = docked ? "" : `${screen.availWidth - 320}px`;
  let icon = style?.dock.icon ?? 32;
  const gaps = items.filter(isGap).length;
  const count = pinned.size - gaps + running.size + bin.shown;
  if (docked && count) {
    const lines = 9 + 11 * (gaps + bin.shown); // kreska z marginesami, a przy kolejnych także odstęp od sąsiada
    const room = screen[along.screen] - 2 * SIDE - 20 - lines; // 20: padding półki
    const fitting = Math.floor((room - 2 * (count - 1)) / count) - 14;
    icon = Math.max(SMALLEST[side], Math.min(icon, fitting));
  }
  shelf.style.setProperty("--icon", `${icon}px`);
}

/** Rozmiar półki w spoczynku, bez powiększenia. */
function reportLayout() {
  const size = { width: shelf.offsetWidth, height: shelf.offsetHeight };
  size[along.size] -= 2 * extra;
  invoke("set_layout", size);
}

/* Po zmianie wielkości ikony rosną przez chwilę, więc to, co zgłosiło `arrange`, było jeszcze w drodze. */
list.addEventListener("transitionend", ({ target, propertyName }) => {
  if (propertyName === along.size && target === apps().at(-1) && !drag) reportLayout();
});

/** Półka staje przy innej krawędzi. To, co ustawiono wzdłuż poprzedniej, znika bez śladu. */
function stand(at) {
  if (at === side) return;
  cancelAnimationFrame(frame);
  [cursor, frame, extra] = [null, 0, 0];
  shelf.style[along.pad] = "";
  label.classList.remove("shown", "problem");
  label.removeAttribute("style");
  for (const node of list.children) {
    node.style.translate = node.style.scale = "";
    delete node.size;
  }
  side = at;
  along = at === "bottom" ? LYING : UPRIGHT;
  inward = INWARD[at];
}

function showItems(next) {
  const fresh = next.filter((item) => loaded && !pinned.has(item.target) && !isGap(item));
  const kept = new Set(next.map((item) => item.target));
  for (const target of pinned.keys()) if (!kept.has(target)) forgetIcon(target);
  items = next;
  loaded = true;
  arrange(fresh);
}

/* ---- zdarzenia ---- */

hint.addEventListener("click", () => invoke("open_popup", { name: "picker" }));
warms(hint, "picker");
addEventListener("contextmenu", () => invoke("show_menu", { target: null }));
addEventListener("pointermove", (event) => {
  if (drag) return moveDragged(event);
  setNear(event.target.closest?.(".app") ?? null);
  aim(event);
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
/** To, od czego zależy dok. Tytuły okien zmieniają się nieraz co chwilę, a ikony od nich nie. */
const shapeOf = (all) => JSON.stringify(all.map(({ target, name, active }) => [target, name, active]));

await listen("groups", ({ payload }) => {
  const before = shapeOf(groups);
  groups = payload ?? [];
  if (docked && !drag?.moved && shapeOf(groups) !== before) arrange(); // w trakcie przeciągania ikony wróciłyby na stare miejsca; odświeży je `endDrag`
});
await listen("files-progress", ({ payload }) => {
  const root = document.documentElement;
  root.classList.toggle("copying", payload !== null);
  root.style.setProperty("--copied", (payload ?? 0) / 100);
}, here);
await listen("problem", ({ payload }) => showProblem(payload), here);
await listen("trash", ({ payload }) => showBin(payload), here);
await onFiles({ enter: hold, over: hold, leave: () => (leaveTimer = setTimeout(letGo, 140)), drop: dropFiles });
onLook((look) => {
  const { style: next, docked: on } = look;
  style = next;
  docked = on;
  stand(sideOf(look) ?? "bottom");
  shelf.style.setProperty("--zoom", next.dock.zoom);
  arrange();
});
/** Po zmianie układu ikony wyrastają od środka ku bokom. Okno doku rusza chwilę po pasku, stąd dodatkowe czekanie. */
onShift(() => {
  const nodes = apps();
  nodes.forEach((node, index) => node.style.setProperty("--late", `${Math.round(60 + Math.abs(index - (nodes.length - 1) / 2) * 28)}ms`));
  fit(); // dok oddał miejsce przy jednej krawędzi i zajął przy innej, więc może się zmieścić inaczej
  if (loaded) reportLayout();
}, 70);
showBin((await invoke("trash_state").catch(() => null)) ?? bin);
showItems(await invoke("items"));
groups = (await invoke("groups").catch(() => [])) ?? [];
arrange();
