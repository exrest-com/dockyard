/** Tapeta za szkłem dużych okien. Zgrywa się z pulpitem także wtedy, gdy okno właśnie jedzie za myszą. */
import { invoke, label, listen, paintGlass } from "./common.js";

let stands = "";
let monitor = null;
let resting = 0;

/** `spot` to miejsce okna na jego monitorze i rozmiar monitora, w pikselach CSS (src/own.rs). */
function put(spot) {
  if (!spot) return; // zminimalizowane nigdzie nie stoi
  const [before, after] = [monitor, String(spot.monitor)];
  monitor = after;
  if (before && before !== after) paintGlass(spot); // każdy monitor może mieć inną tapetę
  const [w, h] = [Math.max(spot.width, innerWidth), Math.max(spot.height, innerHeight)];
  // Okno na styku monitorów wystaje poza tapetę jednego z nich, więc obraz trzyma się wtedy brzegu okna.
  const at = (offset, room, size) => `${Math.min(0, Math.max(size - room, -offset))}px`;
  const now = [`${at(spot.x, w, innerWidth)} ${at(spot.y, h, innerHeight)}`, `${w}px ${h}px`];
  if (now.join() === stands) return;
  stands = now.join();
  // Wprost, a nie przez --at-x: po zmianie zmiennej przeglądarka liczyłaby od nowa styl wszystkiego, co jest w oknie.
  // Pierwsza warstwa szkła to nalot, druga to tapeta (theme.css).
  const { style } = document.body;
  [style.backgroundPosition, style.backgroundSize] = [`0 0, ${now[0]}`, `auto, ${now[1]}`];
}

/** Pyta program, gdzie okno stoi. */
export const settle = () => invoke("own_spot").then(put, () => {});

export async function followWallpaper() {
  // W ruchu program opuszcza część kroków, żeby nie zasypać strony, więc na końcu pytamy, gdzie okno stanęło.
  await listen("own-spot", ({ payload }) => {
    put(payload);
    clearTimeout(resting);
    resting = setTimeout(settle, 120);
  }, { target: { kind: "AnyLabel", label } });
  addEventListener("focus", settle);
  await settle();
}
