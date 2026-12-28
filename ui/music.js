import { invoke, onOpen } from "./common.js";
import { gear, settings } from "./gear.js";
import { onGrip, onWheel, slides, SPEAKER, waves } from "./level.js";
import { AERI_SWITCH, follow, NEXT, NOTE, paintCover, position, press, PREVIOUS, REPEAT, SHUFFLE, TOGGLE, watch } from "./player.js";
import { t } from "./words.js";

const $ = (id) => document.getElementById(id);
$("cover").insertAdjacentHTML("afterbegin", NOTE);
$("shuffle").innerHTML = SHUFFLE;
$("repeat").innerHTML = REPEAT;
$("mute").innerHTML = `<svg viewBox="0 0 20 20" class="speaker" aria-hidden="true">${SPEAKER}</svg>`;
$("previous").innerHTML = PREVIOUS;
$("next").innerHTML = NEXT;
$("toggle").innerHTML = $("disc").innerHTML = TOGGLE;

let state = { track: null };
let held = null; // przewijany utwór; pusty napis: zaczął się już inny, więc to, co robi ręka, nie jest dla niego
const song = (track) => (track ? [track.id, track.title, track.artist].join("\n") : null);
let timer = 0;

const clock = (ms) => {
  const seconds = Math.floor(ms / 1000);
  const [h, m, s] = [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60, String(seconds % 60).padStart(2, "0")];
  return h ? `${h}:${String(m).padStart(2, "0")}:${s}` : `${m}:${s}`;
};

/** Wykonuje polecenie, a kłopot pokazuje po ludzku. `opening`: nie dało się otworzyć odtwarzacza, więc pomóc może wybór innego.
 *  `minor`: ruch kółka albo suwaka, który nie zabiera z ekranu kłopotu z czymś innym. */
async function run(work, { opening = false, minor = false } = {}) {
  const trouble = $("trouble");
  if (!minor || trouble.dataset.minor) {
    trouble.textContent = "";
    $("change").hidden = true;
  }
  try {
    await work();
  } catch (reason) {
    trouble.textContent = String(reason);
    trouble.dataset.minor = minor ? "1" : "";
    $("change").hidden = !opening;
  }
}

function showTime() {
  clearTimeout(timer);
  const { track } = state;
  if (!track) return;
  const { duration, playing } = track;
  const at = held ? Number($("seek").value) : position(track);
  if (!held) $("seek").value = at;
  $("seek").style.setProperty("--at", duration ? at / duration : 0);
  $("seek").ariaValueText = clock(at);
  $("passed").textContent = clock(at);
  // Do następnej pełnej sekundy; schowane okienko nie liczy.
  const asleep = document.documentElement.classList.contains("asleep");
  if (playing && !asleep) timer = setTimeout(showTime, 1005 - (at % 1000));
}

function show(next) {
  state = next;
  const { track, player, starting } = state;
  if (held && held !== song(track)) held = "";
  $("now").hidden = !track;
  $("play").hidden = Boolean(track);
  $("play").disabled = starting;
  $("play").querySelector("b").textContent = starting ? t("Uruchamiam…", "Starting…") : t("Puść muzykę", "Play music");
  $("quit").hidden = !player || Boolean(track && !["own", "aeri"].includes(track.source));
  showModes();
  $("open").textContent = { spotify: t("Otwórz Spotify", "Open Spotify"), aeri: t("Otwórz Aeri", "Open Aeri") }[track?.source] ?? t("Otwórz YouTube Music", "Open YouTube Music");
  if (!track) return;

  const { title, artist, album, playing, duration, can, cover } = track;
  $("title").textContent = $("title").title = title;
  $("artist").textContent = $("artist").title = [artist, album !== title && album].filter(Boolean).join(" · ");
  showHint();
  paintCover($("cover"), cover);
  $("now").classList.toggle("playing", playing);
  $("toggle").title = $("toggle").ariaLabel = playing ? t("Pauza", "Pause") : t("Graj", "Play");
  $("toggle").disabled = !(playing ? can.pause : can.play);
  $("previous").disabled = !can.previous;
  $("next").disabled = !can.next;
  $("line").hidden = !duration;
  $("seek").max = duration;
  $("seek").disabled = !can.seek;
  $("total").textContent = clock(duration);
  showTime();
}

$("toggle").addEventListener("click", () => {
  const { track } = state;
  // Przycisk reaguje od razu; prawdziwy stan i tak przyjdzie zdarzeniem.
  $("now").classList.toggle("playing", !track.playing);
  run(async () => {
    try {
      await press(track, track.playing ? "pause" : "play");
    } catch (reason) {
      show(state);
      throw reason;
    }
  });
});
$("previous").addEventListener("click", () => run(() => press(state.track, "previous")));
$("next").addEventListener("click", () => run(() => press(state.track, "next")));

$("seek").addEventListener("input", () => {
  held ??= song(state.track);
  showTime();
});
// Suwak puszczony tam, gdzie był, nie zgłasza zmiany. Ta, jeśli jest, przychodzi zaraz po puszczeniu.
onGrip($("seek"), () => (held = null), () => setTimeout(() => {
  held = null;
  showTime();
}));
$("seek").addEventListener("change", ({ target }) => {
  const at = Number(target.value);
  const mine = Boolean(held);
  held = null;
  if (!mine) return showTime();
  Object.assign(state.track, { position: at, seen: performance.now() });
  showTime();
  run(() => press(state.track, "seek", { at }));
});

/* ---- losowo i w kółko ---- */

let modes = null; // odpowiedź `music_modes`
const asked = {}; // kliknięte, ale jeszcze niepotwierdzone: { id odtwarzacza, value }; od razu widać skutek

const NAMES = { shuffle: t("Losowa kolejność", "Shuffle"), repeat: t("Powtarzanie", "Repeat") };
/** Co jest teraz i co zrobi kliknięcie. */
const SAYS = {
  shuffle: {
    true: t("Losowa kolejność jest włączona. Kliknij, żeby grać po kolei.", "Shuffle is on. Click to play in order."),
    false: t("Utwory grają po kolei. Kliknij, żeby grać losowo.", "Playing in order. Click to shuffle."),
    null: t("Kliknij, żeby grać losowo.", "Click to shuffle."),
  },
  repeat: {
    off: t("Powtarzanie jest wyłączone. Kliknij, żeby powtarzać całą listę.", "Repeat is off. Click to repeat the whole queue."),
    all: t("Powtarza się cała lista. Kliknij, żeby powtarzać ten utwór.", "The whole queue repeats. Click to repeat this track."),
    one: t("Powtarza się ten utwór. Kliknij, żeby wyłączyć powtarzanie.", "This track repeats. Click to turn repeat off."),
    null: t("Kliknij, żeby powtarzać całą listę.", "Click to repeat the whole queue."),
  },
};
const FOLLOWS = { off: "all", all: "one", one: "off" };
const next = (kind, now) => (kind === "shuffle" ? !now : FOLLOWS[now] ?? "all");

const DISMISSED = "music-aeri-switch";
let dismissed = false;
try {
  dismissed = localStorage.getItem(DISMISSED) !== null;
} catch {
  // Bez pamięci strony napis pokaże się jeszcze raz.
}
const STRANGE = t("Aeri nie odpowiada na polecenia Dockyard, więc losową kolejność i powtarzanie zmienisz tylko w nim.", "Aeri does not answer Dockyard, so shuffle and repeat can be changed only there.");

function showModes() {
  const now = modes?.id && modes.id === state.track?.id ? modes : null; // wiadomość o poprzednim odtwarzaczu
  for (const kind of ["shuffle", "repeat"]) {
    const button = $(kind);
    if (asked[kind] && asked[kind].id !== state.track?.id) delete asked[kind]; // gra już kto inny
    const value = asked[kind]?.value ?? now?.[kind] ?? null;
    button.hidden = !now?.can[kind];
    button.title = SAYS[kind][value];
    button.ariaLabel = kind === "repeat" && value ? `${NAMES.repeat}: ${{ off: t("wyłączone", "off"), all: t("cała lista", "whole queue"), one: t("ten utwór", "this track") }[value]}` : NAMES[kind];
    button.ariaPressed = value === null ? null : String(value !== false && value !== "off");
    button.dataset.mode = value;
  }
  const off = now?.remote === "off" && !dismissed;
  $("switch").hidden = !off && now?.remote !== "strange";
  $("switch").querySelector("p").textContent = off ? AERI_SWITCH : STRANGE;
  $("enough").hidden = !off;
}

/** W drodze jest najwyżej jedno polecenie na przycisk. Szybkie kliknięcia się nie gubią: liczy się ostatnie.
 *  Wszystkie idą do odtwarzacza, przy którym kliknięto, a gdy zacznie grać inny, reszta przepada. */
function ask(kind) {
  if (asked[kind]) {
    asked[kind].value = next(kind, asked[kind].value);
    return showModes();
  }
  const { id } = modes;
  const mine = (asked[kind] = { id, value: next(kind, modes[kind]) });
  const current = () => asked[kind] === mine;
  showModes();
  run(async () => {
    try {
      for (let done; current() && done !== mine.value;) {
        done = mine.value;
        const shown = await press({ id }, kind, kind === "shuffle" ? { on: done } : { mode: done });
        // Zdarzenie bywa później niż odpowiedź, a następne kliknięcie ma liczyć od nowej wartości.
        if (shown !== false && modes?.id === id) modes = { ...modes, [kind]: done };
      }
    } catch (reason) {
      if (current()) throw reason;
    } finally {
      if (current()) delete asked[kind];
      showModes();
    }
  });
}
for (const kind of ["shuffle", "repeat"]) $(kind).addEventListener("click", () => ask(kind));
$("enough").addEventListener("click", () => {
  dismissed = true;
  try {
    localStorage.setItem(DISMISSED, "1");
  } catch {
    // Bez pamięci strony napis wróci przy następnym uruchomieniu.
  }
  const focused = document.activeElement === $("enough");
  showModes();
  if (focused) $(loud ? "mute" : "toggle").focus(); // klawiatura zostaje obok, a nie na początku strony
});

/* ---- głośność odtwarzacza ---- */

let loud = null; // { player, level, muted } albo nic, gdy nie otworzył jeszcze dźwięku

const MUTE = t("Wycisz odtwarzacz", "Mute the player");
$("mute").ariaLabel = MUTE; // o stanie mówi ariaPressed, więc nazwa się nie zmienia

/** Suwak, głośnik i liczba na okładce. Wyciszony zostawia suwak na swoim miejscu, ale mówi, że nic nie słychać. */
function drawVolume(level, muted) {
  const heard = muted ? 0 : level;
  $("volume").classList.toggle("muted", muted);
  $("level").style.setProperty("--at", level / 100);
  $("level").ariaValueText = `${level}%${muted ? t(", wyciszone", ", muted") : ""}`;
  $("percent").textContent = `${heard}%`;
  $("mute").firstChild.dataset.level = waves({ level, muted });
  $("mute").ariaPressed = String(muted);
  $("mute").title = muted ? t("Włącz dźwięk odtwarzacza", "Unmute the player") : MUTE;
}
/** Każde polecenie mówi, czyją głośność było widać. Gdy gra już kto inny, program je pominie. */
async function change(command, what, minor = true) {
  if (!loud) return;
  const { player } = loud;
  await run(() => invoke(command, { id: player, ...what }).catch((reason) => {
    if (loud?.player !== player) return;
    volume.show(loud); // wraca to, co jest naprawdę
    throw reason;
  }), { minor });
}
const volume = slides($("level"), {
  draw: drawVolume,
  send: (level) => change("music_level", { level }),
  silence: (muted) => change("music_mute", { muted }, false),
});
function showVolume(now) {
  if (loud?.player !== now?.player) {
    volume.replace(now);
    drops.forEach((drop) => drop());
  }
  loud = now;
  $("volume").hidden = $("loud").hidden = !now;
  if (!now) return;
  volume.show(now);
  const heard = now.muted ? 0 : now.level;
  $("loud").firstChild.textContent = `${heard}%`;
  $("loud").style.setProperty("--at", heard / 100);
}
$("mute").addEventListener("click", volume.mute);

/** Dymek wyskakuje przy kursorze, więc podczas kręcenia zasłaniałby liczbę. */
function showHint() {
  const wheel = loud && t("Kółko myszy zmienia głośność", "The mouse wheel changes the volume");
  $("cover").title = $("cover").classList.contains("turning") ? "" : [$("open").textContent, wheel].filter(Boolean).join("\n");
}
const turn = (by) => change("music_turn", { by });
const drops = [onWheel($("cover"), turn, showHint), onWheel($("volume"), turn)];

$("play").addEventListener("click", () => run(() => invoke("music_play"), { opening: true }));
for (const id of ["open", "cover"]) {
  $(id).addEventListener("click", () => run(() => invoke("music_open", { id: state.track?.id ?? null }), { opening: true }));
}
$("quit").addEventListener("click", () => run(() => invoke("music_quit")));
$("change").addEventListener("click", () => settings("music"));
gear($("setup"), "music");
addEventListener("keydown", ({ key }) => key === "Escape" && invoke("close_popup"));

/* ---- okno ---- */

/** Program przycina okno do karty. W trakcie zmiany działa całe, żeby nic nie było ucięte. */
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

const refreshers = [
  await follow(show),
  await watch("music-volume", "music_volume", (now) => {
    showVolume(now);
    showHint();
  }),
  await watch("music-modes", "music_modes", (now) => {
    modes = now;
    showModes();
  }),
];
/** O zamknięciu cichego okna przeglądarki nikt nie dał znać, a przełącznik w Aeri można było włączyć przed chwilą. */
const refresh = () => refreshers.forEach((again) => again());
addEventListener("focus", refreshers[2]);
onOpen(() => {
  held = null;
  $("trouble").textContent = "";
  $("change").hidden = true;
  showTime();
  refresh();
  fit();
});
