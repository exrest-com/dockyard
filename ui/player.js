/** Co gra: wspólne dla widgetu na pasku i okienka muzyki. */
import { el, invoke, listen } from "./common.js";

const icon = (name, body) => `<svg viewBox="0 0 20 20" class="${name}" aria-hidden="true">${body}</svg>`;
export const NOTE = icon("note", '<path d="M7.6 14.4V5.6l7-1.6v8.6"/><circle cx="5.7" cy="14.4" r="1.9"/><circle cx="12.7" cy="12.6" r="1.9"/>');
export const TOGGLE = icon("toggle", '<path class="one"/><path class="two"/>');
export const NEXT = icon("skip next", '<path d="M5 5.2v9.6l7.4-4.8Z"/><path d="M14.8 5v10"/>');
export const PREVIOUS = icon("skip previous", '<path d="M15 5.2v9.6L7.6 10Z"/><path d="M5.2 5v10"/>');

/** Śledzi muzykę: `show(stan)` od razu i po każdej zmianie. Oddaje funkcję, która pyta o stan jeszcze raz. */
export async function follow(show) {
  let heard = 0;
  const take = (state) => {
    if (state?.track) state.track.seen = performance.now();
    show(state);
  };
  await listen("music", ({ payload }) => {
    heard++;
    take(payload);
  });
  const refresh = async () => {
    const before = heard;
    const state = await invoke("music_state");
    if (heard === before) take(state); // zdarzenie, które przyszło w międzyczasie, jest nowsze
  };
  await refresh();
  return refresh;
}

/** Miejsce w utworze w tej chwili, w milisekundach. Program podaje je tylko przy zmianach. */
export function position({ position, duration, playing, rate, seen }) {
  const now = position + (playing ? (performance.now() - seen) * rate : 0);
  return duration ? Math.min(now, duration) : now;
}

export const press = ({ id }, name, at) => invoke("music_press", { id, press: name, at });

const covers = new Map(); // numer okładki → Promise<data URI | null>
function coverUri(id) {
  if (!covers.has(id)) {
    if (covers.size > 6) covers.delete(covers.keys().next().value);
    covers.set(id, invoke("music_cover", { id }).catch(() => null));
  }
  return covers.get(id);
}

/** Wstawia okładkę, a stara znika dopiero pod nową, więc nic nie miga. Bez okładki zostaje nuta. */
export async function paintCover(box, id) {
  if (box.dataset.cover === (id ?? "")) return;
  box.dataset.cover = id ?? "";
  const uri = id && (await coverUri(id));
  if (id && !uri) covers.delete(id); // utwór zdążył się zmienić; gdy wróci, zapytamy jeszcze raz
  const next = uri && el("img", "", { src: uri, alt: "", draggable: false });
  if (next && !document.hidden) await next.decode().catch(() => {});
  if (box.dataset.cover !== (id ?? "")) return; // w międzyczasie zaczął się inny utwór
  if (id && !uri) box.dataset.cover = ""; // następnym razem spróbujemy jeszcze raz
  const old = [...box.querySelectorAll("img")];
  if (next) box.append(next);
  if (document.hidden) return old.forEach((image) => image.remove()); // schowana strona nie dokończyłaby przenikania
  const fade = next
    ? next.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 260, easing: "ease-out" })
    : old.at(-1)?.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 200, fill: "forwards" });
  await fade?.finished.catch(() => {});
  old.forEach((image) => image.remove());
}
