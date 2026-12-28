/** Połączone kalendarze, w Centrum: lista, zmiana nazwy i koloru, logowanie do Google i dodawanie adresem iCal.
 *  Adres kalendarza jest jak hasło. Zna go wyłącznie src/calendars.rs i ta strona nigdy go nie dostaje z powrotem.
 *  O koncie Google (src/calendars/google.rs) strona wie tylko, czy jest zalogowane, a bez `google.ready` w ogóle o nim nie wspomina.
 *
 *  const calendars = createCalendars({ row, option, say, turnOn, changed });
 *  calendars.ask();          // przy każdym otwarciu
 *  calendars.lacks(part);    // część, bez której wydarzeń nie widać („bar” albo „calendar”), albo `null`
 *  calendars.spot();         // miejsce, do którego prowadzi zębatka z okienka
 *  `changed(some)` woła, gdy wiadomo, czy jest choć jeden kalendarz */
import { el, invoke, listen, onAway, reconcile } from "./common.js";
import { moment } from "./limits-words.js";
import { plural, t } from "./words.js";

/** Kolory do wyboru: nazwa z src/calendars.rs i słowo dla człowieka. Wyglądają tak, jak mówi calendar-tones.css. */
const TONES = [
  ["accent", t("Kolor stylu", "Style colour")],
  ["teal", t("Morski", "Teal")],
  ["green", t("Zielony", "Green")],
  ["amber", t("Bursztynowy", "Amber")],
  ["coral", t("Koralowy", "Coral")],
  ["pink", t("Różowy", "Pink")],
  ["violet", t("Fioletowy", "Violet")],
  ["slate", t("Szary", "Grey")],
];
const [EDIT, LEAVE] = [t("Zmień nazwę albo kolor", "Change the name or colour"), t("Odłącz", "Disconnect")];
const READ = 700; // ms; dwuklik to za mało, żeby zdążyć przeczytać pytanie
const GOOGLE = "Google"; // tak zamiast komputera podpisane są kalendarze z konta
const KEY = '<circle cx="7" cy="10" r="3.500"/><path d="M10.500 10h6.300M14 10v2.700M16.800 10v2"/>';
const PLUS = '<rect x="3.200" y="4.500" width="13.600" height="12" rx="2.200"/><path d="M3.200 8.500h13.600M7 3v3M13 3v3M10 10.400v4M8 12.400h4"/>';
const draw = (path) => `<svg viewBox="0 0 20 20" aria-hidden="true">${path}</svg>`;
const PEN = draw('<path d="m4 16 .8-3.400 8.100-8.100a1.600 1.600 0 0 1 2.300 0l.3.300a1.600 1.600 0 0 1 0 2.300l-8.100 8.100Z"/><path d="m11.600 5.800 2.600 2.600"/>');
const OUT = draw('<path d="M4.500 6h11M8 6V4.300h4V6M6 6l.7 9.700h6.600L14 6"/>');

/** Czytnik ekranu powtarza każdą zmianę, więc tego samego nie piszemy drugi raz. */
const write = (node, text) => node.textContent !== text && (node.textContent = text);

export function createCalendars({ row, option, say, turnOn, changed }) {
  const node = el("div", "calendars");
  let view = null; // `null`: jeszcze nie wiadomo
  const account = () => view?.google ?? {};

  /* ---- lista ---- */

  const list = el("div", "panel", { hidden: true });
  const rows = new Map(); // numer → wiersz; zostaje, żeby nic nie zniknęło pod palcem
  const wishes = new Map(); // „numer nazwa pola” → wybór, którego program jeszcze nie zapisał
  const leaving = new Set();
  const wish = (one, what) => wishes.get(`${one.id} ${what}`) ?? one[what];

  async function change(id, what, value) {
    const key = `${id} ${what}`;
    wishes.set(key, value);
    say("");
    dress();
    await invoke("calendars_change", { id, change: { option: what, value } }).catch((reason) => say(String(reason)));
    if (wishes.get(key) !== value) return; // był już następny wybór
    wishes.delete(key);
    await ask();
  }

  function create({ target: id }) {
    const box = el("div", "linked");
    const input = option("");
    const head = row("", "", "", input);
    head.firstChild.replaceWith(el("i", "tone-mark"));
    head.querySelector("small").setAttribute("role", "status");
    input.addEventListener("change", () => change(id, "on", input.checked));
    const edit = el("button", "extra", { type: "button", innerHTML: PEN, title: EDIT, ariaExpanded: "false" });
    const editor = pen(id, edit);
    input.before(edit, remover(id, head));
    box.append(head, editor.node);
    Object.assign(box, { head, input, edit, editor });
    return box;
  }

  function update({ head, input, edit, editor }, one) {
    const name = wish(one, "name");
    const color = wish(one, "color");
    write(head.querySelector("b"), name);
    write(head.querySelector("small"), about(head, one));
    head.querySelector(".tone-mark").className = `tone-mark tone-${color}`;
    head.classList.toggle("off", !wish(one, "on"));
    input.checked = wish(one, "on");
    input.disabled = leaving.has(one.id);
    input.ariaLabel = `${t("Pokazuj wydarzenia", "Show events")}: ${name}`;
    edit.ariaLabel = `${EDIT}: ${name}`; // z `title` nie da się czytać: pod myszą trzyma go ui/tips.js
    const cut = head.querySelector(".cut");
    cut.ariaLabel = `${LEAVE}: ${name}`;
    cut.ariaDisabled = String(leaving.has(one.id)); // wyłączony guzik zgubiłby klawiaturę
    editor.show(name, color);
  }

  function about(head, one) {
    if (leaving.has(one.id)) return t("Odłączam…", "Disconnecting…");
    if (head.classList.contains("sure")) return t("Na pewno? Kliknij jeszcze raz", "Are you sure? Click again");
    if (one.trouble) return `${one.trouble}${one.seen ? `. ${t("Ostatnio wczytany", "Last loaded")} ${moment(one.seen)}` : ""}`;
    if (!wish(one, "on")) return `${one.host}, ${t("wydarzenia ukryte", "events hidden")}`;
    return one.seen ? `${one.host}, ${t("sprawdzono", "checked")} ${moment(one.seen)}` : t("Wczytuję wydarzenia…", "Loading events…");
  }

  /** Pyta drugi raz, zanim zrobi `act`. `idle` mówi, czy guzik może w tej chwili działać. */
  function twice(button, head, idle, act) {
    let asked = 0;
    const doubt = (on) => {
      asked = on ? performance.now() : 0;
      head.classList.toggle("sure", on);
      dress();
    };
    button.addEventListener("click", (event) => {
      event.preventDefault(); // wiersz bywa etykietą przełącznika
      if (!idle()) return;
      if (!asked) return doubt(true);
      if (performance.now() - asked >= READ) act(doubt);
    });
    onAway(button, () => asked && doubt(false));
  }

  /** Odłączanie wymaga drugiego kliknięcia, bo adres trzeba by potem wklejać od nowa. */
  function remover(id, head) {
    const button = el("button", "extra cut", { type: "button", innerHTML: OUT, title: LEAVE });
    twice(button, head, () => !leaving.has(id), async (doubt) => {
      leaving.add(id);
      say("");
      doubt(false);
      const good = await invoke("calendars_remove", { id }).then(() => true, (reason) => void say(String(reason)));
      const held = node.contains(document.activeElement) || document.activeElement === document.body;
      await ask();
      leaving.delete(id);
      dress();
      if (good && held) onward();
    });
    return button;
  }

  /** Dokąd idzie klawiatura, gdy zniknął wiersz, na którym stała. */
  function onward() {
    const next = [more, sign.node, address, leave].find((one) => one.checkVisibility());
    (next === sign.node ? sign : next)?.focus({ preventScroll: true });
  }

  /** Nazwa i kolor, rozwijane pod wierszem. */
  function pen(id, button) {
    const box = el("div", "calendar-edit", { hidden: true, id: `calendar-edit-${id}` });
    const name = el("input", "", { type: "text", maxLength: 60, ariaLabel: t("Nazwa", "Name"), placeholder: t("Nazwa z kalendarza", "The calendar's own name"), autocomplete: "off", spellcheck: false });
    const colors = el("div", "tone-picks", { role: "radiogroup", ariaLabel: t("Kolor", "Colour") });
    const picks = TONES.map(([tone, words]) => {
      const pick = el("button", `tone-mark tone-${tone}`, { type: "button", title: words, ariaLabel: words });
      pick.setAttribute("role", "radio");
      pick.addEventListener("click", () => change(id, "color", tone));
      return pick;
    });
    colors.append(...picks);
    box.append(name, colors);
    button.setAttribute("aria-controls", box.id);

    const open = (on) => {
      box.hidden = !on;
      button.ariaExpanded = String(on);
      if (on) name.focus({ preventScroll: true });
    };
    button.addEventListener("click", (event) => {
      event.preventDefault();
      open(box.hidden);
    });
    let known = "";
    name.addEventListener("change", () => name.value.trim() !== known && change(id, "name", name.value.trim()));
    box.addEventListener("keydown", (event) => {
      if (event.key === "Enter" && event.target === name) name.blur();
      const at = picks.indexOf(event.target);
      const to = { ArrowRight: at + 1, ArrowDown: at + 1, ArrowLeft: at - 1, ArrowUp: at - 1 }[event.key];
      if (event.key === "Escape") {
        event.stopPropagation(); // zamyka tylko nazwę i kolor
        name.value = known;
        open(false);
        button.focus();
      } else if (at >= 0 && to !== undefined) {
        event.preventDefault();
        const next = picks[(to + picks.length) % picks.length];
        next.focus();
        next.click();
      }
    });
    return {
      node: box,
      show(now, color) {
        known = now;
        if (document.activeElement !== name) name.value = now; // nie pod palcami
        TONES.forEach(([tone], index) => {
          picks[index].ariaChecked = String(tone === color);
          picks[index].tabIndex = tone === color ? 0 : -1;
        });
      },
    };
  }

  /* ---- konto Google ---- */

  let opening = false; // przeglądarka dopiero się otwiera
  let going = false; // trwa wylogowanie

  /** Guzik logowania, a w trakcie „Anuluj”. Jest w dwóch miejscach: przy dodawaniu i przy koncie, które Google wylogował. */
  function signer(words) {
    const box = el("div", "sign-in");
    const go = el("button", "act main", { type: "button", textContent: words });
    const stop = el("button", "act", { type: "button", textContent: t("Anuluj", "Cancel"), hidden: true });
    const about = el("span", "");
    about.setAttribute("role", "status");
    box.append(go, stop, about);
    go.addEventListener("click", async () => {
      if (opening) return;
      opening = true;
      say("");
      dress();
      await invoke("calendars_sign_in").catch((reason) => say(String(reason)));
      await ask();
      opening = false;
      dress();
    });
    stop.addEventListener("click", async () => {
      await invoke("calendars_sign_in_cancel");
      await ask();
    });
    return {
      node: box,
      focus: (how) => (stop.hidden ? go : stop).focus(how),
      /** `quiet` stoi tam, gdzie nic się nie dzieje. */
      show(quiet) {
        const { step, trouble } = account();
        const held = box.contains(document.activeElement);
        const swap = stop.hidden === Boolean(step);
        go.hidden = Boolean(step);
        stop.hidden = !step;
        if (held && swap && box.checkVisibility()) this.focus({ preventScroll: true }); // guzik zmienił się pod klawiaturą
        go.ariaDisabled = String(opening);
        about.classList.toggle("wrong", !step && Boolean(trouble));
        write(about, step === "browser" ? t("Dokończ w przeglądarce", "Finish in the browser") : step ? t("Wczytuję listę kalendarzy…", "Loading the list of calendars…") : (trouble ?? quiet));
      },
    };
  }

  const leave = el("button", "quiet", { type: "button", textContent: t("Wyloguj", "Sign out") });
  const holder = row(GOOGLE, "", KEY, leave);
  const again = signer(t("Zaloguj się ponownie", "Sign in again"));
  const accountPanel = el("div", "panel", { hidden: true });
  holder.querySelector("small").setAttribute("role", "status");
  accountPanel.append(holder, again.node);
  twice(leave, holder, () => !going, async (doubt) => {
    going = true;
    say("");
    doubt(false);
    const told = await invoke("calendars_sign_out").catch((reason) => void say(String(reason)));
    const held = [leave, document.body].includes(document.activeElement); // Google odpowiada długo i ktoś mógł zacząć już co innego
    await ask();
    going = false;
    dress();
    if (told === false) say(t("Wylogowano, ale Google tego nie potwierdził. Zgodę możesz cofnąć na stronie swojego konta Google", "Signed out, but Google did not confirm it. You can take the consent back on your Google account page"));
    if (told !== undefined && held) onward();
  });

  function standing() {
    const { account: stands, ready, left } = account();
    if (going) return t("Wylogowuję…", "Signing out…");
    if (holder.classList.contains("sure")) return t("Jego kalendarze znikną z listy. Na pewno? Kliknij jeszcze raz", "Its calendars will leave the list. Are you sure? Click again");
    if (stands === "out") return ready ? t("Google wylogował Dockyard", "Google signed Dockyard out") : t("Google wylogował Dockyard, a do ponownego logowania brakuje pliku google-client.json", "Google signed Dockyard out, and the google-client.json file needed to sign in again is missing");
    const all = t("Zalogowano, tylko do odczytu", "Signed in, only for reading");
    if (!left) return all;
    const rest = plural(left, ["kalendarz się nie zmieścił", "kalendarze się nie zmieściły", "kalendarzy się nie zmieściło"], ["calendar did not fit", "calendars did not fit"]);
    return `${all}. ${left} ${rest}: ${t(`najwyżej ${view.most} razem`, `${view.most} in all at most`)}`;
  }

  /* ---- dodawanie ---- */

  const panel = el("div", "panel");
  const more = el("button", "quiet", { type: "button", textContent: t("Dodaj", "Add"), hidden: true });
  const head = row(t("Połącz kalendarz", "Connect a calendar"), "", PLUS, more);
  const words = head.querySelector("small");
  words.setAttribute("role", "status");
  const google = el("button", "quiet", { type: "button", textContent: t("Otwórz ustawienia Google", "Open Google settings") });
  const address = el("input", "", { type: "password", placeholder: t("Tajny adres iCal", "Secret iCal address"), ariaLabel: t("Adres kalendarza w formacie iCal", "Calendar address in iCal format"), autocomplete: "off", spellcheck: false, maxLength: 4000 });
  const join = el("button", "quiet", { type: "submit", textContent: t("Połącz", "Connect") });
  const form = el("form", "server-form");
  form.append(address, join);
  const step = (text, ...nodes) => {
    const item = el("li");
    item.append(el("span", "", { textContent: text }), ...nodes);
    return item;
  };
  const steps = el("ol", "lead-in");
  steps.append(
    step(t("W ustawieniach Kalendarza Google, po lewej, w części „Ustawienia moich kalendarzy”, wybierz kalendarz.", "In the Google Calendar settings, on the left under “Settings for my calendars”, choose a calendar."), google),
    step(t("Znajdź „Integrowanie kalendarza” i skopiuj „Tajny adres w formacie iCal”, a nie publiczny.", "Find “Integrate calendar” and copy “Secret address in iCal format”, not the public one.")),
    step(t("Wklej go tutaj.", "Paste it here."), form),
  );
  const sign = signer(t("Zaloguj się przez Google", "Sign in with Google"));
  const byAddress = el("button", "quiet", { type: "button", textContent: t("Mam adres iCal", "I have an iCal address"), ariaExpanded: "false" });
  sign.node.append(byAddress);
  const guide = el("div", "", { hidden: true });
  guide.append(sign.node, steps);
  panel.append(head, guide);

  const other = el("p", "tip", { textContent: t(
    "Nie ma tam tajnego adresu? W kontach firmowych i szkolnych administrator mógł go ukryć. Kalendarz z Outlooka, iCloud albo innego programu połączysz tak samo: opublikuj go tam i wklej jego adres iCal (ICS). Może zaczynać się od webcal://.",
    "No secret address there? In work and school accounts the administrator may have hidden it. A calendar from Outlook, iCloud or another program connects the same way: publish it there and paste its iCal (ICS) address. It may start with webcal://.",
  ) });
  const risk = el("p", "terms", { textContent: t(
    "Kto zna ten adres, widzi cały kalendarz, więc nikomu go nie pokazuj. Dockyard trzyma go w Menedżerze poświadczeń Windows, a nie w swoich ustawieniach, i tylko odczytuje wydarzenia: co 30 minut i po otwarciu kalendarza. Odłączenie nie zmienia niczego w Google. Jeśli adres wpadł w cudze ręce, kliknij tam „Resetuj”, a stary przestanie działać.",
    "Anyone who knows this address can see the whole calendar, so show it to nobody. Dockyard keeps it in Windows Credential Manager, not in its settings, and only reads the events: every 30 minutes and when you open the calendar. Disconnecting changes nothing in Google. If somebody else got the address, select “Reset” there and the old one stops working.",
  ) });

  const trust = el("p", "terms", { textContent: t(
    "Po zalogowaniu Dockyard może tylko odczytać listę Twoich kalendarzy i wydarzenia. Niczego nie zmieni i nie zobaczy hasła, bo podajesz je w przeglądarce. Przepustkę od Google trzyma w Menedżerze poświadczeń Windows. Kalendarz odłączony z listy wróci, gdy się wylogujesz i zalogujesz jeszcze raz.",
    "After signing in Dockyard can only read the list of your calendars and the events. It changes nothing and never sees the password, because you give it in the browser. It keeps the pass from Google in Windows Credential Manager. A calendar disconnected from the list comes back when you sign out and in again.",
  ) });

  let folded = true; // z połączonym kalendarzem instrukcja czeka, aż ktoś chce dodać następny
  let unfolded = false; // instrukcja z adresem iCal obok logowania
  let busy = false;

  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    if (busy) return;
    if (!address.value.trim()) return address.focus();
    busy = true;
    say("");
    dress();
    const id = await invoke("calendars_add", { address: address.value }).catch((reason) => void say(String(reason)));
    if (id) {
      address.value = "";
      folded = true;
    }
    await ask();
    busy = false;
    dress();
    if (id) rows.get(id)?.edit.focus({ preventScroll: true });
    else address.focus({ preventScroll: true });
  });
  more.addEventListener("click", () => {
    if (busy) return; // sprawdzania adresu nie da się cofnąć
    folded = !guide.hidden;
    if (folded) {
      address.value = "";
      unfolded = false;
      if (signing()) invoke("calendars_sign_in_cancel").then(ask);
      Object.assign(view.google ?? {}, { step: null, trouble: null }); // widać to od razu
    }
    dress();
    if (folded) return;
    (offered() ? sign : address).focus({ preventScroll: true });
    panel.scrollIntoView({ block: "nearest" });
  });
  byAddress.addEventListener("click", () => {
    if (busy) return;
    unfolded = !unfolded;
    dress();
    if (!unfolded) return;
    address.focus({ preventScroll: true });
    panel.scrollIntoView({ block: "nearest" });
  });
  google.addEventListener("click", () => invoke("calendars_google").catch((reason) => say(String(reason))));

  /* ---- całość ---- */

  const lack = el("button", "quiet", { type: "button", textContent: t("Włącz", "Turn on") });
  const lacking = row("", t("Bez tego nie zobaczysz wydarzeń", "Without it you will not see the events"), '<path d="M10 3v6.500"/><path d="M6 5.400a6 6 0 1 0 8 0"/>', lack);
  let part = null;
  lacking.hidden = true;
  lack.addEventListener("click", () => turnOn(part));
  node.append(lacking, list, accountPanel, panel, other, risk, trust);

  /** Czy przy dodawaniu jest logowanie. Zalogowane konto ma swój wiersz, więc wtedy zostaje sam adres. */
  const offered = () => Boolean(account().ready && !account().account);
  /** Logowanie, o którym trzeba powiedzieć także przy zwiniętej instrukcji, na przykład po ponownym otwarciu Centrum. */
  const signing = () => offered() && Boolean(account().step || account().trouble);

  function dress() {
    const some = view?.calendars ?? [];
    const full = some.length >= (view?.most ?? 1);
    list.hidden = !some.length;
    reconcile(list, rows, some.map((one) => ({ target: one.id, ...one })), create, update);
    more.hidden = !some.length || full;
    guide.hidden = !view || full || (some.length > 0 && folded && !signing());
    more.textContent = guide.hidden ? t("Dodaj", "Add") : t("Anuluj", "Cancel");
    more.ariaExpanded = String(!guide.hidden);
    sign.node.hidden = !offered();
    steps.hidden = offered() && !unfolded;
    byAddress.ariaExpanded = String(!steps.hidden);
    other.hidden = guide.hidden || steps.hidden;
    risk.hidden = !view || (other.hidden && some.length > 0 && some.every((one) => one.host === GOOGLE)) || (other.hidden && !some.length);
    const { account: stands, ready } = account();
    trust.hidden = !stands && (guide.hidden || !ready);
    accountPanel.hidden = !stands;
    again.node.hidden = stands !== "out" || !ready;
    leave.ariaLabel = `${leave.textContent}: ${GOOGLE}`;
    leave.ariaDisabled = String(going);
    write(holder.querySelector("small"), stands ? standing() : "");
    sign.show(t("Dockyard będzie tylko odczytywać kalendarze.", "Dockyard will only read the calendars."));
    again.show("");
    write(words, busy ? t("Sprawdzam adres…", "Checking the address…") : full && view ? t(`Połączono już ${view.most}, więcej się nie zmieści`, `${view.most} are connected, there is no room for more`) : t("Kalendarz Google albo inny, który ma adres iCal", "Google Calendar or another one with an iCal address"));
    address.readOnly = busy;
    for (const one of [join, more]) one.ariaDisabled = String(busy); // wyłączony guzik zgubiłby klawiaturę
    lacking.hidden = !part || !some.length;
  }

  let turn = 0;
  function take(now) {
    turn += 1;
    if (!now) return;
    const known = new Set(view?.calendars.map((one) => one.id));
    const held = [sign, again].some((one) => one.node.contains(document.activeElement));
    const entered = view && account().account !== "in" && now.google?.account === "in";
    view = now;
    if (entered) folded = true;
    dress();
    if (entered && held) {
      const fresh = view.calendars.find((one) => !known.has(one.id));
      (rows.get(fresh?.id)?.edit ?? leave).focus({ preventScroll: true }); // guziki logowania właśnie zniknęły
    }
    changed(view.calendars.length > 0);
  }
  async function ask() {
    const mine = (turn += 1);
    const now = await invoke("calendars_state").catch(() => null);
    if (mine === turn) take(now);
  }
  listen("calendars", ({ payload }) => take(payload));
  dress();

  return {
    node,
    ask() {
      ask();
      invoke("calendars_check");
    },
    lacks(now) {
      part = now;
      if (part) write(lacking.querySelector("b"), part === "bar" ? t("Pasek jest wyłączony", "The bar is off") : t("Kalendarz pod zegarem jest wyłączony", "The calendar under the clock is off"));
      dress();
    },
    spot: () => (list.hidden ? panel : list),
  };
}
