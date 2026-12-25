/** Rozmowa z asystentem. Stan trzyma program; to okno można w każdej chwili zamknąć i otworzyć. */
import { aurora, loud, orb, roll, seconds } from "./agent.js";
import { el, invoke, label as windowName, listen, onOpen } from "./common.js";
import { createRun } from "./run.js";
import { moodOf, sphere } from "./sphere.js";

const $ = (id) => document.getElementById(id);
const [log, scroll, text] = [$("log"), $("scroll"), $("text")];

let busy = false;
let outside = false; // steruje inna aplikacja
let active = false; // i właśnie wykonuje polecenie
let ready = false;
let stopped = false;
let quiet = 0;
let options = null;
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
  if (!run) begin({ label: `Steruje ${name}` });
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

const phases = { dictating: ["Zapisuję…", "Mów, zapisuję…"] };

/** Co się dzieje: słowem w nagłówku i podpowiedzią w pustym polu. */
function describe() {
  const [status, hint] = phases[voice?.phase] ?? [];
  $("status").textContent = status ?? (busy || ready || !$("problem").hidden ? "" : "Uruchamiam…");
  text.placeholder = hint ?? (busy ? "Dopisz uwagę…" : "Napisz, co zrobić");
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
  const rest = phase === "waiting" ? `Powiedz „${name(voice.phrase)}” albo kliknij` : "Kliknij i mów";
  $("caption").classList.toggle("words", Boolean(words));
  if (words) return ($("caption").lastElementChild.textContent = $("caption").dataset.text = tailOf(words));
  const said = { connecting: "Łączę…", listening: "Słucham…", dictating: "Zapisuję…", thinking: "Myślę", speaking: "Mówię" };
  roll($("caption"), said[phase] ?? rest);
  $("caption").classList.toggle("shimmer", phase === "thinking" || phase === "connecting");
  $("ball").title = $("ball").ariaLabel = ends() ? "Zakończ rozmowę" : talking() ? "Przerwij i mów" : "Porozmawiaj";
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
  openSettings(false);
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
  $("mic").title = recording() ? "Zakończ dyktowanie" : "Dyktuj";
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

/** Gdy nie ma czym słuchać, prowadzimy do ustawień. Rozmowa z OpenAI obywa się bez pobranego modelu, dyktowanie nie. */
async function hearable(talk) {
  const able = () => speech && (talk && speech.options.engine === "openai" ? speech.live?.ready !== false : speech.installed);
  if (able()) return true;
  await loadVoice();
  if (able()) return true;
  openSettings(true);
  $("voice").focus({ preventScroll: true });
  $("voice").scrollIntoView();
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
  else if (!$("settings").hidden) openSettings(false);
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
$("tune").addEventListener("click", () => openSettings(true));
$("switch").addEventListener("click", () => openSettings(true));
$("back").addEventListener("click", () => openSettings(false));

/* ---- zamknięte okno ---- */

const away = () => document.documentElement.classList.contains("asleep");

/** Długo zamknięte okno znika z pamięci, a zaczęte polecenie i to, co się nie udało, mają na człowieka poczekać. */
function remember() {
  const settings = !$("settings").hidden;
  const seen = settings ? { failure, trouble: $("trouble").textContent } : { failure: "", trouble: "" };
  invoke("leave_note", { note: { text: text.value, settings, ...seen } });
}

/* ---- ustawienia ---- */

function openSettings(open) {
  if (open === !$("settings").hidden) return;
  $("settings").hidden = !open;
  $("talk").hidden = open;
  $("back").hidden = !open;
  $("fresh").hidden = $("tune").hidden = open;
  $("title").textContent = open ? "Ustawienia asystenta" : "Asystent";
  if (open) {
    if (recording()) dictate(false); // pola już nie widać
    failure = "";
    loadVoice();
    $("back").focus();
    complain("");
    $("settings").scrollTop = 0;
    showAccounts().then(showLinks); // przy Claude Code pokazujemy też jego konto
  } else {
    follow();
    text.focus();
  }
}

const complain = (reason) => ($("trouble").textContent = String(reason));

function showOptions() {
  for (const radio of document.getElementsByName("model")) radio.checked = radio.value === options.model;
  const consent = !options.ask_first ? "never" : options.trust_basic ? "serious" : "all";
  for (const radio of document.getElementsByName("consent")) radio.checked = radio.value === consent;
  $("allow-others").checked = options.allow_others;
}

/* ---- konta ---- */

const plans = { free: "Free", pro: "Pro", max: "Max", team: "Team", enterprise: "Enterprise" };
let shared = null; // adres konta, którego używa Claude Code

async function showAccounts() {
  try {
    const accounts = await invoke("agent_accounts");
    shared = accounts[0]?.email;
    $("accounts").replaceChildren(...accounts.map(account));
  } catch (reason) {
    complain(reason);
  }
}

function account({ name, email, organization, plan, logged_in, current }) {
  const row = el("label", "");
  const radio = el("input", "", { type: "radio", name: "account", checked: current, disabled: !logged_in });
  const about = logged_in
    ? [plan ? plans[plan] ?? plan : "Console, płatne za użycie", organization, name ? "" : "to samo co w Claude Code"]
    : [name ? "Wylogowane" : "Claude Code nie jest zalogowane"];
  const text = el("span", "", { textContent: email ?? (name ? `Konto ${name}` : "Konto z Claude Code") });
  text.append(el("small", "", { textContent: about.filter(Boolean).join(" · ") }));
  row.append(radio, text);
  radio.addEventListener("change", (event) => {
    event.stopPropagation(); // to nie jest zwykłe ustawienie
    change(() => invoke("agent_use_account", { name }));
  });
  if (name) {
    const remove = el("button", "", { type: "button", textContent: "Usuń", title: "Wyloguj i usuń z Dockyard" });
    remove.addEventListener("click", (event) => {
      event.preventDefault();
      change(() => invoke("agent_forget_account", { name }));
    });
    row.append(remove);
  }
  return row;
}

async function change(action) {
  complain("");
  try {
    await action();
  } catch (reason) {
    complain(reason);
  }
  await showAccounts();
  if (away()) remember();
}

let loginLink = "";
for (const button of $("add").children) {
  button.addEventListener("click", async () => {
    loginLink = "";
    $("copy-link").disabled = true;
    $("copy-link").textContent = "Kopiuj link";
    [$("login").hidden, $("add").hidden] = [false, true];
    await change(() => invoke("agent_add_account", { console: button.dataset.console === "true" }));
    [$("login").hidden, $("add").hidden] = [true, false];
  });
}
$("cancel-login").addEventListener("click", () => invoke("agent_cancel_login"));
$("copy-link").addEventListener("click", async () => {
  await navigator.clipboard.writeText(loginLink);
  $("copy-link").textContent = "Skopiowano";
});
listen("login-link", ({ payload }) => {
  loginLink = payload;
  $("copy-link").disabled = false;
});

$("settings").addEventListener("change", async () => {
  const before = options;
  const consent = document.querySelector("[name=consent]:checked")?.value;
  options = {
    model: document.querySelector("[name=model]:checked")?.value ?? before.model,
    ask_first: consent ? consent !== "never" : before.ask_first,
    trust_basic: consent ? consent === "serious" : before.trust_basic,
    allow_others: $("allow-others").checked,
  };
  try {
    await invoke("agent_set", { options });
    complain("");
  } catch (reason) {
    options = before; // przełącznik ma pokazywać to, co naprawdę obowiązuje
    showOptions();
    complain(reason);
  }
});

async function showLinks() {
  try {
    const links = await invoke("agent_connections");
    $("links").replaceChildren(...links.map(link));
  } catch (reason) {
    complain(reason);
  }
}

function link({ app, name, installed, connected, detail }) {
  const row = el("div", "link");
  const label = el("span", "", { textContent: app === "code" && shared ? `${name} (${shared})` : name });
  const state = !installed ? "Nie ma na tym komputerze" : connected ? "Połączono" : "Nie połączono";
  label.append(el("small", "", { textContent: detail || state }));
  row.append(label);
  if (!installed) return row;
  const button = el("button", "", { textContent: connected ? "Rozłącz" : "Połącz" });
  button.setAttribute("aria-label", `${button.textContent} ${name}`);
  button.addEventListener("click", async () => {
    button.disabled = true;
    complain("");
    try {
      await invoke("agent_connect", { app, on: !connected });
      ({ options } = await invoke("agent_state")); // podłączenie włącza też zgodę na sterowanie
      showOptions();
    } catch (reason) {
      complain(reason);
    }
    showLinks();
  });
  row.append(button);
  return row;
}

/* ---- ustawienia głosu ---- */

let speech = null; // odpowiedź `voice_state`
let fetching = false; // pobieranie zaczęte w tym oknie samo powie, że się skończyło
let failure = "";
let watch = 0;

const stages = { downloading: "Pobieram", verifying: "Sprawdzam pliki", unpacking: "Rozpakowuję" };
const languages = new Intl.DisplayNames("pl", { type: "language" });
const megabytes = (bytes) => `${Math.round(bytes / 1_000_000)} MB`;

async function loadVoice() {
  try {
    const fresh = await invoke("voice_state");
    if (fetching) fresh.loading ??= speech.loading;
    speech = fresh;
    showVoice();
  } catch (reason) {
    failure = String(reason);
    showFailure();
  }
}

const showFailure = () => ($("voice-problem").textContent = failure || speech?.problem || "");
const LIVE = $("live-state").textContent;

/** Czy Codex pozwala rozmawiać; dopóki tego nie wiemy, `live` jest puste. */
function showLive() {
  const { options, live } = speech;
  $("live-state").textContent = live?.ready === false ? live.problem : LIVE;
  $("live-state").classList.toggle("wrong", live?.ready === false);
  const voices = (live?.voices ?? []).map((voice) => new Option(name(voice), voice));
  if (!voices.some(({ value }) => value === options.live_voice)) voices.unshift(new Option("Domyślny", options.live_voice ?? ""));
  $("live-voice").replaceChildren(...voices);
  $("live-voice").value = options.live_voice ?? "";
}

function showVoice() {
  const { options, installed, package: files, voices, loading } = speech;
  const focused = document.activeElement;
  $("package").hidden = installed;
  $("about").textContent = `Do hasła i dyktowania potrzebne jest rozpoznawanie mowy, które działa w całości na tym komputerze. Pliki pochodzą z ${files.source}: do pobrania jest ${megabytes(files.download)}, a na czas instalacji potrzeba ${megabytes(files.disk)} wolnego miejsca.`;
  $("download").hidden = Boolean(loading);
  $("progress").hidden = $("cancel-download").hidden = !loading;
  if (!loading) $("cancel-download").disabled = false;
  $("speech").hidden = false;
  for (const node of document.querySelectorAll(".installed")) node.hidden = !installed;

  $("voice").classList.toggle("live", options.engine === "openai");
  for (const radio of document.getElementsByName("engine")) radio.checked = radio.value === options.engine;
  showLive();
  $("wake").checked = options.wake;
  $("read").checked = options.read;
  if (focused !== $("phrase")) $("phrase").value = options.phrase;
  const names = voices.map(({ name, language }) =>
    new Option(`${name.replace(/^Microsoft /, "")}, ${languages.of(language.split("-")[0])}`, name));
  if (!voices.some(({ name }) => name === options.voice)) names.unshift(new Option("Domyślny", options.voice ?? ""));
  $("speaker").replaceChildren(...names);
  $("speaker").value = options.voice ?? "";

  showFailure();
  showProgress();
  // Przycisk, który właśnie zniknął, oddaje fokus następnemu.
  if ($("voice").contains(focused) && !focused.checkVisibility()) {
    [...$("voice").querySelectorAll("button, input")].find((node) => node.checkVisibility())?.focus();
  }
}

function showProgress() {
  clearTimeout(watch);
  if (!speech.loading) return;
  const { stage, done, total } = speech.loading;
  const share = total ? Math.min(done / total, 1) : 0;
  const percent = Math.floor(share * 100);
  if ($("stage").textContent !== stages[stage]) $("stage").textContent = stages[stage];
  $("percent").textContent = `${percent}%`;
  $("meter").ariaValueNow = percent;
  $("meter").firstElementChild.style.transform = `scaleX(${share})`;
  if (!fetching) watch = setTimeout(loadVoice, 2000);
}

/** Zapisuje zmianę; zwraca powód odmowy, a wtedy wracają obowiązujące ustawienia. */
async function saveVoice(patch) {
  const before = speech.options;
  speech.options = { ...before, ...patch };
  failure = "";
  showFailure();
  try {
    await invoke("voice_set", { options: speech.options });
  } catch (reason) {
    speech.options = before;
    await loadVoice();
    return String(reason);
  }
}

async function switchVoice(patch) {
  failure = (await saveVoice(patch)) ?? "";
  showFailure();
}

async function savePhrase() {
  const phrase = $("phrase").value.trim();
  if (phrase === speech.options.phrase) return;
  const reason = await saveVoice({ phrase });
  $("phrase-problem").textContent = reason ?? "";
  if ($("phrase").value.trim() === phrase) $("phrase").value = speech.options.phrase;
}

$("voice").addEventListener("change", (event) => event.stopPropagation()); // `#settings` zapisuje ustawienia asystenta
$("wake").addEventListener("change", () => switchVoice({ wake: $("wake").checked }));
$("read").addEventListener("change", () => switchVoice({ read: $("read").checked }));
$("engines").addEventListener("change", async ({ target }) => {
  await switchVoice({ engine: target.value });
  showVoice();
});
$("live-voice").addEventListener("change", () => switchVoice({ live_voice: $("live-voice").value }));
$("speaker").addEventListener("change", () => switchVoice({ voice: $("speaker").value }));
$("phrase").addEventListener("blur", savePhrase);
$("phrase").addEventListener("input", () => ($("phrase-problem").textContent = ""));
$("phrase").addEventListener("keydown", ({ key }) => {
  if (key === "Enter") savePhrase();
  if (key === "Escape") $("phrase").value = speech.options.phrase; // zamyka ustawienia bez zapisu
});

$("download").addEventListener("click", async () => {
  fetching = true;
  failure = "";
  speech.loading = { stage: "downloading", done: 0, total: 0 };
  showVoice();
  try {
    await invoke("voice_download");
  } catch (reason) {
    failure = String(reason);
  }
  fetching = false;
  speech.loading = null;
  if (away()) remember();
  await loadVoice();
  if (speech.installed && !speech.options.wake) {
    await switchVoice({ wake: true });
    showVoice();
  }
});
$("cancel-download").addEventListener("click", () => {
  $("cancel-download").disabled = true;
  invoke("voice_cancel");
});
$("remove").addEventListener("click", async () => {
  $("remove").disabled = true;
  failure = "";
  try {
    await invoke("voice_remove");
  } catch (reason) {
    failure = String(reason);
  }
  $("remove").disabled = false;
  loadVoice();
});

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
    if (!busy) finish("Zatrzymano", true);
    leave();
    // Wysłane, które nie zdążyło ruszyć (np. w trakcie łączenia), nie zostawia okna w pracy.
    if (busy && !run) setBusy(false);
    stopped = busy;
  },
  outside({ on: working, name }) {
    active = working;
    visit(name);
    if (!working && !busy) run.think("Czekam na kolejny krok");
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
    finish(`${stopped ? "Zatrzymano po" : "Gotowe w"} ${seconds(ms)}`, stopped);
    setBusy(false);
    if (joined) await load(); // początek tej pracy znamy tylko z migawki
  },
  error({ message, login }) {
    closeAsk();
    finish("Przerwane", true);
    if (login || !log.childElementCount) setProblem(message);
    else add("error", message);
    setBusy(false);
  },
  voice(next) {
    setVoice(next);
    if (!speech) return;
    speech.problem = next.problem;
    showFailure();
  },
  level: ({ level }) => (talking() || recording()) && pulse(level),
  heard({ text: words, done }) {
    hear(words, done);
    if (away()) remember(); // końcówka dyktowania przychodzi już po zamknięciu okna
  },
  /** Słowa człowieka, zanim skończy zdanie; gotowe przychodzi jako `user`. */
  caption: ({ who, text: words }) => who === "user" && voice?.phase === "listening" && caption(words),
  "voice-live"({ ready, problem, login, voices }) {
    if (!speech) return;
    speech.live = { ready, problem, login, voices };
    showLive();
  },
  "voice-load"({ stage, done, total }) {
    if (!speech?.loading) return; // spóźnione, już po wszystkim
    speech.loading = { stage, done, total };
    showProgress();
  },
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
  ({ ready, options } = state);
  joined = state.busy;
  setProblem(state.problem);
  setBusy(state.busy);
  setVoice(state.voice);
  showOptions();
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
loadVoice();
await listen("settings", () => openSettings(true));
await listen("close", remember, { target: { kind: "AnyLabel", label: windowName } });
const left = await invoke("left_note");
if (left?.text) {
  text.value = left.text;
  text.dispatchEvent(new Event("input"));
}
if (left?.settings) {
  openSettings(true);
  failure = left.failure ?? "";
  showFailure();
  complain(left.trouble ?? "");
}
onOpen(() => {
  ball.wake();
  if (!$("settings").hidden) loadVoice();
  else if (!asked) text.focus();
});
