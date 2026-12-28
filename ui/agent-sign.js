/** Znak asystenta: rysunki do wyboru i `orb()`, które wstawia wybrany albo obrazek. Wybór pamięta program (src/agent_sign.rs), a ruch jest w agent.css. */
import { el, invoke, onLook } from "./common.js";
import { t } from "./words.js";

const twin = '<path class="hue twin" d="M15.6 2C16 3.3 16.8 4.1 18.1 4.5C16.8 4.9 16 5.7 15.6 7C15.2 5.7 14.4 4.9 13.1 4.5C14.4 4.1 15.2 3.3 15.6 2Z"/>';

/** Nazwa w ustawieniach, podpis i rysunek w polu 20 na 20. Klasy: `line` to kreska zamiast plamy, `hue` kolor stylu, `hole` prześwit w plamie. Pierwszy jest domyślny. */
export const MARKS = [
  ["buddy", t("Kumpel", "Buddy"), '<path class="skin" d="M8.7 2.7h2.6a6.3 6.3 0 0 1 6.3 6.3v2a6.3 6.3 0 0 1-6.3 6.3H4.6a2.2 2.2 0 0 1-2.2-2.2V9a6.3 6.3 0 0 1 6.3-6.3Z"/><g class="gaze"><path class="line hole lids" d="M7.5 7.7v3.2M12.5 7.7v3.2"/></g>'],
  ["smile", t("Uśmiech", "Smile"), '<g class="gaze"><path class="line hue lids" d="M6 4.5v3.4M14 4.5v3.4" stroke-width="2.7"/></g><path class="line lips" d="M3.6 11.8c1.3 2.8 3.5 4.3 6.4 4.3s5.1-1.5 6.4-4.3"/>'],
  ["voice", t("Głos", "Voice"), '<path class="line beam" d="M4 8.3v3.4"/><path class="line beam hue" d="M8 4v12"/><path class="line beam" d="M12 6.4v7.2"/><path class="line beam" d="M16 8.7v2.6"/>'],
  ["spark", t("Iskra", "Spark"), `<path class="star" d="M8.3 5.3C9.3 8.3 11.4 10.4 14.4 11.4C11.4 12.4 9.3 14.5 8.3 17.5C7.3 14.5 5.2 12.4 2.2 11.4C5.2 10.4 7.3 8.3 8.3 5.3Z"/>${twin}`],
  ["comet", t("Kometa", "Comet"), '<g class="orbit"><path d="M15.2 4.3C13.9 3.2 12.4 2.6 10.8 2.5C9.2 2.4 7.7 2.8 6.3 3.6C5 4.4 4 5.6 3.4 7C2.8 8.4 2.7 10 3 11.4C3.4 12.9 4.2 14.2 5.3 15.1C6.4 16.1 7.8 16.6 9.2 16.8C10.6 16.9 12 16.5 13.2 15.8C14.4 15.1 15.4 14 15.9 12.7L15.4 12.5C14.9 13.7 13.9 14.6 12.8 15.1C11.7 15.7 10.5 15.9 9.3 15.7C8.1 15.5 7.1 14.9 6.2 14.1C5.4 13.3 4.9 12.2 4.7 11.1C4.5 10 4.7 8.8 5.2 7.8C5.7 6.8 6.5 6.1 7.5 5.6C8.4 5.1 9.5 4.9 10.5 5.1C11.6 5.2 12.5 5.7 13.2 6.4Z"/><circle class="hue" cx="14.2" cy="5.4" r="2.5"/></g>'],
  ["bubble", t("Dymek", "Bubble"), '<path class="line" stroke-width="1.5" d="M6.2 3.3h7.6a3.5 3.5 0 0 1 3.5 3.5v4a3.5 3.5 0 0 1-3.5 3.5h-3.5l-3.2 2.5c-.4.3-.9 0-.9-.5v-2a3.5 3.5 0 0 1-3.5-3.5v-4a3.5 3.5 0 0 1 3.5-3.5Z"/><circle class="hue dot" cx="6.6" cy="8.8" r="1.25"/><circle class="hue dot" cx="10" cy="8.8" r="1.25"/><circle class="hue dot" cx="13.4" cy="8.8" r="1.25"/>'],
  ["pointer", t("Kursor", "Pointer"), `<path class="arrow" d="M3 6.9 6.9 17c.4 1 1.7 1 2.1.1l1.9-4.2 4.2-1.9c.9-.4.9-1.7-.1-2.1L4.5 5.4C3.5 5 2.6 5.9 3 6.9Z"/>${twin}`],
  ["robot", t("Robot", "Robot"), '<path fill-rule="evenodd" d="M6 3.8h8a3.3 3.3 0 0 1 3.3 3.3v5.8a3.3 3.3 0 0 1-3.3 3.3H6a3.3 3.3 0 0 1-3.3-3.3V7.1A3.3 3.3 0 0 1 6 3.8Zm1 3a2.5 2.5 0 0 0-2.5 2.5v.6A2.5 2.5 0 0 0 7 12.4h6a2.5 2.5 0 0 0 2.5-2.5v-.6A2.5 2.5 0 0 0 13 6.8Z"/><g class="gaze"><path class="line hue lids" stroke-width="2" d="M7.7 9.1v1M12.3 9.1v1"/></g><path class="line" stroke-width="1.5" d="M.9 8.7v2.6M19.1 8.7v2.6"/>'],
  ["fluff", t("Kłębek", "Fluff"), '<path class="skin puff" d="M7.7 4.4A2.4 2.4 0 0 1 12.3 4.4A2.4 2.4 0 0 1 15.7 7.3A2.4 2.4 0 0 1 16.5 11.7A2.4 2.4 0 0 1 14.2 15.7A2.4 2.4 0 0 1 10 17.2A2.4 2.4 0 0 1 5.8 15.7A2.4 2.4 0 0 1 3.5 11.7A2.4 2.4 0 0 1 4.3 7.3A2.4 2.4 0 0 1 7.7 4.4Z"/><path class="line hue" stroke-width="2.2" d="M7.6 18.6h.2M12.2 18.6h.2"/><g class="gaze"><g class="lids"><path class="line hole" stroke-width="4" d="M7.3 10h.1M12.7 10h.1"/><path class="line" stroke-width="1.7" d="M7.8 10.2h.1M12.3 10.2h.1"/></g></g>'],
  ["kitty", t("Kotek", "Kitty"), '<g class="tilt"><path class="skin" d="M3.4 3.2c0-.9 1-1.3 1.7-.8L8 4.6c1.3-.3 2.7-.3 4 0l2.9-2.2c.7-.5 1.7-.1 1.7.8l.3 4.5c.5 1 .7 2.1.7 3.4 0 3.7-3 6.2-7.6 6.2s-7.6-2.5-7.6-6.2c0-1.3.2-2.4.7-3.4Z"/><path class="line hole lids" stroke-width="2" d="M6.6 9.3v1.7M13.4 9.3v1.7"/><path class="line hole lips" stroke-width="1.2" d="M8 13.2c.2 1.2 1.8 1.2 2 0 .2 1.2 1.8 1.2 2 0"/></g>'],
  ["antenna", t("Antenka", "Antenna"), '<g class="mast"><path class="line" stroke-width="1.5" d="M10 7.6 12.2 4"/><circle class="hue bulb" cx="12.8" cy="2.9" r="2"/></g><path class="skin" d="M6.3 6.9h7.4c1.1 0 2 .8 2.2 1.9l1.3 6.2c.3 1.5-.8 2.9-2.3 2.9H5.1c-1.5 0-2.6-1.4-2.3-2.9l1.3-6.2c.2-1.1 1.1-1.9 2.2-1.9Z"/><g class="gaze"><g class="lids"><path class="line hole" stroke-width="3.6" d="M7.3 11h.1"/><path class="line hole" stroke-width="2.2" d="M12.8 11h.1"/></g></g><path class="line hole lips" stroke-width="1.3" d="M8 14.6c.9 1.1 3.1 1.1 4 0"/>'],
  ["flicker", t("Iskierka", "Flicker"), '<path class="skin puff" d="M10.9 1.7c.2 2.5 1.7 3.9 3.2 5.5 1.4 1.5 2.3 3.1 2.3 5a6.4 6.4 0 0 1-12.8 0c0-2.1.9-3.7 2.2-4.9.2 1.1.7 1.8 1.5 2.2-.3-3.1 1-5.8 3.6-7.8Z"/><g class="gaze"><path class="line hole lids" stroke-width="1.9" d="M7.7 11.2v1.5M12.3 11.2v1.5"/></g><path class="hue twin" d="M16.7 1.6C17 2.7 17.6 3.3 18.7 3.6C17.6 3.9 17 4.5 16.7 5.6C16.4 4.5 15.8 3.9 14.7 3.6C15.8 3.3 16.4 2.7 16.7 1.6Z"/>'],
  ["ball", t("Kula", "Ball"), null],
];
const usual = MARKS[0][0];
const drawings = new Map(MARKS.map(([name, , shapes]) => [name, shapes ? `<svg viewBox="0 0 20 20" class="drawn">${shapes}</svg>` : "<i></i>"]));

/** Znaki, które są obrazkiem: własny człowieka i ikona programu z tego komputera. */
const PICTURES = ["own", "app"];
const kept = new Map(); // wczytany raz na każdą zmianę
/** Obrazek jako adres `data:` albo `null`, gdy go nie ma. */
export function pictureOf(mark, stamp = 0) {
  const last = kept.get(mark);
  if (last?.stamp === stamp) return last.uri;
  const now = { stamp, uri: invoke("agent_picture", { mark }).catch(() => null) };
  kept.set(mark, now);
  now.uri.then((uri) => !uri && kept.get(mark) === now && kept.delete(mark)); // plik mógł być zajęty tylko przez chwilę
  return now.uri;
}

/** Który znak naprawdę widać: `{ mark, uri }`. Nieznany i brakujący obrazek zastępuje domyślny. */
export async function shownOf({ agent, agent_picture }) {
  if (!PICTURES.includes(agent)) return { mark: drawings.has(agent) ? agent : usual };
  const uri = await pictureOf(agent, agent_picture?.stamp);
  return uri ? { mark: agent, uri } : { mark: usual };
}

function draw(box, { mark, uri = "" }) {
  if (box.dataset.mark === mark && box.drawn === uri) return;
  box.dataset.mark = mark;
  box.drawn = uri;
  if (!uri) return void (box.innerHTML = drawings.get(mark));
  const image = el("img", "photo", { src: uri, alt: "", draggable: false });
  image.onerror = () => box.drawn === uri && draw(box, { mark: usual });
  box.replaceChildren(image);
}
const blank = () => el("span", "orb", { ariaHidden: "true" });

let chosen = null; // dopóki program nie odpowie, miejsce na znak jest puste, żeby nie mignął zły
let turn = 0;
const placed = new Set(); // WeakRef każdego znaku na stronie, bo prace asystenta przychodzą i znikają
onLook(async (look) => {
  const mine = (turn += 1);
  const next = await shownOf(look);
  if (mine !== turn) return; // w międzyczasie wybrano inny
  if (next.mark === chosen?.mark && next.uri === chosen.uri) return; // styl zmienia się dużo częściej niż znak
  chosen = next;
  for (const ref of placed) {
    const box = ref.deref();
    if (box) draw(box, chosen);
    else placed.delete(ref);
  }
});

/** Znak asystenta, ten wybrany w Centrum. Rusza się, gdy przodek ma klasę `working`, a z klasą `listening` reaguje na głos. */
export function orb() {
  const box = blank();
  placed.add(new WeakRef(box));
  if (chosen) draw(box, chosen);
  return box;
}

/** Jeden określony znak, do wyboru w Centrum. `uri` to obrazek w miejsce rysunku. */
export function sample(mark, uri) {
  const box = blank();
  draw(box, { mark, uri });
  return box;
}
