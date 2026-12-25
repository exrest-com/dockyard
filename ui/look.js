/** Styl programu: kolory, szkło, zaokrąglenia i układ. Podaje go program (src/style.rs), a stąd trafia do arkuszy każdej strony.
 *  W `html` są `data-edge` (krawędź paska), `data-look` (wyspy albo pas) i `data-docked` (dok trzyma też otwarte programy). */
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const root = document.documentElement;
const sheet = document.head.appendChild(document.createElement("style"));
const handlers = new Set();
let now = null; // { style, docked }

/** Woła `handler` z obecnym stylem, gdy tylko jest znany, i po każdej jego zmianie. */
export function onLook(handler) {
  handlers.add(handler);
  if (now) handler(now);
}

const channels = (hex) => [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16));

/** Czy na tym kolorze czytelniejszy jest ciemny napis. */
function isBright(hex) {
  const [r, g, b] = channels(hex).map((part) => ((part / 255 + 0.055) / 1.055) ** 2.4);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.3;
}

/** Kolory jednego motywu. Czego styl nie podaje, zostaje z theme.css. */
function colors({ accent, tint }, glass, plain) {
  const rules = [];
  if (accent) rules.push(`--accent: ${accent}`, `--on-accent: ${isBright(accent) ? "#07131f" : "#fff"}`);
  if (tint) rules.push(`--solid: ${tint}`);
  if (tint || glass !== null) rules.push(`--tint: rgb(${channels(tint ?? plain.tint).join(" ")} / ${glass ?? plain.glass}%)`);
  return rules.join("; ");
}

function apply(next) {
  now = next;
  const { bar, glass, corners, colors: themes } = now.style;
  root.dataset.edge = bar.edge;
  root.dataset.look = bar.look;
  root.toggleAttribute("data-docked", now.docked);
  const round = (part) => `${Math.round(corners * part)}px`;
  sheet.textContent = `:root { --bar: ${bar.height}px; --radius: ${round(1)}; --radius-small: ${round(2 / 3)}; --radius-large: ${round(11 / 6)}; ${colors(themes.dark, glass, { tint: "#141417", glass: 76 })} }
    @media (prefers-color-scheme: light) { :root { ${colors(themes.light, glass, { tint: "#fafafb", glass: 80 })} } }`;
  for (const handler of handlers) handler(now);
}

let told = false; // zdarzenie, które przyszło przed odpowiedzią, jest od niej nowsze
listen("look", ({ payload }) => {
  told = true;
  apply(payload);
});
invoke("look").then((look) => told || !look || apply(look));
