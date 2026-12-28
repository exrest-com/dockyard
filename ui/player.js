/** Co gra: wspólne dla widgetu na pasku i okienka muzyki. */
import { el, invoke, listen } from "./common.js";
import { t } from "./words.js";

const icon = (name, body) => `<svg viewBox="0 0 20 20" class="${name}" aria-hidden="true">${body}</svg>`;
export const NOTE = icon("note", '<path d="M7.6 14.4V5.6l7-1.6v8.6"/><circle cx="5.7" cy="14.4" r="1.9"/><circle cx="12.7" cy="12.6" r="1.9"/>');
export const TOGGLE = icon("toggle", '<path class="one"/><path class="two"/>');
export const NEXT = icon("skip next", '<path d="M5 5.2v9.6l7.4-4.8Z"/><path d="M14.8 5v10"/>');
export const PREVIOUS = icon("skip previous", '<path d="M15 5.2v9.6L7.6 10Z"/><path d="M5.2 5v10"/>');
export const SHUFFLE = icon("shuffle", '<path class="up" d="M2.8 14h1.9c1.7 0 2.7-.8 3.6-2.2l2.4-3.6C11.6 6.8 12.6 6 14.3 6H17M14.8 3.8 17 6l-2.2 2.2"/><path class="down" d="M2.8 6h1.9c1.7 0 2.7.8 3.6 2.2M10.7 11.8c.9 1.4 1.9 2.2 3.6 2.2H17M14.8 11.8 17 14l-2.2 2.2"/>');
/** Jedynka w środku znaczy, że w kółko leci ten sam utwór. */
export const REPEAT = icon("repeat", '<g class="loop"><path d="M2.8 9.4V8a3.2 3.2 0 0 1 3.2-3.2h10.6M14.4 2.6l2.2 2.2-2.2 2.2"/><path d="M17.2 10.6V12a3.2 3.2 0 0 1-3.2 3.2H3.4M5.6 17.4l-2.2-2.2L5.6 13"/></g><path class="once" d="m9.2 8.9 1.3-1v4.4"/>');

/** Aeri mówi o losowej kolejności i powtarzaniu tylko wtedy, gdy człowiek na to pozwoli (src/music/remote.rs). */
export const AERI_SWITCH = t(
  "Losowanie i powtarzanie włączysz w Aeri: Ustawienia › Połączenia › Stream Deck. Sterować nim mogą wtedy też inne programy.",
  "Shuffle and repeat need a switch in Aeri: Settings › Connections › Stream Deck. Other programs can then control the player too.",
);

/** Zdarzenie `event` i polecenie `command` mówią to samo: `show(stan)` od razu i po każdej zmianie.
 *  Oddaje funkcję, która pyta o stan jeszcze raz. */
export async function watch(event, command, show) {
  let heard = 0;
  await listen(event, ({ payload }) => {
    heard++;
    show(payload);
  });
  const refresh = async () => {
    const before = heard;
    const state = await invoke(command);
    if (heard === before) show(state); // zdarzenie, które przyszło w międzyczasie, jest nowsze
  };
  await refresh();
  return refresh;
}

/** Śledzi muzykę, tak jak `watch`. */
export const follow = (show) => watch("music", "music_state", (state) => {
  if (state?.track) state.track.seen = performance.now();
  show(state);
});

/** Miejsce w utworze w tej chwili, w milisekundach. Program podaje je tylko przy zmianach. */
export function position({ position, duration, playing, rate, seen }) {
  const now = position + (playing ? (performance.now() - seen) * rate : 0);
  return duration ? Math.min(now, duration) : now;
}

/** `more`: miejsce w utworze (`at`), losowa kolejność (`on`) albo powtarzanie (`mode`). */
export const press = ({ id }, name, more = {}) => invoke("music_press", { id, press: name, ...more });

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
