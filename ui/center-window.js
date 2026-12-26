/** Duże okno Centrum: belka tytułu, jej przyciski i tapeta za szkłem. Okienko tego nie wczytuje. */
import { followWallpaper, settle } from "./behind.js";
import { invoke, onLook } from "./common.js";
import "./lights.js";
import { t } from "./words.js";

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
  size();
  followWallpaper();
}

async function size() {
  const full = Boolean(await invoke("center_maximized").catch(() => false));
  root.classList.toggle("full", full);
  button("maximize").title = button("maximize").ariaLabel = full ? t("Przywróć rozmiar", "Restore size") : t("Powiększ na cały ekran", "Maximise to the full screen");
}
