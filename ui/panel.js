import { orb } from "./agent.js";
import { ago, count, face, GITHUB, sentence, SIGNS } from "./changes.js";
import { el, iconFor, invoke, label, listen, reconcile } from "./common.js";
import { createMeters } from "./meters.js";
import { pace, rest } from "./pace.js";
import { follow, NEXT, NOTE, paintCover, position, press, PREVIOUS, TOGGLE } from "./player.js";
import { degrees, describe, slowly } from "./sky.js";

// Program sprawdza, czy pasek działa; gdy zamilknie, wraca pasek Windows.
listen("ping", () => invoke("alive"), { target: { kind: "AnyLabel", label } });

const $ = (id) => document.getElementById(id);
const nodes = new Map();
let parts = {}; // co jest włączone w centrum
let groups = [];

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
    invoke("app_menu", { target });
  });
  return button;
}

function updateApp(button, { name, windows, active }) {
  const label = windows.length > 1 ? `${name} (okna: ${windows.length})` : windows[0].title;
  button.ariaLabel = label;
  button.title = windows.length > 1 && parts.preview ? "" : label; // przy kilku oknach dymek zasłaniałby ich podgląd
  button.classList.toggle("active", active);
  button.classList.toggle("many", windows.length > 1);
}

function showGroups(next = groups) {
  groups = next;
  $("divider").hidden = groups.length === 0;
  reconcile($("apps"), nodes, groups, createApp, updateApp);
}

const networks = { wifi: "Wi-Fi", wired: "Sieć przewodowa", none: "Brak internetu" };

let status = null;

function showStatus(next) {
  if (!next) return;
  status = next;
  const { volume, muted, network, battery, charging } = status;
  const silent = volume === null || muted || volume === 0;
  $("network").dataset.kind = network;
  $("sound").dataset.level = silent ? "mute" : volume < 50 ? "low" : "high";

  const cell = $("battery");
  cell.hidden = battery === null;
  cell.classList.toggle("charging", charging);
  cell.classList.toggle("low", battery !== null && battery <= 20 && !charging);
  cell.style.setProperty("--charge", `${battery ?? 0}%`);

  const sound = volume === null ? "Brak urządzenia audio" : muted ? "Dźwięk wyciszony" : `Głośność ${volume}%`;
  const parts = ["Centrum sterowania", networks[network], sound];
  if (battery !== null) parts.push(`Bateria ${battery}%${charging ? ", ładuje się" : ""}`);
  aboutStatus = parts.join("\n");
  drawHint();

  $("level").textContent = volume === null ? "–" : muted ? 0 : volume;
}

/** Głośność samego odtwarzacza; kreska, gdy nie ma czego ściszać. */
function showLoudness(now) {
  const level = !now || now.muted ? 0 : now.level;
  $("music-volume").lastElementChild.textContent = now ? level : "–";
  $("music-volume").style.setProperty("--at", level / 100);
}

/* ---- głośność kółkiem myszy ---- */

const LINGER = 1200; // tyle po ostatnim ruchu widać głośność zamiast zwykłej treści
/* Nad muzyką kółko ścisza sam odtwarzacz, a nad ikonami dźwięku cały komputer. */
const wheels = {
  music: (by) => invoke("music_turn", { by }),
  status: (by) => invoke("quick_set", { change: { what: "turn", by } }),
};
let aboutStatus = "";

/** Dymek wyskakuje przy kursorze, więc podczas kręcenia zasłaniałby głośność. Odtwarzacz załatwia to w stylach. */
function drawHint() {
  const box = $("status");
  box.title = box.classList.contains("turning") ? "" : aboutStatus;
}

for (const [id, send] of Object.entries(wheels)) {
  const box = $(id);
  let turn = 0; // ruch, który jeszcze nie poszedł
  let sending = false;
  /** W drodze jest najwyżej jedno polecenie, a ruchy z tego czasu idą razem jako następne. */
  const sendTurn = async () => {
    if (sending) return;
    sending = true;
    while (turn) {
      const by = Math.max(-100, Math.min(100, turn));
      turn = 0;
      await send(by).catch((reason) => console.error(reason));
    }
    sending = false;
  };
  let rest = 0;
  let timer = 0;
  const settle = () => {
    clearTimeout(timer);
    box.classList.remove("turning");
    drawHint();
  };
  box.addEventListener("pointerdown", settle); // kto klika, chce już przycisków, a nie głośności
  box.addEventListener("wheel", (event) => {
    event.preventDefault();
    rest += event.wheelDeltaY / 60; // ząbek myszy to zawsze 120, czyli 2%; gładzik daje drobniejsze ruchy
    const by = Math.trunc(rest);
    if (!by) return;
    rest -= by;
    turn += by;
    box.classList.add("turning");
    clearTimeout(timer);
    timer = setTimeout(settle, LINGER);
    drawHint();
    sendTurn();
  }, { passive: false });
}

/* ---- zegar ---- */

const time = new Intl.DateTimeFormat("pl", { hour: "2-digit", minute: "2-digit" });
const date = new Intl.DateTimeFormat("pl", { weekday: "short", day: "numeric", month: "short" });
const full = new Intl.DateTimeFormat("pl", { dateStyle: "full" });

function tick() {
  const now = new Date();
  $("time").textContent = time.format(now);
  $("date").textContent = date.format(now);
  $("clock").title = full.format(now);
  setTimeout(tick, 1000 - now.getMilliseconds());
}

for (const button of document.querySelectorAll("[data-system]")) {
  button.addEventListener("click", () => invoke("system", { action: button.dataset.system }));
}
for (const button of document.querySelectorAll("[data-popup]")) {
  button.addEventListener("click", () => invoke("open_popup", { name: button.dataset.popup, area: areaOf(button) }));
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
  const foreign = Boolean(other && !own); // nie widać jej w rozmowie, więc klik ją zatrzymuje
  button.classList.toggle("working", Boolean(own || other));
  button.classList.toggle("outside", foreign);
  // Wyłączony wraca, gdy steruje inna aplikacja, bo tym przyciskiem się ją zatrzymuje.
  button.hidden = !parts.assistant && !foreign;
  // Pasek Windows jest schowany, więc tylko ta kropka i podpowiedź mówią, że mikrofon działa.
  button.classList.toggle("mic", Boolean(mic));
  const name = phrase.charAt(0).toUpperCase() + phrase.slice(1);
  const phases = { waiting: `Czeka na „${name}”`, connecting: "Łączy się", listening: "Słucha", thinking: "Pracuje", speaking: "Mówi", dictating: "Zapisuje, co mówisz" };
  const hearing = problem || phases[phase] || "";
  button.title = button.ariaLabel = foreign
    ? `${other.name} steruje komputerem. Kliknij, aby zatrzymać. ${hearing}`.trim()
    : `Asystent${hearing && ". "}${hearing}`;
}
$("assistant").addEventListener("click", () => {
  invoke($("assistant").classList.contains("outside") ? "agent_stop" : "toggle_assistant");
});
listen("agent", ({ payload }) => {
  const { kind, on, name, by } = payload;
  if (kind === "voice") return hark(payload);
  if (kind === "outside") active = on;
  if (kind === "outside" || by) glow("other", name ?? by, active ? 0 : 12_000);
  else if (kind === "think" && !turns.own) return; // spóźnione, już po pracy
  else if (["user", "text", "say", "step", "think"].includes(kind)) glow("own", "Asystent", 60_000);
  else if (["done", "error", "reset"].includes(kind)) glow("own");
  else if (kind === "stopped") glow("other", (active = null));
});

function hark(next) {
  voice = next;
  showAssistant();
}
invoke("agent_state").then((state) => hark(state?.voice));

/* ---- pogoda ---- */

let drawn = "";
let retry = 0;
async function showWeather() {
  clearTimeout(retry);
  try {
    const { place, show_place, data } = await invoke("weather");
    if (!data) return;
    const now = data.current;
    const { icon, text } = describe(now.weather_code, now.is_day);
    if (icon !== drawn) { // ten sam obrazek nie zaczyna ruchu od nowa
      $("weather-icon").innerHTML = drawn = icon;
      slowly($("weather-icon"));
    }
    $("weather-now").textContent = degrees(now.temperature_2m);
    $("weather-text").textContent = text;
    $("weather").title = `${show_place ? `${place.name}: ` : ""}${text}, odczuwalna ${degrees(now.apparent_temperature)}`;
  } catch (reason) {
    // Zostaje ostatnia znana pogoda; kolejna próba za chwilę.
    $("weather").title = String(reason);
    clearTimeout(retry); // pytania mogły się nałożyć, a czekać ma jedno
    retry = setTimeout(showWeather, 60_000);
  }
}

$("weather-icon").innerHTML = describe(2, 1).icon;
slowly($("weather-icon"));
setInterval(showWeather, 5 * 60_000);
addEventListener("online", showWeather);
await listen("place", showWeather);
showWeather();

/* ---- muzyka ---- */

const WIDE = 232; // cały widget
const TIGHT = 150; // węższy pokazywałby strzępki tytułu, więc zostaje sama okładka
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

/** Ile miejsca zostawiły pogoda i środek paska. GitHub dostaje to, czego nie potrzebuje muzyka. */
function layLeft() {
  const all = $("left").clientWidth;
  const sky = $("weather").hidden ? 0 : $("weather").offsetWidth + 8;
  const rest = all - sky;
  const hub = !$("github").hidden && all >= 180;
  const room = rest - (hub ? 50 : 0);
  layMusic(room, sky, !parts.music || all < 130);
  $("github").classList.toggle("gone", !hub);
  const player = parts.music ? (room < TIGHT ? 42 : Math.min(WIDE, room)) + 8 : 0;
  if (hub) layGithub(rest - player, sky + player + 8);
}

function layMusic(room, sky, hidden) {
  const box = $("music");
  const small = room < TIGHT;
  box.hidden = hidden;
  const turned = box.classList.contains("small") !== small;
  box.classList.toggle("small", small);
  box.style.setProperty("--room", `${Math.max(42, room)}px`);
  box.style.setProperty("--wide", `${small ? 42 : Math.min(WIDE, room)}px`);
  box.style.setProperty("--at-x", `${-(8 + sky)}px`);
  if (turned) moveMusic();
}

/** Porusza słupkami i paskiem postępu tylko wtedy, gdy jest co i komu pokazać. */
function moveMusic() {
  still();
  clearInterval(ticking);
  const { track } = music;
  if (!track) return;
  const line = () => $("music-line").style.setProperty("--at", track.duration ? position(track) / track.duration : 0);
  line();
  const bars = [...$("music-waves").children];
  if (!track.playing || !visible || $("music").classList.contains("small")) return;
  ticking = setInterval(line, 1000);
  if (calm.matches) return bars.forEach((bar, i) => (bar.style.transform = `scaleY(${[0.5, 0.9, 0.65][i]})`));
  still = pace((now) => {
    const t = now / 1000;
    bars.forEach((bar, i) => {
      const wave = Math.sin(t * (5.1 + i * 1.7) + i * 2) + Math.sin(t * (8.3 - i * 1.3) + i);
      bar.style.transform = `scaleY(${(0.58 + wave * 0.2).toFixed(3)})`;
    });
  });
}

function showMusic(next) {
  music = next;
  const { track, starting } = music;
  const box = $("music");
  box.classList.toggle("idle", !track);
  box.classList.toggle("starting", starting);
  box.classList.toggle("playing", Boolean(track?.playing));
  box.classList.toggle("timed", Boolean(track?.duration));
  $("music-open").title = [track?.title ?? "Muzyka", track?.artist, "Kółko myszy zmienia głośność"].filter(Boolean).join("\n");
  if (!track) {
    $("music-title").textContent = "Muzyka";
    $("music-artist").textContent = starting ? "Włączam…" : "Nic nie gra";
    keys.toggle.title = keys.toggle.ariaLabel = "Puść muzykę";
    keys.toggle.disabled = false;
  }
  $("music-open").ariaLabel = track ? `Muzyka: ${track.title}` : "Muzyka";
  paintCover($("music-cover"), track?.cover);
  if (track) {
    const { title, artist, playing, can } = track;
    $("music-title").textContent = title;
    $("music-artist").textContent = artist;
    keys.toggle.title = keys.toggle.ariaLabel = playing ? "Pauza" : "Graj";
    keys.toggle.disabled = !(playing ? can.pause : can.play);
    keys.previous.disabled = !can.previous;
    keys.next.disabled = !can.next;
  }
  moveMusic();
  layLeft();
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

const CALM = 300; // zwykła szerokość, o ile jest miejsce
const LOUD = 420; // tyle zajmuje nowość, o ile jest miejsce
const SHOWN = 5500; // tyle widać jedną nowość, zanim przyjdzie następna
const SILENT = {
  missing: ["GitHub", "Brak programu GitHub CLI"],
  signedOut: ["GitHub", "Zaloguj się"],
  offline: ["GitHub", "Brak połączenia"],
};
const BROKEN = ["missing", "signedOut"]; // samo nie przejdzie, więc ważniejsze niż ostatnia zmiana
let latest = null; // zmiana, którą widać
let queue = []; // nowości czekające na pokazanie
let showing = 0;

/** `before` to odległość od brzegu ekranu, żeby tapeta za szkłem zgrywała się z pulpitem. */
function layGithub(room, before) {
  const box = $("github");
  const small = room < TIGHT;
  box.classList.toggle("small", small);
  const wide = box.classList.contains("loud") ? LOUD : CALM;
  box.style.setProperty("--wide", `${small ? 42 : Math.min(wide, room)}px`);
  box.style.setProperty("--at-x", `${-before}px`);
}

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
  layLeft();
}

function showGithub({ on, ready, trouble, latest: newest, unread, arrived }) {
  const change = BROKEN.includes(trouble?.kind) ? null : newest;
  const box = $("github");
  box.hidden = !on;
  const badge = $("github-count");
  const more = unread > Number(badge.dataset.unread ?? 0);
  badge.hidden = !unread;
  badge.dataset.unread = unread;
  badge.textContent = unread > 99 ? "99+" : unread;
  if (more && visible && !calm.matches) badge.animate([{ scale: 0.5 }, { scale: 1.25, offset: 0.5 }, { scale: 1 }], { duration: 450, easing: "ease-out" });
  const news = unread ? count(unread, "nowa zmiana", "nowe zmiany", "nowych zmian") : "";
  if (arrived.length) {
    queue = [...queue, ...arrived].slice(-3);
    if (!showing) nextNews();
  } else if (change) {
    if (!showing && !queue.length && change.id !== latest?.id) showChange(change, false);
  } else {
    clearTimeout(showing);
    [latest, queue, showing] = [null, [], 0];
    box.classList.remove("loud");
    const [title, text] = trouble ? (SILENT[trouble.kind] ?? ["GitHub", trouble.message]) : ["GitHub", ready ? "Brak zmian" : "Sprawdzam zmiany…"];
    putNews(title, text, [el("span", "face", { innerHTML: GITHUB })], false);
    showAgo();
  }
  const words = change ? `${change.repo}\n${sentence(change)}` : $("github-news").innerText;
  box.title = [news, words].filter(Boolean).join("\n");
  box.ariaLabel = `GitHub. ${[news, words].filter(Boolean).join(". ")}`;
  layLeft();
}

setInterval(() => visible && showAgo(), 30_000);
await listen("github-news", ({ payload }) => showGithub(payload));
invoke("github_news").then((news) => {
  showGithub(news);
  $("github").offsetWidth; // pierwszy raz bez ruchu
  $("github").classList.remove("still");
});

/* ---- zegary ---- */

const meters = createMeters(["CPU", "RAM", "Dysk", "CPU °C", "GPU °C"], {
  every: 2000,
  calm: true,
  resized: () => layMeters(),
  open: (target) => invoke("launch", { target }).catch((reason) => console.error(reason)),
});
$("meters").append(...meters.nodes);

/** Zegary dostają miejsce, które zostało między programami a zegarem, a gdy jest go mało, chudną. */
function layMeters() {
  const box = $("meters");
  $("right").style.setProperty("--beside", `${$("side").offsetWidth}px`);
  const room = $("right").clientWidth - $("side").offsetWidth - 8;
  for (const look of [[], ["bare"], ["bare", "few"], ["bare", "few", "tight"]]) {
    box.classList.remove("bare", "few", "tight");
    box.classList.add(...look);
    if (box.offsetWidth <= room) break;
  }
  runMeters();
}

function showMeters(on) {
  $("meters").hidden = !on;
  layMeters();
}

/** Mierzy tylko wtedy, gdy jest co i komu pokazać. */
let measuring = false;
function runMeters() {
  const wanted = visible && !$("meters").hidden && !$("meters").classList.contains("tight");
  if (wanted === measuring) return;
  measuring = wanted;
  if (wanted) meters.start();
  else meters.stop();
}
new ResizeObserver(layMeters).observe($("right"));
new ResizeObserver(layMeters).observe($("side"));

/* ---- kiedy pasek jest na ekranie ---- */

new ResizeObserver(layLeft).observe($("left"));
new ResizeObserver(layLeft).observe($("weather"));
await listen("shown", ({ payload }) => {
  visible = payload;
  told = true;
  rest(!visible);
  moveMusic();
  runMeters();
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
  showAssistant();
  showMeters(parts.meters);
  showGroups();
  layLeft();
}
await listen("parts", ({ payload }) => showParts(payload));
const ready = await invoke("panel_ready");
if (!told) visible = ready.shown; // zdarzenie, które przyszło w międzyczasie, jest nowsze
rest(!visible);
moveMusic();
groups = ready.groups;
showParts(ready.parts);
showStatus(ready.status);
