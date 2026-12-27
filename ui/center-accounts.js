/** Konta z limitami, w Centrum: czyje są, które widać na pasku, a pod nimi dodawanie następnych i usuwanie dodanych.
 *  Loguje oficjalny program w przeglądarce, a pilnuje tego src/accounts.rs, więc okno można w tym czasie zamknąć.
 *
 *  const accounts = createAccounts({ row, option, say, install });
 *  accounts.ask();        // przy każdym otwarciu: jak stoją logowania
 *  accounts.show(view);   // to, co mówi `limits_state` albo zdarzenie `limits`
 *  accounts.dress();      // gdy zmieniło się coś w instalowaniu programów */
import { el, invoke, listen, reconcile } from "./common.js";
import { TERMS } from "./install.js";
import { logo } from "./limits-ring.js";
import { added, MAKERS, owner, why } from "./limits-words.js";
import { t } from "./words.js";

/** Programy, które pozwalają na kilka kont. Antigravity CLI pamięta jedno naraz i nie ma opisanego sposobu na więcej. */
const MANY = ["claude", "codex"];

const READ = 700; // ms; dwuklik to za mało, żeby zdążyć przeczytać pytanie
const PERSON = '<circle cx="8.500" cy="7" r="3"/><path d="M3 16.500c.6-3 2.600-4.500 5.500-4.500 1.400 0 2.600.4 3.500 1.100"/><path d="M15 12v5M12.500 14.500h5"/>';
const OUT = '<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M4.500 6h11M8 6V4.300h4V6M6 6l.7 9.700h6.600L14 6"/></svg>';

/** Czytnik ekranu powtarza każdą zmianę, więc tego samego nie piszemy drugi raz. */
const write = (node, text) => node.textContent !== text && (node.textContent = text);

export function createAccounts({ row, option, say, install = null }) {
  const node = el("div", "accounts");
  const [list, more] = [el("div", "panel"), el("div", "panel")];
  let sources = [];

  /* ---- lista ---- */

  const rows = new Map(); // id → wiersz; zostaje, żeby przełącznik nie zniknął pod palcem
  const flipping = new Map(); // id → co ktoś właśnie wybrał, dopóki program tego nie zapisze
  const leaving = new Set(); // konta, które się wylogowują

  function create({ target: id, kind }) {
    const input = option(t("Pokazuj na pasku", "Show on the bar"));
    const box = row(MAKERS[kind][0], "", "", input);
    box.classList.add("account");
    box.dataset.kind = kind;
    box.firstChild.outerHTML = logo(kind);
    box.querySelector("small").setAttribute("role", "status");
    input.addEventListener("change", () => flip(id, input.checked));
    if (install) {
      input.before(install.button(kind));
      box.append(install.progress(kind));
    }
    if (added(id)) input.before(remover(id, box));
    return box;
  }

  function update(box, source) {
    const input = box.querySelector("input");
    input.checked = flipping.get(source.id) ?? source.on;
    input.disabled = leaving.has(source.id);
    input.ariaLabel = `${t("Pokazuj na pasku", "Show on the bar")}: ${MAKERS[source.kind][0]}, ${owner(source)}`;
    const button = box.querySelector(".extra");
    if (button) {
      button.ariaDisabled = String(leaving.has(source.id)); // wyłączony guzik zgubiłby klawiaturę
      button.ariaLabel = `${t("Usuń konto", "Remove the account")}: ${MAKERS[source.kind][0]}, ${owner(source)}`;
    }
    write(box.querySelector("small"), about(box, source));
  }

  function about(box, source) {
    if (leaving.has(source.id)) return t("Wylogowuję…", "Signing out…");
    if (box.classList.contains("sure")) return source.kind === "claude" ? t("Zniknie też u asystenta. Na pewno? Kliknij jeszcze raz", "It also leaves the assistant. Are you sure? Click again") : t("Na pewno? Kliknij jeszcze raz", "Are you sure? Click again");
    if (source.trouble && !source.usage) return why(source)[0];
    return twin(source) ? `${owner(source)}, ${t("ten sam adres co wyżej", "the same address as above")}` : owner(source);
  }

  /** W przeglądarce łatwo zalogować się jeszcze raz na to samo konto. */
  const twin = (source) => source.who && sources.slice(0, sources.indexOf(source)).some(({ kind, who }) => kind === source.kind && who === source.who);

  async function flip(id, on) {
    flipping.set(id, on);
    say("");
    await invoke("limits_show", { id, on }).catch((reason) => {
      say(String(reason));
      if (flipping.get(id) === on) flipping.delete(id);
      draw();
    });
    if (flipping.get(id) !== on) return; // ktoś zdążył kliknąć jeszcze raz
    flipping.delete(id);
    const source = sources.find((one) => one.id === id);
    if (source) source.on = on;
  }

  /** Usuwanie wymaga drugiego kliknięcia. */
  function remover(id, box) {
    const button = el("button", "extra", { type: "button", innerHTML: OUT, title: t("Wyloguj i usuń z Dockyard", "Sign out and remove from Dockyard") });
    let asked = 0;
    const doubt = (on) => {
      asked = on ? performance.now() : 0;
      box.classList.toggle("sure", on);
      draw();
    };
    button.addEventListener("click", async (event) => {
      event.preventDefault(); // wiersz jest etykietą przełącznika
      if (leaving.has(id)) return;
      if (!asked) return doubt(true);
      if (performance.now() - asked < READ) return;
      leaving.add(id);
      say("");
      doubt(false);
      // Udane kończy się dopiero wtedy, gdy konta nie ma już na liście.
      await invoke("accounts_forget", { id }).catch((reason) => {
        leaving.delete(id);
        say(String(reason));
        draw();
      });
    });
    button.addEventListener("blur", () => asked && doubt(false));
    button.addEventListener("pointerleave", (event) => event.pointerType !== "touch" && asked && doubt(false)); // palec „schodzi” z guzika po każdym stuknięciu
    return button;
  }

  /* ---- dodawanie ---- */

  let courses = {};
  let turn = 0; // wieści wychodzą z kilku wątków, więc starsze mogą dojść po nowszych
  const starting = new Set(); // kliknięte, zanim program odpowiedział

  const adding = MANY.map((kind) => {
    const button = el("button", "quiet", { type: "button", innerHTML: logo(kind) });
    button.append(MAKERS[kind][0]);
    button.addEventListener("click", () => start(kind));
    return [kind, button];
  });
  const buttons = el("div", "account-tools");
  buttons.append(...adding.map(([, button]) => button));
  const invite = row(t("Dodaj konto", "Add an account"), t("Zalogujesz się w przeglądarce, a jego limity staną obok pozostałych", "You sign in in the browser, and its limits join the others"), PERSON, buttons);
  invite.classList.add("account");
  const lack = el("p", "tip", { hidden: true });
  const single = el("p", "tip", { textContent: t("Gemini: Antigravity CLI pamięta jedno konto naraz. Żeby je zmienić, wpisz w nim /logout i zaloguj się na inne.", "Gemini: Antigravity CLI keeps one account at a time. To change it, type /logout in it and sign in to another one.") });
  const terms = el("p", "terms", { textContent: TERMS, hidden: true });

  /** Przebieg logowania w jednym programie. Wiersz jest zawsze, a widać go, gdy jest o czym mówić. */
  const course = Object.fromEntries(MANY.map((kind) => {
    const name = MAKERS[kind][0];
    const tool = (words, run) => {
      const button = el("button", "quiet", { type: "button", textContent: words });
      button.addEventListener("click", () => run(button));
      return button;
    };
    const send = (command) => invoke(command, { kind }).catch((reason) => say(String(reason)));
    const copy = (words, what) => tool(words, async (button) => {
      const good = await navigator.clipboard.writeText(courses[kind]?.[what] ?? "").then(() => true, () => false);
      if (!good) return say(t("Nie udało się skopiować", "Could not copy"));
      button.textContent = t("Skopiowano", "Copied");
      setTimeout(() => (button.textContent = words), 1600);
    });
    const tools = {
      cancel: tool(t("Anuluj", "Cancel"), () => send("accounts_cancel")),
      code: copy(t("Kopiuj kod", "Copy code"), "code"),
      link: copy(t("Kopiuj link", "Copy link"), "link"),
      open: tool(t("Otwórz jeszcze raz", "Open again"), () => send("accounts_open")),
      again: tool(t("Spróbuj jeszcze raz", "Try again"), () => start(kind)),
      close: tool(t("Zamknij", "Close"), () => send("accounts_cancel")),
    };
    const box = row("", "", "", el("div", "account-tools"));
    box.classList.add("account", "course");
    box.dataset.kind = kind;
    box.hidden = true;
    box.firstChild.outerHTML = logo(kind);
    const text = box.children[1];
    text.setAttribute("role", "status");
    const code = el("output", "account-code", { ariaLabel: t("Kod do przepisania", "Code to type in") });
    text.after(code);
    box.lastChild.append(...Object.values(tools));

    /** Tytuł, zdanie pod nim i guziki na teraz. */
    function stage({ on, leaving, link, code, trouble, added: id }) {
      if (leaving) return [t(`Przerywam logowanie do ${name}`, `Stopping the ${name} sign-in`), t("Sprzątam po nim, to potrwa chwilę.", "Cleaning up after it, this takes a moment.")];
      if (on && code) return [t("Przepisz ten kod na stronie logowania", "Type this code on the sign-in page"), t("Strona otworzyła się w przeglądarce. Jeśli nie przyjmuje kodu, włącz logowanie kodem w zabezpieczeniach swojego konta ChatGPT.", "The page has opened in the browser. If it does not take the code, turn on sign-in with a code in the security settings of your ChatGPT account."), "cancel", "code", "open", "link"];
      if (on && link) return [t("Dokończ logowanie w przeglądarce", "Finish signing in in the browser"), t("Jeśli otworzyło się nie to konto, przełącz je na tamtej stronie albo skopiuj link i otwórz go w innej przeglądarce.", "If the wrong account opened, switch it on that page, or copy the link and open it in another browser."), "cancel", "link", "open"];
      if (on) return [t(`Przygotowuję logowanie do ${name}`, `Getting the ${name} sign-in ready`), t("Za chwilę otworzy się przeglądarka.", "The browser will open in a moment."), "cancel"];
      if (trouble) return [t(`Nie udało się dodać konta ${name}`, `Could not add the ${name} account`), trouble, "again", "close"];
      const source = sources.find((one) => one.id === id);
      if (source && twin(source)) return [t("Ten adres jest już na liście", "This address is already on the list"), t("Jeśli to inna organizacja pod tym samym adresem, wszystko się zgadza. Jeśli miało być inne konto, usuń to i dodaj jeszcze raz, przełączając konto na stronie logowania.", "If it is another organization under the same address, all is well. If you wanted a different account, remove this one and add it again, switching the account on the sign-in page."), "close"];
      return [t(`Dodano konto ${name}`, `${name} account added`), source?.who ?? t("Jest już na liście powyżej.", "It is on the list above."), "close"];
    }

    let owed = false; // klawiatura czeka, aż będzie dokąd ją oddać

    function draw() {
      const now = courses[kind];
      const focused = box.contains(document.activeElement) || (owed && document.activeElement === document.body);
      let moved = false;
      box.hidden = !now;
      box.classList.toggle("fault", Boolean(now?.trouble));
      if (now) {
        const [title, about, ...shown] = stage(now);
        moved = title !== text.querySelector("b").textContent;
        write(text.querySelector("b"), title);
        write(text.querySelector("small"), about);
        for (const [key, button] of Object.entries(tools)) button.hidden = !shown.includes(key);
        box.lastChild.hidden = !shown.length;
      }
      write(code, (now?.on && !now.leaving && now.code) || "");
      code.hidden = !code.textContent;
      // Guzik pod palcem właśnie zniknął: klawiatura idzie do następnego, a po wszystkim z powrotem do „Dodaj konto”.
      const lost = focused && !(box.contains(document.activeElement) && document.activeElement.checkVisibility());
      const next = (!box.hidden && box.querySelector(".quiet:not([hidden])")) || adding.find(([one]) => one === kind)[1];
      owed = lost && next.disabled;
      if (lost) next.focus();
      if (moved && box.contains(document.activeElement)) box.scrollIntoView({ block: "nearest" }); // kolejny krok bywa wyższy
    }
    return [kind, { box, draw, focus: () => tools.cancel.focus() }];
  }));

  function take(view) {
    if (!view || view.turn < turn) return;
    turn = view.turn;
    // Odpowiedź sprzed kliknięcia jeszcze nie wie o tym logowaniu.
    for (const kind of starting) if (!view.courses[kind]?.on) view.courses[kind] = courses[kind];
    courses = view.courses;
    draw();
  }

  async function start(kind) {
    starting.add(kind);
    courses[kind] = { on: true };
    say("");
    draw();
    course[kind].focus();
    await invoke("accounts_add", { kind }).catch((reason) => {
      delete courses[kind];
      say(String(reason));
    });
    starting.delete(kind);
    ask();
  }

  const ask = () => invoke("accounts_state").then(take, () => {});
  listen("accounts", ({ payload }) => take(payload));

  /* ---- całość ---- */

  /** Bez programu nie ma czym się zalogować. O świeżo zainstalowanym wcześniej wie instalator niż limity. */
  const missing = (kind) => install?.step(kind) === "install" || (!install?.state(kind) && sources.find(({ id }) => id === kind)?.trouble === "missing");

  function draw() {
    for (const source of sources) if (rows.has(source.id)) update(rows.get(source.id), source);
    for (const [kind, button] of adding) {
      button.disabled = Boolean(courses[kind]?.on) || missing(kind);
      button.ariaLabel = `${t("Dodaj konto", "Add an account")}: ${MAKERS[kind][0]}`;
    }
    const without = MANY.filter(missing).map((kind) => MAKERS[kind][1]);
    lack.hidden = !without.length;
    if (without.length) write(lack, t(`Żeby dodać konto, najpierw zainstaluj: ${without.join(", ")}.`, `To add an account, first install: ${without.join(", ")}.`));
    single.hidden = !sources.some(({ kind }) => kind === "gemini");
    for (const { draw } of Object.values(course)) draw();
    fetching();
  }

  /** Guzik „Zainstaluj” albo „Zaktualizuj” stoi przy pierwszym koncie programu. */
  function fetching() {
    if (!install) return;
    const seen = new Set();
    for (const { id, kind, trouble } of sources) {
      const box = rows.get(id);
      const [button, bar] = [box.querySelector(".quiet"), box.querySelector(".install")];
      install.dress(button, kind, { brief: true, stale: trouble === "unclear" });
      if (seen.has(kind)) [button.hidden, bar.dataset.off] = [true, "yes"];
      else delete bar.dataset.off;
      seen.add(kind);
    }
    terms.hidden = !sources.some(({ kind }) => install.step(kind) === "install");
  }

  function show(view) {
    if (!view) return;
    sources = view.sources.map((source) => ({ ...source, target: source.id }));
    for (const id of leaving) if (!sources.some((source) => source.id === id)) leaving.delete(id);
    // Usunięty wiersz zabiera ze sobą klawiaturę, więc dostaje ją następny.
    const lost = [...rows].find(([, box]) => box.contains(document.activeElement))?.[0];
    const at = lost && [...rows.keys()].indexOf(lost);
    reconcile(list, rows, sources, create, update);
    if (lost && !rows.has(lost)) (list.children[Math.min(at, sources.length - 1)]?.querySelector("input") ?? adding[0][1]).focus();
    draw();
  }

  more.append(invite, ...Object.values(course).map(({ box }) => box));
  node.append(list, terms, more, lack, single);
  draw();
  return { node, ask, show, dress: draw };
}
