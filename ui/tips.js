// Własne podpowiedzi zamiast windowsowych. Strona pisze je dalej zwyczajnie, w `title`. Na czas najechania zdejmujemy
// go z elementu, żeby przeglądarka nie pokazała swojego dymka, i pokazujemy nasz. Przycisk z samą ikoną i bez `title`
// mówi to, co ma w `aria-label`. Pasek, półka i dok są za niskie na dymek, więc rysuje go dla nich osobne okno (src/tip.rs).

const { invoke } = window.__TAURI__.core;
const LOW = /^(panel-|bar(-|$))/.test(window.__TAURI_INTERNALS__.metadata.currentWindow.label);
const DWELL = 420;
const AGAIN = 90; // po jednej podpowiedzi następna przychodzi od razu
const FRESH = 500; // przez tyle po zniknięciu poprzedniej
const GAP = 7;
const EDGE = 5;

/** Element dymka; tak samo wygląda w oknie strony i w osobnym. */
export function bubble() {
  const node = document.createElement("div");
  node.className = "tipbox";
  node.ariaHidden = "true"; // czytnik ekranu ma już nazwę przycisku
  return node;
}

/** Pierwszy wiersz jest nazwą, a kolejne, jeśli są, szczegółami. */
export function fill(node, text) {
  const [name, ...more] = text.trim().split("\n");
  const first = document.createElement("b");
  first.textContent = name;
  node.replaceChildren(first, ...(more.length ? [`\n${more.join("\n")}`] : []));
}

let at = null; // element pod kursorem, o którym mówimy, i jego tekst
let text = "";
let named = false; // nazwa dla czytnika zastępuje zdjęty `title`
let point = { x: 0, y: 0 };
let wait = 0;
let open = false;
let closed = -FRESH;
let keyed = -1000;
let node = null;

/** Najbliższy element, który ma coś do powiedzenia. Pusty `title` znaczy: tu ma nie być nic. */
function speaker(from) {
  for (let one = from; one instanceof Element; one = one.parentElement) {
    if (one.hasAttribute("data-tip")) return null; // ma dymek z CSS
    if (one.hasAttribute("title")) return one;
    if (one.ariaLabel && one.matches("button, a, [role=button]") && !one.innerText.trim()) return one;
  }
  return null;
}

// Strona może zmienić podpowiedź w trakcie, na przykład na „Skopiowano”.
const watcher = new MutationObserver(() => {
  const next = at.getAttribute("title"), same = next === text;
  text = next ?? "";
  if (next) hush();
  if (same) return; // zegar i widgety wpisują to samo raz za razem
  if (!text.trim()) hide();
  else if (open) show();
});

/** Zdejmuje `title` tak, żeby obserwator nie wziął tego za zmianę strony. */
function hush() {
  if (!at.ariaLabel && !at.textContent.trim()) [at.ariaLabel, named] = [text, true];
  at.title = "";
  watcher.takeRecords();
}

function letGo() {
  if (!at) return;
  if (watcher.takeRecords().length) text = at.title; // zmiana z ostatniej chwili
  watcher.disconnect();
  if (named) at.ariaLabel = null;
  if (text && at.hasAttribute("title")) at.title = text;
  [at, text, named] = [null, "", false];
}

function aim(next) {
  if (next === at) return;
  hide();
  letGo();
  if (!next) return;
  at = next;
  text = at.getAttribute("title") ?? at.ariaLabel;
  if (at.hasAttribute("title")) {
    if (text) hush();
    watcher.observe(at, { attributes: true, attributeFilter: ["title"] });
  }
  if (text.trim()) wait = setTimeout(show, performance.now() - closed < FRESH ? AGAIN : DWELL);
}

/** Dymek stoi nad elementem, a gdy nie ma tam miejsca, pod nim. Przy dużym trzyma się kursora. */
function spot({ width, height }) {
  const card = document.body.getBoundingClientRect(), box = at.getBoundingClientRect();
  const [left, right] = [Math.max(card.left, 0) + EDGE, Math.min(card.right, innerWidth) - EDGE], [top, bottom] = [Math.max(card.top, 0) + EDGE, Math.min(card.bottom, innerHeight) - EDGE];
  const middle = box.width > 220 && point.x ? point.x : (box.left + box.right) / 2;
  const above = box.top - GAP - height, below = box.bottom + GAP;
  const y = above >= top ? above : below + height <= bottom ? below : point.y + 20 + height <= bottom ? point.y + 20 : Math.max(top, point.y - 12 - height);
  return [Math.max(left, Math.min(middle - width / 2, right - width)), y];
}

function show() {
  clearTimeout(wait);
  if (!at?.isConnected || !at.checkVisibility()) return hide();
  if (LOW) {
    const { x, y, width, height } = at.getBoundingClientRect();
    open = true;
    return invoke("tip_show", { text, area: { x, y, width, height } });
  }
  if (!node) {
    node = bubble();
    node.popover = "manual"; // nad oknami pytań i listami
    document.documentElement.append(node); // poza `body`, bo ono wjeżdża i obcina
  }
  fill(node, text);
  if (!open) node.showPopover();
  open = true;
  const [x, y] = spot(node.getBoundingClientRect());
  Object.assign(node.style, { left: `${Math.round(x)}px`, top: `${Math.round(y)}px` });
}

export function hide() {
  clearTimeout(wait);
  if (!open) return;
  [open, closed] = [false, performance.now()];
  if (LOW) invoke("tip_hide");
  else node.hidePopover();
}

const seen = { capture: true, passive: true };
addEventListener("pointerover", ({ target, pointerType, clientX: x, clientY: y }) => {
  if (pointerType === "touch") return; // palec nie najeżdża
  point = { x, y };
  aim(speaker(target));
}, seen);
addEventListener("pointermove", ({ clientX: x, clientY: y }) => (point = { x, y }), seen);
document.documentElement.addEventListener("pointerleave", () => aim(null));
addEventListener("pointerdown", hide, seen);
addEventListener("wheel", hide, seen);
addEventListener("blur", hide);
addEventListener("keydown", ({ key }) => {
  hide();
  if (key === "Tab" || key.startsWith("Arrow")) keyed = performance.now();
}, seen);
// Klawiaturą też można dojść do przycisku z samą ikoną.
if (!LOW) {
  addEventListener("focusin", ({ target }) => {
    if (performance.now() - keyed > 200) return;
    point = { x: 0, y: 0 };
    aim(speaker(target));
  });
  addEventListener("focusout", () => performance.now() - keyed < 200 && aim(null));
}
