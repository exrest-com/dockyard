/** Duże okno Centrum: belka tytułu, jej przyciski i tapeta za szkłem. Okienko tego nie wczytuje. */
import { invoke, onLook } from "./common.js";
import "./lights.js";

const root = document.documentElement;
const frame = document.getElementById("frame");
const button = (name) => frame.querySelector(`[data-button="${name}"]`);

/** `leaving` woła się tuż przed zamknięciem, żeby nic niezapisanego nie przepadło. */
export function setFrame(leaving) {
  document.getElementById("top").hidden = false;
  for (const node of frame.children) {
    node.addEventListener("click", () => {
      if (node.dataset.button === "close") leaving();
      invoke("center_button", { button: node.dataset.button });
    });
  }
  // „Wygląd okien”: w macOS przyciski to kolorowe kółka po lewej, nad menu, a w Dockyard stoją po prawej.
  onLook(({ explorer, style }) => {
    const mac = (explorer ?? style.files ?? (style.dock.apps ? "columns" : "tiles")) === "columns";
    root.dataset.frame = mac ? "mac" : "plain";
    frame.classList.toggle("lights", mac);
    frame.append(...(mac ? ["close", "minimize", "maximize"] : ["minimize", "maximize", "close"]).map(button));
  });
  // Okno powiększa też dwuklik, przyciągnięcie do krawędzi i klawisze Windows; wszystkie zmieniają rozmiar.
  let sized = 0;
  addEventListener("resize", () => {
    clearTimeout(sized);
    sized = setTimeout(() => {
      size();
      settle();
    }, 80);
  });
  addEventListener("focus", settle);
  root.addEventListener("pointerenter", settle);
  size();
  settle();
}

async function size() {
  const full = Boolean(await invoke("center_maximized").catch(() => false));
  root.classList.toggle("full", full);
  button("maximize").title = button("maximize").ariaLabel = full ? "Przywróć rozmiar" : "Powiększ na cały ekran";
}

/** Tapeta za szkłem zgrywa się z pulpitem. Okno można przesunąć, a o tym strona nie wie, więc sprawdza przy okazji. */
let stands = "";
function settle() {
  const [w, h] = [Math.max(screen.width, innerWidth), Math.max(screen.height, innerHeight)];
  // Okno na styku monitorów wystaje poza tapetę jednego z nich, więc obraz trzyma się wtedy brzegu okna.
  const at = (offset, room, size) => Math.min(0, Math.max(size - room, offset));
  const now = [at((screen.availLeft ?? 0) - screenX, w, innerWidth), at((screen.availTop ?? 0) - screenY, h, innerHeight), w, h].map((n) => `${n}px`);
  if (now.join() === stands) return;
  stands = now.join();
  const { style } = document.body;
  style.setProperty("--at-x", now[0]);
  style.setProperty("--at-y", now[1]);
  style.setProperty("--wall-size", `${now[2]} ${now[3]}`);
}
