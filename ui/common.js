import { ask, forget, grow, grown, listening, shrink } from "./grow.js";
import { onLook, onShift } from "./look.js";
import "./words.js"; // tłumaczy napisy z HTML, zanim strona ruszy
import { hide as hideTip } from "./tips.js";

export { onLook, onShift };
export const { invoke } = window.__TAURI__.core;
export const { listen } = window.__TAURI__.event;

/** Które to okno: „bar”, „panel-0”, „start”… */
export const { label } = window.__TAURI_INTERNALS__.metadata.currentWindow;

/** Czy skrót z półki stoi za tym otwartym programem. `\*\` w adresie to dowolny folder z numerem wersji (src/pins.rs). */
export function stands(item, group) {
  const target = group.target.toLowerCase();
  return [item.target.toLowerCase(), ...(item.also ?? [])].some((address) => {
    const [folder, file] = address.split("\\*\\");
    if (!file) return address === target;
    if (!target.startsWith(`${folder}\\`) || !target.endsWith(`\\${file}`)) return false;
    const between = target.slice(folder.length + 1, -file.length - 1);
    return !between.includes("\\") && /\d\.\d/.test(between);
  });
}

/** Tylko zdarzenia tego okna; bez tego każde okno słyszałoby pliki upuszczane na inne. */
const here = { target: { kind: "AnyLabel", label } };

/** Pliki przeciągane nad oknem: `{ enter, over, leave, drop }`, każde dostaje `{ paths, x, y }`. */
export async function onFiles(handlers) {
  for (const [name, handler] of Object.entries(handlers)) {
    await listen(`files-${name}`, ({ payload }) => handler(payload), here);
  }
}

/** Okienka wyjeżdżają od strony paska, także gdy stoi u góry. */
const away = (px) => `${document.documentElement.dataset.edge === "top" ? -px : px}px`;

/** Okienko powstaje, gdy kursor wejdzie na jego przycisk, i zwykle jest gotowe przed kliknięciem (src/spare.rs). */
export function warms(button, name, dwell = 40) {
  let wait = 0;
  const now = () => invoke("warm_popup", { name });
  button.addEventListener("pointerenter", () => (wait = setTimeout(now, dwell))); // przelot nad paskiem to jeszcze nie zamiar
  button.addEventListener("pointerleave", () => clearTimeout(wait));
  button.addEventListener("pointerdown", now);
}

/** Okienko właśnie się otwiera: `handler("start" | "search" | …)`. Strona żyje dalej po zamknięciu.
 *  `from` i `to` to ruch przy wejściu i zejściu; bez nich okienko wyjeżdża od strony paska. */
export async function onOpen(handler, { from = () => `translateY(${away(14)}) scale(.98)`, to = () => `translateY(${away(8)})` } = {}) {
  // Żywe tło wczytuje się tylko wtedy, gdy styl je ma (life.js).
  let life = null;
  let lit = false;
  onLook(({ style }) => {
    if (!life && style.life && style.life !== "none" && document.body.classList.contains("glass")) {
      life = import("./life.js").then(({ backdrop }) => {
        const show = backdrop();
        show(lit);
        return show;
      });
    }
  });
  const light = (on) => {
    lit = on;
    life?.then((show) => show(on));
  };
  // Przeglądarka nie wie, że okno schowano, i animowałaby je dalej, więc usypiamy ruch sami.
  const sleep = (on) => document.documentElement.classList.toggle("asleep", on);
  sleep(true);
  let screenKey = "";
  const open = (popup) => {
    const key = [screen.availLeft, screen.availTop, screen.width, screen.height].join();
    if (screenKey && screenKey !== key) paintGlass(); // inny monitor, więc inna tapeta
    screenKey = key;
    sleep(false);
    light(true);
    // Okienko staje przy swoim przycisku, więc tapeta za szkłem przesuwa się razem z nim. 8 px to zapas z popup.css.
    invoke("popup_corner").then((corner) => {
      document.body.style.setProperty("--at-x", `${-(corner?.[0] ?? 0) - 8}px`);
    });
    handler(popup);
    if (grown()) return grow();
    forget();
    document.body.animate(
      [{ opacity: 0, transform: from() }, { opacity: 1, transform: "none" }],
      { duration: 190, easing: "cubic-bezier(.2, .8, .2, 1)", fill: "both" },
    );
  };
  // Znika przed schowaniem okna. Inaczej następne otwarcie zaczęłoby od mignięcia starą treścią.
  let told = ""; // ostatnie zdarzenie, które tu dotarło
  await listen("close", () => {
    told = "close";
    hideTip();
    if (grown()) shrink();
    else document.body.animate([{ opacity: 0, transform: to() }], { duration: 90, fill: "forwards" });
    sleep(true);
    light(false);
    dispatchEvent(new Event("popup-close"));
  }, here);
  await listening;
  await listen("open", ({ payload }) => {
    told = "open";
    open(payload);
  }, here);
  if (told === "close") told = ""; // było przed pytaniem, a odpowiedź i tak będzie nowsza
  const current = await invoke("current_popup"); // otwarte, zanim strona zdążyła się wczytać
  if (current !== label || told) return;
  await ask();
  if (!told) open(current);
}

const icons = new Map(); // target → Promise<string | null>
const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/** Nieudanej próby nie zapamiętujemy na zawsze, bo ikona zostałaby pusta aż do restartu. */
async function loadIcon(target) {
  for (const wait of [0, 700, 3000]) {
    await pause(wait);
    try {
      return await invoke("icon", { target });
    } catch {}
  }
  icons.delete(target);
  return null;
}

function iconUri(target) {
  if (!icons.has(target)) icons.set(target, loadIcon(target));
  return icons.get(target);
}

/** Pod tą samą ścieżką może się później pojawić inny skrót. */
export const forgetIcon = (target) => icons.delete(target);

export function el(tag, className, props = {}) {
  return Object.assign(document.createElement(tag), { className, ...props });
}

export function iconFor({ target, name }) {
  const box = el("span", "icon");
  // Dopóki nie ma obrazka, zastępuje go litera, żeby miejsce nigdy nie było puste.
  const letter = setTimeout(() => {
    box.classList.add("letter");
    box.textContent = name.trim().charAt(0).toUpperCase();
  }, 250);
  iconUri(target).then((uri) => {
    if (!uri) return;
    clearTimeout(letter);
    box.classList.remove("letter");
    box.replaceChildren(el("img", "", { src: uri, alt: "", draggable: false }));
  });
  return box;
}

/** Uzgadnia dzieci kontenera z listą, zachowując istniejące węzły (kliknięcie w trakcie zmiany nie ginie). */
export function reconcile(container, nodes, list, create, update) {
  const wanted = new Set(list.map((entry) => entry.target));
  for (const [target, node] of nodes) {
    if (!wanted.has(target)) {
      node.remove();
      nodes.delete(target);
    }
  }
  list.forEach((entry, index) => {
    let node = nodes.get(entry.target);
    if (!node) nodes.set(entry.target, (node = create(entry)));
    update(node, entry);
    if (container.children[index] !== node) container.insertBefore(node, container.children[index] ?? null);
  });
}

let paints = 0;

/** Rozmywa tapetę monitora, na którym stoi okno, i podaje ją arkuszom stylów jako --wall.
 *  Przeglądarka dowiaduje się o zmianie monitora z opóźnieniem, więc `size` może podać jego rozmiar za nią. */
export async function paintGlass(size = screen) {
  const mine = ++paints; // okno mogło w międzyczasie przejść dalej
  const { style } = document.documentElement;
  const { image, stretch } = await invoke("backdrop");
  if (mine !== paints) return;
  if (!image) return style.removeProperty("--wall");
  const wall = new Image();
  wall.src = image;
  // Schowana strona nie rysuje, więc na `decode` czekałaby aż do otwarcia.
  if (document.hidden) await new Promise((resolve) => (wall.onload = wall.onerror = resolve));
  else await wall.decode();
  if (mine !== paints) return;

  const canvas = document.createElement("canvas");
  canvas.width = 480;
  canvas.height = Math.round((480 * size.height) / size.width);
  const paint = canvas.getContext("2d");
  paint.filter = "blur(9px) saturate(1.35) brightness(.94)";
  // Zapas za krawędzią, bo rozmycie rozjaśniłoby brzegi.
  const [w, h] = [canvas.width + 40, canvas.height + 40];
  const fill = Math.max(w / wall.width, h / wall.height);
  const [dw, dh] = stretch ? [w, h] : [wall.width * fill, wall.height * fill];
  paint.drawImage(wall, (canvas.width - dw) / 2, (canvas.height - dh) / 2, dw, dh);
  style.setProperty("--wall", `url(${canvas.toDataURL("image/jpeg", 0.92)})`);
  style.setProperty("--wall-size", `${size.width}px ${size.height}px`);
}
listen("wallpaper", () => paintGlass());
paintGlass();

// Menu przeglądarki (Odśwież, Zbadaj…) nie ma tu czego szukać. Faza capture, bo ikony zatrzymują to zdarzenie, zanim dotarłoby do okna.
addEventListener("contextmenu", (event) => event.preventDefault(), { capture: true });

/** Pytanie „Na pewno?” znika, gdy człowiek odchodzi od guzika. Palec „schodzi” z niego po każdym stuknięciu, więc to się nie liczy. */
export function onAway(node, forget) {
  node.addEventListener("blur", forget);
  node.addEventListener("pointerleave", (event) => event.pointerType !== "touch" && forget());
}
