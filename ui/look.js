/** Styl programu: kolory, szkło, zaokrąglenia i układ. Podaje go program (src/style.rs), a stąd trafia do arkuszy każdej strony.
 *  W `html` są `data-edge` (krawędź paska), `data-look` (wyspy albo pas), `data-docked` (dok trzyma też otwarte programy),
 *  `data-side` (left albo right, tylko gdy dok stoi pionowo z boku), `data-windows` (wygląd okien: mac albo own),
 *  `data-island` (pasek jest pigułką) i `data-life` (żywe tło, o ile jakieś jest). */
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const root = document.documentElement;
const sheet = document.head.appendChild(document.createElement("style"));
const handlers = new Set();
let now = null; // { style, docked }

const LEAVE = 180; // tyle pasek i dok zjeżdżają z ekranu przy zmianie układu; tyle samo jest w src/look.rs
const PATIENCE = 900; // najdłużej tyle czekamy, aż program przestawi okna
const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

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

/** Bok ekranu, przy którym stoi dok; na dole i przy zwykłej półce nic. Tak samo liczy src/look.rs. */
export const sideOf = ({ style, docked }) => (docked && ["left", "right"].includes(style.dock.side) ? style.dock.side : null);

function apply(next) {
  now = next;
  const { bar, glass, corners, life, colors: themes } = now.style;
  root.dataset.edge = bar.edge;
  root.dataset.look = bar.look;
  root.toggleAttribute("data-docked", now.docked);
  root.toggleAttribute("data-island", Boolean(bar.island));
  if (life && life !== "none") root.dataset.life = life;
  else delete root.dataset.life;
  const side = sideOf(now);
  if (side) root.dataset.side = side;
  else delete root.dataset.side;
  root.dataset.windows = now.explorer === "columns" ? "mac" : "own";
  const round = (part) => `${Math.round(corners * part)}px`;
  sheet.textContent = `:root { --bar: ${bar.height}px; --radius: ${round(1)}; --radius-small: ${round(2 / 3)}; --radius-large: ${round(11 / 6)}; ${colors(themes.dark, glass, { tint: "#141417", glass: 76 })} }
    @media (prefers-color-scheme: light) { :root { ${colors(themes.light, glass, { tint: "#fafafb", glass: 80 })} } }`;
  for (const handler of handlers) handler(now);
}

/* Zmiana układu: strona paska albo doku zjeżdża za krawędź ekranu, układa się od nowa, gdy nic nie widać, czeka, aż program
   przestawi okno, i wraca. Krok jest w `data-shift`: out, wait, in. Resztę robią arkusze. */
let arrive = null;
let step = "";
let next = null;
let wanted = 0; // numer zmiany, na którą czekamy
let landed = 0; // numer zmiany, po której okna już stoją
let settling = 0;

/** Dla pasków i doków. `handler` woła się tuż przed powrotem na ekran, a `late` to dodatkowe milisekundy czekania. */
export function onShift(handler, late = 0) {
  arrive = async () => {
    await pause(late);
    handler();
  };
}

function take(to) {
  step = to;
  if (to) root.dataset.shift = to;
  else delete root.dataset.shift;
}

async function shift() {
  clearTimeout(settling);
  take("out");
  await pause(LEAVE);
  take("wait");
  try {
    apply(next);
    const since = performance.now();
    const early = () => landed < wanted && performance.now() - since < PATIENCE;
    do {
      while (early()) await pause(15);
      await arrive();
    } while (early()); // w tym czasie mogła przyjść następna zmiana
  } catch (reason) {
    console.error(reason); // lepszy źle ułożony pasek niż pasek, który nie wrócił
  }
  root.offsetWidth; // ruch ma wyjść od miejsca za krawędzią
  take("in");
  settling = setTimeout(take, 900, "");
}

let told = false; // zdarzenie, które przyszło przed odpowiedzią, jest od niej nowsze
listen("look", ({ payload }) => {
  told = true;
  next = payload;
  const moving = step === "out" || step === "wait";
  if (payload.shift && arrive && now) {
    wanted = payload.shift;
    if (!moving) return void shift();
  }
  if (step !== "out") apply(payload); // zjeżdżający pasek zostaje jeszcze taki, jaki był
});
listen("landed", ({ payload }) => (landed = Math.max(landed, payload)));
invoke("look").then((look) => told || !look || apply(look));
