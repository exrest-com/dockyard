/** Wyspa u góry ekranu: asystent, gdy okno rozmowy jest schowane. Mówi, co robi, i słucha. Rozwinięta pokazuje ostatnie kroki i Stop. */
import { el, invoke, listen, warms } from "./common.js";
import { clock, drawing, glyph, halted, orb, roll, short, tick } from "./agent.js";
import { moodOf, sphere } from "./sphere.js";
import { t } from "./words.js";

const $ = (id) => document.getElementById(id);
const [island, body] = [$("island"), document.body];
const ball = sphere(78, 170);
$("head").prepend(orb(), ball.node);

const STAY = 6000; // ms; tyle widać wynik
const MORPH = 340; // trochę dłużej niż przejścia w island.css
const SILENCE = 12_000; // inna aplikacja nie mówi, że skończyła, więc poznajemy to po ciszy

let work = null; // { by, since, answer, writing, stopped, over, ear }; `by` to nazwa innej aplikacji, `ear` znaczy samo słuchanie
let phase = "off"; // rozmowa głosowa
let active = false; // inna aplikacja właśnie wykonuje polecenie
let chatOpen = false;
let shown = false;
let hovered = false;
let leaving = 0;
let settling = 0;

/* ---- kształt ---- */

/** Rozmiar bez skalowania, które wyspa ma przy pojawianiu się. */
const size = () => [Math.ceil(parseFloat(getComputedStyle(island).width)), island.offsetHeight];
const place = (width, height) => invoke("island_shape", { width, height });
place(0, 0); // po awarii strony mogło zostać puste okno

/** Płynnie przechodzi do rozmiaru, jakiego chce treść. Okno rośnie przed ruchem, a maleje po nim. */
function reshape() {
  if (!shown) return;
  const from = [island.offsetWidth, island.offsetHeight];
  island.style.transition = "none";
  island.style.width = island.style.height = "";
  const to = size();
  [island.style.width, island.style.height] = from.map((v) => `${v}px`);
  island.offsetWidth; // bez tego przeglądarka połączyłaby oba rozmiary w jeden
  island.style.transition = "";
  [island.style.width, island.style.height] = to.map((v) => `${v}px`);
  place(Math.max(from[0], to[0]), Math.max(from[1], to[1]));
  clearTimeout(settling);
  settling = setTimeout(() => place(...to), MORPH);
}

function show(on) {
  if (shown === on) return;
  shown = on;
  clearTimeout(settling);
  if (on) {
    island.style.width = island.style.height = "";
    place(...size()).then(() => requestAnimationFrame(() => body.classList.toggle("shown", shown)));
    return;
  }
  body.classList.remove("shown");
  hovered = false; // okno znika spod kursora, więc może nie być `pointerleave`
  settling = setTimeout(() => {
    expand(false);
    place(0, 0);
  }, 170);
}

function expand(on) {
  island.classList.toggle("expanded", on);
  $("head").ariaExpanded = String(on);
  reshape();
}

let glow = null;
/** Poświata od górnej krawędzi ekranu: najmocniejsza w rozmowie, słabsza przy pracy, a po niej żadna. */
function shine() {
  const mood = !work || chatOpen ? null : talking() ? moodOf(phase) : work.over ? null : "work";
  if (mood !== glow) invoke("aura", { mood: (glow = mood) });
}

function refresh() {
  show(Boolean(work) && !chatOpen);
  shine();
}

function leaveIn(ms) {
  clearTimeout(leaving);
  if (ms) leaving = setTimeout(() => (hovered ? leaveIn(1500) : drop()), ms);
}

function drop() {
  clearTimeout(leaving);
  work = null;
  spin(false); // schowana wyspa nie ma czym kręcić
  refresh();
}

/** Wynik znika po chwili, samo słuchanie od razu, a w trakcie rozmowy nic. */
function rest() {
  if (!work?.over) return;
  if (talking()) leaveIn(0);
  else if (work.ear) drop();
  else leaveIn(STAY);
}

/* ---- praca ---- */

function clean(by, ear) {
  leaveIn(0);
  work = { by, since: performance.now(), answer: "", writing: false, stopped: false, over: ear, ear };
  $("steps").replaceChildren();
  $("answer").hidden = true;
  $("ring").replaceChildren();
  $("who").textContent = by ?? t("Asystent", "Assistant");
  body.classList.toggle("outside", Boolean(by));
  spin(!ear);
}

function begin(by = null) {
  clean(by, false);
  tell(t("Myślę", "Thinking"));
  countUp();
  reshape();
  refresh();
}

function spin(on) {
  body.classList.toggle("working", on);
  $("line").classList.toggle("shimmer", on);
}

function tell(text) {
  const line = $("line");
  const before = line.dataset.text;
  if (before === text) return;
  if (before && text.startsWith(before)) line.dataset.text = line.lastChild.textContent = text; // odpowiedź tylko urosła
  else roll(line, text);
  reshape();
}

const countUp = () => ($("time").textContent = clock(performance.now() - work.since));
setInterval(() => work && !work.over && countUp(), 1000);

/** Treść odpowiedzi bez znaczników, w jednym kawałku. */
const plain = (text) => text.replace(/\*\*|`|^\s*#+\s+/gm, "").replace(/\s+/g, " ").trim();

const bad = () => drawing('<path d="M10 5.5v5.5M10 14.3h.01"/>', "bad");

function showAnswer(answer) {
  $("answer").textContent = answer;
  $("answer").hidden = !answer;
}

function finish(text, good = true) {
  if (!work || work.ear) return; // koniec poprzedniej pracy może przyjść, gdy już słuchamy dalej
  work.over = true;
  shine();
  spin(false);
  $("ring").replaceChildren(work.stopped ? halted() : good ? tick() : bad());
  const answer = plain(text);
  showAnswer(answer);
  if (island.classList.contains("expanded")) $("steps").replaceChildren(); // jest miejsce na odpowiedź
  tell(work.stopped ? t("Zatrzymano", "Stopped") : answer || t("Gotowe", "Done"));
  reshape();
  rest();
}

/* ---- rozmowa głosowa ---- */

const talking = () => ["connecting", "listening", "thinking", "speaking"].includes(phase);
/** Teraz wyspa należy do rozmowy, więc kroki innych aplikacji jej nie zabierają. */
const taken = () => ["connecting", "listening", "speaking"].includes(phase);

function hearken(words = t("Słucham…", "Listening…")) {
  clean(null, true);
  $("time").textContent = "";
  tell(words);
  reshape();
  refresh();
}

/** To, co już słychać: całe zdania odpowiedzi, która może się jeszcze pisać. */
function speak() {
  if (!work || work.by || work.over) return;
  const said = work.writing && work.answer.match(/^.*[.!?…](?=\s|$)/s)?.[0];
  const answer = plain(said || work.answer);
  if (!answer) return;
  showAnswer(answer);
  $("line").classList.remove("shimmer");
  tell(answer);
}

/** Krótko, co przeszkodziło w rozmowie. */
function complain(problem) {
  if (!work) return;
  work.ear = false; // jest co przeczytać
  if (work.over) {
    spin(false);
    $("ring").replaceChildren(bad());
  }
  tell(problem);
}

const on = {
  // Spóźniony zapis: odpowiedź już się pokazuje, więc nie zaczynamy od nowa.
  user: ({ late }) => late || begin(),
  voice({ phase: next, problem }) {
    const before = phase;
    const wasTalking = talking();
    phase = next;
    body.classList.toggle("talking", talking());
    ball.mood(moodOf(next));
    ball.level(0);
    if (next === "listening" && before !== next) hearken();
    if (next === "connecting" && before !== next) {
      hearken(t("Łączę…", "Connecting…"));
      $("line").classList.add("shimmer");
    }
    if (next === "thinking" && work?.ear) {
      spin(true);
      tell(t("Myślę", "Thinking"));
    }
    if (next === "thinking" && before === "speaking" && work && !work.over) {
      $("line").classList.add("shimmer");
      tell(t("Myślę", "Thinking"));
    }
    if (next === "speaking") speak();
    if (problem && (wasTalking || talking())) complain(problem);
    if (before === next) return;
    reshape(); // kula ma inny rozmiar niż mały znak
    shine();
    rest();
  },
  level: ({ level }) => talking() && ball.level(level),
  caption: ({ who, text }) => who === "user" && phase === "listening" && work?.ear && tell(plain(text)),
  step({ text, by }) {
    if (by && taken()) return;
    if (!work || work.over) begin(by);
    if (work.by) leaveIn(active ? 0 : SILENCE);
    const what = short(by && by !== work.by ? `${by}: ${text}` : text);
    work.writing = false;
    const row = el("li", "");
    row.append(glyph(what), el("span", "", { textContent: what }));
    $("steps").append(row);
    while ($("steps").childElementCount > 3) $("steps").firstChild.remove();
    if (phase !== "speaking") tell(what);
  },
  think: () => work && !work.over && phase !== "speaking" && tell(t("Myślę", "Thinking")),
  text({ delta, fresh }) {
    if (fresh && (!work || work.over || work.ear)) begin(); // odpowiedź wyprzedziła zapis pytania
    if (!work || work.over) return;
    if (!work.writing) work.answer = "";
    work.writing = true;
    work.answer += delta;
    if (phase === "speaking") speak();
    else tell(t("Piszę odpowiedź", "Writing the answer"));
  },
  say({ text }) {
    if (work) [work.answer, work.writing] = [text, false];
    if (phase === "speaking") speak();
  },
  stopped() {
    active = false;
    if (!work || work.over) return;
    work.stopped = true;
    if (work.by) finish(""); // o końcu własnej pracy powie `done`
  },
  done() {
    // Zdanie, na które nikt nie odpowiedział (np. z telewizora), nie zostawia wyspy na „Myślę”.
    if (phase === "listening" && work && !work.over && !work.answer) return hearken();
    finish(work?.answer ?? "");
  },
  error: ({ message }) => finish(message, false),
  outside({ on: working, name }) {
    active = working;
    if (taken()) return;
    if (working && (!work || work.over)) begin(name);
    if (work?.by && !work.over) leaveIn(working ? 0 : SILENCE);
  },
  window({ shown: open }) {
    chatOpen = open;
    if (work?.over && !talking()) drop(); // wynik widać było w rozmowie
    else refresh();
  },
  reset: drop,
};

$("head").addEventListener("click", () => expand(!island.classList.contains("expanded")));
$("open").addEventListener("click", () => invoke("toggle_assistant"));
warms($("open"), "assistant");
$("stop").addEventListener("click", () => invoke("agent_stop"));
$("dismiss").addEventListener("click", () => {
  // Schowana wyspa nie może zostawić otwartego mikrofonu, więc kończymy też rozmowę.
  if (talking()) {
    invoke("agent_stop");
    invoke("voice_talk", { on: false });
  }
  drop();
});
island.addEventListener("pointerenter", () => (hovered = true));
island.addEventListener("pointerleave", () => (hovered = false));

// Wyspa powstaje dopiero z pierwszym zdarzeniem, więc najpierw odtwarza to, co ją ominęło (src/island.rs).
const early = [];
let hear = (event) => early.push(event);
await listen("island", ({ payload }) => hear(payload));
listen("agent", ({ payload }) => payload.kind === "level" && on.level(payload));
const [missed, open] = await invoke("island_ready");
chatOpen = open;
hear = (event) => on[event.kind]?.(event);
[...missed, ...early].forEach(hear);
const state = await invoke("agent_state"); // po awarii strony zostaje tylko to
if (state.busy && !work) begin();
if (state.voice && phase === "off") on.voice(state.voice);
