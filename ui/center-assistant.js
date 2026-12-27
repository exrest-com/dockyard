/** Dział „Asystent” w Centrum: konto, model, głos i zgody. Wszystko pamięta program, a strona tylko pyta i zapisuje,
 *  więc logowanie i pobieranie trwają dalej za zamkniętym oknem i widać je też w drugim Centrum. */
import { choice as dropdown } from "./choice.js";
import { MARKS, markOf, sample } from "./agent-sign.js";
import { el, invoke, listen, onLook } from "./common.js";
import { createInstall, TERMS } from "./install.js";
import { locale, t } from "./words.js";

const ICONS = {
  person: '<circle cx="10" cy="7" r="3"/><path d="M4.5 16.5a5.5 5.5 0 0 1 11 0"/>',
  load: '<path d="M10 3.5v8.7M6.4 8.8l3.6 3.6 3.6-3.6M4 16h12"/>',
  mic: '<rect x="7.5" y="3" width="5" height="9" rx="2.5"/><path d="M4.8 9.8a5.2 5.2 0 0 0 10.4 0M10 15v2.2"/>',
  words: '<path d="M4.5 4.5h11A1.5 1.5 0 0 1 17 6v6a1.5 1.5 0 0 1-1.5 1.5H10l-3.5 3v-3h-2A1.5 1.5 0 0 1 3 12V6a1.5 1.5 0 0 1 1.5-1.5Z"/>',
  voice: '<path d="M3 8v4h2.8L9.5 15V5L5.8 8ZM12.2 7.8a3.2 3.2 0 0 1 0 4.4M14.5 5.6a6.3 6.3 0 0 1 0 8.8"/>',
  lines: '<path d="M4 5.5h12M4 10h12M4 14.5h7"/>',
  pointer: '<path d="m5 3.8 10.5 4.5-4.4 1.8-1.8 4.5Z"/>',
  code: '<path d="m7 6.5-3.5 3.5L7 13.5M13 6.5l3.5 3.5-3.5 3.5"/>',
  desktop: '<rect x="3" y="4" width="14" height="12" rx="2.2"/><path d="M3 7.5h14"/>',
};
const PLANS = { free: "Free", pro: "Pro", max: "Max", team: "Team", enterprise: "Enterprise" };
const STAGES = { downloading: t("Pobieram", "Downloading"), verifying: t("Sprawdzam pliki", "Checking files"), unpacking: t("Rozpakowuję", "Unpacking") };
const LIVE = t("Naturalny głos, rozmowa na żywo na Twoim koncie ChatGPT", "Natural voice, live talk on your ChatGPT account");
const languages = new Intl.DisplayNames(locale, { type: "language" });
const megabytes = (bytes) => `${Math.round(bytes / 1_000_000)} MB`;
const named = (voice) => voice.charAt(0).toUpperCase() + voice.slice(1);

/** Arkusz też wczytuje się dopiero teraz. Bez niego strona mignęłaby gołymi wierszami. */
function dress() {
  return new Promise((done) => document.head.append(el("link", "", { rel: "stylesheet", href: "center-assistant.css", onload: done, onerror: done })));
}

/** `row` i `group` budują wiersze jak w reszcie Centrum, `on` mówi, czy asystent jest włączony. */
export async function createAssistant({ row, group, say, ours, on }) {
  await dress();
  let looking = false; // ktoś patrzy na ten dział
  let asked = false; // i o wszystko już zapytaliśmy

  /* ---- kłopoty ---- */

  // Zostają w notatce, bo człowiek często jest wtedy w przeglądarce, a po dwóch minutach nie ma już tej strony.
  let trouble = ""; // konta, zgody i połączenia; widać go nad działem
  let failure = ""; // głos; widać go przy głosie

  function complain(reason) {
    if (trouble !== String(reason)) invoke("leave_note", { note: { trouble: String(reason) } });
    trouble = String(reason);
    if (looking) say(trouble);
  }

  function fail(reason) {
    if (failure !== String(reason)) invoke("leave_note", { note: { failure: String(reason) } });
    failure = String(reason);
    showFailure();
  }

  /** To, co czeka na człowieka: co się nie udało, kiedy go nie było, i miejsce, do którego go tu przysłano. */
  async function recall() {
    const left = await invoke("left_note");
    if (!looking) return;
    [trouble, failure] = [left?.trouble ?? "", left?.failure ?? ""];
    if (trouble) say(trouble);
    showFailure();
    if (left?.at !== "voice") return;
    invoke("leave_note", { note: { at: null } });
    await heard;
    voice.focus({ preventScroll: true });
    voice.scrollIntoView({ block: "start" });
  }

  /* ---- wiersze ---- */

  /** Jedna z kilku możliwości. */
  function choice(kind, value, name, about) {
    const box = el("label", "card choose");
    const text = el("span");
    text.append(el("b", "", { textContent: name }), el("small", "", { textContent: about }));
    box.append(el("input", "", { type: "radio", name: kind, value }), text);
    return box;
  }

  function flick(name) {
    const input = el("input", "", { type: "checkbox", ariaLabel: name });
    input.setAttribute("role", "switch");
    return input;
  }

  const quiet = (textContent, run, more = {}) => {
    const button = el("button", "quiet", { type: "button", textContent, ...more });
    button.addEventListener("click", run);
    return button;
  };

  const picked = (rows) => rows.map((node) => node.querySelector("input")).find((input) => input.checked)?.value;
  const pick = (rows, value) => rows.forEach((node) => ((input) => (input.checked = input.value === value))(node.querySelector("input")));

  /** Odpowiedź na starsze pytanie nie zasłania nowszej. */
  function latest(ask, show) {
    let [turn, waiting, saving] = [0, false, 0];
    const again = async () => {
      const mine = (turn += 1);
      waiting = true;
      const data = await ask();
      if (mine !== turn || saving) return;
      waiting = false;
      show(data);
    };
    /** Zapis tego, o co pytamy. Odpowiedź sprzed zapisu cofnęłaby kliknięcie, a następny zapis utrwaliłby to cofnięcie. */
    again.save = async (work) => {
      saving += 1;
      turn += 1;
      try {
        return await work();
      } finally {
        saving -= 1;
        if (waiting && !saving) again();
      }
    };
    return again;
  }

  /* ---- znak ---- */

  const marks = el("div", "marks", { role: "group", ariaLabel: t("Ikona asystenta", "Assistant icon") });
  for (const [mark, name] of MARKS) {
    const button = el("button", "mark-pick", { type: "button" });
    button.append(sample(mark), el("span", "", { textContent: name }));
    button.addEventListener("click", () => invoke("agent_sign", { mark }).then(() => complain(""), complain));
    marks.append(button);
  }
  onLook((look) => [...marks.children].forEach((button, at) => (button.ariaPressed = String(MARKS[at][0] === markOf(look)))));

  /* ---- konto ---- */

  let shared = null; // adres konta, którego używa Claude Code
  let changing = false; // po własnej zmianie i tak pytamy o konta
  let link = "";

  const add = el("div", "card wraps");
  add.append(
    quiet(t("Zaloguj inne konto", "Sign in to another account"), () => signIn(false)),
    quiet(t("Konto Console (płatne za użycie)", "Console account (pay as you go)"), () => signIn(true), { title: t("Konto Claude Console, rozliczane za użycie", "Claude Console account, billed by use") }),
  );
  const copy = quiet(t("Kopiuj link", "Copy link"), async () => {
    await navigator.clipboard.writeText(link);
    copy.textContent = t("Skopiowano", "Copied");
  });
  const choices = el("div", "beside");
  choices.append(quiet(t("Anuluj", "Cancel"), () => invoke("agent_cancel_login")), copy);
  const login = row(t("Dokończ logowanie w przeglądarce", "Finish signing in in the browser"), t("Jeśli otworzyło się nie to konto, przełącz je na tamtej stronie albo skopiuj link i otwórz go w innej przeglądarce.", "If the wrong account opened, switch it on that page, or copy the link and open it in another browser."), ICONS.person, choices);
  login.classList.add("wraps");
  const waiting = el("p", "wait", { textContent: t("Sprawdzam konta…", "Checking accounts…") });
  const accounts = group(t("Konto Claude asystenta", "Assistant's Claude account"), [waiting, add, login], "panel");
  const list = accounts.lastChild;

  const askAccounts = latest(async () => {
    try {
      return await invoke("agent_accounts");
    } catch (reason) {
      complain(reason);
    }
  }, (all) => {
    if (!all) return;
    shared = all[0]?.email;
    const inside = [...list.children].some((node) => node.matches(".choose") && node.contains(document.activeElement));
    list.replaceChildren(...all.map(account), add, login);
    if (inside) list.querySelector(":checked")?.focus();
  });

  function account({ name, email, organization, plan, logged_in, current }) {
    const about = logged_in
      ? [plan ? PLANS[plan] ?? plan : t("Console, płatne za użycie", "Console, pay as you go"), organization, name ? "" : t("to samo co w Claude Code", "the same as in Claude Code")]
      : [name ? t("Wylogowane", "Signed out") : t("Claude Code nie jest zalogowane", "Claude Code is not signed in")];
    const box = choice("account", name, email ?? (name ? `${t("Konto", "Account")} ${name}` : t("Konto z Claude Code", "Account from Claude Code")), about.filter(Boolean).join(" · "));
    const radio = box.firstChild;
    Object.assign(radio, { checked: current, disabled: !logged_in });
    radio.addEventListener("change", () => change(() => invoke("agent_use_account", { name })));
    if (name) {
      box.append(quiet(t("Usuń", "Remove"), (event) => {
        event.preventDefault(); // wiersz jest etykietą, więc kliknięcie wybrałoby to konto
        change(() => invoke("agent_forget_account", { name }));
      }, { title: t("Wyloguj i usuń z Dockyard", "Sign out and remove from Dockyard"), ariaLabel: `${t("Usuń", "Remove")} ${email ?? `${t("konto", "account")} ${name}`}` }));
    }
    return box;
  }

  async function change(action) {
    complain("");
    changing = true;
    await action().catch(complain);
    changing = false;
    if (looking) await askAccounts();
  }

  async function signIn(console) {
    showLogin({ on: true });
    await change(() => invoke("agent_add_account", { console }));
    askLogin();
  }

  function showLogin(now) {
    const next = now?.link ?? "";
    if (next !== link || !now?.on) copy.textContent = t("Kopiuj link", "Copy link");
    link = next;
    copy.disabled = !link;
    [login.hidden, add.hidden] = [!now?.on, Boolean(now?.on)];
  }
  const askLogin = latest(() => invoke("agent_login").catch(() => null), showLogin);
  showLogin(null);

  /* ---- model i zgody ---- */

  let options = null; // { model, ask_first, trust_basic, allow_others }

  const models = [
    choice("model", "haiku", t("Najszybszy", "Fastest"), t("Do prostych poleceń", "For simple commands")),
    choice("model", "sonnet", t("Zrównoważony", "Balanced"), t("Szybki, a radzi sobie z dłuższymi zadaniami", "Quick, and copes with longer tasks")),
    choice("model", "opus", t("Najmądrzejszy", "Smartest"), t("Do trudnych zadań, odpowiada wolniej", "For hard tasks, slower to reply")),
  ];
  const consents = [
    choice("consent", "all", t("Częściej", "More often"), t("Także przy otwarciu nieznanego pliku i wyrzuceniu do Kosza. Dźwięk, jasność i okna zmienia od razu", "Also when opening an unknown file and putting something in the Recycle Bin. Sound, brightness and windows change at once")),
    choice("consent", "serious", t("Tylko przy poważnych rzeczach", "Only for serious things"), t("Administrator, polecenia, instalowanie, hasła, zakupy, wysyłanie do ludzi i trwałe usuwanie", "Administrator, commands, installing, passwords, purchases, sending to people and permanent deletion")),
    choice("consent", "never", t("Nigdy", "Never"), t("Bez pytania także wyśle, kupi i usunie na trwałe. O wyłączenie komputera, sieci albo programu i o pliki poza Twoimi folderami zapyta, ale nie wtedy, gdy klika i pisze w innych programach", "Without asking, it will also send, buy and delete permanently. It still asks about turning off the computer, the network or a program and about files outside your folders, but not when it clicks and types in other programs")),
  ];
  const others = flick(t("Pozwól innym aplikacjom Claude sterować komputerem", "Let other Claude apps control the computer"));

  function showOptions(now) {
    if (!now) return;
    options = now;
    pick(models, options.model);
    pick(consents, !options.ask_first ? "never" : options.trust_basic ? "serious" : "all");
    others.checked = options.allow_others;
    others.disabled = false;
  }
  const askOptions = latest(async () => (await invoke("agent_state").catch(() => null))?.options, showOptions);
  others.disabled = true;

  async function save() {
    if (!options) return askOptions();
    const before = options;
    const consent = picked(consents);
    options = {
      model: picked(models) ?? before.model,
      ask_first: consent ? consent !== "never" : before.ask_first,
      trust_basic: consent ? consent === "serious" : before.trust_basic,
      allow_others: others.checked,
    };
    try {
      await askOptions.save(() => invoke("agent_set", { options }));
      complain("");
    } catch (reason) {
      showOptions(before); // przełącznik ma pokazywać to, co naprawdę obowiązuje
      complain(reason);
      askOptions();
    }
  }

  /* ---- inne aplikacje ---- */

  const allow = row(t("Pozwól innym aplikacjom Claude sterować komputerem", "Let other Claude apps control the computer"), t("Bez tej zgody podłączone aplikacje nic tu nie zrobią", "Without this, connected apps cannot do anything here"), ICONS.pointer, others);
  const outside = group(t("Sterowanie z innych aplikacji (MCP)", "Control from other apps (MCP)"), [allow], "panel");
  outside.append(el("p", "tip", { textContent: t("To nie jest logowanie. Podłączona aplikacja działa na swoim koncie i dostaje tylko narzędzia do klikania na tym komputerze.", "This is not sign-in. A connected app works on its own account and gets only the tools to click on this computer.") }));

  // Claude Code można zainstalować stąd; gdy się pojawi, wiersz sam zmieni się w „Połącz”.
  const get = el("span", "get");
  const terms = el("p", "tip", { textContent: TERMS, hidden: true });
  outside.append(terms);
  const install = createInstall(() => {
    install.dress(getCode, "claude", { brief: true });
    getCode.hidden ||= install.step("claude") !== "install";
    showCode();
    if (get.isConnected && getCode.hidden) askLinks();
  });
  const getCode = install.button("claude");
  const progress = install.progress("claude"); // jeden i ten sam węzeł, przenoszony do nowego wiersza
  get.append(getCode);

  /** Wiersze powstają od nowa, więc postęp idzie za guzikiem. Po udanej instalacji zostaje przy „Połącz”. */
  function showCode() {
    outside.querySelector('[data-app="code"]')?.append(progress);
    terms.hidden = !get.isConnected || getCode.hidden;
  }

  const askLinks = latest(async () => {
    try {
      return await invoke("agent_connections");
    } catch (reason) {
      complain(reason);
    }
  }, (all) => {
    if (!all) return;
    allow.parentNode.replaceChildren(allow, ...all.map(connection));
    showCode();
  });

  function connection({ app, name, installed, connected, detail }) {
    const button = quiet(connected ? t("Rozłącz", "Disconnect") : t("Połącz", "Connect"), async () => {
      button.disabled = true;
      complain("");
      try {
        await invoke("agent_connect", { app, on: !connected });
        await askOptions(); // podłączenie włącza też zgodę na sterowanie
      } catch (reason) {
        complain(reason);
      }
      askLinks();
    }, { ariaLabel: `${connected ? t("Rozłącz", "Disconnect") : t("Połącz", "Connect")} ${name}` });
    const state = !installed ? t("Nie ma na tym komputerze", "Not on this computer") : connected ? t("Połączono", "Connected") : t("Nie połączono", "Not connected");
    const box = row(app === "code" && shared ? `${name} (${shared})` : name, detail || state, app === "code" ? ICONS.code : ICONS.desktop, installed ? button : app === "code" ? get : el("i"));
    box.dataset.app = app;
    return box;
  }

  /* ---- głos ---- */

  let speech = null; // odpowiedź `voice_state`
  let ready = () => {};
  const heard = new Promise((done) => (ready = done));

  const engines = [
    choice("engine", "openai", t("OpenAI przez Codexa", "OpenAI via Codex"), LIVE),
    choice("engine", "local", t("Na tym komputerze", "On this computer"), t("Prosty głos Windows, działa bez OpenAI", "Simple Windows voice, works without OpenAI")),
  ];
  for (const node of engines) node.firstChild.disabled = true; // dopóki nie wiadomo, co jest włączone
  const liveState = engines[0].querySelector("small");
  const download = el("button", "act main", { type: "button", textContent: t("Pobierz i włącz", "Download and turn on") });
  const cancel = el("button", "act", { type: "button", textContent: t("Anuluj", "Cancel") });
  const remove = quiet(t("Usuń pliki", "Delete files"), removeFiles, { title: t("Usuń pobrane pliki", "Delete the downloaded files") });
  const files = row(t("Rozpoznawanie mowy", "Speech recognition"), "", ICONS.load, download);
  const filesState = files.querySelector("small");
  const about = el("small", "notes");
  const meter = el("i", "gauge", { role: "progressbar", ariaLabel: t("Pobieranie rozpoznawania mowy", "Downloading speech recognition"), ariaValueMin: 0, ariaValueMax: 100 });
  download.before(cancel, remove);
  files.append(about, meter);

  const wake = flick(t("Reaguj na hasło", "Respond to the wake phrase"));
  const read = flick(t("Czytaj na głos odpowiedzi na pisane polecenia", "Read replies aloud to typed commands"));
  const phrase = el("input", "", { ariaLabel: t("Hasło", "Wake phrase"), maxLength: 60, autocomplete: "off", spellcheck: false });
  const phraseProblem = el("small", "fault", { id: "phrase-problem", role: "alert" });
  const liveVoice = dropdown({ label: t("Głos asystenta", "Assistant's voice") });
  const speaker = dropdown({ label: t("Głos asystenta", "Assistant's voice") });
  const wakeRow = row(t("Reaguj na hasło", "Respond to the wake phrase"), t("Z włączonym hasłem mikrofon słucha cały czas", "With the wake phrase on, the microphone listens all the time"), ICONS.mic, wake);
  const phraseRow = row(t("Hasło", "Wake phrase"), t("Tym słowem zaczynasz rozmowę", "This word starts a conversation"), ICONS.words, phrase);
  phrase.setAttribute("aria-describedby", phraseProblem.id);
  phraseRow.classList.add("wraps");
  phraseRow.append(phraseProblem);
  const liveRow = row(t("Głos asystenta", "Assistant's voice"), t("Jeden z głosów OpenAI", "One of the OpenAI voices"), ICONS.voice, liveVoice);
  const speakerRow = row(t("Głos asystenta", "Assistant's voice"), t("Jeden z głosów Windows", "One of the Windows voices"), ICONS.voice, speaker);
  const readRow = row(t("Czytaj na głos", "Read aloud"), t("Odpowiedzi na pisane polecenia", "Replies to typed commands"), ICONS.lines, read);

  const voice = group(t("Rozmowa głosowa", "Voice conversation"), [...engines, files, wakeRow, phraseRow, liveRow, speakerRow, readRow], "panel");
  const voiceProblem = el("p", "tip fault", { role: "alert" });
  const openaiTip = el("p", "tip", { textContent: t("W czasie rozmowy dźwięk z mikrofonu i treść okien, na których pracuje asystent, trafiają do OpenAI, a rozmowa zużywa limit Twojego planu ChatGPT.", "During a conversation, sound from the microphone and what is in the windows the assistant works in go to OpenAI, and the conversation uses up the limit of your ChatGPT plan.") });
  const localTip = el("p", "tip", { textContent: t("Nagrania zostają na tym komputerze, a do Claude trafia tylko tekst polecenia.", "Recordings stay on this computer, and only the text of the command goes to Claude.") });
  voice.append(voiceProblem, openaiTip, localTip, el("p", "tip", { textContent: t("Hasło i dyktowanie rozpoznaje ten komputer.", "This computer recognises the wake phrase and dictation.") }));
  voice.tabIndex = -1;
  for (const node of [files, wakeRow, phraseRow, liveRow, speakerRow, readRow, openaiTip, localTip]) node.hidden = true;

  const askVoice = latest(async () => {
    try {
      return await invoke("voice_state");
    } catch (reason) {
      fail(reason);
    }
  }, (now) => {
    if (now) {
      speech = now;
      showVoice();
    }
    ready();
  });

  const showFailure = () => (voiceProblem.textContent = failure || speech?.problem || "");

  /** Czy Codex pozwala rozmawiać; dopóki tego nie wiemy, `live` jest puste. */
  function showLive() {
    const { options, live } = speech;
    const shut = live?.ready === false;
    liveState.textContent = shut ? live.problem : LIVE;
    liveState.classList.toggle("wrong", shut);
    fill(liveVoice, (live?.voices ?? []).map((voice) => [named(voice), voice]), options.live_voice);
  }

  /** Zapisany głos zostaje na liście także wtedy, gdy ten komputer go nie zna. Rozwiniętej listy bez potrzeby nie ruszamy. */
  function fill(select, entries, value) {
    const now = value ?? "";
    if (!entries.some(([, known]) => known === now)) entries.unshift([t("Domyślny", "Default"), now]);
    select.fill(entries.map(([name, value]) => ({ name, value })));
    select.value = now;
  }

  function showVoice() {
    const { options, installed, package: pack, voices, loading } = speech;
    const focused = document.activeElement;
    const live = options.engine === "openai";
    pick(engines, options.engine);
    for (const node of engines) node.firstChild.disabled = false;
    files.hidden = false;
    about.textContent = t(`Do hasła i dyktowania potrzebne jest rozpoznawanie mowy, które działa w całości na tym komputerze. Pliki pochodzą z ${pack.source}: do pobrania jest ${megabytes(pack.download)}, a na czas instalacji potrzeba ${megabytes(pack.disk)} wolnego miejsca.`, `The wake phrase and dictation need speech recognition that runs entirely on this computer. The files come from ${pack.source}: ${megabytes(pack.download)} to download, and ${megabytes(pack.disk)} of free space is needed during installation.`);
    about.hidden = installed;
    download.hidden = installed || Boolean(loading);
    cancel.hidden = !loading;
    if (!loading) cancel.disabled = false;
    remove.hidden = !installed;
    wakeRow.hidden = phraseRow.hidden = !installed;
    liveRow.hidden = openaiTip.hidden = !live;
    speakerRow.hidden = readRow.hidden = localTip.hidden = live;
    showLive();
    wake.checked = options.wake;
    read.checked = options.read;
    showPhrase();
    fill(speaker, voices.map(({ name, language }) => [`${name.replace(/^Microsoft /, "")}, ${languages.of(language.split("-")[0])}`, name]), options.voice);
    showFailure();
    showProgress();
    // Przycisk, który właśnie zniknął, oddaje fokus następnemu.
    if (voice.contains(focused) && focused !== voice && !focused.checkVisibility()) {
      [...files.querySelectorAll("button"), ...voice.querySelectorAll("input")].find((node) => node.checkVisibility())?.focus();
    }
  }

  function showProgress() {
    const { loading, installed } = speech;
    const { stage, done = 0, total = 0 } = loading ?? {};
    const share = total ? Math.min(done / total, 1) : 0;
    const percent = Math.floor(share * 100);
    files.classList.toggle("busy", Boolean(loading));
    files.style.setProperty("--part", share);
    meter.hidden = !loading;
    meter.ariaValueNow = percent;
    filesState.textContent = loading ? `${STAGES[stage]} ${percent}%` : installed ? t("Pobrane, działa w całości na tym komputerze", "Downloaded, runs entirely on this computer") : t("Jeszcze niepobrane", "Not downloaded yet");
  }

  /** Zapisuje zmianę; zwraca powód odmowy, a wtedy wracają obowiązujące ustawienia. */
  async function saveVoice(patch) {
    const before = speech.options;
    speech.options = { ...before, ...patch };
    fail("");
    try {
      await askVoice.save(() => invoke("voice_set", { options: speech.options }));
    } catch (reason) {
      speech.options = before;
      showVoice();
      await askVoice();
      return String(reason);
    }
  }

  async function switchVoice(patch) {
    const reason = await saveVoice(patch);
    if (reason) fail(reason);
  }

  let typed = false; // samo stanie w polu to jeszcze nie zmiana: hasło mogło się w tym czasie zmienić w drugim Centrum

  function showPhrase() {
    if (!typed && phrase.value !== speech.options.phrase) phrase.value = speech.options.phrase;
  }

  async function savePhrase() {
    if (!speech || !typed) return;
    typed = false;
    const words = phrase.value.trim();
    if (words === speech.options.phrase) return showPhrase();
    const reason = await saveVoice({ phrase: words });
    phraseProblem.textContent = reason ?? "";
    showPhrase();
  }

  async function removeFiles() {
    remove.disabled = true;
    fail("");
    await invoke("voice_remove").catch(fail);
    remove.disabled = false;
    askVoice();
  }

  download.addEventListener("click", async () => {
    fail("");
    speech.loading = { stage: "downloading", done: 0, total: 0 };
    showVoice();
    await invoke("voice_download").catch(fail);
    askVoice();
  });
  cancel.addEventListener("click", () => {
    cancel.disabled = true;
    invoke("voice_cancel");
  });
  for (const node of engines) {
    node.firstChild.addEventListener("change", async ({ target }) => {
      await switchVoice({ engine: target.value });
      showVoice();
    });
  }
  wake.addEventListener("change", () => switchVoice({ wake: wake.checked }));
  read.addEventListener("change", () => switchVoice({ read: read.checked }));
  liveVoice.addEventListener("change", () => switchVoice({ live_voice: liveVoice.value }));
  speaker.addEventListener("change", () => switchVoice({ voice: speaker.value }));
  phrase.addEventListener("blur", savePhrase);
  phrase.addEventListener("input", () => {
    typed = true;
    phraseProblem.textContent = "";
  });
  phrase.addEventListener("keydown", ({ key }) => {
    if (key === "Enter") savePhrase();
    if (key === "Escape" && speech) {
      typed = false; // zamyka okienko bez zapisu
      showPhrase();
    }
  });

  /* ---- całość ---- */

  const node = el("div", "pair");
  const [left, right] = [el("div"), el("div")];
  left.append(group(t("Ikona asystenta", "Assistant icon"), [marks], "panel"), accounts, group(t("Model", "Model"), models, "panel"), group(t("Kiedy asystent ma pytać o zgodę", "When the assistant should ask for permission"), consents, "panel"));
  right.append(voice, outside);
  node.append(left, right);
  for (const input of [...models, ...consents].map((box) => box.firstChild).concat(others)) input.addEventListener("change", save);

  /** Wieści od programu i z drugiego Centrum. Gdy nikt nie patrzy, przepadają, bo `start` i tak pyta o wszystko. */
  const news = {
    login(now) {
      showLogin(now);
      if (!now.on && !changing) askAccounts();
    },
    accounts: () => askAccounts().then(askLinks), // przy Claude Code stoi też jego konto
    options: askOptions,
    trouble: recall, // zaczęła to strona, której mogło już nie być
    links() {
      askOptions();
      askLinks();
    },
    voice({ problem }) {
      if (!speech) return;
      speech.problem = problem;
      showFailure();
    },
    "voice-live"({ ready, problem, login, voices }) {
      if (!speech) return;
      speech.live = { ready, problem, login, voices };
      showLive();
    },
    "voice-load"({ stage, done, total }) {
      if (!speech) return;
      const fresh = !speech.loading; // pobieranie zaczęło się w drugim Centrum
      speech.loading = { stage, done, total };
      if (fresh) showVoice();
      else showProgress();
    },
    "voice-over": askVoice,
    "voice-set": askVoice,
  };
  await listen("assistant", ({ payload }) => looking && on() && news[payload.kind]?.(payload), ours);
  await listen("center-section", () => looking && on() && recall(), ours); // ten dział mógł być już otwarty

  /** Wyłączony asystent nie ma czego ustawiać, a o konta i głos nikt wtedy nie pyta. */
  function refresh() {
    node.hidden = !on();
    if (node.hidden) asked = false;
    if (node.hidden || !looking || asked) return;
    asked = true;
    askLogin();
    askOptions();
    askVoice();
    recall();
    install.ask();
    askAccounts().then(askLinks);
  }
  refresh();

  return {
    node,
    refresh,
    flush: savePhrase,
    start() {
      looking = true;
      refresh();
    },
    stop() {
      looking = asked = false;
      savePhrase();
    },
    /** Kto poszedł do innego działu, ten już przeczytał, co się nie udało. */
    leave() {
      if (trouble || failure) invoke("leave_note", { note: { trouble: "", failure: "" } });
      trouble = failure = phraseProblem.textContent = "";
    },
  };
}
