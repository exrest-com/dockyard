/** Znak na przycisku Start: na pasku, w podglądzie i do wyboru w centrum. Ruch pod kursorem jest w start-icon.css. */
import { el, invoke } from "./common.js";
import { t } from "./words.js";

const drawing = (name, shapes) => `<svg viewBox="0 0 20 20" class="sign ${name}" aria-hidden="true">${shapes}</svg>`;

/** Co można wybrać: nazwa w ustawieniach (src/start_icon.rs), podpis i rysunek. */
export const SIGNS = [
  ["dockyard", "Dockyard", '<rect x="3.4" y="6.4" width="3.6" height="6.6" rx="1.1"/><rect x="8.2" y="3.4" width="3.6" height="9.6" rx="1.1"/><rect x="13" y="8" width="3.6" height="5" rx="1.1"/><rect x="2" y="14.4" width="16" height="2.4" rx="1.2"/>'],
  ["windows", t("Okienka", "Tiles"), '<rect x="3" y="3" width="6" height="6" rx="1.6"/><rect x="11" y="3" width="6" height="6" rx="1.6"/><rect x="3" y="11" width="6" height="6" rx="1.6"/><rect x="11" y="11" width="6" height="6" rx="1.6"/>'],
  ["apple", t("Jabłko", "Apple shape"), '<path d="M10 6.7c1-.9 2.2-1.3 3.4-1.1 2.2.3 3.6 2.2 3.6 4.8 0 3.4-2.2 6.9-4.6 6.9-.9 0-1.5-.5-2.4-.5s-1.5.5-2.4.5C5.2 17.3 3 13.8 3 10.4c0-2.6 1.4-4.5 3.6-4.8 1.2-.2 2.4.2 3.4 1.1Z"/><path class="leaf" d="M10.3 5.2c-.1-1.9 1-3.3 3-3.6.1 2-1 3.4-3 3.6Z"/>'],
  ["dots", t("Siatka", "Grid"), [4.6, 10, 15.4].flatMap((y) => [4.6, 10, 15.4].map((x) => `<circle cx="${x}" cy="${y}" r="1.75"/>`)).join("")],
  ["rocket", t("Rakieta", "Rocket"), '<path fill-rule="evenodd" d="M10 2c2.5 1.7 3.8 4.2 3.8 7 0 1.5-.3 2.8-.8 4H7c-.5-1.2-.8-2.5-.8-4 0-2.8 1.3-5.3 3.8-7Zm0 4.6a1.7 1.7 0 1 0 0 3.4 1.7 1.7 0 0 0 0-3.4Z"/><path d="M5.2 10.2 3.1 12.8v3.3l2.7-1.9c-.4-1.2-.6-2.5-.6-4ZM14.8 10.2l2.1 2.6v3.3l-2.7-1.9c.4-1.2.6-2.5.6-4Z"/><path class="flame" d="M8.5 14.4h3L10 18.2Z"/>'],
];
const shapes = new Map(SIGNS.map(([name, , drawn]) => [name, drawing(name, drawn)]));

let kept = { stamp: null, uri: null }; // obrazek człowieka; wczytany raz na każdą jego zmianę
export function picture(stamp = 0) {
  if (kept.stamp !== stamp) {
    const now = (kept = { stamp, uri: invoke("start_picture").catch(() => null) });
    now.uri.then((uri) => !uri && kept === now && (kept = { stamp: null, uri: null })); // plik mógł być zajęty tylko przez chwilę
  }
  return kept.uri;
}

/** Bez wyboru decyduje styl: na wyspach okienka, a na pasie znak programu. */
export const natural = ({ bar }) => (bar.look === "strip" ? "dockyard" : "windows");

/** Rysuje znak w `box`. Gdy obrazka już nie ma, zostaje ten ze stylu. */
export async function paint(box, { style, sign }) {
  const { mark = "auto", stamp } = sign ?? {};
  const name = mark === "auto" ? natural(style) : mark;
  const key = `${name} ${name === "own" ? stamp : ""}`;
  if (box.dataset.sign === key) return;
  box.dataset.sign = key;
  const uri = name === "own" && (await picture(stamp));
  if (box.dataset.sign !== key) return; // w międzyczasie wybrano inny
  if (name === "own" && !uri) delete box.dataset.sign; // przy następnym rysowaniu spróbuje jeszcze raz
  if (uri) box.replaceChildren(el("img", "sign mine", { src: uri, alt: "", draggable: false }));
  else box.innerHTML = shapes.get(name) ?? shapes.get(natural(style));
}
