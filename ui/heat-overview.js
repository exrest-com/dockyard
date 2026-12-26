/** Dział „Wentylatory”, widok ogólny: temperatury, dwa przełączniki, a pod każdym jego wentylatory. */
import { el, invoke } from "./common.js";
import { asks, control, draw, FAN, holder, least, put, reading, same, stranger, within } from "./heat-common.js";
import { thumb } from "./heat-curve.js";
import { locale, t } from "./words.js";

const READ = 700; // ms; dwuklik to za mało, żeby zdążyć przeczytać pytanie
const CPU = "cpu/package";

/** `order` wysyła polecenie i trzyma przełącznik, dopóki nie ma odpowiedzi, `say` pokazuje kłopot, a `open` otwiera wentylator. */
export function createOverview({ order, say, open }) {
  let now = null; // ostatnia migawka
  let sure = 0; // kiedy padło pytanie „Na pewno?”

  /* ---- włączanie ---- */

  const card = control(t("Karta graficzna", "Graphics card"), '<rect x="2.5" y="5" width="15" height="9.5" rx="2"/><circle cx="7" cy="9.75" r="2.2"/><circle cx="13" cy="9.75" r="2.2"/><path d="M5.5 14.5v2M9 14.5v2"/>');
  const board = control(t("Płyta główna i procesor", "Motherboard and processor"), '<rect x="5" y="5" width="10" height="10" rx="2"/><rect x="8" y="8" width="4" height="4" rx=".8"/><path d="M8 5V2.8M12 5V2.8M8 17.2V15M12 17.2V15M5 8H2.8M5 12H2.8M17.2 8H15M17.2 12H15"/>');
  const starts = () => (now.installed && !now.outdated ? t("Włączam…", "Switching on…") : t("Czekam na zgodę administratora w oknie Windows…", "Waiting for administrator permission in the Windows window…"));

  const flip = (on, from = card) => order("card", from, "fans_switch", { on }, on ? starts() : t("Oddaję wentylatory karcie…", "Handing the fans back to the card…"));
  card.input.addEventListener("change", () => flip(card.input.checked));
  const renew = el("button", "quiet", { textContent: t("Odśwież", "Refresh"), hidden: true });
  renew.addEventListener("click", () => flip(true));

  const doubt = (on) => {
    sure = on ? performance.now() : 0;
    showCard();
  };
  const remove = el("button", "quiet", { hidden: true, title: t("Odinstalowuje z Windows część Dockyarda, która czyta temperatury i steruje wentylatorami", "Uninstalls from Windows the part of Dockyard that reads temperatures and controls the fans") });
  remove.addEventListener("click", () => {
    if (!sure) return doubt(true);
    if (performance.now() - sure < READ) return;
    sure = 0;
    order("card", card, "fans_remove", undefined, t("Usuwam pomocnika. Windows zapyta o zgodę administratora…", "Removing the helper. Windows will ask for administrator permission…"));
  });
  for (const away of ["blur", "pointerleave"]) remove.addEventListener(away, () => sure && doubt(false));
  card.input.before(renew, remove);

  const watch = (on) => order("board", board, "fans_machine", { on }, on ? starts() : t("Zamykam odczyt…", "Closing the reading…"));
  board.input.addEventListener("change", () => watch(board.input.checked));
  const again = el("button", "quiet", { textContent: t("Odśwież", "Refresh"), hidden: true });
  again.addEventListener("click", () => watch(true));
  const driver = el("button", "quiet", { textContent: t("Pobierz PawnIO", "Download PawnIO"), title: t("Otwiera pawnio.eu w przeglądarce", "Opens pawnio.eu in the browser"), hidden: true });
  driver.addEventListener("click", () => invoke("github_open", { url: "https://pawnio.eu/" }).catch((reason) => say(String(reason))));
  board.input.before(again, driver);
  const games = el("p", "about", { textContent: t("Odczyt płyty i procesora korzysta ze sterownika PawnIO. Niektóre gry z ochroną przed oszustami, np. Battlefield 6, mogą się przez to wyłączać. Na czas znanych gier Dockyard się odłącza, a przełącznik wyłączysz w każdej chwili.", "Reading the board and the processor uses the PawnIO driver. Some games with anti-cheat protection, for example Battlefield 6, may shut down because of it. For the games known to do this, Dockyard disconnects, and you can turn the switch off at any time.") });

  function cardStatus() {
    if (now.busy?.what === "card") return now.busy.about;
    if (now.old) return now.lost ? t("Nie udało się sprawdzić karty", "The card could not be checked") : t("Sprawdzam kartę…", "Checking the card…");
    if (sure) return t("Kliknij jeszcze raz, żeby usunąć pomocnika", "Click once more to remove the helper");
    // Bez wentylatorów karty i gniazd powód jest niżej.
    if (now.support) return now.sockets.length ? now.support : t("Tą kartą nie da się sterować", "This card cannot be controlled");
    if (now.trouble) return now.trouble;
    const held = now.fans.map((fan) => holder(fan, now).who);
    if (!now.on && held.includes("other")) return t("Wentylatorami karty steruje inny program", "Another program controls the card's fans");
    if (!now.on) return now.installed ? t("Karta steruje sobą sama", "The card controls itself") : t("Karta steruje sobą sama. Przy włączeniu Windows zapyta o zgodę administratora", "The card controls itself. Windows will ask for administrator permission when you turn this on");
    if (now.outdated) return t("Pomocnik jest ze starszej wersji Dockyarda", "The helper is from an older version of Dockyard");
    if (now.status === "trouble") return t("Sterowanie nie działa", "Control does not work");
    if (now.status !== "works") return t("Uruchamiam sterowanie…", "Starting the control…");
    if (held.includes("full")) return t("Pełne obroty: jest za gorąco, zniknął odczyt albo wentylator stanął", "Full speed: it is too hot, the reading has gone, or the fan stopped");
    if (held.includes("other")) return t("Steruje inny program, więc Dockyard się nie wtrąca", "Another program controls it, so Dockyard stays out");
    if (held.includes("own") && !held.includes("us")) return t("Działa. Jest chłodno, więc karta decyduje sama", "It works. It is cool, so the card decides itself");
    if (held.includes("wait")) return t("Przejmuję wentylatory karty…", "Taking over the card's fans…");
    return t("Działa według krzywej", "It works by the curve");
  }

  function showCard() {
    const { busy } = now;
    const on = busy?.what === "card" ? busy.on : now.on;
    card.input.checked = on;
    card.input.disabled = Boolean(busy || !now.known || (now.support && !on)); // wyłączyć da się zawsze
    card.box.classList.toggle("off", !on);
    card.box.classList.toggle("bad", Boolean(!busy && now.trouble && !now.support));
    renew.hidden = Boolean(busy || !now.outdated || !on || now.support);
    remove.hidden = Boolean(busy || !now.installed || on || now.machine?.on);
    put(remove, sure ? t("Na pewno?", "Are you sure?") : t("Usuń pomocnika", "Remove the helper"));
    put(card.about, cardStatus());
  }

  function boardStatus() {
    if (now.busy?.what === "board") return now.busy.about;
    if (now.old || !now.machine) return now.lost ? t("Nie udało się sprawdzić", "Could not check") : t("Sprawdzam…", "Checking…");
    const { on, status, trouble, game, missing } = now.machine;
    if (!on) return trouble ?? missing ?? `${t("Temperatury, obroty i sterowanie gniazdami płyty", "Temperatures, speeds and control of the board's headers")}${now.installed ? "" : t(". Przy włączeniu Windows zapyta o zgodę administratora", ". Windows will ask for administrator permission when you turn this on")}`;
    if (game) return trouble ?? `${t("Odłączone na czas gry", "Disconnected for the game")}: ${game}. ${t("Gniazdami steruje BIOS", "The BIOS controls the headers")}`;
    if (trouble) return trouble;
    if (now.outdated) return t("Pomocnik jest ze starszej wersji Dockyarda", "The helper is from an older version of Dockyard");
    if (status !== "works") return t("Uruchamiam odczyt…", "Starting the reading…");
    const foreign = (socket) => holder(socket, now).who === "other";
    const ours = now.sockets.filter((socket) => socket.runs && !foreign(socket)).map(({ name }) => name);
    if (!ours.length) return now.sockets.some(foreign) ? t(`Działa. Częścią gniazd steruje ${stranger(now)}`, `It works. ${stranger(now)} controls some of the headers`) : t("Działa. Gniazdami steruje BIOS", "It works. The BIOS controls the headers");
    return `${t("Działa. Dockyard steruje", "It works. Dockyard controls")}${ours.length > 2 ? ` ${ours.length} ${t("gniazdami", "headers")}` : `: ${ours.join(", ")}`}`;
  }

  function showBoard() {
    const { busy, machine } = now;
    const on = busy?.what === "board" ? busy.on : Boolean(machine?.on);
    board.input.checked = on;
    board.input.disabled = Boolean(busy || !machine || (machine.missing && !on));
    board.box.classList.toggle("off", !on);
    board.box.classList.toggle("bad", Boolean(!busy && !now.old && machine?.on && !machine.game && machine.trouble));
    again.hidden = Boolean(busy || !now.outdated || !on || !renew.hidden); // jeden wystarczy dla obu
    driver.hidden = Boolean(busy || !machine?.missing);
    put(board.about, boardStatus());
    games.hidden = !machine || on;
  }

  /* ---- temperatury ---- */

  const heats = el("section", "heats", { ariaLabel: t("Temperatury", "Temperatures") });
  const spots = el("dl", "spots");
  let big = [];

  function processor() {
    const { machine } = now;
    const heat = machine?.sensors.find(({ id }) => id === CPU)?.heat ?? null;
    if (heat !== null) return [t("Procesor", "Processor"), heat, t("czujnik w procesorze", "sensor in the processor")];
    // Bez naszego odczytu temperaturę zna czasem MSI Afterburner. Tę samą pokazuje pasek.
    if (now.cpu !== null) return [t("Procesor", "Processor"), now.cpu, t("według MSI Afterburnera", "by MSI Afterburner")];
    const why = !machine || now.old ? "" : machine.missing && !machine.on ? t("potrzebny sterownik PawnIO", "needs the PawnIO driver") : !machine.on ? t("odczyt jest wyłączony", "reading is off") : machine.game ? t("odłączony na czas gry", "disconnected for the game")
      : machine.trouble || now.outdated ? t("odczyt nie działa", "reading does not work") : machine.status !== "works" ? t("uruchamiam odczyt…", "starting the reading…") : t("nie podaje temperatury", "does not report a temperature");
    return [t("Procesor", "Processor"), null, why];
  }
  /** Sterowanie karty może być wyłączone i nic nie mierzyć. Wtedy tę samą kartę zna też Windows. */
  function cards() {
    if (!now.sensors.length) return [[t("Karta graficzna", "Graphics card"), now.gpu?.heat ?? null, now.gpu?.name ?? (now.loaded ? t("nie podaje temperatury", "does not report a temperature") : "")]];
    return now.sensors.map(({ id, name, heat }) => {
      const device = now.fans.find((fan) => fan.id.startsWith(id.slice(0, id.lastIndexOf("/") + 1)))?.device ?? name;
      const known = heat ?? (!now.on && now.gpu?.name === device ? now.gpu.heat : null);
      return [name, known, known !== null ? device : now.old ? "" : t("nie podaje temperatury", "does not report a temperature")];
    });
  }

  function showHeats() {
    const list = [processor(), ...cards()];
    if (big.length !== list.length) {
      big = list.map(() => reading());
      heats.replaceChildren(...big.map(({ box }) => box), spots);
    }
    list.forEach(([name, heat, about], i) => {
      big[i].write(name, heat === null ? "–" : `${heat}°C`, about || (now.lost ? t("brak świeżego odczytu", "no fresh reading") : t("sprawdzam…", "checking…")));
      big[i].box.classList.toggle("empty", heat === null);
    });
    const rest = (now.machine?.sensors ?? []).filter(({ id }) => id !== CPU);
    spots.hidden = !rest.length;
    if (spots.childElementCount !== rest.length) {
      spots.replaceChildren(...rest.map(() => {
        const box = el("div", "spot");
        box.append(el("dt"), el("dd"));
        return box;
      }));
    }
    rest.forEach(({ name, heat }, i) => [name, heat === null ? "–" : `${heat}°C`].forEach((text, part) => put(spots.children[i].children[part], text)));
  }

  /* ---- wentylatory ---- */

  const tiles = new Map(); // wentylator → kafelek

  function tile(fan) {
    const opens = fan.kind !== "gauge"; // czego nie da się zmienić, nie udaje przycisku
    const box = el(opens ? "button" : "div", "tile");
    const [name, turns, unit, how] = [el("b", "name"), el("strong"), el("small"), el("span", "how")];
    const value = el("span", "value");
    const words = el("span");
    value.append(turns, unit);
    how.innerHTML = draw(FAN);
    how.append(words);
    box.append(name, value, how);
    const picture = opens ? thumb() : null;
    if (picture) {
      value.append(picture.node);
      box.addEventListener("click", () => open(fan.id));
    }
    return {
      box,
      kind: fan.kind,
      show(fan) {
        const { who, name: whose } = holder(fan, now);
        const mute = fan.plug && fan.rpm === 0; // to nie znaczy, że stoi
        // Nazwę „Wentylator” podaje usługa po polsku; po angielsku też, gdy tak przyjdzie.
        const [big, small] = mute ? ["", fan.quieted ? t("sygnał zniknął", "signal gone") : t("bez sygnału", "no signal")] : fan.rpm === 0 ? [t("Stoi", "Stopped"), ""]
          : fan.rpm !== null ? [fan.rpm.toLocaleString(locale), t("obr./min", "rpm")] : fan.kind === "card" && fan.speed !== null ? [`${fan.speed}%`, ""] : ["–", ""];
        put(name, fan.kind === "card" && ["Wentylator", "Fan"].includes(fan.name) ? t("Wentylator karty", "Card fan") : fan.name); // bez tłumaczenia
        put(turns, big);
        put(unit, small);
        put(words, [big !== `${fan.speed}%` && fan.speed !== null && `${fan.speed}%`, whose].filter(Boolean).join(" · "));
        box.dataset.who = who;
        box.classList.toggle("silent", Boolean(fan.silent));
        box.title = opens ? (fan.silent ? t("Płyta nie dostaje stąd sygnału obrotów. To nie znaczy, że wentylator stoi", "The board gets no speed signal from here. That does not mean the fan is stopped") : t("Otwórz krzywą", "Open the curve")) : "";
        picture?.show(within(fan.curve, least(fan), fan.max), asks(fan, now).heat);
      },
    };
  }

  /** Układa kafelki w tej kolejności. Rusza tylko te, które stoją gdzie indziej, bo przestawiony gubi klawiaturę. */
  function lay(box, list) {
    box.hidden = !list.length;
    list.forEach((fan, i) => {
      let one = tiles.get(fan.id);
      if (!one || one.kind !== fan.kind) {
        one?.box.remove();
        tiles.set(fan.id, (one = tile(fan)));
      }
      one.show(fan);
      if (box.children[i] !== one.box) box.insertBefore(one.box, box.children[i] ?? null);
    });
  }

  const grid = (look, name) => el("div", `tiles${look}`, { role: "group", ariaLabel: name });
  const [ofCard, ofBoard, quiet] = [grid("", t("Wentylatory karty", "Card fans")), grid("", t("Wentylatory płyty głównej", "Board fans")), grid(" calm", t("Gniazda bez sygnału obrotów", "Headers without a speed signal"))];
  const rack = (...nodes) => {
    const box = el("section", "rack");
    box.append(...nodes);
    return box;
  };
  const none = el("p", "none");

  function showFans() {
    const place = document.activeElement;
    const listed = [...now.cards, ...now.plugs];
    for (const [id, { box }] of tiles) {
      if (listed.some((fan) => fan.id === id)) continue;
      box.remove();
      tiles.delete(id);
    }
    lay(ofCard, now.cards);
    lay(ofBoard, now.plugs.filter(({ silent }) => !silent));
    lay(quiet, now.plugs.filter(({ silent }) => silent));
    if (place !== document.activeElement && place.isConnected) place.focus();
    none.hidden = !now.known || now.fans.length + now.sockets.length > 0;
    put(none, now.support ?? t("Nie znaleziono wentylatora, którym można sterować", "No fan that can be controlled was found"));
  }

  const box = el("div", "overview");
  box.append(heats, rack(card.box, ofCard), rack(board.box, games, ofBoard, quiet), none);
  return {
    box,
    /** Ten sam przełącznik jest też na stronie wentylatora karty. */
    flip,
    status: cardStatus,
    /** Czemu nie widać gniazd. */
    why: () => (now.machine?.on ? boardStatus() : t("Odczyt płyty głównej jest wyłączony", "Reading the motherboard is off")),
    show(next) {
      now = next;
      showCard();
      showBoard();
      if (!box.hidden) {
        showHeats();
        showFans();
      }
    },
    /** Wraca z klawiaturą tam, skąd ktoś wyszedł. */
    focus: (id) => tiles.get(id)?.box.focus({ preventScroll: true }),
    stop: () => (sure = 0),
  };
}

/** Czy wentylatory mają tę samą krzywą i te same czujniki. */
export const sameRules = (list) => list.every((fan) => same(fan.curve, list[0].curve) && same([...fan.sensors].sort(), [...list[0].sensors].sort()));
