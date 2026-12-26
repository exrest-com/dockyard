/** Rozmowa z asystentem. Stan trzyma program; to okno można w każdej chwili zamknąć i otworzyć. */
import { aurora, loud, orb, roll, seconds } from "./agent.js";
import { el, invoke, label as windowName, listen, onOpen, warms } from "./common.js";
import { createRun } from "./run.js";
import { moodOf, sphere } from "./sphere.js";
import { t } from "./words.js";

const $ = (id) => document.getElementById(id);
const [log, scroll, text] = [$("log"), $("scroll"), $("text")];

let busy = false;
let outside = false; // steruje inna aplikacja
let active = false; // i właśnie wykonuje polecenie
let ready = false;
let stopped = false;
let quiet = 0;
let voice = null; // { phase, phrase, problem, engine }

/* ---- tekst modelu ---- */

/** Pogrubienie i `kod`. Zawsze przez węzły tekstowe, bo treść może pochodzić z cudzej strony albo maila. */
function inline(node, source) {
  for (const part of source.split(/(\*\*[^*]+\*\*|`[^`]+`)/)) {
    if (/^\*\*.+\*\*$/.test(part)) node.append(el("b", "", { textContent: part.slice(2, -2) }));
    else if (/^`.+`$/.test(part)) node.append(el("code", "", { textContent: part.slice(1, -1) }));
    else node.append(part);
  }
  return node;
}

/** Akapity, listy i bloki kodu; reszta znaczników zostaje zwykłym tekstem. */
function format(source) {
  const blocks = [];
  let open = null; // blok, do którego dochodzą kolejne wiersze
  for (const line of source.split("\n")) {
    const fence = /^\s*```/.test(line);
    const item = line.match(/^\s*(?:[-*•]|(\d+)[.)])\s+(.*)/);
    if (open?.tagName === "PRE") {
      if (fence) open = null;
      else open.textContent += (open.textContent && "\n") + line;
    } else if (fence) {
      blocks.push((open = el("pre", "")));
    } else if (item) {
      const tag = item[1] ? "OL" : "UL";
      if (open?.tagName !== tag) blocks.push((open = el(tag, "", item[1] ? { start: Number(item[1]) } : {})));
      open.append(inline(el("li", ""), item[2]));
    } else if (!line.trim()) {
      if (open?.tagName === "P") open = null; // puste wiersze między punktami nie dzielą listy
    } else {
      const words = line.replace(/^#+\s+/, "");
      if (open?.tagName === "P") open.append(el("br", ""));
      else blocks.push((open = el("p", "")));
      inline(open, words);
    }
  }
  return blocks;
}

/* ---- wiadomości ---- */

let last = null; // { who, text, node }
let reply = null; // odpowiedź na bieżące polecenie; nowsza ją zastępuje
let run = null; // trwająca praca: „Myślę” i kroki
let atBottom = true;
let frame = 0;

scroll.addEventListener("scroll", () => {
  atBottom = scroll.scrollHeight - scroll.scrollTop - scroll.clientHeight < 40;
});
const follow = () => atBottom && (scroll.scrollTop = scroll.scrollHeight);
// Rosnące pole i karta pytania zabierają miejsce rozmowie, a kroki ją wydłużają.
const resized = new ResizeObserver(follow);
resized.observe(scroll);
resized.observe(log);

function paint({ who, text: content, node }) {
  if (who === "assistant") node.replaceChildren(...format(content));
  else node.textContent = content;
}

function add(who, content) {
  flush();
  last = { who, text: content, node: el("div", who) };
  paint(last);
  log.append(last.node);
  if (who === "user") reply = null;
  if (who === "assistant") reply = last.node;
  $("welcome").hidden = true;
  if (who === "user") atBottom = true;
  follow();
}

/** Zapis pytania, który przyszedł po rozpoczęciu odpowiedzi, staje nad nią. */
function addAbove(content) {
  flush();
  const node = el("div", "user", { textContent: content });
  log.insertBefore(node, reply);
  $("welcome").hidden = true;
  follow();
}

/** Dopisuje kawałek odpowiedzi; rysuje najwyżej raz na klatkę. */
function stream(delta) {
  if (last?.who !== "assistant") {
    if (!delta.trim()) return;
    add("assistant", "");
  }
  last.text += delta;
  frame ||= requestAnimationFrame(flush);
}

function flush() {
  if (!frame) return;
  cancelAnimationFrame(frame);
  frame = 0;
  paint(last);
  follow();
}

/** Zaczyna pracę: jeden blok kroków na jedno polecenie. */
function begin(options) {
  run?.end();
  stopped = false;
  run = createRun(options);
  last = null;
  log.append(run.node);
  $("welcome").hidden = true;
}

function finish(text, broken) {
  run?.end(text, broken);
  run = null;
}

/** Inna aplikacja nie mówi, że skończyła, więc poznajemy to po ciszy. */
function visit(name) {
  outside = true;
  clearTimeout(quiet);
  if (!active) quiet = setTimeout(leave, 12_000);
  if (!run) begin({ label: t(`Steruje ${name}`, `${name} is controlling`) });
  fits();
}

function leave() {
  clearTimeout(quiet);
  outside = active = false;
  if (!busy) finish();
  fits();
}

function clear() {
  flush();
  finish();
  last = reply = null;
  atBottom = true;
  log.replaceChildren();
  $("welcome").hidden = false;
}

/* ---- stan pracy ---- */

function setBusy(value) {
  busy = value;
  document.body.classList.toggle("working", busy);
  fits();
  describe();
}

const phases = { dictating: [t("Zapisuję…", "Writing…"), t("Mów, zapisuję…", "Speak, I'm writing it down…")] };

/** Co się dzieje: słowem w nagłówku i podpowiedzią w pustym polu. */
function describe() {
  const [status, hint] = phases[voice?.phase] ?? [];
  $("status").textContent = status ?? (busy || ready || !$("problem").hidden ? "" : t("Uruchamiam…", "Starting…"));
  text.placeholder = hint ?? (busy ? t("Dopisz uwagę…", "Add a note…") : t("Napisz, co zrobić", "Type what to do"));
  const lit = talking() || recording() || busy;
  document.body.classList.toggle("lit", lit || !$("welcome").hidden);
  caption();
}

/** Z długiej wypowiedzi widać koniec, bo to on właśnie powstaje. */
const tailOf = (words) => (words.length > 70 ? `…${words.slice(-70).replace(/^\S*\s/, "")}` : words);
const name = (phrase) => phrase.charAt(0).toUpperCase() + phrase.slice(1);

/** Podpis kuli i to, co zrobi kliknięcie w nią. `words` to słowa, które właśnie słychać. */
function caption(words) {
  const phase = voice?.phase;
  const rest = phase === "waiting" ? t(`Powiedz „${name(voice.phrase)}” albo kliknij`, `Say “${name(voice.phrase)}” or click`) : t("Kliknij i mów", "Click and talk");
  $("caption").classList.toggle("words", Boolean(words));
  if (words) return ($("caption").lastElementChild.textContent = $("caption").dataset.text = tailOf(words));
  const said = { connecting: t("Łączę…", "Connecting…"), listening: t("Słucham…", "Listening…"), dictating: t("Zapisuję…", "Writing…"), thinking: t("Myślę", "Thinking"), speaking: t("Mówię", "Speaking") };
  roll($("caption"), said[phase] ?? rest);
  $("caption").classList.toggle("shimmer", phase === "thinking" || phase === "connecting");
  $("ball").title = $("ball").ariaLabel = ends() ? t("Zakończ rozmowę", "End the conversation") : talking() ? t("Przerwij i mów", "Interrupt and talk") : t("Porozmawiaj", "Talk");
}

function setProblem(message) {
  $("problem").hidden = !message;
  $("problem").firstElementChild.textContent = message ?? "";
  if (message) $("welcome").hidden = true;
  else $("welcome").hidden = log.childElementCount > 0;
}

/* ---- zgoda ---- */

const GUARD = 400; // ms; kliknięcie wycelowane w coś innego nie może zatwierdzić świeżego pytania
let asked = null;
let shownAt = 0;

function showAsk(question) {
  asked = question;
  $("ask").hidden = !asked;
  if (!asked) return;
  $("question").textContent = asked.question;
  shownAt = performance.now();
  $("no").focus();
}

function answer(yes) {
  if (!asked || (yes && performance.now() - shownAt < GUARD)) return;
  invoke("agent_answer", { id: asked.id, yes });
  closeAsk();
}

function closeAsk() {
  const focused = $("ask").contains(document.activeElement);
  showAsk(null);
  if (focused) text.focus();
}

$("yes").addEventListener("click", () => answer(true));
$("no").addEventListener("click", () => answer(false));

/* ---- pisanie ---- */

/** W trakcie pracy przycisk wysyłania ustępuje miejsca Stop, dopóki nie ma czego dopisać. */
function fits() {
  const empty = !text.value.trim();
  $("stop").hidden = !busy && !outside && !talking();
  $("send").disabled = empty;
  $("send").hidden = empty && !$("stop").hidden;
}

async function send(command) {
  if (starting || recording() || piece) dictate(false, false);
  [piece, deaf] = [null, true];
  setBusy(true);
  try {
    await invoke("agent_send", { text: command });
  } catch {
    text.value ||= command; // powód pokazuje zdarzenie `error`
    fits();
  }
}

$("composer").addEventListener("submit", (event) => {
  event.preventDefault();
  const command = text.value.trim();
  if (!command) return;
  text.value = "";
  fits();
  send(command);
});
text.addEventListener("input", () => {
  if (piece) edited();
  fits();
});
text.addEventListener("keydown", (event) => {
  if (event.key !== "Enter" || event.shiftKey || event.isComposing) return;
  event.preventDefault();
  $("composer").requestSubmit();
});
for (const example of document.querySelectorAll(".example")) {
  example.addEventListener("click", () => {
    send(example.textContent);
    text.focus();
  });
}

/* ---- mikrofon ---- */

const talking = () => ["connecting", "listening", "thinking", "speaking"].includes(voice?.phase);
/** Kliknięcie w kulę kończy rozmowę, w której nikt nie mówi i nic się nie robi. */
const ends = () => voice?.phase === "listening" || voice?.phase === "connecting";
const recording = () => voice?.phase === "dictating";
const mark = orb();
const ball = sphere(176);
const glow = aurora();

function setVoice(next) {
  voice = next;
  starting = false;
  const { classList } = document.body;
  classList.toggle("listening", voice?.phase === "listening");
  classList.toggle("talking", talking());
  classList.toggle("hearing", recording() || voice?.phase === "listening");
  ball.mood(moodOf(voice?.phase));
  $("mic").ariaPressed = String(recording());
  $("mic").title = recording() ? t("Zakończ dyktowanie", "End dictation") : t("Dyktuj", "Dictate");
  $("unheard").textContent = voice?.problem ?? "";
  pulse(0);
  describe();
  fits();
}

/** Głos porusza kulą i poświatą, a obwódką pola tylko wtedy, gdy to mówi człowiek. */
function pulse(level) {
  for (const node of [glow, $("composer")]) loud(node, level);
  loud($("mic"), recording() ? level : 0);
  loud(mark, voice?.phase === "listening" ? level : 0);
  ball.level(level);
}

/** Ustawienia są w Centrum Dockyard. */
function openSettings(at = {}) {
  if (recording()) dictate(false); // Centrum może zasłonić pole
  invoke("assistant_settings", at).catch((reason) => setProblem(String(reason)));
}

/** Gdy nie ma czym słuchać, prowadzimy do ustawień. Rozmowa z OpenAI obywa się bez pobranego modelu, dyktowanie nie.
 *  Pytamy za każdym razem, bo w Centrum mogło się to właśnie zmienić. */
async function hearable(talk) {
  const speech = await invoke("voice_state").catch(() => null);
  if (speech && (talk && speech.options.engine === "openai" ? speech.live?.ready !== false : speech.installed)) return true;
  openSettings({ voice: true });
}

$("ball").addEventListener("click", async () => {
  if (!(await hearable(true))) return;
  try {
    await invoke("voice_talk", { on: !ends() });
  } catch (reason) {
    setVoice({ ...voice, problem: String(reason) });
  }
});

let piece = null; // wypowiedź w polu, którą podmieni następne rozpoznanie: { start, end, words, skip }
let known = ""; // treść pola po ostatniej zmianie
let deaf = false; // po wysłaniu spóźniony tekst przepada
let starting = false; // prosiliśmy o dyktowanie, a mikrofon jeszcze nie ruszył

async function dictate(on, keep = true) {
  starting = on;
  if (on) [piece, deaf] = [null, false];
  try {
    await invoke("voice_dictate", { on, keep });
  } catch (reason) {
    setVoice({ ...voice, problem: String(reason) });
  }
}

/** Wpisuje wypowiedź za tym, co już jest w polu. Kursor zostaje tam, gdzie był. */
function hear(speech, done) {
  if (deaf) return;
  const last = text.value.length;
  piece ??= { start: last, end: last, words: 0, skip: 0 };
  const { start, end, skip } = piece;
  const words = speech.split(/\s+/).filter(Boolean);
  let added = words.slice(skip).join(" ");
  if (added && /\S$/.test(text.value.slice(0, start))) added = ` ${added}`;
  if (added && /^[\p{L}\p{N}]/u.test(text.value.slice(end))) added += " ";
  const grown = start + added.length;
  const move = (at) => (at >= end ? at + grown - end : Math.min(at, grown));
  const caret = [text.selectionStart, text.selectionEnd].map(move);
  text.setRangeText(added, start, end);
  text.setSelectionRange(...caret);
  if (caret[1] === text.value.length) text.scrollTop = text.scrollHeight;
  piece = done ? null : { start, end: grown, words: words.length, skip };
  known = text.value;
  fits();
}

/** Człowiek pisze w trakcie dyktowania. Słowa, które sam poprawił, są już jego i nie wrócą z następnym rozpoznaniem. */
function edited() {
  const now = text.value;
  let tail = now.length - text.selectionEnd; // zmiana kończy się na kursorze
  if (tail > known.length || known.slice(known.length - tail) !== now.slice(now.length - tail)) tail = 0;
  const to = known.length - tail;
  const most = Math.min(to, now.length - tail);
  let from = 0;
  while (from < most && known[from] === now[from]) from++;
  const shift = now.length - known.length;
  if (to <= piece.start) [piece.start, piece.end] = [piece.start + shift, piece.end + shift];
  else if (from < piece.end) {
    piece.start = piece.end = Math.max(to, piece.end) + shift;
    piece.skip = piece.words;
  }
  known = now;
}

$("mic").addEventListener("click", async () => {
  if (!recording() && !(await hearable())) return;
  text.focus();
  dictate(!recording());
});

const stop = () => invoke("agent_stop");
$("stop").addEventListener("click", () => {
  stop();
  text.focus();
});

addEventListener("keydown", (event) => {
  if (event.key !== "Escape") return;
  if (busy || outside || talking()) stop();
  else if (recording()) dictate(false);
  else if (!text.value) invoke("close_popup"); // zaczętego polecenia nie wyrzucamy
});

/* ---- nagłówek ---- */

$("close").addEventListener("click", () => invoke("close_popup"));
$("fresh").addEventListener("click", () => {
  invoke("agent_reset");
  text.focus();
});
$("retry").addEventListener("click", () => {
  setProblem(null);
  setBusy(false);
  invoke("agent_reset");
  text.focus();
});
for (const button of [$("tune"), $("switch")]) {
  button.addEventListener("click", () => openSettings());
  warms(button, "center");
}

/* ---- zamknięte okno ---- */

const away = () => document.documentElement.classList.contains("asleep");

/** Długo zamknięte okno znika z pamięci, a zaczęte polecenie ma na człowieka poczekać. */
const remember = () => invoke("leave_note", { note: { text: text.value } });

/* ---- zdarzenia ---- */

const on = {
  user({ text: command, late }) {
    if (late) return addAbove(command);
    setProblem(null);
    add("user", command);
    begin();
    setBusy(true);
  },
  text({ delta, fresh }) {
    if (fresh) last = null; // nowa odpowiedź w nowym dymku
    if (last?.who !== "assistant" && delta.trim()) run?.write();
    stream(delta);
  },
  /** Odpowiedź podana z góry: pojawia się, gdy tylko udały się kroki. */
  say({ text: content }) {
    flush();
    reply?.remove();
    add("assistant", content);
  },
  step({ text: what, by }) {
    flush();
    last = null; // dalszy tekst to już nowy akapit pod krokami
    if (by) visit(by);
    else if (!run) begin();
    run.step(by && busy ? `${by}: ${what}` : what);
  },
  think() {
    run?.think();
  },
  stopped() {
    if (!busy) finish(t("Zatrzymano", "Stopped"), true);
    leave();
    // Wysłane, które nie zdążyło ruszyć (np. w trakcie łączenia), nie zostawia okna w pracy.
    if (busy && !run) setBusy(false);
    stopped = busy;
  },
  outside({ on: working, name }) {
    active = working;
    visit(name);
    if (!working && !busy) run.think(t("Czekam na kolejny krok", "Waiting for the next step"));
  },
  ask({ id, question }) {
    showAsk({ id, question });
  },
  answered({ id }) {
    if (asked?.id === id) closeAsk();
  },
  async done({ ms }) {
    flush();
    closeAsk();
    finish(`${stopped ? t("Zatrzymano po", "Stopped after") : t("Gotowe w", "Done in")} ${seconds(ms)}`, stopped);
    setBusy(false);
    if (joined) await load(); // początek tej pracy znamy tylko z migawki
  },
  error({ message, login }) {
    closeAsk();
    finish(t("Przerwane", "Interrupted"), true);
    if (login || !log.childElementCount) setProblem(message);
    else add("error", message);
    setBusy(false);
  },
  voice: setVoice,
  level: ({ level }) => (talking() || recording()) && pulse(level),
  heard({ text: words, done }) {
    hear(words, done);
    if (away()) remember(); // końcówka dyktowania przychodzi już po zamknięciu okna
  },
  /** Słowa człowieka, zanim skończy zdanie; gotowe przychodzi jako `user`. */
  caption: ({ who, text: words }) => who === "user" && voice?.phase === "listening" && caption(words),
  window({ shown }) {
    if (!shown && recording()) dictate(false); // schowane okno nie może dalej nagrywać
  },
  ready() {
    ready = true;
    setProblem(null);
    if (!busy) setBusy(false);
  },
  reset() {
    clear();
    closeAsk();
    setProblem(null);
    ready = false;
    setBusy(false);
  },
};

let loading = true;
let joined = false; // okno otwarto w trakcie pracy

async function load() {
  const state = await invoke("agent_state");
  loading = false;
  clear();
  for (const { who, text: content } of state.messages) {
    if (who === "user") finish();
    if (who === "step") (run ?? (begin({ past: true }), run)).step(content);
    else add(who, content);
  }
  if (!state.busy) finish();
  ({ ready } = state);
  joined = state.busy;
  setProblem(state.problem);
  setBusy(state.busy);
  setVoice(state.voice);
  if (state.ask?.id !== asked?.id) showAsk(state.ask);
}

$("title").before(mark);
$("ball").append(ball.node);
document.body.prepend(glow);
fits();
await listen("agent", ({ payload }) => {
  if (!loading) on[payload.kind]?.(payload);
});
await load();
invoke("voice_state").catch(() => {}); // program sprawdza przy tym w tle, czy Codex jest zalogowany, i pierwsze kliknięcie kuli już to wie
await listen("close", remember, { target: { kind: "AnyLabel", label: windowName } });
/* Zmiana języka wczytuje stronę od nowa, a to, co jest w polu, ma zostać. */
const kept = sessionStorage.getItem("draft");
addEventListener("pagehide", () => sessionStorage.setItem("draft", text.value));
const left = kept ?? (await invoke("left_note"))?.text;
if (left) {
  text.value = left;
  text.dispatchEvent(new Event("input"));
}
onOpen(() => {
  ball.wake();
  if (!asked) text.focus();
});
