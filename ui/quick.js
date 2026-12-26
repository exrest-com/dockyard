import { el, iconFor, invoke, listen, onLook, onOpen, reconcile } from "./common.js";
import { follow, NEXT, NOTE, paintCover, press, PREVIOUS, TOGGLE } from "./player.js";
import { english, t } from "./words.js";

const $ = (id) => document.getElementById(id);
const root = document.documentElement;
const calm = matchMedia("(prefers-reduced-motion: reduce)");
const parser = document.createElement("template");
const drawing = (shapes, className = "") => {
  parser.innerHTML = `<svg viewBox="0 0 20 20" class="${className}" aria-hidden="true">${shapes}</svg>`;
  return parser.content.firstChild;
};
const speaker = () => drawing(`<path d="M3 8v4h2.8L9.5 15V5L5.8 8Z"/><path class="low" d="M12.2 7.8a3.2 3.2 0 0 1 0 4.4"/><path class="high" d="M14.5 5.6a6.2 6.2 0 0 1 0 8.8"/><path class="mute" d="m12.6 8 4 4m0-4-4 4"/>`, "speaker");
const microphone = () => drawing(`<rect x="7.5" y="3" width="5" height="9" rx="2.5"/><path d="M4.8 9.8a5.2 5.2 0 0 0 10.4 0M10 15v2.2"/><path class="slash" d="m4 3.5 12 13"/>`, "microphone");
const sun = () => drawing(`<circle cx="10" cy="10" r="3.2"/><path d="M10 2.8v1.4m0 11.6v1.4M2.8 10h1.4m11.6 0h1.4M4.9 4.9l1 1m8.2 8.2 1 1m0-10.2-1 1m-8.2 8.2-1 1"/>`, "sun");
const signal = () => drawing(`<path class="bar3" d="M2.8 8.2a10.4 10.4 0 0 1 14.4 0"/><path class="bar2" d="M5.4 11a6.6 6.6 0 0 1 9.2 0"/><circle class="bar1 dot" cx="10" cy="14.4" r="1.4"/>`);
const box = () => drawing(`<rect x="5" y="2.8" width="10" height="14.4" rx="2.2"/><circle cx="10" cy="12" r="2.5"/><path d="M10 6.2v.01"/>`);
const rune = () => drawing(`<path d="m5.8 6.4 8.2 7.2-4 3.6V2.8l4 3.6-8.2 7.2"/>`);
const arrow = () => drawing(`<path d="m8 5.5 4.5 4.5L8 14.5"/>`, "arrow");

let view = $("front"); // kafelki albo jedna z ich stron

/** Dwa wyglądy: `mac` jak Centrum sterowania w macOS i `tiles` w stylu Dockyard. Decyduje to samo, co o oknie Pliki. */
onLook(({ explorer }) => {
  root.dataset.quick = explorer === "columns" ? "mac" : "tiles";
  arrange();
});

/* ---- polecenia ---- */

let failed = null; // co się ostatnio nie udało; komunikat zdejmuje dopiero powodzenie tego samego

/** Mówi, co się nie udało, tam, gdzie człowiek właśnie patrzy. */
function tell(reason, what = null) {
  view.querySelector(".trouble").textContent = reason;
  failed = what;
}

async function run(what, work) {
  try {
    await work();
    if (failed === what) tell("");
    return true;
  } catch (reason) {
    tell(String(reason), what);
    return false;
  }
}
const change = (what, details) => run(what, () => invoke("quick_set", { change: { what, ...details } }));

/** Zamyka okienko i otwiera wskazaną stronę ustawień Windows. */
const settings = (target) => invoke("open_from_popup", { target });

/* ---- strony ---- */

for (const page of document.querySelectorAll(".page")) {
  const { title, switch: toggles, settings: target, more, enTitle, enMore } = page.dataset;
  const header = el("header");
  const back = el("button", "back", { title: t("Wróć", "Back"), ariaLabel: t("Wróć", "Back") });
  back.append(drawing(`<path class="nudge" d="m12 5-5 5 5 5"/>`));
  back.addEventListener("click", () => go("front"));
  header.append(back, el("h2", "", { textContent: english ? enTitle : title }));
  if (toggles) {
    const toggle = el("input", "", { type: "checkbox", ariaLabel: title });
    toggle.setAttribute("role", "switch");
    toggle.addEventListener("change", () => {
      if (!turn(toggles, toggle.checked)) toggle.checked = !toggle.checked; // poprzednia zmiana jeszcze trwa
    });
    header.append(toggle);
  }
  const link = el("button", "link", { textContent: `${english ? enMore : more}…` });
  link.addEventListener("click", () => settings(target));
  const footer = el("footer");
  footer.append(link);
  page.prepend(header);
  page.append(el("p", "trouble", { role: "alert" }), footer);
}
for (const button of document.querySelectorAll("[data-go]")) button.addEventListener("click", () => go(button.dataset.go, button));
for (const button of document.querySelectorAll("button.open[data-settings]")) button.addEventListener("click", () => settings(button.dataset.settings));

let opener = null; // tu wraca klawiatura po zamknięciu strony

/** Przechodzi do strony kafelka albo z powrotem. Karta płynnie zmienia wysokość, a treść wjeżdża z boku. */
function go(id, from = null) {
  const next = $(id);
  if (next === view) return;
  const before = document.body.offsetHeight;
  tell("");
  if (id === "wifi-page") {
    shown = []; // lista dopiero się pokaże, więc układa się od nowa
    showNetwork(known.network);
  }
  view.hidden = true;
  next.hidden = false;
  view = next;
  (next.querySelector(".scroll") ?? next.querySelector("main")).scrollTop = 0;
  if (from) opener = from;
  const target = id !== "front" ? next.querySelector(".back") : opener && present(opener) ? opener : volumes[0].range;
  target?.focus({ focusVisible: false, preventScroll: true });
  if (calm.matches || document.hidden) return;
  const ease = { duration: 300, easing: "cubic-bezier(.22, 1, .36, 1)" };
  document.body.animate([{ height: `${before}px` }, { height: `${document.body.offsetHeight}px` }], ease);
  next.animate([{ opacity: 0, transform: `translateX(${id === "front" ? -26 : 26}px)` }, { opacity: 1, transform: "none" }], ease);
}

/** Czy coś jest wśród kafelków, także wtedy, gdy zasłania je otwarta strona. */
const present = (node) => [null, $("front")].includes(node.closest("[hidden]"));

/** Kafelek nieparzysty zostałby sam w wierszu, więc ostatni zajmuje wtedy cały.
 *  Strona odłączonego urządzenia nie ma już czego pokazać. Mikser sam mówi, że nic nie gra. */
function arrange() {
  $("windows").classList.toggle("wide", [...document.querySelectorAll("#front .tile")].filter(present).length % 2 === 1);
  if (view.id !== "front" && view.id !== "mixer-page" && !present(document.querySelector(`[data-go="${view.id}"]`))) go("front");
}

/* ---- suwaki ---- */

const QUIET = 400; // tyle po ruchu ręki nie słuchamy wartości, które właśnie do nas wracają

/** Suwak z ikoną na początku. `show({ level, muted })` ustawia go z zewnątrz, `send(level)` wysyła ruch.
 *  Ruch suwaka zdejmuje wyciszenie, chyba że `held`. */
function strip({ lead, label, send, held = false }) {
  const row = el("div", "strip");
  const range = el("input", "", { type: "range", min: 0, max: 100, step: 1, ariaLabel: label });
  const value = el("output", "", { ariaHidden: "true" });
  if (lead) row.append(lead);
  row.append(range, value);

  let muted = false;
  function draw() {
    const level = range.valueAsNumber;
    row.style.setProperty("--at", level / 100);
    row.classList.toggle("far", level > 88); // wypełnienie wjechało pod liczbę
    range.ariaValueText = `${level}%${muted ? t(", wyciszone", ", muted") : ""}`;
    value.textContent = level;
    row.classList.toggle("muted", muted || level === 0);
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

/* ---- przełączniki ---- */

/** Czym jest włączony mikrofon, a czym sieć: `ask` wysyła zmianę, `draw` przywraca prawdziwy stan po nieudanej. */
const toggles = {
  wifi: { ask: (on) => change("wifi", { on }), draw: () => showNetwork(known.network) },
  bluetooth: { ask: (on) => change("bluetooth", { on }), draw: () => showBluetooth(known.bluetooth) },
  talk: { ask: (on) => change("mute", { input: true, muted: !on }), draw: () => showSound(known.sound) },
};
const switchesOf = (id) => [$(id).querySelector(".knob"), document.querySelector(`[data-switch="${id}"] input`)];

for (const id of Object.keys(toggles)) {
  const [knob] = switchesOf(id);
  knob.addEventListener("click", () => turn(id, knob.ariaChecked !== "true"));
}

/** Mówi, czy zmiana ruszyła: w drodze jest najwyżej jedna. */
function turn(id, on) {
  const one = toggles[id];
  if (one.busy) return false;
  toggled(id, on); // przełącznik rusza od razu, a prawdziwy stan przyjdzie zdarzeniem
  one.busy = true;
  one.news = false;
  switchesOf(id).forEach((node) => node.classList.add("busy"));
  one.ask(on).then((done) => {
    one.busy = false;
    switchesOf(id).forEach((node) => node.classList.remove("busy"));
    if (!done || one.news) one.draw();
  });
  return true;
}

function toggled(id, on) {
  if (toggles[id].busy) return void (toggles[id].news = true); // pokaże się zaraz po zmianie
  const [knob, input] = switchesOf(id);
  knob.ariaChecked = String(on);
  input.checked = on;
  $(id).classList.toggle("on", on);
}

/** Drugi wiersz kafelka. Ucięty zostaje w podpowiedzi. */
function say(id, words, title = null) {
  const [name, small] = $(id).querySelectorAll("b, small");
  if (title) name.textContent = title;
  small.textContent = words;
  small.hidden = !words;
  $(id).querySelector(".open").title = [title, words].filter(Boolean).join("\n");
}

/* ---- dźwięk ---- */

/** Ten sam suwak głośności stoi na kafelku i na stronie dźwięku. */
const volumes = ["volume", "volume-too"].map((id) => {
  const lead = el("button", "lead");
  lead.append(speaker());
  lead.addEventListener("click", () => change("mute", { input: false, muted: lead.ariaPressed !== "true" }));
  const made = strip({ lead, label: t("Głośność", "Volume"), send: (level) => change("level", { level }) });
  $(id).append(made.row);
  return { ...made, lead };
});
$("talk").querySelector(".knob").append(microphone());
const mic = el("button", "lead", { id: "mic" });
mic.append(microphone());
// Wyciszony mikrofon włącza tylko przycisk, żeby nikt nie zaczął nadawać przez przypadek.
const talk = strip({ lead: mic, label: t("Głośność mikrofonu", "Microphone volume"), held: true, send: (level) => change("level", { input: true, level }) });
$("talk-level").append(talk.row);
mic.addEventListener("click", () => turn("talk", mic.ariaPressed === "true"));

function pressed(button, muted, [on, off]) {
  button.ariaPressed = String(muted);
  button.title = button.ariaLabel = muted ? off : on;
}

const choices = { outputs: new Map(), inputs: new Map() };

/** Sprzęt, do którego należy urządzenie. Sterowniki wirtualnych kart powtarzają tu jego nazwę. */
const adapterOf = ({ name, adapter }) => (adapter.startsWith(name.split(" - ")[0]) ? "" : adapter);

/** Wiersz listy: ikona w kółku, nazwa i dopisek. */
function item(tag, drawn) {
  const row = el(tag, "item");
  const chip = el("i", "chip");
  chip.append(drawn);
  const words = el("span", "words");
  words.append(el("b"), el("small"));
  row.append(chip, words);
  return row;
}
function fill(row, name, detail) {
  const [title, small] = row.querySelectorAll("b, small");
  title.textContent = name;
  small.textContent = detail;
  small.hidden = !detail;
}

function showDevices(id, devices) {
  const list = devices.map((device) => ({ ...device, target: device.id }));
  reconcile($(id), choices[id], list, ({ id: device }) => {
    const button = item("button", id === "outputs" ? box() : microphone());
    button.addEventListener("click", () => button.ariaCurrent !== "true" && change("device", { id: device }));
    return button;
  }, (button, device) => {
    fill(button, device.name, adapterOf(device));
    button.title = `${device.name}\n${device.adapter}`;
    button.ariaCurrent = String(device.current);
  });
}

const playing = new Map();
const strips = new WeakMap();

/** Program w mikserze: ikona wycisza, a suwak ścisza tylko jego. */
function createApp({ id, name, icon }) {
  const row = el("div", "app");
  const lead = el("button", "glyph");
  lead.append(iconFor({ name, target: icon }));
  lead.addEventListener("click", () => change("appMute", { id, muted: lead.ariaPressed !== "true" }));
  const made = strip({ label: t(`Głośność: ${name}`, `Volume: ${name}`), send: (level) => change("appLevel", { id, level }) });
  const middle = el("div", "middle");
  middle.append(el("small", "name", { textContent: name, title: name }), made.row);
  row.append(lead, middle);
  strips.set(row, { ...made, lead });
  return row;
}

function showSound(state) {
  if (!state) return;
  known.sound = state;
  const { output, input, outputs, inputs, apps } = state;
  // Gdy obecne głośniki nie odpowiadają, zostaje wybór innych.
  $("sound").hidden = !output && !outputs.length;
  $("volume").parentElement.hidden = $("volume-too").hidden = !output;
  if (output) {
    const silent = output.muted || output.level === 0;
    for (const { show, lead } of volumes) {
      show(output);
      lead.firstChild.dataset.level = silent ? "mute" : output.level < 50 ? "low" : "high";
      pressed(lead, output.muted, t(["Wycisz dźwięk", "Włącz dźwięk"], ["Mute sound", "Unmute sound"]));
    }
  }
  const through = outputs.find((device) => device.current)?.name ?? t("Wybierz głośniki", "Choose speakers");
  $("sound").querySelector(".to span").textContent = through;
  $("sound").querySelector(".to").title = $("sound").querySelector(".round").title = t(`Dźwięk idzie przez: ${through}`, `Sound goes through: ${through}`);
  showDevices("outputs", outputs);

  $("mixer").hidden = !apps.length;
  $("no-apps").hidden = apps.length > 0;
  $("mixer").title = apps.map(({ name }) => name).join(", ");
  // Ikona ma własną ścieżkę, a wiersz rozpoznajemy po programie.
  const list = apps.map((app) => ({ ...app, icon: app.target, target: app.id }));
  reconcile($("apps"), playing, list, createApp, (row, app) => {
    const { show, lead } = strips.get(row);
    show(app);
    row.classList.toggle("silent", app.muted);
    pressed(lead, app.muted, t([`Wycisz: ${app.name}`, `Włącz dźwięk: ${app.name}`], [`Mute: ${app.name}`, `Unmute sound: ${app.name}`]));
  });

  $("talk").hidden = !input;
  if (input) {
    talk.show(input);
    pressed(mic, input.muted, t(["Wycisz mikrofon", "Włącz mikrofon"], ["Mute microphone", "Unmute microphone"]));
    toggled("talk", !input.muted);
    const used = inputs.find((device) => device.current);
    // Wiele mikrofonów nazywa się po prostu „Mikrofon”, więc wtedy mówi o nim nazwa sprzętu.
    // Windows nazywa jedyny mikrofon po swojemu, w każdym języku, więc sprawdzamy oba nazwy.
    say("talk", input.muted ? t("Wyciszony", "Muted") : (["Mikrofon", "Microphone"].includes(used?.name) ? adapterOf(used) : used?.name) || t("Włączony", "On")); // bez tłumaczenia
  }
  showDevices("inputs", inputs);
  arrange();
}

/* ---- połączenia ---- */

const known = {}; // ostatnie stany, do cofnięcia nieudanego przełączenia

function drawLinks() {
  $("network").hidden = !known.network || known.network.kind === "wifi";
  $("wifi").hidden = !known.network?.wifi;
  $("bluetooth").hidden = !known.bluetooth;
  $("links").hidden = !known.network && !known.bluetooth;
  arrange();
}

const access = { none: t("Brak internetu", "No internet"), local: t("Brak internetu", "No internet"), portal: t("Zaloguj się na stronie tej sieci", "Sign in on this network’s page") };
const carriers = { wired: t("Przez kabel", "Wired"), mobile: t("Sieć komórkowa", "Mobile network") };
const nearby = new Map();
let shown = []; // sieci w kolejności z ekranu
let joining = null;

function showNetwork(network) {
  if (!network) return;
  known.network = network;
  const { kind, name, vpn, wifi } = network;
  const more = [access[network.access], vpn && `VPN: ${vpn}`];
  $("network").dataset.kind = kind;
  $("network").classList.toggle("on", kind !== "none");
  if (kind === "none") say("network", t("Nic nie jest podłączone", "Nothing is connected"), t("Brak sieci", "No network"));
  else say("network", [access[network.access] ?? carriers[kind], vpn && `VPN: ${vpn}`].filter(Boolean).join(", "), name);
  if (wifi) showWifi(wifi, kind === "wifi" ? [name, ...more].filter(Boolean).join(", ") : null);
  drawLinks();
}

function showWifi({ on, blocked, networks }, current) {
  toggled("wifi", on);
  say("wifi", !on ? t("Wyłączone", "Off") : current ?? (networks.length || blocked ? t("Nie połączono", "Not connected") : t("Szukam sieci…", "Looking for networks…")));
  const about = document.querySelector("#wifi-page .about");
  about.textContent = on && current?.includes(", ") ? current : ""; // brak internetu i VPN mieszczą się na kafelku tylko w kawałku

  // Kliknięcie od razu łączy, więc pod kursorem nic nie może się przesunąć:
  // otwarta lista trzyma kolejność, znikające sieci czekają na jej zamknięcie, a nowe idą na koniec.
  if (networks.length && view.id === "wifi-page") {
    const fresh = new Map(networks.map((one) => [one.name, one]));
    const kept = shown.map((one) => fresh.get(one.name) ?? { ...one, connected: false, gone: true });
    shown.forEach(({ name }) => fresh.delete(name));
    networks = [...kept, ...fresh.values()];
  }
  shown = networks;

  const list = networks.map((one) => ({ ...one, target: one.name }));
  reconcile($("networks"), nearby, list, ({ name }) => {
    const button = item("button", signal());
    button.addEventListener("click", () => join(name));
    return button;
  }, (button, { name, signal, secured, connected, known: saved, gone }) => {
    button.firstChild.dataset.bars = signal > 66 ? 3 : signal > 33 ? 2 : 1;
    fill(button, name, joining === name ? t("Łączę…", "Connecting…") : gone ? t("Poza zasięgiem", "Out of range") : connected ? t("Połączono", "Connected") : saved ? t("Zapisana", "Saved") : secured ? t("Wymaga hasła", "Password needed") : t("Otwarta", "Open"));
    button.title = saved || connected ? t(`Siła sygnału: ${signal}%`, `Signal strength: ${signal}%`) : t("Nowa sieć: połączysz się z nią w ustawieniach Windows", "New network: you will connect to it in the Windows settings");
    button.ariaCurrent = String(connected);
    button.disabled = joining !== null || Boolean(gone);
  });
  const note = $("no-networks");
  note.textContent = !on ? t("Wi-Fi jest wyłączone.", "Wi-Fi is off.") : blocked ? t("Windows pokazuje listę sieci dopiero po włączeniu lokalizacji. ", "Windows shows the list of networks only after location is turned on. ") : networks.length ? "" : t("Szukam sieci…", "Looking for networks…");
  if (on && blocked) {
    const allow = el("button", "", { textContent: t("Otwórz ustawienia lokalizacji", "Open location settings") });
    allow.addEventListener("click", () => settings("ms-settings:privacy-location"));
    note.append(allow);
  }
}

async function join(name) {
  const network = known.network.wifi.networks.find((one) => one.name === name);
  if (!network || network.connected) return;
  if (!network.known) return settings("ms-settings:network-wifi");
  joining = name;
  showNetwork(known.network);
  await change("join", { name });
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
  say("bluetooth", !on ? t("Wyłączony", "Off") : connected || t("Nic nie połączono", "Nothing connected"));
  $("no-devices").textContent = !on ? t("Bluetooth jest wyłączony.", "Bluetooth is off.") : devices.length ? "" : t("Brak sparowanych urządzeń.", "No paired devices.");
  $("devices").replaceChildren(...(on ? devices : []).map(({ name, connected }) => {
    const row = item("li", rune());
    fill(row, name, connected ? t("Połączono", "Connected") : t("Nie połączono", "Not connected"));
    row.title = name;
    row.ariaCurrent = String(connected);
    return row;
  }));
}

/* ---- jasność ---- */

const lamps = new Map();

function showScreens(screens) {
  if (!screens) return;
  $("screens").hidden = !screens.length;
  $("screens").classList.toggle("many", screens.length > 1); // przy jednym monitorze jego nazwa stoi w nagłówku
  $("screens").querySelector(".cap small").textContent = screens.length === 1 ? screens[0].name : "";
  const list = screens.map((screen) => ({ ...screen, target: screen.id }));
  reconcile($("levels"), lamps, list, ({ id, name }) => {
    const lead = el("span", "lead");
    lead.append(sun());
    const made = strip({ lead, label: t(`Jasność: ${name}`, `Brightness: ${name}`), send: (level) => change("brightness", { id, level }) });
    const row = el("div", "lamp");
    row.append(el("small", "name", { textContent: name, title: name }), made.row);
    strips.set(row, made);
    return row;
  }, (row, screen) => strips.get(row).show(screen));
}

/* ---- muzyka ---- */

let music = null;
let wanted = false; // widget muzyki jest włączony w centrum
$("cover").innerHTML = NOTE;
$("previous").innerHTML = PREVIOUS;
$("toggle").innerHTML = TOGGLE;
$("next").innerHTML = NEXT;

function showMusic(state = music) {
  music = state;
  const track = music?.track;
  $("now").hidden = !track && !wanted;
  $("now").classList.toggle("idle", !track);
  $("now").classList.toggle("playing", Boolean(track?.playing));
  const [title, artist] = $("track").querySelectorAll("b, small");
  title.textContent = track?.title ?? (music?.starting ? t("Uruchamiam…", "Starting…") : t("Nic nie gra", "Nothing is playing"));
  artist.textContent = track ? track.artist : "";
  artist.hidden = !artist.textContent;
  $("track").title = track ? [track.title, track.artist].filter(Boolean).join("\n") : t("Otwórz odtwarzacz", "Open the player");
  $("toggle").title = $("toggle").ariaLabel = track?.playing ? t("Pauza", "Pause") : track ? t("Graj", "Play") : t("Puść muzykę", "Play music");
  $("toggle").disabled = track ? !(track.playing ? track.can.pause : track.can.play) : Boolean(music?.starting);
  $("previous").disabled = !track?.can.previous;
  $("next").disabled = !track?.can.next;
  paintCover($("cover"), track?.cover);
}
$("toggle").addEventListener("click", async () => {
  const { track } = music;
  if (!track) return run("music", () => invoke("music_play"));
  $("now").classList.toggle("playing", !track.playing); // przycisk reaguje od razu, a prawdziwy stan przyjdzie zdarzeniem
  if (!await run("music", () => press(track, track.playing ? "pause" : "play"))) showMusic();
});
for (const id of ["previous", "next"]) $(id).addEventListener("click", () => run("music", () => press(music.track, id)));
for (const id of ["cover", "track"]) $(id).addEventListener("click", () => run("music", () => invoke("music_open", { id: music?.track?.id ?? null })));

/* ---- bateria ---- */

let minutes = null; // na ile starczy baterii; zna to tylko pełny odczyt

function showBattery(battery) {
  if (!battery) return void ($("battery").textContent = "");
  const { level, charging } = battery;
  const left = [Math.floor(minutes / 60) && `${Math.floor(minutes / 60)} ${t("godz.", "h")}`, minutes % 60 && `${minutes % 60} min`].filter(Boolean).join(" ");
  $("battery").title = left && !charging ? t(`Zostało ${left} pracy na baterii`, `About ${left} of battery left`) : "";
  $("battery").textContent = `${t("Bateria", "Battery")} ${level}%${charging ? t(" · ładuje się", " · charging") : left ? ` · ${left}` : ""}`;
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
const heed = (parts) => {
  wanted = Boolean(parts?.music);
  showMusic();
};
await listen("parts", ({ payload }) => heed(payload));
heed(await invoke("center_state"));
await follow(showMusic);
show(await invoke("quick_state"));

onOpen(async () => {
  // Kształt okna mógł zostać po innym monitorze, a przy tej samej treści nic by go nie odświeżyło.
  clearTimeout(settled);
  settled = 0;
  document.querySelectorAll(".trouble").forEach((trouble) => (trouble.textContent = ""));
  view.hidden = true;
  view = $("front");
  view.hidden = false;
  document.querySelector("main").scrollTop = 0;
  fit();
  volumes[0].range.focus({ focusVisible: false, preventScroll: true });
  show(await invoke("quick_state"));
});
