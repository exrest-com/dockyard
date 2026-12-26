/** Dział „Asystent” w Centrum: konto, model, głos i zgody. Wszystko pamięta program, a strona tylko pyta i zapisuje,
 *  więc logowanie i pobieranie trwają dalej za zamkniętym oknem i widać je też w drugim Centrum. */
import { el, invoke, listen } from "./common.js";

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
const STAGES = { downloading: "Pobieram", verifying: "Sprawdzam pliki", unpacking: "Rozpakowuję" };
const LIVE = "Naturalny głos, rozmowa na żywo na Twoim koncie ChatGPT";
const languages = new Intl.DisplayNames("pl", { type: "language" });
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

  /* ---- konto ---- */

  let shared = null; // adres konta, którego używa Claude Code
  let changing = false; // po własnej zmianie i tak pytamy o konta
  let link = "";

  const add = el("div", "card wraps");
  add.append(
    quiet("Zaloguj inne konto", () => signIn(false)),
    quiet("Konto Console (płatne za użycie)", () => signIn(true), { title: "Konto Claude Console, rozliczane za użycie" }),
  );
  const copy = quiet("Kopiuj link", async () => {
    await navigator.clipboard.writeText(link);
    copy.textContent = "Skopiowano";
  });
  const choices = el("div", "beside");
  choices.append(quiet("Anuluj", () => invoke("agent_cancel_login")), copy);
  const login = row("Dokończ logowanie w przeglądarce", "Jeśli otworzyło się nie to konto, przełącz je na tamtej stronie albo skopiuj link i otwórz go w innej przeglądarce.", ICONS.person, choices);
  login.classList.add("wraps");
  const waiting = el("p", "wait", { textContent: "Sprawdzam konta…" });
  const accounts = group("Konto Claude asystenta", [waiting, add, login], "panel");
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
      ? [plan ? PLANS[plan] ?? plan : "Console, płatne za użycie", organization, name ? "" : "to samo co w Claude Code"]
      : [name ? "Wylogowane" : "Claude Code nie jest zalogowane"];
    const box = choice("account", name, email ?? (name ? `Konto ${name}` : "Konto z Claude Code"), about.filter(Boolean).join(" · "));
    const radio = box.firstChild;
    Object.assign(radio, { checked: current, disabled: !logged_in });
    radio.addEventListener("change", () => change(() => invoke("agent_use_account", { name })));
    if (name) {
      box.append(quiet("Usuń", (event) => {
        event.preventDefault(); // wiersz jest etykietą, więc kliknięcie wybrałoby to konto
        change(() => invoke("agent_forget_account", { name }));
      }, { title: "Wyloguj i usuń z Dockyard", ariaLabel: `Usuń ${email ?? `konto ${name}`}` }));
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
    if (next !== link || !now?.on) copy.textContent = "Kopiuj link";
    link = next;
    copy.disabled = !link;
    [login.hidden, add.hidden] = [!now?.on, Boolean(now?.on)];
  }
  const askLogin = latest(() => invoke("agent_login").catch(() => null), showLogin);
  showLogin(null);

  /* ---- model i zgody ---- */

  let options = null; // { model, ask_first, trust_basic, allow_others }

  const models = [
    choice("model", "haiku", "Najszybszy", "Do prostych poleceń"),
    choice("model", "sonnet", "Zrównoważony", "Szybki, a radzi sobie z dłuższymi zadaniami"),
    choice("model", "opus", "Najmądrzejszy", "Do trudnych zadań, odpowiada wolniej"),
  ];
  const consents = [
    choice("consent", "all", "Zawsze, gdy to coś zmienia", "Także przy otwarciu nieznanego pliku i wyrzuceniu do Kosza"),
    choice("consent", "serious", "Tylko przy poważnych rzeczach", "Administrator, polecenia, instalowanie, hasła, zakupy, wysyłanie do ludzi i trwałe usuwanie"),
    choice("consent", "never", "Nigdy", "Bez pytania także wyśle, kupi i usunie na trwałe"),
  ];
  const others = flick("Pozwól innym aplikacjom Claude sterować komputerem");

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

  const allow = row("Pozwól innym aplikacjom Claude sterować komputerem", "Bez tej zgody podłączone aplikacje nic tu nie zrobią", ICONS.pointer, others);
  const outside = group("Sterowanie z innych aplikacji (MCP)", [allow], "panel");
  outside.append(el("p", "tip", { textContent: "To nie jest logowanie. Podłączona aplikacja działa na swoim koncie i dostaje tylko narzędzia do klikania na tym komputerze." }));

  const askLinks = latest(async () => {
    try {
      return await invoke("agent_connections");
    } catch (reason) {
      complain(reason);
    }
  }, (all) => all && allow.parentNode.replaceChildren(allow, ...all.map(connection)));

  function connection({ app, name, installed, connected, detail }) {
    const button = quiet(connected ? "Rozłącz" : "Połącz", async () => {
      button.disabled = true;
      complain("");
      try {
        await invoke("agent_connect", { app, on: !connected });
        await askOptions(); // podłączenie włącza też zgodę na sterowanie
      } catch (reason) {
        complain(reason);
      }
      askLinks();
    }, { ariaLabel: `${connected ? "Rozłącz" : "Połącz"} ${name}` });
    const state = !installed ? "Nie ma na tym komputerze" : connected ? "Połączono" : "Nie połączono";
    return row(app === "code" && shared ? `${name} (${shared})` : name, detail || state, app === "code" ? ICONS.code : ICONS.desktop, installed ? button : el("i"));
  }

  /* ---- głos ---- */

  let speech = null; // odpowiedź `voice_state`
  let ready = () => {};
  const heard = new Promise((done) => (ready = done));

  const engines = [
    choice("engine", "openai", "OpenAI przez Codexa", LIVE),
    choice("engine", "local", "Na tym komputerze", "Prosty głos Windows, działa bez OpenAI"),
  ];
  for (const node of engines) node.firstChild.disabled = true; // dopóki nie wiadomo, co jest włączone
  const liveState = engines[0].querySelector("small");
  const download = el("button", "act main", { type: "button", textContent: "Pobierz i włącz" });
  const cancel = el("button", "act", { type: "button", textContent: "Anuluj" });
  const remove = quiet("Usuń pliki", removeFiles, { title: "Usuń pobrane pliki" });
  const files = row("Rozpoznawanie mowy", "", ICONS.load, download);
  const filesState = files.querySelector("small");
  const about = el("small", "notes");
  const meter = el("i", "gauge", { role: "progressbar", ariaLabel: "Pobieranie rozpoznawania mowy", ariaValueMin: 0, ariaValueMax: 100 });
  download.before(cancel, remove);
  files.append(about, meter);

  const wake = flick("Reaguj na hasło");
  const read = flick("Czytaj na głos odpowiedzi na pisane polecenia");
  const phrase = el("input", "", { ariaLabel: "Hasło", maxLength: 60, autocomplete: "off", spellcheck: false });
  const phraseProblem = el("small", "fault", { id: "phrase-problem", role: "alert" });
  const liveVoice = el("select", "", { ariaLabel: "Głos asystenta" });
  const speaker = el("select", "", { ariaLabel: "Głos asystenta" });
  const wakeRow = row("Reaguj na hasło", "Z włączonym hasłem mikrofon słucha cały czas", ICONS.mic, wake);
  const phraseRow = row("Hasło", "Tym słowem zaczynasz rozmowę", ICONS.words, phrase);
  phrase.setAttribute("aria-describedby", phraseProblem.id);
  phraseRow.classList.add("wraps");
  phraseRow.append(phraseProblem);
  const liveRow = row("Głos asystenta", "Jeden z głosów OpenAI", ICONS.voice, liveVoice);
  const speakerRow = row("Głos asystenta", "Jeden z głosów Windows", ICONS.voice, speaker);
  const readRow = row("Czytaj na głos", "Odpowiedzi na pisane polecenia", ICONS.lines, read);

  const voice = group("Rozmowa głosowa", [...engines, files, wakeRow, phraseRow, liveRow, speakerRow, readRow], "panel");
  const voiceProblem = el("p", "tip fault", { role: "alert" });
  const openaiTip = el("p", "tip", { textContent: "W czasie rozmowy dźwięk z mikrofonu i treść okien, na których pracuje asystent, trafiają do OpenAI, a rozmowa zużywa limit Twojego planu ChatGPT." });
  const localTip = el("p", "tip", { textContent: "Nagrania zostają na tym komputerze, a do Claude trafia tylko tekst polecenia." });
  voice.append(voiceProblem, openaiTip, localTip, el("p", "tip", { textContent: "Hasło i dyktowanie rozpoznaje ten komputer." }));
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
    if (!entries.some(([, known]) => known === now)) entries.unshift(["Domyślny", now]);
    if (entries.flat().join() !== [...select.options].flatMap(({ text, value }) => [text, value]).join()) select.replaceChildren(...entries.map(([text, value]) => new Option(text, value)));
    select.value = now;
  }

  function showVoice() {
    const { options, installed, package: pack, voices, loading } = speech;
    const focused = document.activeElement;
    const live = options.engine === "openai";
    pick(engines, options.engine);
    for (const node of engines) node.firstChild.disabled = false;
    files.hidden = false;
    about.textContent = `Do hasła i dyktowania potrzebne jest rozpoznawanie mowy, które działa w całości na tym komputerze. Pliki pochodzą z ${pack.source}: do pobrania jest ${megabytes(pack.download)}, a na czas instalacji potrzeba ${megabytes(pack.disk)} wolnego miejsca.`;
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
    filesState.textContent = loading ? `${STAGES[stage]} ${percent}%` : installed ? "Pobrane, działa w całości na tym komputerze" : "Jeszcze niepobrane";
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
  left.append(accounts, group("Model", models, "panel"), group("Kiedy asystent ma pytać o zgodę", consents, "panel"));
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
