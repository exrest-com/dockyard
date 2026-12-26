/** Podgląd pulpitu rysowany według stylu i dział „Wygląd”: style, kolory i szkło, układ.
 *  Podgląd jest jeden i nad każdym działem działa tak samo: kliknięcie włącza i wyłącza, przeciągnięcie przestawia. */
import { createStart } from "./center-start.js";
import { el, iconFor, invoke, onLook, stands } from "./common.js";
import { trashIcon } from "./trash.js";
import { locale, t } from "./words.js";

const AREAS = ["left", "center", "right"];
const EDGES = { weather: [64, 360], music: [150, 480], github: [150, 480], limits: [130, 360], openbot: [130, 360] }; // tyle pozwala src/style.rs
const PICTURE = 42; // muzyka, GitHub, limity i OpenBot zwinięte do samego obrazka
const NAMES = {
  start: "Start", search: t("Szukajka", "Search"), assistant: t("Asystent", "Assistant"), apps: t("Otwarte programy", "Open programs"), weather: t("Pogoda", "Weather"), music: t("Muzyka", "Music"), github: "GitHub",
  meters: t("Obciążenie", "Load"), limits: t("Limity", "Limits"), openbot: "OpenBot", tray: t("Ukryte ikony", "Hidden icons"), status: t("Dźwięk i sieć", "Sound and network"), clock: t("Zegar", "Clock"), title: t("Nazwa programu", "Program name"), desktop: t("Pokaż pulpit", "Show desktop"),
};
/** Czego styl nie podaje. To samo jest w theme.css i look.js. */
const PLAIN = { dark: { accent: "#4fb0fe", tint: "#141417", glass: 76 }, light: { accent: "#0f6fd0", tint: "#fafafb", glass: 80 } };
/** Akcenty do wyboru: ten sam odcień na ciemne i na jasne okna. */
const ACCENTS = [
  [t("Błękit", "Blue"), "#4fb0fe", "#0f6fd0"], [t("Fiolet", "Violet"), "#a99bff", "#5b49c8"], [t("Róż", "Pink"), "#f29ac4", "#b23a78"], [t("Zieleń", "Green"), "#7dcf9f", "#1c7f49"],
  [t("Morski", "Sea"), "#62cbc9", "#0f7480"], [t("Piasek", "Sand"), "#dcbf92", "#86632a"], [t("Grafit", "Graphite"), "#c9ccd3", "#54575e"],
];

const bright = matchMedia("(prefers-color-scheme: light)");
const theme = () => (bright.matches ? "light" : "dark");
const clamp = (value, low, high) => Math.min(Math.max(value, low), high);
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

/* ---- rozmieszczenie ---- */

/** Rodziny z panel.js: obok siebie dzielą wyspę. Pozostałe elementy mają własne. */
const KIN = { start: "nav", search: "nav", assistant: "nav", apps: "nav", tray: "aside", status: "aside", clock: "aside", desktop: "aside" };
const WIDTH = { start: 30, search: 30, assistant: 30, apps: 78, meters: 92, tray: 24, status: 52, clock: 48, title: 88, desktop: 12 };
const AUTO = { weather: 150, music: 232, github: 300, limits: 190, openbot: 160 }; // szerokość, gdy styl jej nie podaje
const [SQUARE, GAP, RIM, APART] = [36, 6, 3, 10]; // obrazek, odstęp, brzeg wyspy, odstęp między częściami paska
const MOST = 0.34; // największa skala szerokości widgetów
const [ROOM, TALL] = [844, 206]; // podgląd w okienku

/** Elementy jednej części paska po kolei, liczone od zera. */
function pack(names, islands, width) {
  const [at, runs] = [[], []];
  let [x, run] = [0, null];
  const close = () => {
    if (!run) return;
    x += RIM;
    run.w = x - run.x;
    run = null;
  };
  for (const name of names) {
    const kin = islands ? KIN[name] : undefined;
    if (run?.kin !== kin) close();
    if (x && !run) x += GAP;
    if (kin && !run) {
      runs.push((run = { x, w: 0, kin }));
      x += RIM;
    }
    at.push({ name, x, w: width(name) });
    x += width(name);
  }
  close();
  return { w: x, at, runs };
}

/** Gdzie na podglądzie stoi każdy element i szkło pod nimi. Widgety są w skali, a gdy się nie mieszczą, maleje dla wszystkich. */
function plan({ bar, widths }, { room = ROOM, gone = [], auto, most = MOST }) {
  const islands = bar.look === "islands";
  const pad = islands ? 10 : 8;
  const areas = AREAS.map((area) => bar[area].filter((name) => !gone.includes(name)));
  const real = (name) => (widths[name] ?? auto[name]) - PICTURE;
  const rows = (k) => areas.map((names) => pack(names, islands, (name) => (name in EDGES ? SQUARE + real(name) * k : WIDTH[name])));
  const spare = room - 2 * (pad + APART) - rows(0).reduce((all, { w }) => all + w, 0);
  const wide = areas.flat().filter((name) => name in EDGES).reduce((all, name) => all + real(name), 0);
  const k = clamp(spare / (wide || 1), 0.05, most);
  const [left, center, right] = rows(k);
  const end = room - pad - right.w;
  const middle = Math.max(Math.min((room - center.w) / 2, end - APART - center.w), pad + left.w + APART);
  const [at, runs] = [new Map(), []];
  [[left, pad], [center, middle], [right, end]].forEach(([row, from], index) => {
    for (const { name, x, w } of row.at) at.set(name, { x: from + x, w, area: AREAS[index] });
    for (const { x, w } of row.runs) runs.push({ x: from + x, w });
  });
  return { at, runs: islands ? runs : [{ x: 0, w: room }], k };
}

/** Styl z elementem przestawionym przed `next`, a bez niego na koniec części `area`. */
function put(style, name, area, next) {
  const bar = { ...style.bar };
  for (const one of AREAS) bar[one] = bar[one].filter((other) => other !== name);
  bar[area].splice(next ? bar[area].indexOf(next) : bar[area].length, 0, name);
  return { ...style, bar };
}

/** Wszystkie miejsca, w których element może stanąć, od lewej. */
function places(style, name, gone) {
  return AREAS.flatMap((area) => [...style.bar[area].filter((other) => other !== name && !gone.includes(other)), null].map((next) => put(style, name, area, next)));
}

const sized = (style, name, width) => ({ ...style, widths: { ...style.widths, [name]: width } });
/** Szerokość, którą program przyjmie: między samym obrazkiem a najwęższym napisem nie ma nic. */
function fitting(name, width) {
  const [low, high] = EDGES[name];
  return name !== "weather" && width < (PICTURE + low) / 2 ? PICTURE : clamp(Math.round(width), low, high);
}

/* ---- wygląd ---- */

function paint(node, { glass, colors, corners }) {
  const plain = PLAIN[theme()];
  const { accent, tint } = colors[theme()];
  const mix = (tint ?? plain.tint).slice(1).match(/../g).map((part) => parseInt(part, 16)).join(" ");
  node.style.setProperty("--accent", accent ?? plain.accent);
  node.style.setProperty("--tint", `rgb(${mix} / ${glass ?? plain.glass}%)`);
  node.style.setProperty("--round", `${corners * 0.83}px`);
}

/** Miniatura stylu: sam układ paska i półki. */
function sketch(style) {
  const { bar, dock, corners } = style;
  const islands = bar.look === "islands";
  const docked = dock.apps && bar.edge === "top";
  const [high, tall] = [250, bar.height * 1.1];
  const y = bar.edge === "top" ? (islands ? 14 : 0) : high - tall - (islands ? 14 : 0);
  const { at, runs } = plan(style, { gone: docked ? ["apps"] : [], auto: AUTO });
  const box = (x, top, w, h, round, look) => `<rect class="${look}" x="${x.toFixed(1)}" y="${top.toFixed(1)}" width="${w.toFixed(1)}" height="${h.toFixed(1)}" rx="${Math.min(round, h / 2).toFixed(1)}"/>`;
  const glass = [...runs, ...[...at].filter(([name]) => islands && !KIN[name]).map(([, place]) => place)];
  const marks = [...at].map(([name, { x, w }]) => {
    const [size, middle] = [tall * 0.38, y + tall / 2];
    if (name === "apps") return [0, 1, 2].map((i) => box(x + 7 + i * 23, middle - size / 2, size, size, 5, "mark")).join("");
    if (name === "start") return box(x + (w - size) / 2, middle - size / 2, size, size, 5, "main");
    if (name === "desktop") return "";
    const wide = Math.min(w - 8, w * 0.7);
    return w < 40 ? box(x + (w - size) / 2, middle - size / 2, size, size, size / 2, "mark") : box(x + (w - wide) / 2, middle - tall * 0.1, wide, tall * 0.2, 9, "mark");
  });
  const [icon, count] = [dock.icon * 1.05, docked ? 8 : 5];
  const width = count * (icon + 8) + 12;
  const [left, low] = [(ROOM - width) / 2, bar.edge === "top" ? high - icon - 32 : y - icon - 28];
  return `<svg viewBox="0 0 ${ROOM} ${high}" preserveAspectRatio="xMidYMid slice" aria-hidden="true">${glass.map(({ x, w }) => box(x, y, w, tall, islands ? corners * 1.2 : 0, "pane")).join("")}${marks.join("")}${
    box(left, low, width, icon + 20, corners * 1.5, "pane")}${Array.from({ length: count }, (_, i) => box(left + 10 + i * (icon + 8), low + 10, icon, icon, icon * 0.26, i ? "mark" : "main")).join("")}</svg>`;
}

/* ---- dział ---- */

/** `on(part)` mówi, czy część jest włączona, `say(text)` pokazuje kłopot pod podglądem, a `grows` pozwala podglądowi rosnąć z oknem. */
export function createStyles({ stage, on, say, tell, grows = false }) {
  const bar = stage.querySelector(".bar");
  const shelf = stage.querySelector(".shelf");
  const landing = bar.querySelector(".landing");
  const size = stage.querySelector(".size");
  const pieces = new Map([...bar.querySelectorAll("[data-piece]")].map((node) => [node.dataset.piece, node]));
  const auto = { ...AUTO }; // pogodę dopasowuje `fill`
  for (const name of Object.keys(EDGES)) pieces.get(name).append(el("i", "brim before"), el("i", "brim after"));
  for (const [name, node] of pieces) {
    node.ariaLabel = NAMES[name];
    node.classList.toggle("lone", !KIN[name]);
  }

  let style = null; // to, co widać: obecny styl razem ze zmianami, o których program jeszcze nie wie
  let known = null; // ostatnia odpowiedź programu
  let held = null; // trzymany element albo jego brzeg
  let layout = null; // ostatnie rozmieszczenie
  let content = { items: [], groups: [], full: false };

  /* ---- rozmowa z programem ---- */

  let turn = 0; // każda nowsza zmiana unieważnia odpowiedzi na wcześniejsze
  let line = Promise.resolve(); // polecenia idą po kolei, żeby starszy styl nie zapisał się na nowszym
  let timer = 0;
  let last = 0;
  const flying = new Set(); // własne zmiany w drodze; program ogłasza je wszystkim, więc nam też

  /** Wysyła polecenie i pokazuje stan, który wrócił. Obiecuje, czy się udało. */
  function send(name, args, stale = () => false) {
    const mine = (turn += 1);
    const step = line.then(async () => {
      try {
        if (stale()) return false;
        const next = await invoke(name, args);
        if (name !== "styles_state") say("");
        if (mine === turn) adopt(next);
        return true;
      } catch (reason) {
        say(String(reason));
        const next = await invoke("styles_state").catch(() => null);
        if (mine === turn) adopt(next);
        return false;
      }
    });
    line = step;
    return step;
  }

  function flush() {
    if (!timer) return;
    clearTimeout(timer);
    timer = 0;
    last = performance.now();
    const wanted = style;
    flying.add(wanted);
    send("styles_change", { style: wanted }, () => style !== wanted).finally(() => flying.delete(wanted)); // gdy czekał w kolejce, a jest już nowszy
  }

  /** Zmiana od razu na podglądzie, a do programu najwyżej raz na 150 ms; ostatnia zawsze. */
  function change(next, now = false) {
    if (same(next, style)) return draw();
    style = next;
    turn += 1;
    draw();
    show();
    timer ||= setTimeout(flush, Math.max(0, last + 150 - performance.now()));
    if (now) flush();
  }

  /** Polecenie po niewysłanych jeszcze zmianach. */
  function order(name, args) {
    flush();
    return send(name, args);
  }

  function ask() {
    if (!timer && !held) send("styles_state");
  }

  function adopt(next) {
    if (!next) return;
    if (held) return (held.later = next);
    known = next;
    style = next.style;
    draw();
    show();
  }

  /** Pasek wyłączony: program podaje stronom krawędź dolną, choć styl mówi co innego. */
  const alike = (told, ours = style) => same(on("bar") ? told : { ...told, bar: { ...told.bar, edge: ours.bar.edge } }, ours);

  /* ---- podgląd ---- */

  const docked = () => style.dock.apps && style.bar.edge === "top" && on("bar") && on("shelf");
  const gone = () => (docked() ? ["apps"] : []);
  const room = () => stage.clientWidth || ROOM;
  let [scale, tall] = [1, TALL];

  /** W dużym oknie cały podgląd rośnie i maleje razem z miejscem, a gdy okno jest wysokie, jest też trochę wyższy. */
  function fit() {
    const main = stage.parentNode;
    const wide = main.clientWidth - 2 * parseFloat(getComputedStyle(main).paddingLeft);
    scale = clamp(wide / ROOM, 0.6, 1.5);
    tall = Math.round(clamp((innerHeight * 0.3) / scale, TALL, 250));
    stage.style.zoom = scale;
    stage.style.setProperty("--scale", scale);
    stage.style.setProperty("--high", `${tall}px`);
    if (!held) draw();
  }
  if (grows) new ResizeObserver(fit).observe(stage.parentNode);

  function draw() {
    if (!style) return;
    const { edge, look, height } = style.bar;
    const top = edge === "top";
    const h = Math.round(height * 0.9);
    const off = look === "islands" ? 9 : 0;
    Object.assign(stage.dataset, { edge, look });
    stage.toggleAttribute("data-docked", docked());
    bar.inert = !on("bar"); // niewidocznego paska nie da się układać także z klawiatury
    paint(stage, style);
    const low = !on("bar") ? 44 : top ? 9 : off + h + 8;
    for (const [name, value] of Object.entries({ h, top: top ? off : tall - off - h, low, icon: style.dock.icon * 0.75 })) stage.style.setProperty(`--${name}`, `${value}px`);
    stage.style.setProperty("--zoom", style.dock.zoom);
    stock();
    arrange(style);
    if (held) return;
    // Tabulator chodzi po elementach tak, jak stoją. `moveBefore` nie gubi przy tym skupienia ani ruchu.
    let next = landing;
    for (const name of [...layout.at.keys()].reverse()) {
      const node = pieces.get(name);
      if (node.nextElementSibling !== next) bar.moveBefore ? bar.moveBefore(node, next) : bar.insertBefore(node, next);
      next = node;
    }
  }

  /** Ustawia elementy na pasku; trzymany idzie za kursorem, a w jego miejscu zostaje obrys. */
  function arrange(shown) {
    layout = plan(shown, { room: room(), gone: gone(), auto, most: held ? held.k : MOST });
    stage.style.setProperty("--k", layout.k.toFixed(4));
    for (const [name, node] of pieces) {
      const place = layout.at.get(name);
      node.hidden = !place && !(name === "apps" && docked());
      if (!place) continue;
      if (held?.name !== name || held.side) {
        node.style.setProperty("--x", `${place.x.toFixed(1)}px`);
        node.style.setProperty("--w", `${place.w.toFixed(1)}px`);
      } else {
        landing.style.setProperty("--x", `${place.x.toFixed(1)}px`);
        landing.style.setProperty("--w", `${place.w.toFixed(1)}px`);
      }
      node.classList.toggle("narrow", name in EDGES && place.w < (name === "weather" ? 46 : 66));
      node.classList.toggle("roomy", name === "weather" && place.w > 92);
    }
    const panes = [...bar.querySelectorAll(".run")];
    layout.runs.forEach(({ x, w }, index) => {
      const pane = panes[index] ?? bar.insertBefore(el("i", "run"), bar.firstChild);
      pane.style.setProperty("--x", `${x.toFixed(1)}px`);
      pane.style.setProperty("--w", `${w.toFixed(1)}px`);
      pane.hidden = false;
    });
    for (const pane of panes.slice(layout.runs.length)) pane.hidden = true;
  }

  let stocked = "";
  /** Półka ze skrótami. Gdy jest dokiem, stoją na niej też otwarte programy, a przypięte mają pod sobą kropkę. */
  function stock() {
    const together = docked();
    const bin = on("trash");
    const key = JSON.stringify([together, bin, content]);
    if (key === stocked) return;
    stocked = key;
    const { items, groups } = content;
    const pinned = items.slice(0, 9);
    const icons = pinned.map((item) => {
      if (item.target.startsWith("dockyard:gap:")) return el("i", "gap");
      const icon = iconFor(item);
      icon.classList.toggle("runs", together && groups.some((group) => stands(item, group)));
      return icon;
    });
    const running = (together ? groups.filter((group) => !items.some((item) => stands(item, group))) : groups).slice(0, together ? 4 : 3);
    const apps = pieces.get("apps");
    if (together) for (const name of ["--x", "--w"]) apps.style.removeProperty(name);
    apps.replaceChildren(...(running.length ? running.map(iconFor) : together ? [] : [el("i"), el("i"), el("i")]));
    apps.classList.toggle("none", together && !running.length);
    shelf.replaceChildren(...(icons.length || together ? icons : [el("small", "", { textContent: t("Pusta półka", "Empty shelf") })]));
    if (together) shelf.append(apps);
    else if (apps.parentNode !== bar) bar.insertBefore(apps, landing);
    if (bin) shelf.append(el("i", "gap"), trashIcon(content.full));
    pieces.get("title").querySelector("b").textContent = groups.find(({ active }) => active)?.name ?? t("Program", "Program");
  }

  /** Okienko na podglądzie otwiera się przy swoim elemencie, tak jak na pulpicie. */
  function aim(key) {
    const anchor = { start: "start", search: "search", quick: "status", calendar: "clock", preview: "apps" }[key];
    stage.classList.remove("covered");
    if (!anchor || !layout) return;
    const pop = stage.querySelector(`.pop.${key}`);
    const [width, wide] = [pop.offsetWidth, room()];
    const place = layout.at.get(anchor);
    const left = !place || place.area === "center" ? (wide - width) / 2 : clamp(place.x + (place.w - width) / 2, 10, wide - width - 10);
    pop.style.left = `${left}px`;
    const [from, to] = [shelf.offsetLeft - shelf.offsetWidth / 2, shelf.offsetLeft + shelf.offsetWidth / 2];
    const beside = left > to || left + width < from;
    const above = style.bar.edge === "top" && bar.offsetTop + bar.offsetHeight + 8 + pop.offsetHeight < shelf.offsetTop;
    stage.classList.toggle("covered", !beside && !above && !(key === "preview" && docked()));
  }

  /* ---- układanie ---- */

  let pointed = "";
  let arranging = false; // czy układa się też klawiaturą
  let keyed = false; // ostatnio rządziła klawiatura
  let dropped = false; // puszczenie po przeciągnięciu to nie kliknięcie
  stage.addEventListener("pointerdown", () => (dropped = false), { capture: true });

  /** Co da się zrobić z elementem pod kursorem albo pod klawiaturą. */
  function hint() {
    const name = pointed || pieces.get(document.activeElement?.dataset?.piece)?.dataset.piece;
    if (!on("bar") || !name || gone().includes(name)) return null;
    const wide = name in EDGES;
    const keys = keyed && !pointed;
    const text = keys ? `${t("strzałki przesuwają", "arrow keys move")}${wide ? t(", a z Shiftem zmieniają szerokość", ", and Shift changes the width") : ""}` : `${t("złap i przesuń", "grab and drag")}${wide ? t(", a za brzeg zmień szerokość", ", and the edge changes the width") : ""}`;
    return { name: NAMES[name], text, keys };
  }

  const width = (name) => style.widths[name] ?? Math.round(auto[name]);

  bar.addEventListener("pointerdown", (event) => {
    const node = event.target.closest("[data-piece]");
    if (held || event.button || !node) return;
    keyed = false;
    const name = node.dataset.piece;
    const brim = event.target.closest(".brim");
    held = { node, name, side: !brim ? 0 : brim.classList.contains("before") ? -1 : 1, from: [event.clientX, event.clientY], k: layout.k, start: layout.at.get(name), id: event.pointerId, next: style };
    // Brzeg trzyma wskaźnik sam, bo inaczej dwuklik trafiłby w cały element.
    (brim ?? node).setPointerCapture(event.pointerId);
  });

  bar.addEventListener("pointermove", (event) => {
    if (held?.id !== event.pointerId) return;
    const by = [event.clientX - held.from[0], event.clientY - held.from[1]].map((way) => way / scale);
    if (!held.moved) {
      if (Math.hypot(...by) < (held.side ? 2 : 4)) return;
      lift();
    }
    held.side ? stretch(by[0]) : carry(by);
  });

  function lift() {
    const { node, name, side } = held;
    held.moved = true;
    stage.classList.add(side ? "sizing" : "moving");
    stage.classList.remove("covered");
    node.classList.add("held");
    if (side) return (held.width = width(name));
    // Dla każdego miejsca środek elementu, gdyby tam stał. Wygrywa najbliższe, więc nic nie miga na granicy.
    held.spots = places(style, name, gone()).map((next) => {
      const { x, w } = plan(next, { room: room(), gone: gone(), auto, most: held.k }).at.get(name);
      return { next, middle: x + w / 2 };
    });
  }

  function carry([dx, dy]) {
    const { node, start, spots } = held;
    const x = clamp(start.x + dx, 4, room() - start.w - 4);
    const [top, high] = [bar.offsetTop, bar.offsetHeight];
    node.style.setProperty("--x", `${x}px`);
    node.style.setProperty("--y", `${clamp(dy, 4 - top, tall - high - top - 4)}px`);
    const middle = x + start.w / 2;
    held.next = spots.reduce((best, spot) => (Math.abs(spot.middle - middle) < Math.abs(best.middle - middle) ? spot : best)).next;
    arrange(held.next);
  }

  function stretch(dx) {
    const { name, side, k } = held;
    held.next = sized(style, name, fitting(name, held.width + (side * dx) / k));
    arrange(held.next);
    measure(name, held.next.widths[name]);
  }

  let fading = 0;
  /** Szerokość przy zmienianym elemencie. `brief`: zniknie sama. */
  function measure(name, value, brief = false) {
    clearTimeout(fading);
    size.textContent = value === null ? t("dopasowana", "fitted") : value === PICTURE && name !== "weather" ? `${value} px, ${t("sam obrazek", "picture only")}` : `${value} px`;
    const { x, w } = layout.at.get(name);
    size.classList.add("shown");
    size.style.setProperty("--x", `${clamp(x + w / 2, size.offsetWidth / 2 + 6, room() - size.offsetWidth / 2 - 6)}px`);
    if (brief) fading = setTimeout(() => size.classList.remove("shown"), 1100);
  }

  /** Puszcza element. Po rezygnacji nic nie idzie do programu, a po zmianie stylu z zewnątrz też nie, bo cofnęłoby ją. */
  function settle(keep) {
    const { node, moved, next, later, outrun } = held;
    held = null;
    dropped = Boolean(moved);
    node.classList.remove("held");
    node.style.removeProperty("--y");
    stage.classList.remove("moving", "sizing");
    size.classList.remove("shown");
    if (keep && moved && !outrun && !same(next, style)) change(next, true);
    else if (later) adopt(later);
    else if (moved) draw();
    tell();
  }
  bar.addEventListener("pointerup", ({ pointerId }) => held?.id === pointerId && settle(true));
  for (const name of ["pointercancel", "lostpointercapture"]) bar.addEventListener(name, ({ pointerId }) => held?.id === pointerId && settle(false));

  bar.addEventListener("dblclick", ({ target }) => {
    const name = target.closest(".brim")?.parentNode.dataset.piece;
    if (!name) return;
    change(sized(style, name, null), true);
    measure(name, null, true);
  });

  bar.addEventListener("keydown", (event) => {
    const step = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
    const name = event.target.dataset.piece;
    if (!arranging || !step || !name || held || event.ctrlKey || event.altKey) return;
    event.preventDefault();
    keyed = true;
    if (!event.shiftKey) {
      const spots = places(style, name, gone());
      const now = spots.findIndex(({ bar: spot }) => AREAS.every((area) => same(spot[area].filter(seen), style.bar[area].filter(seen))));
      if (spots[now + step]) change(spots[now + step]);
    } else if (name in EDGES) {
      const [now, low] = [width(name), EDGES[name][0]];
      const narrow = name !== "weather" && now + step * 10 < low;
      const next = !narrow ? fitting(name, now + step * 10) : step < 0 && now <= low ? PICTURE : low;
      change(sized(style, name, next));
      measure(name, next, true);
    }
    tell();
  });
  const seen = (name) => !gone().includes(name);

  // Zanim Escape zamknie okno, odkłada to, co się właśnie dzieje.
  addEventListener("keydown", (event) => {
    if (event.key !== "Escape" || !(held || naming || box.querySelector(".asking"))) return;
    event.stopImmediatePropagation();
    if (held) return settle(false);
    if (naming) return label(false);
    for (const tile of box.querySelectorAll(".asking")) doubt(tile, false);
  }, { capture: true });

  for (const [name, node] of pieces) {
    node.addEventListener("pointerenter", () => ((pointed = name), tell()));
    node.addEventListener("pointerleave", () => ((pointed = ""), tell()));
    node.addEventListener("focus", () => ((keyed ||= node.matches(":focus-visible")), tell()));
    node.addEventListener("blur", tell);
  }

  /** Klawiaturą układa się tylko w Wyglądzie: w innych działach te same części mają pod podglądem swoje karty. */
  function byKeys(yes) {
    arranging = yes;
    if (held) settle(false);
    pointed = "";
    keyed = false;
    stage.ariaHidden = yes ? null : "true";
    for (const node of pieces.values()) node.tabIndex = yes ? 0 : -1;
  }

  /* ---- wybór stylu ---- */

  const box = el("div", "styles");
  const flaws = el("ul", "flaws");
  const mend = el("div", "mend");
  const title = el("div", "heading");
  const tabs = el("div", "chips", { role: "group", ariaLabel: t("Część wyglądu", "Part of the look") });
  title.append(tabs, mend);

  const press = (text, look, run) => {
    const button = el("button", look, { type: "button", textContent: text });
    button.addEventListener("click", run);
    return button;
  };
  const note = el("small");
  const field = el("input", "", { type: "text", maxLength: 40, placeholder: t("Nazwa stylu", "Style name"), ariaLabel: t("Nazwa stylu", "Style name"), spellcheck: false });
  const keep = el("button", "act main", { textContent: t("Zapisz", "Save") });
  const form = el("form");
  form.append(field, keep, press(t("Anuluj", "Cancel"), "quiet", () => label(false)));
  const changed = el("div");
  changed.append(note, press(t("Przywróć", "Restore"), "quiet", () => use(known.base)), press(t("Zapisz jako własny", "Save as own"), "quiet", () => label(true)));
  mend.append(changed, form);
  let naming = false;

  const base = () => known?.styles.find(({ id }) => id === known.base);
  function label(yes) {
    naming = yes;
    show();
    if (!yes) return;
    field.value = base()?.own ? base().style.name : "";
    keep.disabled = !field.value.trim();
    field.focus();
    field.select();
  }
  field.addEventListener("input", () => (keep.disabled = !field.value.trim()));
  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    const text = field.value.trim();
    if (!text || keep.disabled) return;
    keep.disabled = true;
    if (await order("styles_save", { name: text })) label(false);
    else keep.disabled = false;
  });

  function use(id) {
    clearTimeout(timer); // niewysłana zmiana i tak zaraz zniknie
    timer = 0;
    naming = false;
    // Od razu na ekranie, żeby zmiana zrobiona przed odpowiedzią dotyczyła już tego stylu.
    style = known.styles.find((one) => one.id === id).style;
    known = { ...known, style, base: id, changed: false };
    draw();
    show();
    send("styles_use", { id });
  }

  const cross = '<svg viewBox="0 0 20 20" aria-hidden="true"><path d="m6 6 8 8M14 6l-8 8"/></svg>';
  function tile({ id, own, style: look }) {
    const tile = el("div", "style");
    const button = el("button", "use", { title: look.about });
    const thumb = el("span", "thumb", { innerHTML: sketch(look) });
    paint(thumb, look);
    const words = el("span", "about-style");
    words.append(el("b", "", { textContent: look.name }), el("small", "by", { textContent: own ? look.author || t("własny", "own") : `${t("od", "from")} ${look.author}` }), el("small", "", { textContent: look.about || (own ? t("Zapisany na tym komputerze", "Saved on this computer") : "") }));
    button.append(thumb, words);
    button.addEventListener("click", () => use(id));
    button.dataset.id = id;
    tile.append(button);
    if (own) {
      const remove = el("button", "extra", { title: t("Usuń styl", "Delete style"), ariaLabel: `${t("Usuń styl", "Delete style")} ${look.name}`, innerHTML: cross });
      remove.addEventListener("click", () => doubt(tile, true));
      const sure = el("div", "sure");
      const buttons = el("span");
      buttons.append(press(t("Usuń", "Delete"), "act main", () => order("styles_remove", { id })), press(t("Zostaw", "Keep"), "quiet", () => doubt(tile, false)));
      sure.append(el("b", "", { textContent: `${t("Usunąć styl", "Delete style")} ${look.name}?` }), buttons);
      tile.append(remove, sure);
    }
    return tile;
  }
  function doubt(tile, yes, focus = true) {
    tile.classList.toggle("asking", yes);
    tile.querySelector(".use").inert = yes;
    if (focus) tile.querySelector(yes ? ".sure .quiet" : ".extra").focus();
  }

  const folder = el("button", "folder", { innerHTML: '<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M3 6.2c0-1 .7-1.7 1.7-1.7h3l1.8 2h5.8c1 0 1.7.7 1.7 1.7v5.6c0 1-.7 1.7-1.7 1.7H4.7c-1 0-1.7-.7-1.7-1.7Z"/><path d="M10 9.2v3.6M8.2 11h3.6"/></svg>' });
  const words = el("span");
  words.append(el("b", "", { textContent: t("Otwórz folder ze stylami", "Open the styles folder") }), el("small", "", { textContent: t("Styl to plik: możesz go komuś wysłać, a od kogoś wrzucić tutaj.", "A style is a file: you can send it to someone, and put one from someone here.") }));
  folder.append(words);
  folder.addEventListener("click", () => invoke("styles_folder").catch((reason) => say(String(reason))));

  /* ---- dopasowanie ---- */

  const knobs = [];
  /** Wiersz z nazwą i kontrolką. `read` odświeża go z obecnego stylu i mówi, czy ma teraz sens. */
  function knob(text, control, read) {
    const row = el("div", "knob");
    row.append(el("b", "", { textContent: text }), ...[control].flat());
    knobs.push(() => (row.hidden = read() === false));
    return row;
  }

  function slide(text, [min, max, step], unit, read, write, fits = () => true) {
    const range = el("input", "", { type: "range", min, max, step, ariaLabel: text });
    const value = el("output");
    range.addEventListener("input", () => change(write(range.valueAsNumber)));
    return knob(text, [range, value], () => {
      const now = read(style);
      if (range.valueAsNumber !== now) range.value = now;
      range.style.setProperty("--at", (now - min) / (max - min));
      value.textContent = range.ariaValueText = unit(now);
      return fits();
    });
  }

  function choice(text, options, read, write, fits = () => true) {
    const buttons = options.map(([value, label]) => {
      const button = press(label, "quiet", () => change(write(value)));
      button.dataset.value = value;
      return button;
    });
    const chips = el("div", "chips", { role: "group", ariaLabel: text });
    chips.append(...buttons);
    return knob(text, chips, () => {
      for (const button of buttons) button.ariaPressed = String(button.dataset.value === String(read(style)));
      return fits();
    });
  }

  const onBar = (more) => ({ ...style, bar: { ...style.bar, ...more } });
  const onDock = (more) => ({ ...style, dock: { ...style.dock, ...more } });
  const percent = (value) => `${value}%`;
  const px = (value) => `${value} px`;

  const own = el("input", "own", { type: "color", title: t("Własny kolor", "Own colour"), ariaLabel: t("Własny kolor akcentu", "Own accent colour") });
  const swatches = ACCENTS.map(([name, dark, light]) => {
    const swatch = el("button", "swatch", { title: name, ariaLabel: name });
    swatch.addEventListener("click", () => tinted(dark, light));
    return swatch;
  });
  const tinted = (dark, light) => change({ ...style, colors: { dark: { ...style.colors.dark, accent: dark }, light: { ...style.colors.light, accent: light } } });
  own.addEventListener("input", () => tinted(...["dark", "light"].map((one) => (one === theme() ? own.value : readable(own.value, one)))));
  const palette = el("div", "palette", { role: "group", ariaLabel: t("Kolor akcentu", "Accent colour") });
  palette.append(...swatches, own);
  const accents = knob(t("Akcent", "Accent"), palette, () => {
    const now = style.colors[theme()].accent ?? PLAIN[theme()].accent;
    const at = ACCENTS.findIndex((accent) => accent[bright.matches ? 2 : 1] === now);
    swatches.forEach((swatch, index) => {
      swatch.style.setProperty("--color", ACCENTS[index][bright.matches ? 2 : 1]);
      swatch.ariaPressed = String(index === at);
    });
    own.classList.toggle("picked", at < 0);
    if (own.value !== now) own.value = now;
  });

  const panel = (text, rows) => {
    const [group, list] = [el("section", "group"), el("div", "panel")];
    list.append(...rows);
    group.append(el("h2", "", { textContent: text }), list);
    return group;
  };
  const [paints, layouts, rest] = [el("div", "pair"), el("div", "pair"), el("div")];
  paints.append(
    panel(t("Kolor", "Colour"), [accents]),
    panel(t("Szkło i rogi", "Glass and corners"), [
      slide(t("Szkło", "Glass"), [0, 100, 1], percent, ({ glass }) => glass ?? PLAIN[theme()].glass, (glass) => ({ ...style, glass })),
      slide(t("Zaokrąglenia", "Rounding"), [0, 20, 1], px, ({ corners }) => corners, (corners) => ({ ...style, corners })),
    ]),
  );
  const zoomRow = slide(t("Powiększenie", "Zoom"), [1, 2, 0.05], (zoom) => `${zoom.toLocaleString(locale)}×`, ({ dock: { zoom } }) => zoom, (zoom) => onDock({ zoom }), () => on("shelf"));
  rest.append(
    panel(t("Półka", "Shelf"), [
      slide(t("Ikony na półce", "Icons on the shelf"), [24, 64, 1], px, ({ dock: { icon } }) => icon, (icon) => onDock({ icon }), () => on("shelf")),
      zoomRow,
    ]),
    panel(t("Menu i okna", "Menu and windows"), [
      choice(t("Menu programów", "Program menu"), [["menu", "Start"], ["launchpad", "Launchpad"]], ({ launcher }) => launcher, (launcher) => ({ ...style, launcher }), () => on("bar") && on("launchpad")),
      choice(t("Wygląd okien", "Window look"), [["tiles", "Dockyard"], ["columns", "macOS"]], ({ files }) => files, (files) => ({ ...style, files })), // Pliki, Centrum sterowania i Centrum Dockyard
    ]),
  );
  layouts.append(
    panel(t("Pasek", "Bar"), [
      choice(t("Miejsce", "Position"), [["bottom", t("Na dole", "At the bottom")], ["top", t("U góry", "At the top")]], ({ bar: { edge } }) => edge, (edge) => ({ ...onBar({ edge }), dock: { ...style.dock, apps: style.dock.apps && edge === "top" } })),
      choice(t("Szkło paska", "Bar glass"), [["islands", t("Wyspy", "Islands")], ["strip", t("Jeden pas", "One strip")]], ({ bar: { look } }) => look, (look) => onBar({ look })),
      choice(t("Otwarte programy", "Open programs"), [[false, t("Na pasku", "On the bar")], [true, t("Na półce", "On the shelf")]], ({ dock: { apps } }) => apps, (apps) => onDock({ apps }), () => style.bar.edge === "top" && on("shelf")),
      slide(t("Wysokość paska", "Bar height"), [28, 48, 1], px, ({ bar: { height } }) => height, (height) => onBar({ height })),
      knob(t("Przycisk Start", "Start button"), createStart({ bit: pieces.get("start"), say }), () => on("bar")),
    ]),
    rest,
  );
  // Powiększenie widać dopiero pod kursorem, więc na czas zmiany podgląd pokazuje je sam.
  const zoom = zoomRow.querySelector("input");
  let showing = 0;
  zoom.addEventListener("input", () => {
    stage.classList.add("zooming");
    clearTimeout(showing);
    showing = setTimeout(() => stage.classList.remove("zooming"), 1200);
  });

  /* Style, kolory i układ to osobne części, żeby wybór stylu nie mieszał się z jego zmienianiem. Zmiany zapisuje się z każdej. */
  const looks = el("div");
  looks.append(box, flaws);
  const faces = [[t("Style", "Styles"), looks], [t("Kolory i szkło", "Colours and glass"), paints], [t("Układ", "Layout"), layouts]].map(([text, node]) => {
    const tab = press(text, "quiet", () => face(node));
    tabs.append(tab);
    return { tab, node };
  });
  function face(now) {
    for (const { tab, node } of faces) {
      node.hidden = node !== now;
      tab.ariaPressed = String(node === now);
    }
    if (title.isConnected) title.parentNode.parentNode.scrollTop = 0;
  }
  face(looks);

  let listed = null;
  function show() {
    if (!style) return;
    for (const read of knobs) read();
    if (!known) return;
    const { styles, broken, base: id } = known;
    const list = JSON.stringify([styles, theme()]);
    if (list !== listed) {
      listed = list;
      box.replaceChildren(...styles.map(tile), folder);
    }
    for (const button of box.querySelectorAll(".use")) button.ariaPressed = String(button.dataset.id === id);
    naming &&= known.changed;
    note.textContent = `${t("Zmieniono styl", "Changed style")} ${base()?.style.name ?? ""}`;
    changed.hidden = !known.changed || naming;
    form.hidden = !naming;
    flaws.hidden = !broken.length;
    flaws.replaceChildren(...broken.map(({ file, reason }) => {
      const flaw = el("li");
      flaw.append(el("b", "", { textContent: file }), ` ${reason}`);
      return flaw;
    }));
  }
  changed.hidden = form.hidden = flaws.hidden = true;
  onLook(({ style: told }) => {
    if (!style) {
      style = told;
      draw();
      show();
    } else if (!timer && !alike(told) && ![...flying].some((ours) => alike(told, ours))) {
      // Zmienił go ktoś inny, na przykład asystent.
      if (held) held.outrun = true;
      send("styles_state");
    }
  });
  bright.addEventListener("change", () => {
    listed = null;
    draw();
    show();
  });
  addEventListener("focus", ask); // plik mógł w tym czasie trafić do folderu

  return {
    nodes: [title, ...faces.map(({ node }) => node)],
    ask,
    aim,
    byKeys,
    hint,
    dropped: () => dropped,
    flush,
    stop() {
      if (held) settle(false);
      flush();
      if (naming) label(false);
      for (const tile of box.querySelectorAll(".asking")) doubt(tile, false, false);
    },
    refresh() {
      draw();
      show();
    },
    /** Skróty, otwarte programy i pogoda, takie jak naprawdę. */
    fill(more) {
      const { weather, ...rest } = more;
      content = { ...content, ...rest };
      if (weather) {
        const pen = document.createElement("canvas").getContext("2d");
        pen.font = '13px "Segoe UI Variable Text", "Segoe UI", sans-serif';
        auto.weather = clamp(Math.round(92 + pen.measureText(weather).width), ...EDGES.weather);
      }
      if (!held) draw();
    },
  };
}

/** Ten sam kolor, ale czytelny na oknach drugiego motywu. */
function readable(hex, theme) {
  const parts = hex.slice(1).match(/../g).map((part) => parseInt(part, 16));
  const light = () => 0.2126 * parts[0] + 0.7152 * parts[1] + 0.0722 * parts[2];
  const [goal, far] = theme === "light" ? [0, () => light() > 120] : [255, () => light() < 130];
  for (let step = 0; step < 20 && far(); step += 1) parts.forEach((part, index) => (parts[index] = part + (goal - part) * 0.1));
  return `#${parts.map((part) => Math.round(part).toString(16).padStart(2, "0")).join("")}`;
}
