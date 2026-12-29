/** Wyspa: pasek zebrany w pigułkę na środku górnej krawędzi (`bar.island` w stylu). Na co dzień widać `center`, a `left` i `right`
 *  wysuwają się po najechaniu. Gdy na pigułkę wejdzie czyjeś okno, zostaje sam zegar. Okienko otwiera się dokładnie na niej,
 *  więc zwija się pod nim, a na Starcie zjeżdża na dół. Części stoją w pigułce zawsze tak samo i tylko przejeżdżają,
 *  a okno paska jest większe i przycięte do kształtu, który stąd dostaje (src/pill.rs). */
import { invoke, label, listen } from "./common.js";

export const DROP = 10; // od krawędzi ekranu; tyle samo jest w src/pill.rs
const SIDE = 9; // od końca pigułki do treści
const GAP = 4; // między częściami
const SHADOW = 8; // zapas na cień dookoła
const MINI = { width: 92, height: 30, top: 5 };
const FOOT = 8; // od pigułki do dołu Startu
const POWER = 48; // tyle na dole Startu zajmuje guzik zasilania
const [GROW, SHUT] = [620, 400]; // tyle samo jest w pill.css
const [ENTER, LEAVE] = [70, 260]; // przelot nad pigułką jej nie rozwija, a zjechanie z niej na moment nie zwija
const [TOUCH, STAY] = [250, 5000]; // palec trafia od razu w to, co widać, a dopiero gdy nic się nie otworzy, rozwija resztę
const NARROW = { calendar: 342 }; // karta węższa od okna, gdy nie ma w niej pogody ani planu

const even = (width) => 2 * Math.ceil(width / 2); // środek ma wypadać na całym pikselu
const long = (list) => list.reduce((sum, { width }) => sum + width + GAP, -GAP);

/** `areas`: trzy części paska. `changed(mode)` mówi, że widać co innego: rest, peek, mini, under albo sunk. */
export function createPill({ areas, changed }) {
  const root = document.documentElement;
  const [pill, mini, canvas] = ["pill", "pill-mini", "life"].map((id) => document.getElementById(id));
  const parts = { left: [], center: [], right: [] }; // co stoi w każdej części: { node, width }
  let on = false;
  let height = 40;
  let mode = "";
  let over = false;
  let covered = false;
  let held = false; // ktoś obcy steruje komputerem, a zatrzymuje się go przyciskiem z lewej części
  let popup = null; // { name, width, height }: co z niej wyrosło
  let wait = 0;
  let landing = 0;
  let last = null; // poprzednie granice
  let moving = null; // { reach, flying } na czas ruchu: granice, które obejmują całą drogę
  const news = { covered: false, popup: false }; // co strona wie już ze zdarzeń

  function modeNow() {
    if (popup) return popup.name === "start" ? "sunk" : "under";
    return over || held ? "peek" : covered ? "mini" : "rest";
  }

  const width = (side) => (parts[side].length ? long(parts[side]) : 0);
  const rest = () => even(Math.max(width("center"), MINI.width - 2 * SIDE) + 2 * SIDE);

  /** Rozwinięta pigułka: środek stoi tam, gdzie stał, żeby nic nie uciekało spod kursora, a boki dosuwają się do niego.
   *  Dopiero gdy któryś nie mieści się w oknie, przesuwa się wszystko. `aside` to środek pigułki, liczony od środka ekranu. */
  function spread({ left, center, right }) {
    const half = rest() / 2;
    const most = innerWidth / 2 - SHADOW - GAP;
    const [from, to] = [Math.min(-half, width("left") ? left - SIDE : 0), Math.max(half, width("right") ? right + width("right") + SIDE : 0)];
    const size = even(to - from);
    const aside = Math.round((from + to) / 2);
    const push = Math.max(0, -most - (aside - size / 2)) - Math.max(0, aside + size / 2 - most);
    return { width: size, height, top: DROP, aside: aside + push, at: { left: left + push, center: center + push, right: right + push } };
  }

  /** Rozmiar pigułki i miejsce każdej części, liczone od środka ekranu. */
  function place(mode) {
    const middle = -width("center") / 2;
    const usual = { left: middle - GAP - width("left"), center: middle, right: -middle + GAP };
    switch (mode) {
      case "mini": return { ...MINI, at: usual };
      case "under": return { width: even(Math.min(rest(), Math.min(popup.width, NARROW[popup.name] ?? Infinity) - 16)), height, top: DROP, at: usual };
      case "peek": return spread(usual);
      case "sunk": {
        const half = popup.width / 2 - 12;
        return { width: 2 * half, height, top: DROP + popup.height - FOOT - height, at: { left: -half, center: -half, right: half - POWER - width("right") }, end: half - POWER };
      }
      default: return { width: rest(), height, top: DROP, at: usual };
    }
  }

  /** Na dole Startu mieści się tylko tyle, ile zostaje: od lewej to, co zwykle w pigułce, a od prawej reszta. */
  function squeeze(sunk) {
    let room = sunk ? sunk.end + sunk.width / 2 : Infinity;
    const keep = (list) => list.forEach(({ node, width }) => {
      room -= width + GAP;
      node.classList.toggle("out", room < -GAP);
    });
    keep(parts.center);
    keep([...parts.right].reverse());
  }

  const edges = ({ width, height, top, end, aside = 0 }) => [aside - width / 2 - SHADOW, top - SHADOW, end ?? aside + width / 2 + SHADOW, top + height + (end === undefined ? SHADOW : 0)];

  /** Gdzie są rzeczy, które przelecą do okienka: [x, y, szerokość, wysokość] od środka ekranu i jego góry. */
  function marks({ at, top }) {
    const spot = (id, side) => {
      const node = document.getElementById(id);
      if (mode === "mini" || !areas[side]?.contains(node) || node.closest("[hidden], .gone, .out")) return null;
      const [box, home] = [node.getBoundingClientRect(), areas[side].getBoundingClientRect()];
      return [at[side] + box.left - home.left, top + box.top - home.top, box.width, box.height];
    };
    const find = (id) => Object.keys(areas).reduce((found, side) => found ?? spot(id, side), null);
    const clock = mode === "mini" ? [-mini.firstElementChild.offsetWidth / 2, top + (MINI.height - mini.firstElementChild.offsetHeight) / 2, mini.firstElementChild.offsetWidth, mini.firstElementChild.offsetHeight] : find("time");
    return { cover: find("music-cover"), clock };
  }

  /** Program przycina okno: najpierw do obu miejsc naraz, a po ruchu do nowego. Zmiana w trakcie ruchu niczego nie ucina. */
  function tell(next, before) {
    const here = edges(next);
    if (last && String(last) !== String(here)) {
      const flying = Boolean(moving?.flying) || (mode !== before && [mode, before].includes("sunk"));
      // Sprężyna na chwilę przekracza cel, więc po bokach jest zapas.
      const wide = ([left, top, right, bottom]) => [left - 12, top, right + 12, bottom + 6];
      const [from, to] = [moving?.reach ?? wide(last), wide(here)];
      moving = { flying, reach: from.map((edge, i) => (i < 2 ? Math.min : Math.max)(edge, to[i])) };
      clearTimeout(landing);
      landing = setTimeout(() => ((moving = null), say(place(mode))), flying ? SHUT + 40 : GROW + 40);
    }
    last = here;
    say(next);
  }

  function say(next) {
    const { width, height: high, top, aside = 0 } = next;
    const { reach, flying } = moving ?? { reach: edges(next), flying: false };
    invoke("pill_shape", { shape: { width, height: high, top, aside, rest: rest(), tall: height, reach: reach.map(Math.round), flying }, marks: marks(next) });
  }

  function draw() {
    if (!on) return;
    const before = mode;
    mode = modeNow();
    const next = place(mode);
    squeeze(mode === "sunk" ? next : null);
    const size = pill.offsetWidth * pill.offsetHeight;
    root.style.setProperty("--move", !before ? "0s" : next.width * next.height >= size && mode !== "sunk" && before !== "sunk" ? "var(--grow)" : "var(--shut)");
    pill.dataset.mode = mode;
    const { aside = 0 } = next;
    for (const [name, value] of [["--pill-width", next.width], ["--pill-height", next.height], ["--pill-top", next.top], ["--pill-aside", aside]]) pill.style.setProperty(name, `${value}px`);
    for (const [side, box] of Object.entries(areas)) box.style.transform = `translateX(${next.at[side] - aside}px)`;
    const open = spread(place("rest").at);
    canvas.style.width = `${open.width + 2 * Math.abs(open.aside)}px`; // stoi na środku ekranu i sięga dalszego brzegu
    tell(next, before);
    if (before !== mode) changed(mode);
  }

  pill.addEventListener("pointerenter", ({ pointerType }) => {
    if (!on) return;
    clearTimeout(wait);
    const touch = pointerType === "touch";
    wait = setTimeout(() => {
      over = true;
      draw();
      if (touch) close(STAY); // palec z niej nie zjeżdża, więc zwija się sama
    }, !touch ? ENTER : mode === "rest" ? TOUCH : 0);
  });
  function close(after) {
    clearTimeout(wait);
    if (over) wait = setTimeout(() => ((over = false), draw()), after);
  }
  pill.addEventListener("pointerleave", ({ pointerType }) => pointerType !== "touch" && close(LEAVE));

  const here = { target: { kind: "AnyLabel", label } };
  listen("pill-popup", ({ payload }) => {
    clearTimeout(wait);
    [popup, over, news.popup] = [payload, false, true];
    draw();
  }, here);
  listen("covered", ({ payload }) => {
    [covered, news.covered] = [payload, true];
    draw();
  }, here);

  return {
    /** Ile miejsca mają wszystkie części razem. */
    room: (screen) => screen - 2 * (SHADOW + SIDE + GAP),
    use(style) {
      [on, height] = [Boolean(style.bar.island), style.bar.height];
      if (on) return;
      [mode, last, moving] = ["", null, null];
      clearTimeout(landing);
      for (const box of Object.values(areas)) box.style.transform = "";
      pill.removeAttribute("data-mode");
      for (const node of pill.querySelectorAll(".out")) node.classList.remove("out");
    },
    /** Nowe szerokości tego, co stoi w każdej części: { left, center, right }. */
    fit(next) {
      Object.assign(parts, next);
      draw();
    },
    /** Co było na pigułce i co z niej wyrosło, zanim strona się wczytała. Zdarzenia, które przyszły w międzyczasie, są nowsze. */
    begin(over, open) {
      if (!news.covered) covered = over;
      if (!news.popup) popup = open;
      draw();
    },
    hold(next) {
      if (next === held) return;
      held = next;
      draw();
    },
    /** Co widać z płótna o tej szerokości: [lewy brzeg, szerokość]. Zwykły pas widać cały. */
    span: (whole) => (on && last ? [(whole - pill.offsetWidth) / 2 + (mode === "peek" ? place(mode).aside : 0), pill.offsetWidth] : [0, whole]),
    /** Czy widać tę część paska. */
    sees: (side) => !on || (side === "center" ? !["mini", "under"].includes(mode) : mode === "peek" || (side === "right" && mode === "sunk")),
    get mode() {
      return on ? mode : "";
    },
  };
}
