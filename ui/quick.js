import { el, iconFor, invoke, listen, onOpen, reconcile } from "./common.js";

const $ = (id) => document.getElementById(id);
const parser = document.createElement("template");
const drawing = (shapes, className = "") => {
  parser.innerHTML = `<svg viewBox="0 0 20 20" class="${className}" aria-hidden="true">${shapes}</svg>`;
  return parser.content.firstChild;
};
const speaker = () => drawing(`<path d="M3 8v4h2.8L9.5 15V5L5.8 8Z"/><path class="low" d="M12.2 7.8a3.2 3.2 0 0 1 0 4.4"/><path class="high" d="M14.5 5.6a6.2 6.2 0 0 1 0 8.8"/><path class="mute" d="m12.6 8 4 4m0-4-4 4"/>`, "speaker");
const microphone = () => drawing(`<rect x="7.5" y="3" width="5" height="9" rx="2.5"/><path d="M4.8 9.8a5.2 5.2 0 0 0 10.4 0M10 15v2.2"/><path class="slash" d="m4 3.5 12 13"/>`);
const sun = () => drawing(`<circle cx="10" cy="10" r="3.2"/><path d="M10 2.8v1.4m0 11.6v1.4M2.8 10h1.4m11.6 0h1.4M4.9 4.9l1 1m8.2 8.2 1 1m0-10.2-1 1m-8.2 8.2-1 1"/>`, "glyph");
const tick = () => drawing(`<path d="m5 10.4 3.3 3.3L15 7"/>`, "tick");
const signal = () => drawing(`<path class="bar3" d="M2.8 8.2a10.4 10.4 0 0 1 14.4 0"/><path class="bar2" d="M5.4 11a6.6 6.6 0 0 1 9.2 0"/><circle class="bar1 dot" cx="10" cy="14.4" r="1.4"/>`);

/* ---- polecenia ---- */

/** Wykonuje zmianę; powód niepowodzenia zostaje w karcie, której dotyczył. */
async function change(section, what, details) {
  const trouble = section.querySelector(".trouble");
  try {
    await invoke("quick_set", { change: { what, ...details } });
    trouble.textContent = "";
    return true;
  } catch (reason) {
    trouble.textContent = String(reason);
    return false;
  }
}

/** Zamyka okienko i otwiera wskazaną stronę ustawień Windows. */
const settings = (target) => invoke("open_from_popup", { target });

/* ---- suwaki ---- */

const QUIET = 400; // tyle po ruchu ręki nie słuchamy wartości, które właśnie do nas wracają

/** Wiersz z suwakiem. `show({ level, muted })` ustawia go z zewnątrz, `send(level)` wysyła ruch.
 *  Ruch suwaka zdejmuje wyciszenie, chyba że `held`. */
function strip({ lead, name, label, send, held = false }) {
  const row = el("div", "row strip");
  const middle = el("div", "middle");
  const range = el("input", "", { type: "range", min: 0, max: 100, step: 1, ariaLabel: label });
  const value = el("output", "", { ariaHidden: "true" });
  if (name) middle.append(el("small", "name", { textContent: name, title: name }));
  middle.append(range);
  row.append(lead, middle, value);

  let muted = false;
  function draw() {
    const level = range.valueAsNumber;
    range.style.setProperty("--at", level / 100);
    range.ariaValueText = `${level}%${muted ? ", wyciszone" : ""}`;
    value.textContent = level;
    row.classList.toggle("muted", muted);
  }

  // W drodze jest najwyżej jedno polecenie; kolejne ruchy czekają, a liczy się ostatni z nich.
  let wanted = null;
  let busy = false;
  async function push() {
    if (busy) return;
    busy = true;
    while (wanted !== null) {
      const level = wanted;
      wanted = null;
      await send(level);
    }
    busy = false;
    moved = performance.now(); // potwierdzenie tej zmiany może być jeszcze w drodze
  }

  let moved = -QUIET;
  let latest = null;
  let timer = 0;
  function show(state) {
    latest = state;
    clearTimeout(timer);
    const wait = busy ? QUIET : moved + QUIET - performance.now();
    if (wait > 0) return void (timer = setTimeout(() => show(latest), wait));
    muted = Boolean(state.muted);
    range.value = state.level;
    draw();
  }

  range.addEventListener("input", () => {
    moved = performance.now();
    muted = muted && (held || range.valueAsNumber === 0);
    draw();
    wanted = range.valueAsNumber;
    push();
  });
  let turned = 0;
  row.addEventListener("wheel", (event) => {
    event.preventDefault();
    turned += event.wheelDeltaY / 60; // ząbek myszy to zawsze 120, czyli 2%; gładzik daje drobniejsze ruchy
    const steps = Math.trunc(turned);
    if (!steps) return;
    turned -= steps;
    range.value = range.valueAsNumber + steps;
    range.dispatchEvent(new Event("input"));
  }, { passive: false });
  return { row, range, show };
}

/* ---- rozwijane listy ---- */

for (const button of document.querySelectorAll("button.open")) {
  button.append(drawing(`<path d="m6 8 4 4 4-4"/>`, "chevron"));
  button.ariaExpanded = "false";
  button.setAttribute("aria-controls", button.dataset.fold);
  button.addEventListener("click", () => unfold(button.ariaExpanded === "true" ? null : button.dataset.fold));
}

/** Naraz otwarta jest najwyżej jedna lista, żeby okienko nie urosło ponad ekran. */
function unfold(id) {
  if (id === "networks") showNetwork(known.network); // jeszcze zwinięta, więc układa się od nowa
  for (const button of document.querySelectorAll("button.open")) {
    const open = button.dataset.fold === id;
    button.ariaExpanded = String(open);
    $(button.dataset.fold).classList.toggle("open-now", open);
    $(button.dataset.fold).inert = !open;
  }
}

/** Nagłówek listy. Bez niczego do wyboru zostaje samym napisem. */
function head(id, title, detail, choice) {
  const button = $(id).querySelector(".open");
  const [name, small] = button.querySelectorAll("b, small");
  name.textContent = name.title = title;
  small.textContent = small.title = detail;
  small.hidden = !detail;
  if (button.dataset.fold) {
    button.disabled = !choice;
    if (!choice && button.ariaExpanded === "true") unfold(null);
  }
}

for (const button of document.querySelectorAll(".more")) {
  button.append(drawing(`<path d="M7 13 13.2 6.8M8 6.5h5.5V12"/>`));
  button.ariaLabel = button.title;
  button.addEventListener("click", () => settings(button.dataset.settings));
}

/* ---- dźwięk ---- */

const sound = $("sound");
const mute = el("button", "glyph");
mute.append(speaker());
const volume = strip({ lead: mute, name: "Głośność", label: "Głośność", send: (level) => change(sound, "level", { level }) });
$("volume").append(volume.row);
const mic = el("button", "glyph", { id: "mic" });
mic.append(microphone());
// Wyciszony mikrofon włącza tylko przycisk, żeby nikt nie zaczął nadawać przez przypadek.
const talk = strip({ lead: mic, name: "Mikrofon", label: "Głośność mikrofonu", held: true, send: (level) => change(sound, "level", { input: true, level }) });
$("talk").append(talk.row);

function pressed(button, muted, [on, off]) {
  button.ariaPressed = String(muted);
  button.title = button.ariaLabel = muted ? off : on;
}
mute.addEventListener("click", () => change(sound, "mute", { input: false, muted: mute.ariaPressed !== "true" }));
mic.addEventListener("click", () => change(sound, "mute", { input: true, muted: mic.ariaPressed !== "true" }));

const choices = { outputs: new Map(), inputs: new Map() };

/** Sprzęt, do którego należy urządzenie. Sterowniki wirtualnych kart powtarzają tu jego nazwę. */
const adapterOf = ({ name, adapter }) => (adapter.startsWith(name.split(" - ")[0]) ? "" : adapter);

function showDevices(fold, row, devices, detail) {
  const current = devices.find((device) => device.current);
  const kind = fold === "outputs" ? "Wyjście dźwięku" : "Mikrofon";
  head(row, current?.name ?? "Wybierz urządzenie", detail || (current && adapterOf(current)) || kind, devices.length > 1 || !current);
  const list = devices.map((device) => ({ ...device, target: device.id }));
  reconcile($(fold).firstElementChild, choices[fold], list, ({ id }) => {
    const button = el("button", "item");
    button.append(tick(), el("span", ""), el("small", ""));
    button.addEventListener("click", async () => {
      if (button.ariaCurrent === "true" || await change(sound, "device", { id })) unfold(null);
    });
    return button;
  }, (button, device) => {
    button.children[1].textContent = device.name;
    button.children[2].textContent = adapterOf(device);
    button.title = `${device.name}\n${device.adapter}`;
    button.ariaCurrent = String(device.current);
  });
}

const playing = new Map();
const strips = new WeakMap();

function createApp({ id, name, icon }) {
  const lead = el("button", "glyph");
  lead.append(iconFor({ name, target: icon }));
  const made = strip({ lead, name, label: `Głośność: ${name}`, send: (level) => change(sound, "appLevel", { id, level }) });
  lead.addEventListener("click", () => change(sound, "appMute", { id, muted: lead.ariaPressed !== "true" }));
  strips.set(made.row, { ...made, lead });
  return made.row;
}

function showSound(state) {
  if (!state) return;
  const { output, input, outputs, inputs, apps } = state;
  sound.hidden = !output && !outputs.length && !input;
  $("volume").hidden = !output;
  if (output) {
    const silent = output.muted || output.level === 0;
    volume.show(output);
    mute.firstChild.dataset.level = silent ? "mute" : output.level < 50 ? "low" : "high";
    pressed(mute, output.muted, ["Wycisz dźwięk", "Włącz dźwięk"]);
  }
  $("output").hidden = !outputs.length;
  showDevices("outputs", "output", outputs);

  $("mixer").hidden = !apps.length;
  head("mixer", "Głośność programów", apps.map(({ name }) => name).join(", "), apps.length > 0);
  // Ikona ma własną ścieżkę, a wiersz rozpoznajemy po programie.
  const list = apps.map((app) => ({ ...app, icon: app.target, target: app.id }));
  reconcile($("apps").firstElementChild, playing, list, createApp, (row, app) => {
    const { show, lead } = strips.get(row);
    show(app);
    pressed(lead, app.muted, [`Wycisz: ${app.name}`, `Włącz dźwięk: ${app.name}`]);
  });

  $("talk").hidden = $("input").hidden = !input;
  if (input) {
    talk.show(input);
    pressed(mic, input.muted, ["Wycisz mikrofon", "Włącz mikrofon"]);
  }
  showDevices("inputs", "input", inputs, input?.muted && "Wyciszony");
}

/* ---- połączenia ---- */

const links = $("links");
const known = {}; // ostatnie stany sieci i Bluetooth, do cofnięcia nieudanego przełączenia

function drawLinks() {
  $("network").hidden = !known.network || known.network.kind === "wifi";
  $("wifi").hidden = !known.network?.wifi;
  $("bluetooth").hidden = !known.bluetooth;
  links.hidden = !known.network && !known.bluetooth;
}

for (const [id, draw] of [["wifi", () => showNetwork(known.network)], ["bluetooth", () => showBluetooth(known.bluetooth)]]) {
  const toggle = $(id).querySelector("[role=switch]");
  toggle.addEventListener("change", async () => {
    toggle.disabled = true;
    const done = await change(links, id, { on: toggle.checked });
    toggle.disabled = false;
    if (!done) draw();
  });
}

function toggled(id, on) {
  const toggle = $(id).querySelector("[role=switch]");
  if (!toggle.disabled) toggle.checked = on;
  $(id).classList.toggle("off", !on);
}

const access = { none: "Brak internetu", local: "Brak internetu", portal: "Zaloguj się na stronie tej sieci" };
const carriers = { wired: "Połączono kablem", mobile: "Połączono przez sieć komórkową", wifi: "Połączono" };
const nearby = new Map();
let shown = []; // sieci w kolejności z ekranu
let joining = null;

function showNetwork(network) {
  if (!network) return;
  known.network = network;
  const { kind, name, vpn, wifi } = network;
  const state = [access[network.access] ?? carriers[kind], vpn && `VPN: ${vpn}`].filter(Boolean).join(" · ");
  $("network").dataset.kind = kind;
  head("network", kind === "none" ? "Brak połączenia" : name, kind === "none" ? "" : state);
  if (wifi) showWifi(wifi, kind === "wifi" ? { name, state } : null);
  drawLinks();
}

function showWifi({ on, blocked, networks }, current) {
  toggled("wifi", on);
  const idle = !on ? "Wyłączone" : networks.length ? "Nie połączono" : blocked ? "Włączone" : "Szukam sieci…";
  head("wifi", current?.name ?? "Wi-Fi", current?.state ?? idle, on && (networks.length > 0 || blocked));

  // Kliknięcie od razu łączy, więc pod kursorem nic nie może się przesunąć:
  // rozwinięta lista trzyma kolejność, znikające sieci czekają na zwinięcie, a nowe idą na koniec.
  if (networks.length && $("networks").classList.contains("open-now")) {
    const fresh = new Map(networks.map((one) => [one.name, one]));
    const kept = shown.map((one) => fresh.get(one.name) ?? { ...one, connected: false, gone: true });
    shown.forEach(({ name }) => fresh.delete(name));
    networks = [...kept, ...fresh.values()];
  }
  shown = networks;

  const list = networks.map((one) => ({ ...one, target: one.name }));
  const box = $("networks").firstElementChild;
  box.querySelector("p")?.remove();
  reconcile(box, nearby, list, ({ name }) => {
    const button = el("button", "item");
    button.append(signal(), el("span", ""), el("small", ""));
    button.addEventListener("click", () => join(name));
    return button;
  }, (button, { name, signal, secured, connected, known: saved, gone }) => {
    button.firstChild.dataset.bars = signal > 66 ? 3 : signal > 33 ? 2 : 1;
    button.children[1].textContent = name;
    button.children[2].textContent = joining === name ? "Łączę…" : gone ? "Poza zasięgiem" : connected ? "Połączono" : saved ? "Zapisana" : secured ? "Wymaga hasła" : "Otwarta";
    button.title = saved || connected ? `Siła sygnału: ${signal}%` : "Nowa sieć: połączysz się z nią w ustawieniach Windows";
    button.ariaCurrent = String(connected);
    button.disabled = joining !== null || Boolean(gone);
  });
  if (blocked) {
    const note = el("p", "", { textContent: "Windows pokazuje listę sieci dopiero po włączeniu lokalizacji. " });
    const allow = el("button", "", { textContent: "Otwórz ustawienia lokalizacji" });
    allow.addEventListener("click", () => settings("ms-settings:privacy-location"));
    note.append(allow);
    box.append(note);
  }
}

async function join(name) {
  const network = known.network.wifi.networks.find((one) => one.name === name);
  if (!network || network.connected) return;
  if (!network.known) return settings("ms-settings:network-wifi");
  joining = name;
  showNetwork(known.network);
  await change(links, "join", { name });
  joining = null;
  showNetwork(known.network);
}

function showBluetooth(bluetooth) {
  known.bluetooth = bluetooth;
  drawLinks();
  if (!bluetooth) return;
  const { on, devices } = bluetooth;
  const connected = devices.filter((device) => device.connected).map(({ name }) => name).join(", ");
  toggled("bluetooth", on);
  head("bluetooth", "Bluetooth", !on ? "Wyłączony" : connected || (devices.length ? "Nic nie jest połączone" : "Brak sparowanych urządzeń"), devices.length > 0);
  $("devices").firstElementChild.replaceChildren(...devices.map(({ name, connected }) => {
    const item = el("li", `item${connected ? " on" : ""}`);
    item.append(el("i", "mark"), el("span", "", { textContent: name, title: name }), el("small", "", { textContent: connected ? "Połączono" : "Nie połączono" }));
    return item;
  }));
}

/* ---- jasność ---- */

const lamps = new Map();

function showScreens(screens) {
  if (!screens) return;
  $("screens").hidden = !screens.length;
  const list = screens.map((screen) => ({ ...screen, target: screen.id }));
  reconcile($("levels"), lamps, list, ({ id, name }) => {
    const made = strip({ lead: sun(), name, label: `Jasność: ${name}`, send: (level) => change($("screens"), "brightness", { id, level }) });
    strips.set(made.row, made);
    return made.row;
  }, (row, screen) => strips.get(row).show(screen));
}

/* ---- bateria ---- */

let minutes = null; // na ile starczy baterii; zna to tylko pełny odczyt

function showBattery(battery) {
  if (!battery) return void ($("battery").textContent = "");
  const { level, charging } = battery;
  const left = [Math.floor(minutes / 60) && `${Math.floor(minutes / 60)} godz.`, minutes % 60 && `${minutes % 60} min`].filter(Boolean).join(" ");
  $("battery").title = left && !charging ? `Zostało ${left} pracy na baterii` : "";
  $("battery").textContent = `Bateria ${level}%${charging ? " · ładuje się" : left ? ` · ${left}` : ""}`;
}

/* ---- okno ---- */

/** Program przycina okno do karty. W trakcie ruchu działa całe, żeby nic nie było ucięte. */
let settled = 0;
function fit() {
  if (!settled) invoke("quick_fit", { height: null });
  clearTimeout(settled);
  settled = setTimeout(() => {
    settled = 0;
    invoke("quick_fit", { height: document.body.offsetHeight });
  }, 120);
}
new ResizeObserver(fit).observe(document.body);

$("windows").addEventListener("click", () => invoke("system", { action: "quick" }));
addEventListener("keydown", ({ key }) => key === "Escape" && invoke("close_popup"));

function show({ sound, network, bluetooth, screens, battery }) {
  showSound(sound);
  showNetwork(network);
  showBluetooth(bluetooth);
  showScreens(screens);
  minutes = battery?.minutes ?? null;
  showBattery(battery);
}

await listen("sound", ({ payload }) => showSound(payload));
await listen("network", ({ payload }) => showNetwork(payload));
await listen("bluetooth", ({ payload }) => showBluetooth(payload));
await listen("screens", ({ payload }) => showScreens(payload));
// Baterii pilnuje już pasek i ogłasza każdą zmianę.
await listen("status", ({ payload }) => {
  const { battery, charging } = payload ?? {};
  showBattery(battery === null || battery === undefined ? null : { level: battery, charging });
});
show(await invoke("quick_state"));

onOpen(async () => {
  // Kształt okna mógł zostać po innym monitorze, a przy tej samej treści nic by go nie odświeżyło.
  clearTimeout(settled);
  settled = 0;
  fit();
  document.body.classList.add("still");
  unfold(null);
  document.body.offsetHeight; // zwinięcie ma się stać, zanim wrócą animacje
  document.body.classList.remove("still");
  document.querySelectorAll(".trouble").forEach((trouble) => (trouble.textContent = ""));
  document.querySelector("main").scrollTop = 0;
  volume.range.focus({ focusVisible: false, preventScroll: true });
  show(await invoke("quick_state"));
});
