/** Dział „Wentylatory”, widok ogólny: temperatury, dwa przełączniki, a pod każdym jego wentylatory. */
import { el, invoke } from "./common.js";
import { asks, control, draw, FAN, holder, least, put, reading, same, stranger, within } from "./heat-common.js";
import { thumb } from "./heat-curve.js";

const READ = 700; // ms; dwuklik to za mało, żeby zdążyć przeczytać pytanie
const CPU = "cpu/package";

/** `order` wysyła polecenie i trzyma przełącznik, dopóki nie ma odpowiedzi, `say` pokazuje kłopot, a `open` otwiera wentylator. */
export function createOverview({ order, say, open }) {
  let now = null; // ostatnia migawka
  let sure = 0; // kiedy padło pytanie „Na pewno?”

  /* ---- włączanie ---- */

  const card = control("Karta graficzna", '<rect x="2.5" y="5" width="15" height="9.5" rx="2"/><circle cx="7" cy="9.75" r="2.2"/><circle cx="13" cy="9.75" r="2.2"/><path d="M5.5 14.5v2M9 14.5v2"/>');
  const board = control("Płyta główna i procesor", '<rect x="5" y="5" width="10" height="10" rx="2"/><rect x="8" y="8" width="4" height="4" rx=".8"/><path d="M8 5V2.8M12 5V2.8M8 17.2V15M12 17.2V15M5 8H2.8M5 12H2.8M17.2 8H15M17.2 12H15"/>');
  const starts = () => (now.installed && !now.outdated ? "Włączam…" : "Czekam na zgodę administratora w oknie Windows…");

  const flip = (on, from = card) => order("card", from, "fans_switch", { on }, on ? starts() : "Oddaję wentylatory karcie…");
  card.input.addEventListener("change", () => flip(card.input.checked));
  const renew = el("button", "quiet", { textContent: "Odśwież", hidden: true });
  renew.addEventListener("click", () => flip(true));

  const doubt = (on) => {
    sure = on ? performance.now() : 0;
    showCard();
  };
  const remove = el("button", "quiet", { hidden: true, title: "Odinstalowuje z Windows część Dockyarda, która czyta temperatury i steruje wentylatorami" });
  remove.addEventListener("click", () => {
    if (!sure) return doubt(true);
    if (performance.now() - sure < READ) return;
    sure = 0;
    order("card", card, "fans_remove", undefined, "Usuwam pomocnika. Windows zapyta o zgodę administratora…");
  });
  for (const away of ["blur", "pointerleave"]) remove.addEventListener(away, () => sure && doubt(false));
  card.input.before(renew, remove);

  const watch = (on) => order("board", board, "fans_machine", { on }, on ? starts() : "Zamykam odczyt…");
  board.input.addEventListener("change", () => watch(board.input.checked));
  const again = el("button", "quiet", { textContent: "Odśwież", hidden: true });
  again.addEventListener("click", () => watch(true));
  const driver = el("button", "quiet", { textContent: "Pobierz PawnIO", title: "Otwiera pawnio.eu w przeglądarce", hidden: true });
  driver.addEventListener("click", () => invoke("github_open", { url: "https://pawnio.eu/" }).catch((reason) => say(String(reason))));
  board.input.before(again, driver);
  const games = el("p", "about", { textContent: "Odczyt płyty i procesora korzysta ze sterownika PawnIO. Niektóre gry z ochroną przed oszustami, np. Battlefield 6, mogą się przez to wyłączać. Na czas znanych gier Dockyard się odłącza, a przełącznik wyłączysz w każdej chwili." });

  function cardStatus() {
    if (now.busy?.what === "card") return now.busy.about;
    if (now.old) return now.lost ? "Nie udało się sprawdzić karty" : "Sprawdzam kartę…";
    if (sure) return "Kliknij jeszcze raz, żeby usunąć pomocnika";
    // Bez wentylatorów karty i gniazd powód jest niżej.
    if (now.support) return now.sockets.length ? now.support : "Tą kartą nie da się sterować";
    if (now.trouble) return now.trouble;
    const held = now.fans.map((fan) => holder(fan, now).who);
    if (!now.on && held.includes("other")) return "Wentylatorami karty steruje inny program";
    if (!now.on) return now.installed ? "Karta steruje sobą sama" : "Karta steruje sobą sama. Przy włączeniu Windows zapyta o zgodę administratora";
    if (now.outdated) return "Pomocnik jest ze starszej wersji Dockyarda";
    if (now.status === "trouble") return "Sterowanie nie działa";
    if (now.status !== "works") return "Uruchamiam sterowanie…";
    if (held.includes("full")) return "Pełne obroty: jest za gorąco, zniknął odczyt albo wentylator stanął";
    if (held.includes("other")) return "Steruje inny program, więc Dockyard się nie wtrąca";
    if (held.includes("own") && !held.includes("us")) return "Działa. Jest chłodno, więc karta decyduje sama";
    if (held.includes("wait")) return "Przejmuję wentylatory karty…";
    return "Działa według krzywej";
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
    put(remove, sure ? "Na pewno?" : "Usuń pomocnika");
    put(card.about, cardStatus());
  }

  function boardStatus() {
    if (now.busy?.what === "board") return now.busy.about;
    if (now.old || !now.machine) return now.lost ? "Nie udało się sprawdzić" : "Sprawdzam…";
    const { on, status, trouble, game, missing } = now.machine;
    if (!on) return trouble ?? missing ?? `Temperatury, obroty i sterowanie gniazdami płyty${now.installed ? "" : ". Przy włączeniu Windows zapyta o zgodę administratora"}`;
    if (game) return trouble ?? `Odłączone na czas gry: ${game}. Gniazdami steruje BIOS`;
    if (trouble) return trouble;
    if (now.outdated) return "Pomocnik jest ze starszej wersji Dockyarda";
    if (status !== "works") return "Uruchamiam odczyt…";
    const foreign = (socket) => holder(socket, now).who === "other";
    const ours = now.sockets.filter((socket) => socket.runs && !foreign(socket)).map(({ name }) => name);
    if (!ours.length) return now.sockets.some(foreign) ? `Działa. Częścią gniazd steruje ${stranger(now)}` : "Działa. Gniazdami steruje BIOS";
    return `Działa. Dockyard steruje${ours.length > 2 ? ` ${ours.length} gniazdami` : `: ${ours.join(", ")}`}`;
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

  const heats = el("section", "heats", { ariaLabel: "Temperatury" });
  const spots = el("dl", "spots");
  let big = [];

  function processor() {
    const { machine } = now;
    const heat = machine?.sensors.find(({ id }) => id === CPU)?.heat ?? null;
    if (heat !== null) return ["Procesor", heat, "czujnik w procesorze"];
    // Bez naszego odczytu temperaturę zna czasem MSI Afterburner. Tę samą pokazuje pasek.
    if (now.cpu !== null) return ["Procesor", now.cpu, "według MSI Afterburnera"];
    const why = !machine || now.old ? "" : machine.missing && !machine.on ? "potrzebny sterownik PawnIO" : !machine.on ? "odczyt jest wyłączony" : machine.game ? "odłączony na czas gry"
      : machine.trouble || now.outdated ? "odczyt nie działa" : machine.status !== "works" ? "uruchamiam odczyt…" : "nie podaje temperatury";
    return ["Procesor", null, why];
  }
  /** Sterowanie karty może być wyłączone i nic nie mierzyć. Wtedy tę samą kartę zna też Windows. */
  function cards() {
    if (!now.sensors.length) return [["Karta graficzna", now.gpu?.heat ?? null, now.gpu?.name ?? (now.loaded ? "nie podaje temperatury" : "")]];
    return now.sensors.map(({ id, name, heat }) => {
      const device = now.fans.find((fan) => fan.id.startsWith(id.slice(0, id.lastIndexOf("/") + 1)))?.device ?? name;
      const known = heat ?? (!now.on && now.gpu?.name === device ? now.gpu.heat : null);
      return [name, known, known !== null ? device : now.old ? "" : "nie podaje temperatury"];
    });
  }

  function showHeats() {
    const list = [processor(), ...cards()];
    if (big.length !== list.length) {
      big = list.map(() => reading());
      heats.replaceChildren(...big.map(({ box }) => box), spots);
    }
    list.forEach(([name, heat, about], i) => {
      big[i].write(name, heat === null ? "–" : `${heat}°C`, about || (now.lost ? "brak świeżego odczytu" : "sprawdzam…"));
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
        const [big, small] = mute ? ["", fan.quieted ? "sygnał zniknął" : "bez sygnału"] : fan.rpm === 0 ? ["Stoi", ""]
          : fan.rpm !== null ? [fan.rpm.toLocaleString("pl"), "obr./min"] : fan.kind === "card" && fan.speed !== null ? [`${fan.speed}%`, ""] : ["–", ""];
        put(name, fan.kind === "card" && fan.name === "Wentylator" ? "Wentylator karty" : fan.name);
        put(turns, big);
        put(unit, small);
        put(words, [big !== `${fan.speed}%` && fan.speed !== null && `${fan.speed}%`, whose].filter(Boolean).join(" · "));
        box.dataset.who = who;
        box.classList.toggle("silent", Boolean(fan.silent));
        box.title = opens ? (fan.silent ? "Płyta nie dostaje stąd sygnału obrotów. To nie znaczy, że wentylator stoi" : "Otwórz krzywą") : "";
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
  const [ofCard, ofBoard, quiet] = [grid("", "Wentylatory karty"), grid("", "Wentylatory płyty głównej"), grid(" calm", "Gniazda bez sygnału obrotów")];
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
    put(none, now.support ?? "Nie znaleziono wentylatora, którym można sterować");
  }

  const box = el("div", "overview");
  box.append(heats, rack(card.box, ofCard), rack(board.box, games, ofBoard, quiet), none);
  return {
    box,
    /** Ten sam przełącznik jest też na stronie wentylatora karty. */
    flip,
    status: cardStatus,
    /** Czemu nie widać gniazd. */
    why: () => (now.machine?.on ? boardStatus() : "Odczyt płyty głównej jest wyłączony"),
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
