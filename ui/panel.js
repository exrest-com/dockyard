import { orb } from "./agent.js";
import { ago, count, face, GITHUB, sentence, SIGNS } from "./changes.js";
import { el, iconFor, invoke, label, listen, onLook, onShift, reconcile, warms } from "./common.js";
import { onWheel } from "./level.js";
import { createNext } from "./events-next.js";
import { createLife, skyOf } from "./life.js";
import { createLimits, shapeOf } from "./limits-bar.js";
import { createMeters } from "./meters.js";
import { createBell } from "./notices-bar.js";
import { createOpenbot } from "./openbot-bar.js";
import { CALM, pace, rest } from "./pace.js";
import { createMemory } from "./panel-memory.js";
import { createPill } from "./pill.js";
import { follow, NEXT, NOTE, paintCover, position, press, PREVIOUS, TOGGLE } from "./player.js";
import { beside, degrees, describe, facts, slowly, useUnit } from "./sky.js";
import { paint as paintSign } from "./start-icon.js";
import { locale, t } from "./words.js";

// Program sprawdza, czy pasek działa; gdy zamilknie, wraca pasek Windows.
listen("ping", () => invoke("alive"), { target: { kind: "AnyLabel", label } });

const $ = (id) => document.getElementById(id);
const nodes = new Map();
let parts = {}; // co jest włączone w centrum
let groups = [];
let look = null; // { style, docked }: gdzie co stoi i jak wygląda

/** Prostokąt kafelka; program ustawia nad nim podgląd okien. */
function areaOf(node) {
  const { x, y, width, height } = node.getBoundingClientRect();
  return { x, y, width, height };
}

function createApp({ target, name }) {
  const button = el("button", "tile");
  button.append(iconFor({ target, name }), el("span", "mark"));
  button.addEventListener("pointerenter", () => invoke("hover_app", { target, area: areaOf(button) }));
  button.addEventListener("click", () => invoke("click_app", { target, area: areaOf(button) }));
  button.addEventListener("contextmenu", (event) => {
    event.stopPropagation();
    invoke("app_menu", { target, item: null });
  });
  return button;
}

function updateApp(button, { name, windows, active }) {
  const label = windows.length > 1 ? `${name} (${t("okna", "windows")}: ${windows.length})` : windows[0].title;
  button.ariaLabel = label;
  button.title = windows.length > 1 && parts.preview ? "" : label; // przy kilku oknach dymek zasłaniałby ich podgląd
  button.classList.toggle("active", active);
  button.classList.toggle("many", windows.length > 1);
}

let laid = "";
/** Bez `next` układa pasek od nowa, na przykład po zmianie stylu. */
function showGroups(next) {
  groups = next ?? groups;
  const here = look?.docked ? [] : groups; // resztę trzyma dok
  $("apps").hidden = !here.length;
  reconcile($("apps"), nodes, here, createApp, updateApp);
  const name = groups.find(({ active }) => active)?.name ?? "";
  $("title").hidden = !name;
  $("title").title = $("title").firstElementChild.textContent = name;
  // Tytuły okien zmieniają się nieraz co chwilę, jak postęp pobierania, a miejsca na pasku od nich nie zależą.
  const shape = JSON.stringify([here.map(({ target }) => target), name]);
  if (next && shape === laid) return;
  laid = shape;
  lay();
}

const networks = { wifi: "Wi-Fi", wired: t("Sieć przewodowa", "Wired network"), none: t("Brak internetu", "No internet") };

let status = null;

function showStatus(next) {
  if (!next) return;
  status = next;
  const { volume, muted, network, battery, charging } = status;
  const silent = volume === null || muted || volume === 0;
  $("network").dataset.kind = network;
  $("sound").dataset.level = silent ? "mute" : volume < 50 ? "low" : "high";

  const cell = $("battery");
  const other = cell.hidden !== (battery === null);
  cell.hidden = battery === null;
  cell.classList.toggle("charging", charging);
  cell.classList.toggle("low", battery !== null && battery <= 20 && !charging);
  cell.style.setProperty("--charge", `${battery ?? 0}%`);

  const sound = volume === null ? t("Brak urządzenia audio", "No audio device") : muted ? t("Dźwięk wyciszony", "Sound muted") : `${t("Głośność", "Volume")} ${volume}%`;
  const parts = [t("Centrum sterowania", "Control center"), networks[network], sound];
  if (battery !== null) parts.push(`${t("Bateria", "Battery")} ${battery}%${charging ? t(", ładuje się", ", charging") : ""}`);
  aboutStatus = parts.join("\n");
  drawHint();

  $("level").textContent = volume === null ? "–" : muted ? 0 : volume;
  if (other) lay(); // bateria poszerza swoją wyspę
}

/** Głośność samego odtwarzacza; kreska, gdy nie ma czego ściszać. */
function showLoudness(now) {
  if (player !== (now?.player ?? null)) drops.music(); // ruch był dla poprzedniego
  player = now?.player ?? null;
  const level = !now || now.muted ? 0 : now.level;
  $("music-volume").lastElementChild.textContent = now ? level : "–";
  $("music-volume").style.setProperty("--at", level / 100);
}

/* ---- układ ---- */

const EDGE = 8; // odstęp od brzegu ekranu
const APART = 12; // między środkiem a bokami
const LOW = 42; // na niższym pasku tekst ma jeden wiersz zamiast dwóch
const TIGHT = 150; // węższa muzyka i GitHub pokazywałyby strzępki tekstu, więc zostaje sam obrazek
const SCRAP = 30; // na krótszy skrawek tekstu szkoda miejsca
const LOUD = 420; // tyle zajmuje nowość z GitHuba, o ile jest miejsce
/** Elementy z jednej rodziny dzielą wyspę, gdy stoją obok siebie. Pozostałe są wyspami same. */
const KIN = { start: "nav", search: "nav", assistant: "nav", apps: "nav", tray: "aside", status: "aside", notices: "aside", clock: "aside", desktop: "aside" };
const KIN_NAMES = { nav: t("Aplikacje", "Apps"), aside: "System" };
/** Kto pierwszy dostaje miejsce. Gdy brakuje go nawet na najmniejsze widgety, znikają od końca. */
const ORDER = ["title", "weather", "music", "github", "limits", "openbot", "meters"];
/** Coraz węższe zegary i limity. „tight” to przy limitach same liczby obok pierścieni. */
const SHAPES = { meters: [[], ["bare"], ["bare", "few"]], limits: [[], ["short"], ["short", "tight"], ["bare"], ["bare", "few"]] };
const WORDY = 300; // długa nazwa miejscowości nie rozpycha paska
const LONE = 86; // węższe limity to same pierścienie wszystkich kont, a węższy OpenBot sam znak
const BRIEF = 110; // na krótszy napis obok znaku OpenBota szkoda miejsca

const areas = { left: $("left"), center: $("center"), right: $("right") };
const pieces = Object.fromEntries([...document.querySelectorAll("[data-piece]")].map((node) => [node.dataset.piece, node]));
const dividers = [...document.querySelectorAll(".divider")];
const isles = new Map(); // pierwszy element → wyspa rodziny
let cell = 34; // wysokość przycisku
/** Wyspa: to samo, co na pasku, ale w pigułce (pill.js). */
const pill = createPill({ areas, changed: () => (moveMusic(), runMeters(), showLife(), calmDown()) });
const sideOf = (name) => look?.style.bar.center.includes(name) ? "center" : look?.style.bar.left.includes(name) ? "left" : "right";
/** Czy ten element paska teraz widać. */
const sees = (name) => visible && pill.sees(sideOf(name));

/** `moveBefore` przenosi bez przerywania ruchu, a zwykłe wstawienie zaczęłoby go od nowa. */
function fill(box, list) {
  list.forEach((node, index) => {
    const next = box.children[index] ?? null;
    if (next === node) return;
    if (box.moveBefore && node.isConnected) box.moveBefore(node, next);
    else box.insertBefore(node, next);
  });
}

function isleOf(name) {
  const kin = KIN[name];
  if (!isles.has(name)) isles.set(name, el(kin, "island glass group", { ariaLabel: KIN_NAMES[kin] }));
  return isles.get(name);
}

/** Ustawia elementy tak, jak chce styl. */
function arrange() {
  const { bar } = look.style;
  const used = new Set();
  for (const [side, box] of Object.entries(areas)) {
    const row = []; // wyspy i samodzielne widgety
    const inside = new Map(); // wyspa → jej elementy
    let isle = null;
    let kin = null;
    for (const name of bar[side]) {
      used.add(name);
      if (KIN[name] !== kin || !kin) {
        kin = KIN[name];
        isle = kin ? isleOf(name) : pieces[name];
        row.push(isle);
        if (kin) inside.set(isle, []);
      }
      if (kin) inside.get(isle).push(...(name === "apps" ? [dividers[0], pieces.apps, dividers[1]] : [pieces[name]]));
    }
    fill(box, row);
    for (const [node, list] of inside) fill(node, list);
  }
  fill($("spare"), Object.keys(pieces).filter((name) => !used.has(name)).map((name) => pieces[name]));
  for (const [name, node] of isles) {
    if (node.childElementCount) continue;
    node.remove();
    isles.delete(name);
  }
}

const widthOf = (node) => node.getBoundingClientRect().width;

const sizes = { meters: { key: "" }, limits: { key: "" } };
/** Szerokości zegarów w każdym wyglądzie. Liczby w nich niczego nie przesuwają, więc wystarczy zmierzyć raz na zestaw podpisów. */
function meterSizes(box) {
  const known = sizes[box.id];
  const names = box.id === "limits" ? [shapeOf(box)] : [...box.querySelectorAll(".meter:not([hidden]) > span")].map((node) => node.textContent);
  const key = [cell, look.style.bar.height < LOW, look.style.bar.look, ...names].join();
  if (known.key !== key) {
    const before = box.className;
    box.style.width = "";
    known.list = SHAPES[box.id].map((shape) => {
      box.classList.remove("short", "tight", "bare", "few");
      box.classList.add(...shape);
      return box.offsetWidth;
    });
    box.className = before;
    known.key = key;
  }
  return known.list;
}

/** Pasek po starcie od razu stoi tak, jak przed zamknięciem, a treść wchodzi na swoje miejsca. */
const memory = createMemory(`bar ${label}`, ["weather", "github", "limits", "openbot"], (name) => [look.style.bar.look, look.style.bar.height, look.style.widths[name]].join(), () => lay());

/** Ile widget chce miejsca (`want`), ile musi mieć (`min`) i ile weźmie z danego (`fit`). */
function widget(node) {
  const usual = measured(node);
  const kept = memory.width(usual.name);
  return kept ? { ...usual, want: kept, fit: (room) => (kept <= room ? kept : usual.fit(room)) } : usual;
}

function measured(node) {
  const { widths } = look.style;
  const name = node.dataset.piece;
  if (name === "meters") {
    const list = meterSizes(node);
    // W pigułce podpisy zajęłyby połowę miejsca; mówią je dymki.
    return { name, node, want: list[look.style.bar.island ? 1 : 0], min: list.at(-1), fit: (room) => list.find((width) => width <= Math.min(room, look.style.bar.island ? list[1] : Infinity)) };
  }
  if (name === "limits") {
    const list = meterSizes(node);
    const [whole, tight, bare, few] = [list[0], ...list.slice(-3)];
    // Liczby są ważniejsze od podanej szerokości: przy trzecim koncie nie znikają, dopóki na pasku jest na nie miejsce.
    const want = widths.limits === null ? whole : widths.limits < LONE ? bare : Math.max(widths.limits, tight);
    // Podana szerokość to najwyżej tyle. Widget jest tak szeroki jak to, co w nim widać, bo zapas rozsuwałby pierścienie.
    const fit = (room) => list.find((width) => width <= Math.min(want, room));
    return { name, node, want, min: few, fair: bare, fit };
  }
  if (name === "music" || name === "github") {
    const small = cell + 8;
    const quiet = name === "music" && look.style.bar.island && node.classList.contains("idle"); // w pigułce szkoda miejsca na „Nic nie gra”
    const chosen = quiet ? small : widths[name] ?? (name === "music" ? 232 : 300);
    const want = chosen < TIGHT ? small : chosen;
    return { name, node, want, min: small, fit: (room) => (Math.min(want, room) < TIGHT ? small : Math.min(want, room)) };
  }
  node.style.width = "";
  node.classList.remove("small", "tight");
  const natural = widthOf(node);
  if (name === "openbot") {
    const small = cell + 8;
    const chosen = widths.openbot ?? Infinity;
    const list = openbot.widths([cell, look.style.bar.height < LOW, look.style.bar.look].join());
    if (list) {
      // Widget jest tak szeroki jak twarze, które się w nim mieszczą, bo zapas zostawiałby puste szkło.
      const fit = (room) => (chosen <= small ? small : (list.find((width) => width <= Math.min(chosen, room)) ?? small));
      return { name, node, natural: Infinity, want: fit(Infinity), min: small, fit };
    }
    const want = widths.openbot === null ? natural : widths.openbot < LONE ? small : Math.min(widths.openbot, natural);
    const least = Math.min(natural, BRIEF);
    return { name, node, natural, want, min: small, fit: (room) => (Math.min(want, room) < least ? small : Math.min(want, room)) };
  }
  // Bez napisu obok stopni nie ma czym wypełnić szerszego pola.
  const bare = name === "weather" && $("weather-text").hidden;
  const want = name !== "weather" ? Math.min(natural, 240) : bare ? Math.min(widths.weather ?? natural, natural) : (widths.weather ?? Math.min(natural, WORDY));
  const min = Math.min(want, 64);
  // Gdy na opis pogody zostałoby tylko parę liter, widget od razu zwija się do obrazka i stopni.
  const legible = bare ? natural : name === "weather" ? natural - widthOf($("weather-text")) + SCRAP : 0;
  return { name, node, natural, want, min, fit: (room) => (room < want && room < legible ? min : Math.min(want, room)) };
}

/** Dzieli miejsce między widgety: ważniejszy bierze, ile chce, byle dla reszty zostało chociaż najmniej. Zwraca resztę. */
function allot(widgets, room, gap) {
  const queue = [...widgets].sort((a, b) => ORDER.indexOf(a.name) - ORDER.indexOf(b.name));
  let least = queue.reduce((sum, { min }) => sum + min + gap, 0);
  while (queue.length && least > room) {
    const out = queue.pop();
    least -= out.min + gap;
    out.width = 0;
  }
  // Oba limity są ważniejsze od szerokiego sąsiada, ale nie od samej jego obecności.
  for (const one of queue) {
    const more = (one.fair ?? one.min) - one.min;
    if (least + more > room) continue;
    one.min += more;
    least += more;
  }
  for (const one of queue) {
    least -= one.min + gap;
    one.room = room - least - gap;
    one.width = one.fit(one.room);
    room -= Math.round(one.width) + gap;
  }
  return room;
}

/** Rozdziela szerokość paska. Najpierw chudną i znikają widgety, a dopiero potem ubywa widocznych programów. */
function lay() {
  const whole = document.body.clientWidth;
  if (!look || !whole) return;
  const gap = look.style.bar.look === "strip" ? 4 : 8;
  const sum = (list, of) => list.reduce((all, one) => all + of(one) + gap, 0);
  document.body.style.setProperty("--gap", `${gap}px`);

  const { apps } = pieces;
  const tile = apps.firstElementChild?.offsetWidth ?? 0;
  apps.style.width = `${apps.childElementCount * tile}px`;
  const island = look.style.bar.island;
  const [left, center, right] = Object.values(areas).map((box) => {
    const all = [...box.children]
      .filter((node) => !node.hidden && (node.dataset.piece || node.offsetWidth))
      .map((node) => (node.dataset.piece ? widget(node) : { node, width: widthOf(node) }));
    const widgets = all.filter(({ fit }) => fit);
    // `load` to wyspy, które nie chudną, każda z odstępem; `least` dolicza najmniejsze widgety.
    const load = sum(all.filter(({ fit }) => !fit), ({ width }) => Math.round(width));
    return { all, widgets, load, least: load + sum(widgets, ({ min }) => min) };
  });
  const rows = [left, center, right];
  const inner = whole - 2 * (EDGE + APART);
  const span = (load) => Math.max(0, load - gap); // bez odstępu za ostatnią wyspą
  if (island) return layPill(rows, { gap, tile, whole });

  const over = rows.reduce((all, { load }) => all + span(load), 0) - inner;
  if (over > 0 && tile) {
    const lost = Math.min(apps.childElementCount, Math.ceil(over / tile)) * tile; // całe kafelki, nie połówki
    apps.style.width = `${apps.childElementCount * tile - lost}px`;
    const row = rows.find(({ all }) => all.some(({ node }) => node.contains(apps)));
    row.all.find(({ node }) => node.contains(apps)).width -= lost;
    row.load -= lost;
    row.least -= lost;
  }

  let share = 0; // szerokość lewej strony, gdy coś stoi na środku
  let middle = 0;
  if (!center.all.length) {
    // Pusty środek: boki dzielą się całym paskiem.
    const free = allot([...left.widgets, ...right.widgets], inner + 2 * gap - left.load - right.load, gap);
    left.free = right.free = free;
  } else {
    const kept = inner + gap - 2 * span(Math.max(left.least, right.least)) - center.load;
    const most = inner + gap - span(left.load) - span(right.load) - center.load;
    allot(center.widgets, Math.min(most, Math.max(kept, center.least - center.load)), gap);
    middle = span(center.load + sum(center.widgets.filter(({ width }) => width), ({ width }) => width));
    // Środek stoi na środku ekranu, dopóki któryś bok nie potrzebuje więcej niż połowę reszty.
    share = Math.min(Math.max((inner - middle) / 2, span(left.load)), inner - middle - span(right.load));
    left.free = allot(left.widgets, Math.round(share) + gap - left.load, gap);
    right.free = allot(right.widgets, Math.round(inner - middle - share) + gap - right.load, gap);
    center.free = 2 * Math.max(0, Math.min(left.free, right.free));
  }

  for (const { widgets, free } of rows) for (const one of widgets) place(one, free);
  // Stałych wysp nic nie ściśnie, a przy pustym środku bok może zająć więcej niż połowę paska.
  for (const [side, { all }] of [["left", left], ["right", right]]) {
    const firm = all.filter(({ fit, width }) => width && !(fit && center.all.length));
    areas[side].style.minWidth = `${span(sum(firm, ({ width }) => width))}px`;
  }
  const grown = span(sum(center.all.filter(({ width }) => width), ({ width }) => width)) - middle;
  align(left.all, center.all, right.all, { gap, whole, start: EDGE + share + APART - grown / 2 });
  for (const { name, node, width } of [left, center, right].flatMap(({ all }) => all)) if (width && !node.classList.contains("loud")) memory.keep(name, width);
  runMeters();
}

/** W pigułce wszystko stoi obok siebie, więc jest jedna wspólna reszta miejsca, a pustych miejsc nie ma. */
function layPill(rows, { gap, tile, whole }) {
  const { apps } = pieces;
  const room = pill.room(whole) + gap - rows.reduce((all, { load }) => all + load, 0);
  const least = rows.reduce((all, { load, least }) => all + least - load, 0);
  if (room < least && tile) {
    const lost = Math.min(apps.childElementCount, Math.ceil((least - room) / tile)) * tile;
    apps.style.width = `${apps.childElementCount * tile - lost}px`;
    const isle = rows.flatMap(({ all }) => all).find(({ node }) => node.contains(apps));
    if (isle) isle.width -= lost;
  }
  // Szersza nowość z GitHuba zmieniałaby kształt całej pigułki.
  allot(rows.flatMap(({ widgets }) => widgets), room, gap);
  for (const one of rows.flatMap(({ widgets }) => widgets)) place(one, 0);
  const seen = (row) => row.all.filter(({ width }) => width).map(({ node, width }) => ({ node, width: Math.round(width * 100) / 100 }));
  for (const box of Object.values(areas)) box.style.minWidth = "";
  for (const { name, node, width } of rows.flatMap(({ all }) => all)) {
    node.style.marginRight = "";
    if (width) memory.keep(name, width);
  }
  pill.fit({ left: seen(rows[0]), center: seen(rows[1]), right: seen(rows[2]) });
  runMeters();
}

/** Nadaje widgetowi jego szerokość. */
function place(one, free) {
  const { name, node, natural, room } = one;
  let { width } = one;
  const back = node.classList.contains("gone");
  node.classList.toggle("gone", !width);
  if (!width) return;
  if (name === "meters" || name === "limits") {
    const shape = SHAPES[name][sizes[name].list.findIndex((least) => least <= width)] ?? SHAPES[name].at(-1);
    for (const look of ["short", "tight", "bare", "few"]) node.classList.toggle(look, shape.includes(look));
    if (name === "limits") node.style.width = `${width}px`;
  } else if (name === "music" || name === "github") {
    const small = width < TIGHT;
    // Nowość rozsuwa się tylko na wolne miejsce, nikogo nie ściska.
    if (node.classList.contains("loud") && !small) one.width = width = Math.max(width, Math.min(LOUD, width + Math.max(0, free)));
    const turned = node.classList.contains("small") !== small;
    node.classList.toggle("small", small);
    node.style.setProperty("--room", `${Math.max(width, room)}px`);
    node.style.setProperty("--wide", `${width}px`);
    if (turned && name === "music") moveMusic();
  } else {
    // Bez podanej szerokości tekst mieści się co do ułamka piksela.
    if (width !== natural) node.style.width = `${width}px`;
    const text = $("weather-text");
    if (name === "openbot") {
      const small = width === cell + 8;
      node.classList.toggle("small", small);
      const list = openbot.widths([cell, look.style.bar.height < LOW, look.style.bar.look].join());
      const count = small || !list ? 1 : list.length - Math.max(0, list.findIndex((one) => one <= width + 0.5));
      openbot.show(count, small);
      if (back) openbot.move(); // znowu jest dla niego miejsce
    }
    if (name === "weather") node.classList.toggle("small", text.hidden ? width < Math.floor(natural) : text.clientWidth < Math.min(SCRAP, text.scrollWidth));
  }
}

/** Ustawia tapetę za każdym szkłem tak, żeby zgrywała się z pulpitem. */
function align(left, center, right, { gap, whole, start }) {
  const seen = (list) => list.filter(({ width }) => width);
  // `at` dostaje odległość szkła od lewego i prawego brzegu elementu, bo limity mają w sobie kilka szkieł.
  const put = ({ name, node, width }, at, shift = 0) => {
    const panes = name === "limits" ? [...node.children] : [node];
    const spots = panes.map((pane) => (pane === node ? [0, 0] : [pane.offsetLeft, Math.round(width) - pane.offsetLeft - pane.offsetWidth]));
    panes.forEach((pane, index) => pane.style.setProperty("--at-x", at(...spots[index])));
    node.style.marginRight = shift ? `${shift}px` : "";
  };
  let at = EDGE;
  for (const one of seen(left)) {
    put(one, (before) => `${-at - before}px`);
    at += Math.round(one.width) + gap;
  }
  at = EDGE;
  let shift = 0; // napisy obok zegara stoją na całych pikselach, bo między nimi się rozmywają
  for (const one of seen(right).reverse()) {
    put(one, (before, after) => `calc(100% + ${at + after}px)`, shift);
    at += Math.round(one.width) + gap;
    shift = Math.round(one.width) - one.width;
  }
  at = start;
  for (const one of seen(center)) {
    put(one, (before, after) => `calc(50% + ${Math.round(whole / 2 - at - (one.width + before - after) / 2)}px)`);
    at += one.width + gap;
  }
}

/* ---- głośność kółkiem myszy ---- */

/* Nad muzyką kółko ścisza sam odtwarzacz, a nad ikonami dźwięku cały komputer. */
let player = null; // czyją głośność widać
const wheels = {
  music: async (by) => player && invoke("music_turn", { id: player, by }),
  status: (by) => invoke("quick_set", { change: { what: "turn", by } }),
};
let aboutStatus = "";

/** Dymek wyskakuje przy kursorze, więc podczas kręcenia zasłaniałby głośność. Odtwarzacz załatwia to w stylach. */
function drawHint() {
  const box = $("status");
  box.title = box.classList.contains("turning") ? "" : aboutStatus;
}

const drops = Object.fromEntries(Object.entries(wheels).map(([id, send]) => [id, onWheel($(id), send, drawHint)]));

/* ---- zegar ---- */

const time = new Intl.DateTimeFormat(locale, { hour: "2-digit", minute: "2-digit" });
const date = new Intl.DateTimeFormat(locale, { weekday: "short", day: "numeric", month: "short" });
const full = new Intl.DateTimeFormat(locale, { dateStyle: "full" });
const next = createNext(); // następne wydarzenie dzisiaj, gdy jest połączony kalendarz

/** Ten sam napis wpisany drugi raz też kosztuje, a zegar pyta co sekundę. */
const write = (node, what, text) => node[what] !== text && (node[what] = text);

function tick() {
  const now = new Date();
  write($("time"), "textContent", time.format(now));
  write($("pill-mini").firstElementChild, "textContent", time.format(now));
  write($("date"), "textContent", date.format(now));
  write($("clock"), "title", [full.format(now), next(now)].filter(Boolean).join("\n"));
  setTimeout(tick, 1000 - now.getMilliseconds());
}

for (const button of document.querySelectorAll("[data-system]")) {
  button.addEventListener("click", () => invoke("system", { action: button.dataset.system }));
}
/** `about`: o kim ma być okienko, które umie być o jednym koncie. */
function opens(button, name, about = null) {
  button.addEventListener("click", (event) => {
    const face = name === "openbot" ? openbot.faceAt(event) : null;
    invoke("open_popup", { name, area: areaOf(face?.node ?? button), about: face?.id ?? about });
  });
  warms(button, name);
}
for (const button of document.querySelectorAll("[data-popup]")) {
  opens(button, button.dataset.popup);
}
addEventListener("contextmenu", () => invoke("show_menu", { target: null }));

/* ---- asystent ---- */

$("assistant").prepend(orb());
const turns = { own: null, other: null }; // kto teraz steruje komputerem: { name, timer }
let active = false; // inna aplikacja właśnie wykonuje polecenie
let voice = null; // { phase, phrase, problem, mic }

/** Świeci, gdy ktoś pracuje. Po `limit` ciszy gaśnie samo, bo inne aplikacje nie mówią, że skończyły. */
function glow(who, name, limit) {
  clearTimeout(turns[who]?.timer);
  turns[who] = name && { name, timer: limit && setTimeout(() => glow(who), limit) };
  showAssistant();
}

function showAssistant() {
  const { own, other } = turns;
  const { phase = "off", phrase = "", problem, mic } = voice ?? {};
  const button = $("assistant");
  const before = button.hidden;
  const foreign = Boolean(other && !own); // nie widać jej w rozmowie, więc klik ją zatrzymuje
  button.classList.toggle("working", Boolean(own || other));
  button.classList.toggle("outside", foreign);
  // Wyłączony wraca, gdy steruje inna aplikacja, bo tym przyciskiem się ją zatrzymuje.
  button.hidden = !parts.assistant && !foreign;
  // Pasek Windows jest schowany, więc tylko ta kropka i podpowiedź mówią, że mikrofon działa.
  button.classList.toggle("mic", Boolean(mic));
  $("pill").classList.toggle("mic", Boolean(mic)); // w pigułce ten przycisk bywa schowany
  pill.hold(foreign);
  const name = phrase.charAt(0).toUpperCase() + phrase.slice(1);
  const phases = { waiting: t(`Czeka na „${name}”`, `Waiting for “${name}”`), connecting: t("Łączy się", "Connecting"), listening: t("Słucha", "Listening"), thinking: t("Pracuje", "Working"), speaking: t("Mówi", "Speaking"), dictating: t("Zapisuje, co mówisz", "Writing down what you say") };
  const hearing = problem || phases[phase] || "";
  button.title = button.ariaLabel = foreign
    ? t(`${other.name} steruje komputerem. Kliknij, aby zatrzymać. ${hearing}`, `${other.name} is controlling the computer. Click to stop. ${hearing}`).trim()
    : `${t("Asystent", "Assistant")}${hearing && ". "}${hearing}`;
  if (button.hidden !== before) lay();
}
warms($("assistant"), "assistant");
$("assistant").addEventListener("click", () => {
  invoke($("assistant").classList.contains("outside") ? "agent_stop" : "toggle_assistant");
});
listen("agent", ({ payload }) => {
  const { kind, on, name, by } = payload;
  if (kind === "voice") return hark(payload);
  if (kind === "outside") active = on;
  if (kind === "outside" || by) glow("other", name ?? by, active ? 0 : 12_000);
  else if (kind === "think" && !turns.own) return; // spóźnione, już po pracy
  else if (["user", "text", "say", "step", "think"].includes(kind)) glow("own", t("Asystent", "Assistant"), 60_000);
  else if (["done", "error", "reset"].includes(kind)) glow("own");
  else if (kind === "stopped") glow("other", (active = null));
});

function hark(next) {
  voice = next;
  showAssistant();
}
invoke("agent_state").then((state) => hark(state?.voice));

/* ---- żywe tło ---- */

const life = createLife($("life"), { span: () => pill.span($("life").clientWidth) });
/** Pod okienkiem pigułki nie widać, a na Starcie nie ma ona własnego szkła. */
/** Pod okienkiem i pod cudzym oknem widać najwyżej zegar, więc reszta nie ma dla kogo się ruszać. */
function calmDown() {
  rest(!visible || ["mini", "under"].includes(pill.mode));
}

function showLife() {
  life.show(visible && look?.style.bar.look === "strip" && !["under", "sunk"].includes(pill.mode));
}

/* ---- praca na plikach ---- */

let copied = null; // procent, o ile coś się kopiuje, przenosi albo usuwa
function showCopying() {
  const ring = $("copying");
  const gone = copied === null || !look?.style.bar.island;
  if (!gone) {
    ring.style.setProperty("--done", copied / 100);
    ring.title = t(`Praca na plikach: ${copied}%`, `Working on files: ${copied}%`);
  }
  if (ring.hidden === gone) return;
  ring.hidden = gone;
  if (look) lay();
}
listen("files-progress", ({ payload }) => ((copied = payload), showCopying()), { target: { kind: "AnyLabel", label } });

/* ---- pogoda ---- */

let drawn = "";
let retry = 0;
let forecasts = 0;
let pause = 5_000; // zaraz po starcie sieć bywa jeszcze niegotowa, więc pierwsza powtórka jest szybka
async function showWeather() {
  clearTimeout(retry);
  const turn = (forecasts += 1);
  try {
    const weather = await invoke("weather");
    if (turn !== forecasts) return; // tymczasem zmieniło się miejsce albo wygląd
    const { place, show_place, options, data } = weather;
    pause = 5_000;
    if (!data) return memory.settle("weather");
    const now = data.current;
    const { icon } = describe(now.weather_code, now.is_day);
    useUnit(options?.unit);
    const known = facts(weather);
    life.sky(skyOf(now.weather_code, Boolean(now.is_day)));
    if (icon !== drawn) { // ten sam obrazek nie zaczyna ruchu od nowa
      $("weather-icon").innerHTML = drawn = icon;
      slowly($("weather-icon"));
    }
    $("weather-now").textContent = degrees(now.temperature_2m);
    $("weather-text").textContent = beside(weather, known);
    $("weather-text").hidden = !$("weather-text").textContent;
    // Dymek mówi wszystko, niezależnie od tego, co jest na pasku.
    const signed = show_place || options?.beside === "place";
    const today = [known.range && `${t("Dziś", "Today")} ${known.range}`, known.rain].filter(Boolean).join(", ");
    $("weather").title = [`${signed ? `${place.name}: ` : ""}${degrees(now.temperature_2m)}, ${known.text}`, known.feels, today].filter(Boolean).join("\n");
    memory.settle("weather");
    lay();
  } catch (reason) {
    if (turn !== forecasts) return;
    // Zostaje ostatnia znana pogoda; kolejna próba za chwilę.
    $("weather").title = String(reason);
    if (!drawn) $("weather-text").textContent = t("Pogoda", "Weather"); // miejscowość jest ustawiona, tylko prognozy jeszcze nie ma
    lay();
    clearTimeout(retry); // pytania mogły się nałożyć, a czekać ma jedno
    retry = setTimeout(showWeather, pause);
    pause = Math.min(pause * 3, 60_000);
  }
}

$("weather-icon").innerHTML = describe(2, 1).icon;
slowly($("weather-icon"));
setInterval(showWeather, 5 * 60_000);
addEventListener("online", showWeather);
await listen("place", showWeather);
showWeather();

/* ---- muzyka ---- */

const calm = matchMedia("(prefers-reduced-motion: reduce)");
let music = { track: null };
let visible = false; // program mówi, kiedy pasek jest na ekranie
let told = false;
let still = () => {};
let ticking = 0;

$("music-cover").innerHTML = NOTE;
const keys = Object.fromEntries([...document.querySelectorAll("[data-press]")].map((key) => [key.dataset.press, key]));
keys.previous.innerHTML = PREVIOUS;
keys.toggle.innerHTML = TOGGLE;
keys.next.innerHTML = NEXT;

/** Porusza słupkami i paskiem postępu tylko wtedy, gdy jest co i komu pokazać. */
function moveMusic() {
  still();
  clearInterval(ticking);
  const { track } = music;
  if (!track) return;
  const line = () => $("music-line").style.setProperty("--at", track.duration ? position(track) / track.duration : 0);
  line();
  const bars = [...$("music-waves").children];
  if (!track.playing || !sees("music") || $("music").matches(".small, :hover, :focus-within")) return; // tu słupków nie widać
  ticking = setInterval(line, 1000);
  if (calm.matches) return bars.forEach((bar, i) => (bar.style.transform = `scaleY(${[0.5, 0.9, 0.65][i]})`));
  still = pace((now) => {
    const t = now / 1000;
    bars.forEach((bar, i) => {
      const wave = Math.sin(t * (5.1 + i * 1.7) + i * 2) + Math.sin(t * (8.3 - i * 1.3) + i);
      bar.style.transform = `scaleY(${(0.58 + wave * 0.2).toFixed(3)})`;
    });
  }, CALM);
}

for (const name of ["pointerenter", "pointerleave", "focusin", "focusout"]) $("music").addEventListener(name, () => requestAnimationFrame(moveMusic)); // po zmianie `:hover`

function showMusic(next) {
  music = next;
  const { track, starting } = music;
  const box = $("music");
  const before = box.classList.contains("idle");
  box.classList.toggle("idle", !track);
  life.play(Boolean(track?.playing));
  box.classList.toggle("starting", starting);
  box.classList.toggle("playing", Boolean(track?.playing));
  box.classList.toggle("timed", Boolean(track?.duration));
  $("music-open").title = [track?.title ?? t("Muzyka", "Music"), track?.artist, t("Kółko myszy zmienia głośność", "The mouse wheel changes the volume")].filter(Boolean).join("\n");
  if (!track) {
    $("music-title").textContent = t("Muzyka", "Music");
    $("music-artist").textContent = starting ? t("Włączam…", "Starting…") : t("Nic nie gra", "Nothing playing");
    keys.toggle.title = keys.toggle.ariaLabel = t("Puść muzykę", "Play music");
    keys.toggle.disabled = false;
  }
  $("music-open").ariaLabel = track ? `${t("Muzyka", "Music")}: ${track.title}` : t("Muzyka", "Music");
  paintCover($("music-cover"), track?.cover);
  if (track) {
    const { title, artist, playing, can } = track;
    $("music-title").textContent = title;
    $("music-artist").textContent = artist;
    keys.toggle.title = keys.toggle.ariaLabel = playing ? t("Pauza", "Pause") : t("Graj", "Play");
    keys.toggle.disabled = !(playing ? can.pause : can.play);
    keys.previous.disabled = !can.previous;
    keys.next.disabled = !can.next;
  }
  if (before === Boolean(track) && look?.style.bar.island) lay(); // pusta muzyka to w pigułce sama nuta
  moveMusic();
}

/** Gdy samo włączenie się nie uda, okienko muzyki pokaże, co można zrobić. */
async function startMusic() {
  try {
    await invoke("music_play");
  } catch {
    $("music-open").click();
  }
}

for (const [name, key] of Object.entries(keys)) {
  key.addEventListener("click", async () => {
    const { track } = music;
    if (!track) return startMusic();
    const { playing } = track;
    // Ikona zmienia się od razu, a prawdziwy stan przyjdzie zdarzeniem.
    if (name === "toggle") $("music").classList.toggle("playing", !playing);
    if (name !== "toggle") key.title = key.ariaLabel;
    try {
      await press(track, name === "toggle" ? (playing ? "pause" : "play") : name);
    } catch (reason) {
      showMusic(music);
      key.title = String(reason);
    }
  });
}

/* ---- GitHub ---- */

const SHOWN = 5500; // tyle widać jedną nowość, zanim przyjdzie następna
const SILENT = {
  missing: ["GitHub", t("Brak programu GitHub CLI", "GitHub CLI is missing")],
  signedOut: ["GitHub", t("Zaloguj się", "Sign in")],
  offline: ["GitHub", t("Brak połączenia", "No connection")],
};
const BROKEN = ["missing", "signedOut"]; // samo nie przejdzie, więc ważniejsze niż ostatnia zmiana
let latest = null; // zmiana, którą widać
let queue = []; // nowości czekające na pokazanie
let showing = 0;

/** Podmienia treść; przy nowości stara wyjeżdża do góry, a nowa wjeżdża od dołu. */
function putNews(title, text, picture, moving) {
  const line = el("span");
  line.append(el("b", "", { textContent: title }), el("small", "", { textContent: text }));
  const old = [...$("github-news").children];
  $("github-face").replaceChildren(...picture);
  if (!moving || calm.matches || !visible) return $("github-news").replaceChildren(line);
  $("github-news").append(line);
  const timing = { duration: 420, easing: "cubic-bezier(.22, 1, .36, 1)", fill: "both" };
  line.animate([{ transform: "translateY(28px)", opacity: 0 }, { transform: "none", opacity: 1 }], timing);
  for (const node of old) {
    node.animate([{ transform: "none", opacity: 1 }, { transform: "translateY(-28px)", opacity: 0 }], timing).finished.then(() => node.remove(), () => node.remove());
  }
  $("github-face").animate([{ scale: 0.7 }, { scale: 1.12, offset: 0.55 }, { scale: 1 }], { duration: 480, easing: "ease-out" });
}

function showChange(change, moving) {
  latest = change;
  const kind = el("span", `kind ${change.kind}`, { innerHTML: SIGNS[change.kind] });
  putNews(change.repo.split("/")[1], sentence(change), [face(change.repo, change.avatar), kind], moving);
  showAgo();
}

function showAgo() {
  $("github-ago").textContent = latest ? ago(latest.when) : "";
}

/** Nowości po kolei, każda przez chwilę na szerszym prostokącie. */
function nextNews() {
  clearTimeout(showing);
  showing = 0;
  if (!visible && queue.length) return; // poczekają, aż pasek wróci na ekran
  const change = queue.shift();
  $("github").classList.toggle("loud", Boolean(change));
  if (change) {
    showChange(change, true);
    showing = setTimeout(nextNews, SHOWN);
  }
  lay();
}

function showGithub({ on, ready, trouble, latest: newest, unread, arrived }) {
  const change = BROKEN.includes(trouble?.kind) ? null : newest;
  const box = $("github");
  box.hidden = !on;
  memory.settle("github");
  if (!on && look) memory.keep("github", 0); // odpowiedź bywa szybsza od wyglądu paska
  const badge = $("github-count");
  const more = unread > Number(badge.dataset.unread ?? 0);
  badge.hidden = !unread;
  badge.dataset.unread = unread;
  badge.textContent = unread > 99 ? "99+" : unread;
  if (more && visible && !calm.matches) badge.animate([{ scale: 0.5 }, { scale: 1.25, offset: 0.5 }, { scale: 1 }], { duration: 450, easing: "ease-out" });
  const news = unread ? count(unread, "nowa zmiana", "nowe zmiany", "nowych zmian", ["change", "changes"]) : "";
  if (arrived.length) {
    queue = [...queue, ...arrived].slice(-3);
    if (!showing) nextNews();
  } else if (change) {
    if (!showing && !queue.length && change.id !== latest?.id) showChange(change, false);
  } else {
    clearTimeout(showing);
    [latest, queue, showing] = [null, [], 0];
    box.classList.remove("loud");
    const [title, text] = trouble ? (SILENT[trouble.kind] ?? ["GitHub", trouble.message]) : ["GitHub", ready ? t("Brak zmian", "No changes") : t("Sprawdzam zmiany…", "Checking for changes…")];
    putNews(title, text, [el("span", "face", { innerHTML: GITHUB })], false);
    showAgo();
  }
  const words = change ? `${change.repo}\n${sentence(change)}` : $("github-news").innerText;
  box.title = [news, words].filter(Boolean).join("\n");
  box.ariaLabel = `GitHub. ${[news, words].filter(Boolean).join(". ")}`;
  lay();
}

setInterval(() => visible && showAgo(), 30_000);
await listen("github-news", ({ payload }) => showGithub(payload));
invoke("github_news").then((news) => {
  showGithub(news);
  $("github").offsetWidth; // pierwszy raz bez ruchu
  $("github").classList.remove("still");
});

/* ---- limity ---- */

const limits = createLimits($("limits"), () => lay(), (button, id) => opens(button, "limits", id), () => memory.settle("limits"));
setInterval(() => visible && parts.limits && limits.draw(), 30_000);

/* ---- OpenBot ---- */

const openbot = createOpenbot($("openbot"), () => lay(), () => memory.settle("openbot"));
setInterval(() => visible && parts.openbot && openbot.draw(), 30_000);

/* ---- powiadomienia ---- */

createBell($("notices")).catch((reason) => console.error(reason));

/* ---- zegary ---- */

const meters = createMeters(["CPU", "RAM", t("Dysk", "Disk"), "CPU °C", "GPU °C"], {
  every: 2000,
  calm: true,
  resized: () => lay(),
  open: (target) => invoke("launch", { target }).catch((reason) => console.error(reason)),
});
$("meters").append(...meters.nodes);

function showMeters(on) {
  $("meters").hidden = !on;
  lay();
}

/** Mierzy tylko wtedy, gdy jest co i komu pokazać. */
let measuring = false;
function runMeters() {
  const wanted = sees("meters") && !$("meters").hidden && !$("meters").classList.contains("gone");
  if (wanted === measuring) return;
  measuring = wanted;
  if (wanted) meters.start();
  else meters.stop();
}
const watch = new ResizeObserver(lay);
for (const node of [document.body, pieces.tray, pieces.status, pieces.notices, pieces.clock]) watch.observe(node);

// Dopiero tutaj, bo układ sięga po wszystko, co powyżej.
onLook((next) => {
  paintSign(document.querySelector('[data-piece="start"]'), next);
  look = next;
  pill.use(look.style);
  const { height, look: kind, island } = look.style.bar;
  const strip = kind === "strip";
  cell = Math.min(34, height - (strip ? 6 : 10));
  document.documentElement.style.setProperty("--cell", `${cell}px`);
  document.documentElement.classList.toggle("low", height < LOW);
  document.body.classList.toggle("glass", strip && !island);
  if (memory.width("github")) $("github").hidden = false; // czy jest włączony, wiadomo dopiero po chwili
  arrange();
  showGroups();
  life.use(look.style);
  showLife();
  showCopying();
  calmDown(); // w wyspie część z tego stoi, a po wyjściu z niej ma ruszyć
  moveMusic();
});

/** Po zmianie układu elementy wjeżdżają od środka paska ku bokom. */
onShift(() => {
  const middle = innerWidth / 2;
  for (const node of document.querySelectorAll(".area > *")) {
    const { left, width } = node.getBoundingClientRect();
    node.style.setProperty("--late", `${Math.round((Math.abs(left + width / 2 - middle) / middle) * 170)}ms`);
  }
});

/* ---- kiedy pasek jest na ekranie ---- */

await listen("shown", ({ payload }) => {
  visible = payload;
  told = true;
  calmDown();
  moveMusic();
  runMeters();
  showLife();
  if (visible) limits.draw();
  if (visible) openbot.draw();
  if (visible && queue.length && !showing) nextNews();
}, { target: { kind: "AnyLabel", label } });
follow(showMusic).then(() => {
  // Pierwszy raz bez ruchu: pasek ma się pojawić gotowy.
  $("music").offsetWidth;
  $("music").classList.remove("still");
});

tick();
await listen("groups", ({ payload }) => showGroups(payload));
await listen("status", ({ payload }) => showStatus(payload));
await listen("volume", ({ payload }) => status && showStatus({ ...status, volume: payload?.level ?? null, muted: payload?.muted ?? false }));
let loud = false; // czy przyszło już zdarzenie, nowsze od pierwszego odczytu
await listen("music-volume", ({ payload }) => {
  loud = true;
  showLoudness(payload);
});
invoke("music_volume").then((now) => loud || showLoudness(now)).catch((reason) => console.error(reason));
function showParts(next) {
  parts = next;
  $("weather").hidden = !parts.weather;
  $("music").hidden = !parts.music;
  $("limits").hidden = !parts.limits;
  $("openbot").hidden = !parts.openbot;
  $("notices").hidden = !parts.notices;
  showAssistant();
  showMeters(parts.meters);
  showGroups();
}
await listen("parts", ({ payload }) => showParts(payload));
const ready = await invoke("panel_ready");
if (!told) visible = ready.shown; // zdarzenie, które przyszło w międzyczasie, jest nowsze
calmDown();
moveMusic();
showLife();
pill.begin(Boolean(ready.covered), ready.popup ?? null);
groups = ready.groups;
showParts(ready.parts);
showStatus(ready.status);
