import { el, invoke, onOpen } from "./common.js";
import { follow, NEXT, NOTE, paintCover, position, press, PREVIOUS, TOGGLE } from "./player.js";
import { t } from "./words.js";

const $ = (id) => document.getElementById(id);
$("cover").innerHTML = NOTE;
$("previous").innerHTML = PREVIOUS;
$("next").innerHTML = NEXT;
$("toggle").innerHTML = $("disc").innerHTML = TOGGLE;

let state = { track: null };
let held = false; // palec na suwaku
let timer = 0;

const clock = (ms) => {
  const seconds = Math.floor(ms / 1000);
  const [h, m, s] = [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60, String(seconds % 60).padStart(2, "0")];
  return h ? `${h}:${String(m).padStart(2, "0")}:${s}` : `${m}:${s}`;
};

/** Wykonuje polecenie, a kłopot pokazuje po ludzku. */
async function run(work) {
  $("trouble").textContent = "";
  try {
    await work();
  } catch (reason) {
    $("trouble").textContent = String(reason);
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

/** Gdzie zalogować się na konto, jeśli to nieoczywiste. */
const HINTS = {
  aeri: t("Do konta zalogujesz się w ustawieniach Aeri.", "Sign in to your account in the Aeri settings."),
  own: t("Do konta Google zalogujesz się tylko w przeglądarce.", "Sign in to your Google account only in the browser."),
};

/** Gdzie otwierać YouTube Music: Aeri, przeglądarki z tego komputera i osobne okno. */
function showPlaces({ place, places = [] }) {
  const box = $("places");
  box.hidden = places.length < 2;
  $("hint").textContent = HINTS[place] ?? "";
  const row = box.querySelector("div");
  if (row.childElementCount !== places.length) {
    row.replaceChildren(...places.map(({ id, name }) => {
      const input = el("input", "", { type: "radio", name: "place", value: id });
      input.addEventListener("change", () => run(() => invoke("music_place", { place: id })));
      const label = el("label", "");
      label.append(input, name);
      return label;
    }));
  }
  for (const input of row.querySelectorAll("input")) input.checked = input.value === place;
}

function show(next) {
  state = next;
  const { track, player, starting, others } = state;
  $("now").hidden = !track;
  $("play").hidden = Boolean(track);
  $("play").disabled = starting;
  $("play").querySelector("b").textContent = starting ? t("Uruchamiam…", "Starting…") : t("Puść muzykę", "Play music");
  $("quit").hidden = !player || Boolean(track && !["own", "aeri"].includes(track.source));
  $("open").textContent = { spotify: t("Otwórz Spotify", "Open Spotify"), aeri: t("Otwórz Aeri", "Open Aeri") }[track?.source] ?? t("Otwórz YouTube Music", "Open YouTube Music");
  $("others").checked = others;
  showPlaces(state);
  if (!track) return;

  const { title, artist, album, playing, duration, can, cover } = track;
  $("title").textContent = $("title").title = title;
  $("artist").textContent = $("artist").title = [artist, album !== title && album].filter(Boolean).join(" · ");
  $("cover").title = $("open").textContent;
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
  held = true;
  showTime();
});
$("seek").addEventListener("change", ({ target }) => {
  const at = Number(target.value);
  held = false;
  if (!state.track) return;
  Object.assign(state.track, { position: at, seen: performance.now() });
  showTime();
  run(() => press(state.track, "seek", at));
});

$("play").addEventListener("click", () => run(() => invoke("music_play")));
for (const id of ["open", "cover"]) {
  $(id).addEventListener("click", () => run(() => invoke("music_open", { id: state.track?.id ?? null })));
}
$("quit").addEventListener("click", () => run(() => invoke("music_quit")));
$("others").addEventListener("change", ({ target }) => run(() => invoke("music_others", { on: target.checked })));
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

const refresh = await follow(show);
onOpen(() => {
  held = false;
  $("trouble").textContent = "";
  showTime();
  refresh(); // o zamknięciu cichego okna przeglądarki nikt nie dał znać
  fit();
});
