import { el, invoke, label, listen, onOpen, reconcile } from "./common.js";
import { createMeters } from "./meters.js";

const $ = (id) => document.getElementById(id);

/* ---- ikony ---- */

const nodes = new Map();

function createIcon({ target }) {
  const button = el("button");
  button.append(el("img", "", { alt: "", draggable: false }));
  const send = (action) => invoke("tray_click", { id: target, button: action });
  button.addEventListener("click", ({ detail }) => send(detail === 2 ? "double" : "left"));
  button.addEventListener("contextmenu", (event) => {
    event.stopPropagation();
    send("right");
  });
  return button;
}

function updateIcon(button, { tip, image }) {
  button.title = tip;
  button.ariaLabel = tip || "Ikona zasobnika";
  if (button.firstChild.src !== image) button.firstChild.src = image;
}

function showIcons(icons) {
  $("icons").hidden = icons.length === 0;
  reconcile($("icons"), nodes, icons.map((icon) => ({ ...icon, target: icon.id })), createIcon, updateIcon);
  showEmpty();
}

const showEmpty = () => ($("empty").hidden = !(outside && $("icons").hidden));

/* ---- kółka ---- */

const meters = createMeters(["Procesor", "Pamięć", "Dysk", "Procesor", "Grafika"], {
  every: 1500,
  open: (target) => invoke("open_from_popup", { target }),
});
$("load").append(...meters.nodes);

/** Zegary mają własne pole na pasku, więc tu zostają same ikony. */
let outside = false;
let opened = false;
function place(onBar) {
  outside = onBar;
  $("load").hidden = onBar;
  showEmpty();
  if (opened && !onBar) meters.start();
  else meters.stop();
}

/* ---- okno ---- */

/** Program przycina okno do karty, żeby puste miejsce nad nią przepuszczało kliknięcia. */
let settled = 0;
function fit() {
  if (!settled) invoke("quick_fit", { height: null });
  clearTimeout(settled);
  settled = setTimeout(() => {
    settled = 0;
    invoke("quick_fit", { height: document.body.offsetHeight });
  }, 120);
}
new ResizeObserver(fit).observe(document.body);
addEventListener("keydown", ({ key }) => key === "Escape" && invoke("close_popup"));

await listen("tray", ({ payload }) => showIcons(payload));
await listen("parts", ({ payload }) => place(payload.meters));
await listen("close", () => {
  opened = false;
  meters.stop();
}, { target: { kind: "AnyLabel", label } });
place((await invoke("center_state")).meters);
showIcons(await invoke("tray_icons"));

onOpen(() => {
  clearTimeout(settled);
  settled = 0;
  fit();
  // Okienko staje nad strzałką, więc tapeta za szkłem przesuwa się razem z nim.
  invoke("popup_left").then((left) => document.body.style.setProperty("--at-x", `${-left - 8}px`));
  opened = true;
  if (outside) return;
  document.body.classList.add("still");
  meters.reset();
  document.body.offsetHeight; // łuki mają wrócić do zera bez ruchu, a dopiero potem urosnąć
  document.body.classList.remove("still");
  meters.start();
});
