/** Dział „Wentylatory”: odczyty karty, płyty i procesora, włączanie sterowania i krzywe wentylatorów karty i gniazd płyty. Samym sprzętem steruje Rust. */
import { el, invoke } from "./common.js";

const EVERY = 2000; // ms między odczytami
const GAP = 3; // tyle stopni zostaje między punktami, żeby dało się każdy złapać
const [COOL, HOT] = [20, 100]; // zakres stopni, ten sam w crates/fans/src/curve.rs

/* ---- wykres ---- */

const [WIDTH, LEFT, TOP, RIGHT, BOTTOM] = [820, 44, 14, 806, 264];
const x = (heat) => LEFT + ((heat - COOL) / (HOT - COOL)) * (RIGHT - LEFT);
const y = (speed) => BOTTOM - (speed / 100) * (BOTTOM - TOP);
const clamp = (value, low, high) => Math.min(high, Math.max(low, value));

/** Ile obrotów daje krzywa przy tylu stopniach. Między punktami rosną równo, a poza nimi się nie zmieniają. */
export function speedAt(points, heat) {
  const next = points.findIndex(([at]) => at >= heat);
  if (next === 0) return points[0][1];
  if (next < 0) return points.at(-1)[1];
  const [[fromHeat, from], [toHeat, to]] = [points[next - 1], points[next]];
  return Math.round(from + ((heat - fromHeat) / (toHeat - fromHeat)) * (to - from));
}

/** Przesuwa punkt. Sąsiedzi nie dają się minąć, ale obroty podnosi i opuszcza razem z nimi: krzywa nigdy nie opada.
 *  `least` i `most` to obroty, poza które punkt nie wyjdzie. */
export function move(points, index, heat, speed, least = 0, most = 100) {
  const low = index ? points[index - 1][0] + GAP : COOL;
  const high = index < points.length - 1 ? points[index + 1][0] - GAP : HOT;
  const to = clamp(Math.round(speed), least, most);
  return points.map(([at, was], i) => {
    if (i === index) return [clamp(Math.round(heat), low, high), to];
    return [at, i < index ? Math.min(was, to) : Math.max(was, to)];
  });
}

const READ = 700; // ms; dwuklik to za mało, żeby zdążyć przeczytać pytanie
const draw = (path) => `<svg viewBox="0 0 20 20" aria-hidden="true">${path}</svg>`;
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
/** Co 2 s odświeża się wszystko, więc zmieniamy tylko to, co jest inne: czytnik ekranu nie powtarza tego samego. */
const put = (node, text) => node.textContent !== text && (node.textContent = text);

/** Najmniejsze obroty, na które pozwala krzywa. Niżej karta decyduje sama, o ile umie, a pompka nie zwalnia nigdy. */
const rests = (fan) => fan.rest && !fan.pump;
const least = (fan) => (rests(fan) ? 0 : fan.min);

/** Rząd małych przycisków. Buduje się od nowa dopiero z inną listą, żeby nie gubić miejsca klawiatury. */
function chips(name, run) {
  const box = el("div", "chips", { role: "group", ariaLabel: name });
  let shown = [];
  return {
    box,
    fill(list, pressed) {
      if (!same(list, shown)) {
        box.replaceChildren(...list.map(({ id, name, title = "" }) => {
          const button = el("button", "quiet", { textContent: name, title });
          button.addEventListener("click", () => run(id));
          return button;
        }));
        shown = list;
      }
      list.forEach(({ id }, i) => (box.children[i].ariaPressed = String(pressed(id))));
    },
  };
}

/** Karta z przełącznikiem, taka jak w reszcie Centrum. */
function control(name, icon) {
  const box = el("label", "card");
  const input = el("input", "", { type: "checkbox", ariaLabel: name, disabled: true });
  input.setAttribute("role", "switch");
  const [text, about] = [el("span"), el("small", "", { role: "status" })];
  text.append(el("b", "", { textContent: name }), about);
  box.innerHTML = draw(icon);
  box.append(text, input);
  return { box, input, about };
}

/** `say` pokazuje kłopot u góry strony. */
export function createHeat(say) {
  let state = null; // ostatnia odpowiedź o wentylatorach
  let gpu = null; // karta według Windows, także taka, którą nie umiemy sterować
  let pick; // wybrany wentylator; null to wszystkie
  let busy = null; // polecenie, na które czekamy: `{ part, on, about }`; `part` to karta z przełącznikiem
  let lost = false; // nie udało się zapytać o wentylatory
  const edits = new Map(); // wentylator → zmiana, której Rust jeszcze nie potwierdził

  const fresh = (fan) => ({ ...fan, ...edits.get(fan.id) });
  const fans = () => (state?.fans ?? []).map(fresh); // wentylatory karty
  /** Gniazda płyty, którymi umiemy sterować. Są tylko, gdy odczyt płyty działa. */
  const sockets = () => {
    const machine = state?.machine;
    return machine?.on && !machine.game ? machine.fans.filter(({ can }) => can).map(fresh) : [];
  };
  // Dopóki usługa go nie wzięła, na próbę też się nie kręci.
  const spins = ({ spinning, driven }) => spinning && Boolean(driven) && driven !== "other";
  const plugged = () => sockets().find(({ id }) => id === pick); // wybrane gniazdo; brak, gdy wybrana jest karta
  const chosen = () => {
    const socket = plugged();
    return socket ? [socket] : fans().filter(({ id }) => pick === null || id === pick);
  };
  /** Temperatury, których może słuchać wybrany wentylator. Gniazdo płyty słucha także karty. */
  const sources = () => [...(plugged() ? state.machine.sensors : []), ...(state?.sensors ?? [])];
  const floor = () => Math.max(...chosen().map(least));
  const roof = () => Math.min(...chosen().map(({ max }) => max));
  const curve = () => chosen()[0].curve.map(([at, speed]) => [at, clamp(speed, floor(), roof())]);

  /* ---- rozmowa z Rustem ---- */

  // Odpowiedzi przychodzą w dowolnej kolejności. Zapytanie wysłane, zanim skończyło się jakieś polecenie, może go nie znać.
  let clock = 0;
  let settled = 0; // kiedy skończyło się ostatnie polecenie
  let newest = 0; // kiedy zadano pytanie, z którego jest `state`

  async function ask() {
    const asked = (clock += 1);
    const answer = await invoke("fans_state");
    if (asked < Math.max(settled, newest)) return;
    newest = asked;
    state = answer;
  }

  /** Zwraca, czy się udało. */
  async function send(command, args) {
    const asked = (clock += 1);
    let [answer, trouble] = [null, ""];
    try {
      answer = await invoke(command, args);
    } catch (reason) {
      trouble = String(reason);
    }
    const late = asked < settled;
    settled = clock += 1;
    say(trouble);
    if (answer && !late) state = answer;
    else await ask().catch(console.error);
    return !trouble;
  }

  async function order(part, command, args, about) {
    const place = document.activeElement;
    busy = { part, on: Boolean(args?.on), fan: args?.fan, about };
    show();
    await send(command, args);
    busy = null;
    show();
    // Zablokowany albo schowany przycisk gubi klawiaturę.
    if (part.box.contains(place) && document.activeElement === document.body) part.input.focus();
  }

  /* ---- odczyty ---- */

  const reading = () => {
    const box = el("div", "reading");
    box.append(el("small"), el("b"), el("span"));
    return box;
  };
  const write = (box, ...texts) => texts.forEach((text, i) => put(box.children[i], text));
  const [warm, spin, wish] = [reading(), reading(), reading()];
  const readings = el("div", "readings");
  readings.append(warm, spin, wish);

  /** Temperatura, której słucha wybrany wentylator: najwyższa z zaznaczonych. */
  function hottest() {
    const [fan] = chosen();
    if (!fan) return { name: "Karta graficzna", heat: gpu?.heat ?? null, about: gpu?.name };
    const heard = sources().filter(({ id }) => fan.sensors.includes(id));
    const top = heard.filter(({ heat }) => heat !== null).sort((a, b) => b.heat - a.heat)[0] ?? heard[0];
    const place = (id) => id.slice(0, id.lastIndexOf("/"));
    if (plugged()) return { name: top?.name ?? "Temperatura", heat: top?.heat ?? null, about: heard.length > 1 ? "najwyższa z wybranych" : "według niej działa krzywa" };
    const about = heard.length > 1 ? "najwyższa z wybranych" : top && place(top.id) === place(fan.id) ? fan.device : "według niej działa krzywa";
    // Wyłączone sterowanie może nie mierzyć. Wtedy tę samą kartę zna też Windows.
    const spare = !state.on && gpu?.name === fan.device ? gpu.heat : null;
    return { name: top?.name ?? "Temperatura", heat: top?.heat ?? spare, about };
  }

  function showReadings() {
    const [some, { name, heat, about }] = [chosen(), hottest()];
    write(warm, name, heat === null ? "–" : `${heat}°C`, heat === null ? "nie podaje temperatury" : about);

    const many = some.length > 1;
    const socket = plugged();
    const quick = [...some].sort((a, b) => (b.rpm ?? b.speed ?? 0) - (a.rpm ?? a.speed ?? 0))[0];
    const [rpm, speed] = quick ? [quick.rpm, quick.speed] : [gpu?.fan ?? null, null];
    const title = socket ? socket.name : many ? "Wentylatory karty" : quick ? `${quick.name} karty` : "Wentylator karty";
    const more = many ? " · najszybszy" : speed === null ? "" : ` · ${speed}%`;
    if (socket && rpm === 0) write(spin, title, speed === null ? "–" : `${speed}%`, "bez sygnału obrotów"); // to nie znaczy, że stoi
    else if (rpm === null && speed === null) write(spin, title, "–", "nie podaje obrotów");
    else if (!(rpm ?? speed)) write(spin, title, many ? "Stoją" : "Stoi", "0 obrotów na minutę");
    else if (rpm === null) write(spin, title, `${speed}%`, `obrotów${many ? more : ""}`);
    else write(spin, title, rpm.toLocaleString("pl"), `obrotów na minutę${more}`);

    wish.hidden = !some.length;
    now.toggleAttribute("hidden", !some.length || heat === null);
    if (!some.length) return;
    const at = heat === null ? null : speedAt(curve(), heat);
    const runs = socket ? socket.on : state.on;
    const kept = runs && !some.some(({ id }) => edits.has(id)); // krzywa jest już ta, według której liczy Rust
    const asks = (kept ? some[0].wish : null) ?? at;
    const driven = (kept && ["full", "other"].find((how) => some.some((fan) => fan.driven === how))) || (kept && some[0].driven);
    const rest = driven ? driven === "auto" : rests(some[0]) && at !== null && at < some[0].min;
    const why = socket && spins(socket) ? "teraz rozkręcony na próbę"
      : socket && !socket.on ? `teraz steruje ${socket.manual === true ? stranger() : "BIOS"}`
      : { full: "teraz pełne obroty, dla bezpieczeństwa", other: `teraz steruje ${socket ? stranger() : "inny program"}` }[driven];
    write(wish, "Według krzywej", asks === null ? "–" : `${asks}%`, why ?? (rest ? "karta decyduje sama" : heat === null ? "" : `obrotów przy ${heat}°C`));
    if (heat === null) return;
    const across = x(clamp(heat, COOL, HOT));
    now.querySelector("path").setAttribute("d", `M${across} ${TOP}V${BOTTOM}`);
    now.querySelector("circle").setAttribute("cx", across);
    now.querySelector("circle").setAttribute("cy", y(at));
  }

  /* ---- włączanie ---- */

  const card = control("Karta graficzna", '<rect x="2.5" y="5" width="15" height="9.5" rx="2"/><circle cx="7" cy="9.75" r="2.2"/><circle cx="13" cy="9.75" r="2.2"/><path d="M5.5 14.5v2M9 14.5v2"/>');
  const board = control("Płyta główna i procesor", '<rect x="5" y="5" width="10" height="10" rx="2"/><rect x="8" y="8" width="4" height="4" rx=".8"/><path d="M8 5V2.8M12 5V2.8M8 17.2V15M12 17.2V15M5 8H2.8M5 12H2.8M17.2 8H15M17.2 12H15"/>');
  const controls = el("div", "controls");
  controls.append(card.box, board.box);

  const flip = (on) => order(card, "fans_switch", { on }, !on ? "Oddaję wentylatory karcie…" : state.installed && !state.outdated ? "Włączam…" : "Czekam na zgodę administratora w oknie Windows…");
  card.input.addEventListener("change", () => flip(card.input.checked));
  const renew = el("button", "quiet", { textContent: "Odśwież", hidden: true });
  renew.addEventListener("click", () => flip(true));

  let sure = 0; // kiedy padło pytanie „Na pewno?”
  const doubt = (on) => {
    sure = on ? performance.now() : 0;
    showControl();
  };
  const remove = el("button", "quiet", { hidden: true, title: "Odinstalowuje z Windows część Dockyarda, która czyta temperatury i steruje wentylatorami" });
  remove.addEventListener("click", () => {
    if (!sure) return doubt(true);
    if (performance.now() - sure < READ) return;
    sure = 0;
    order(card, "fans_remove", undefined, "Usuwam pomocnika. Windows zapyta o zgodę administratora…");
  });
  for (const away of ["blur", "pointerleave"]) remove.addEventListener(away, () => sure && doubt(false));
  card.input.before(renew, remove);

  const watch = (on) => order(board, "fans_machine", { on }, !on ? "Zamykam odczyt…" : state.installed && !state.outdated ? "Włączam…" : "Czekam na zgodę administratora w oknie Windows…");
  board.input.addEventListener("change", () => watch(board.input.checked));
  const again = el("button", "quiet", { textContent: "Odśwież", hidden: true });
  again.addEventListener("click", () => watch(true));
  const driver = el("button", "quiet", { textContent: "Pobierz PawnIO", title: "Otwiera pawnio.eu w przeglądarce", hidden: true });
  driver.addEventListener("click", () => invoke("github_open", { url: "https://pawnio.eu/" }).catch((reason) => say(String(reason))));
  board.input.before(again, driver);
  const games = el("p", "about", { textContent: "Odczyt płyty i procesora korzysta ze sterownika PawnIO. Niektóre gry z ochroną przed oszustami, np. Battlefield 6, mogą się przez to wyłączać. Na czas znanych gier Dockyard się odłącza, a przełącznik wyłączysz w każdej chwili." });

  /** Kto trzyma gniazdo, którego nie bierzemy. Z nazwy znamy tylko kilka programów. */
  const stranger = () => state?.machine?.rival ?? "inny program";
  const isForeign = ({ on, driven, manual }) => driven === "other" || (!on && !driven && manual === true);

  function boardStatus({ on, status, trouble, game, missing }) {
    if (busy?.part === board) return busy.about;
    if (!on) return trouble ?? missing ?? `Temperatury, obroty i sterowanie gniazdami płyty${state.installed ? "" : ". Przy włączeniu Windows zapyta o zgodę administratora"}`;
    if (game) return trouble ?? `Odłączone na czas gry: ${game}. Gniazdami steruje BIOS`;
    if (trouble) return trouble;
    if (state.outdated) return "Pomocnik jest ze starszej wersji Dockyarda";
    if (status !== "works") return "Uruchamiam odczyt…";
    const ours = sockets().filter((socket) => socket.on && !isForeign(socket)).map(({ name }) => name);
    if (!ours.length) return sockets().some(isForeign) ? `Działa. Częścią gniazd steruje ${stranger()}` : "Działa. Gniazdami steruje BIOS";
    return `Działa. Dockyard steruje${ours.length > 2 ? ` ${ours.length} gniazdami` : `: ${ours.join(", ")}`}`;
  }

  const spots = el("div", "spots");
  const inside = el("h2", "", { textContent: "Płyta główna i procesor" });

  function showBoard() {
    const machine = state?.machine;
    const on = busy?.part === board ? busy.on : Boolean(machine?.on);
    board.input.checked = on;
    board.input.disabled = Boolean(busy || !machine || (machine.missing && !on));
    board.box.classList.toggle("off", !on);
    board.box.classList.toggle("bad", Boolean(!busy && machine?.on && !machine.game && machine.trouble));
    again.hidden = Boolean(busy || !state?.outdated || !on || !renew.hidden); // jeden wystarczy dla obu
    driver.hidden = Boolean(busy || !machine?.missing);
    put(board.about, machine ? boardStatus(machine) : lost ? "Nie udało się sprawdzić" : "Sprawdzam…");
    games.hidden = !machine || on;

    // Gniazdo, którym umiemy sterować, pokazujemy zawsze: bez sygnału obrotów wentylator też może tam być.
    const spins = machine?.fans.filter(({ can, rpm }) => can || rpm !== 0) ?? [];
    const list = [
      ...(machine?.sensors ?? []).map(({ name, heat }) => [name, heat === null ? "–" : `${heat}°C`, ""]),
      ...spins.map(({ name, rpm, speed }) => [name, rpm === 0 ? "" : (rpm?.toLocaleString("pl") ?? "–"), [rpm === 0 ? "bez sygnału" : rpm !== null && "obr./min", speed !== null && `${speed}%`].filter(Boolean).join(" · ")]),
    ];
    for (const node of [inside, spots]) node.hidden = !list.length;
    if (spots.childElementCount !== list.length) {
      spots.replaceChildren(...list.map(() => {
        const box = el("div", "spot");
        box.append(el("span"), el("b"), el("small"));
        return box;
      }));
    }
    list.forEach((texts, i) => write(spots.children[i], ...texts));
  }

  /* ---- gniazdo płyty ---- */

  const plug = control("Steruje Dockyard", '<circle cx="10" cy="10" r="1.6"/><path d="M10 8.4C9 5.6 10 3 12.2 3.2c2 .3 1.7 3.4-.9 5.6M11.6 10c2.800-1 5.4 0 5.2 2.2-.3 2-3.400 1.7-5.6-.9M10 11.600c1 2.800 0 5.400-2.200 5.200-2-.3-1.7-3.400.9-5.600M8.4 10c-2.800 1-5.400 0-5.200-2.2.3-2 3.400-1.7 5.600.9"/>');
  plug.box.classList.add("plug");
  plug.input.addEventListener("change", () => order(plug, "fans_socket", { fan: pick, on: plug.input.checked }, "Przełączam…"));
  const whirl = el("button", "quiet", { textContent: "Rozkręć na chwilę", title: "Pełne obroty przez 6 sekund, żeby usłyszeć, który to wentylator" });
  // Bez `disabled`, bo przycisk zgubiłby klawiaturę.
  whirl.addEventListener("click", () => whirl.ariaDisabled !== "true" && order(plug, "fans_spin", { fan: pick }, null));
  const pump = el("button", "quiet", { textContent: "To pompka", title: "Pompka nigdy nie zejdzie poniżej 60%" });
  pump.addEventListener("click", () => pump.ariaDisabled !== "true" && order(plug, "fans_pump", { fan: pick, on: pump.ariaPressed !== "true" }, null));
  plug.input.before(pump, whirl);
  const hint = el("p", "about");

  function showPlug() {
    const socket = plugged();
    plug.box.hidden = !socket;
    hint.hidden = !socket;
    if (!socket) return;
    const mine = busy?.part === plug && busy.fan === socket.id;
    const on = mine && busy.about ? busy.on : socket.on;
    plug.input.checked = on;
    plug.input.disabled = Boolean(busy);
    plug.box.classList.toggle("off", !on);
    const foreign = isForeign({ ...socket, on });
    const { rival } = state.machine;
    put(plug.box.querySelector("b"), foreign ? `Steruje ${stranger()}` : on ? "Steruje Dockyard" : "Steruje BIOS");
    pump.hidden = socket.pump && !socket.marked; // tu wiadomo to z opisu płyty
    pump.ariaPressed = String(Boolean(socket.marked));
    pump.ariaDisabled = String(Boolean(busy));
    whirl.ariaDisabled = String(Boolean(busy || socket.spinning));
    put(whirl, socket.spinning ? "Rozkręcam…" : "Rozkręć na chwilę");
    const now = { full: "Teraz pełne obroty, dla bezpieczeństwa", other: rival ? `Zamknij ${rival}, a Dockyard przejmie gniazdo` : "Coś innego zmienia te obroty, więc Dockyard ustępuje", curve: "Obroty idą według krzywej niżej" }[socket.driven];
    const wait = state.machine.trouble ?? "Przejmuję gniazdo…";
    put(plug.about, (mine && busy.about) || (spins(socket) ? "Pełne obroty przez chwilę. Posłuchaj, który to" : on || socket.spinning ? (now ?? wait) : "Krzywa niżej zadziała po włączeniu"));
    const least = "Pompka nigdy nie zejdzie poniżej 60%.";
    const silent = "Płyta nie dostaje stąd sygnału obrotów. Wentylator może tu być, np. na rozdzielaczu, a sterować nim i tak można.";
    const care = socket.pump ? least : "Jeśli jest tu pompka, zaznacz „To pompka”.";
    put(hint, `${socket.rpm === 0 ? `${silent} ` : ""}${care}`);
  }

  function status() {
    if (busy?.part === card) return busy.about;
    if (!state) return lost ? "Nie udało się sprawdzić karty" : "Sprawdzam kartę…";
    if (sure) return "Kliknij jeszcze raz, żeby usunąć pomocnika";
    // Bez wentylatorów karty i gniazd powód jest niżej.
    if (state.support) return state.fans.length || sockets().length ? state.support : "Tą kartą nie da się sterować";
    if (state.trouble) return state.trouble;
    if (!state.on) return state.installed ? "Karta steruje sobą sama" : "Karta steruje sobą sama. Przy włączeniu Windows zapyta o zgodę administratora";
    if (state.outdated) return "Pomocnik jest ze starszej wersji Dockyarda";
    if (state.status === "trouble") return "Sterowanie nie działa";
    if (state.status !== "works") return "Uruchamiam sterowanie…";
    const how = (driven) => state.fans.some((fan) => fan.driven === driven);
    if (how("full")) return "Pełne obroty: jest za gorąco albo zniknął odczyt";
    if (how("other")) return "Steruje inny program, więc Dockyard się nie wtrąca";
    if (how("auto") && !how("curve")) return "Działa. Jest chłodno, więc karta decyduje sama";
    return "Działa według krzywej";
  }

  function showControl() {
    const on = busy?.part === card ? busy.on : Boolean(state?.on);
    card.input.checked = on;
    card.input.disabled = Boolean(busy || !state || (state.support && !on)); // wyłączyć da się zawsze
    card.box.classList.toggle("off", !on);
    card.box.classList.toggle("bad", Boolean(!busy && state?.trouble && !state.support));
    renew.hidden = Boolean(busy || !state?.outdated || !on || state.support);
    remove.hidden = Boolean(busy || !state?.installed || on || state.machine?.on);
    put(remove, sure ? "Na pewno?" : "Usuń pomocnika");
    put(card.about, status());
    showBoard();
    showPlug();
  }

  /* ---- wykres ---- */

  const chart = el("div", "curve");
  const rows = [0, 25, 50, 75, 100].map((speed) => `<path class="grid" d="M${LEFT} ${y(speed)}H${RIGHT}"/><text x="${LEFT - 10}" y="${y(speed) + 4}" text-anchor="end">${speed}%</text>`);
  const columns = [20, 40, 60, 80, 100].map((at) => `<text x="${x(at)}" y="${BOTTOM + 22}" text-anchor="middle">${at}°</text>`);
  chart.innerHTML = `<svg viewBox="0 0 ${WIDTH} ${BOTTOM + 30}">
    <defs><linearGradient id="warmth" gradientUnits="userSpaceOnUse" x1="${LEFT}" x2="${RIGHT}" y1="0" y2="0"><stop class="cool" offset=".3"/><stop class="warm" offset=".68"/><stop class="hot" offset=".92"/></linearGradient></defs>
    <g class="low"><rect x="${LEFT}" width="${RIGHT - LEFT}"/><path/></g>${rows.join("")}${columns.join("")}<path class="area"/><path class="line"/>
    <text class="why" x="${RIGHT - 12}" y="${BOTTOM - 12}" text-anchor="end"></text>
    <g class="now" hidden><path/><circle r="4"/></g><g class="points"></g></svg>`;
  const svg = chart.firstElementChild;
  const [area, line, low, why, now, handles] = [".area", ".line", ".low", ".why", ".now", ".points"].map((name) => svg.querySelector(name));

  function showCurve() {
    const [points, border] = [curve(), Math.max(...chosen().map(({ min }) => min))];
    const path = `M${LEFT} ${y(points[0][1])}${points.map(([at, speed]) => `L${x(at)} ${y(speed)}`).join("")}H${RIGHT}`;
    line.setAttribute("d", path);
    area.setAttribute("d", `${path}V${BOTTOM}H${LEFT}Z`);
    low.firstElementChild.setAttribute("y", y(border));
    low.firstElementChild.setAttribute("height", BOTTOM - y(border));
    low.lastElementChild.setAttribute("d", `M${LEFT} ${y(border)}H${RIGHT}`);
    put(why, !border ? "" : floor() ? `Najmniej ${border}%` : "Karta decyduje sama");
    if (handles.childElementCount !== points.length) handles.replaceChildren(...points.map((_, i) => handle(i)));
    points.forEach(([at, speed], i) => {
      const node = handles.children[i];
      const auto = speed < border ? ", karta decyduje sama" : "";
      const looks = { transform: `translate(${x(at)} ${y(speed)})`, "aria-valuemin": floor(), "aria-valuemax": roof(), "aria-valuenow": speed, "aria-valuetext": `${at}°C: ${speed}% obrotów${auto}` };
      for (const [name, value] of Object.entries(looks)) node.setAttribute(name, value);
      const label = node.querySelector("text");
      put(label, `${at}° · ${speed}%`);
      label.setAttribute("y", speed > 88 ? 26 : -16); // u samej góry podpis schodzi pod punkt
      label.setAttribute("text-anchor", at > 92 ? "end" : at < 26 ? "start" : "middle");
    });
  }

  /* ---- zmiany krzywej i czujników ---- */

  let unsaved = false; // punkty na ekranie są nowsze niż wysłane
  let later = 0;

  function edit(change) {
    for (const { id } of chosen()) edits.set(id, { ...edits.get(id), ...change });
    show();
  }

  /** Dopóki nie ma odpowiedzi na ostatnią zmianę, na ekranie jest ona, a nie to, co mówi Rust. */
  async function keep(...rules) {
    clearTimeout(later);
    unsaved = false;
    const sent = chosen().map(({ id }) => [id, edits.get(id)]);
    for (const rule of rules) if (!(await send("fans_rule", rule))) break;
    for (const [id, change] of sent) if (edits.get(id) === change) edits.delete(id);
    show();
  }
  const save = () => chosen().length && keep({ fan: pick, points: curve(), sensors: null });

  function handle(index) {
    const node = document.createElementNS("http://www.w3.org/2000/svg", "g");
    node.innerHTML = '<circle class="grip" r="17"/><circle r="6"/><text></text>';
    for (const [name, value] of Object.entries({ tabindex: 0, role: "slider", "aria-label": `Punkt ${index + 1}` })) node.setAttribute(name, value);
    const shift = (points, heat, speed) => {
      unsaved = true;
      edit({ curve: move(points, index, heat, speed, floor(), roof()) });
    };

    node.addEventListener("pointerdown", (event) => {
      if (event.button) return;
      node.setPointerCapture(event.pointerId);
      clearTimeout(later);
      const held = pick; // gniazdo może zniknąć w trakcie ruchu, np. na czas gry
      const before = curve(); // liczymy od początku ruchu, więc podniesieni sąsiedzi wracają na miejsce
      const frame = svg.getBoundingClientRect();
      const scale = WIDTH / frame.width;
      const drag = ({ clientX, clientY }) => {
        if (pick !== held || !chosen().length) return;
        const at = COOL + (((clientX - frame.left) * scale - LEFT) / (RIGHT - LEFT)) * (HOT - COOL);
        shift(before, at, ((BOTTOM - (clientY - frame.top) * scale) / (BOTTOM - TOP)) * 100);
      };
      const drop = () => {
        node.classList.remove("held");
        node.removeEventListener("pointermove", drag);
        if (unsaved) save();
      };
      node.classList.add("held");
      node.addEventListener("pointermove", drag);
      node.addEventListener("lostpointercapture", drop, { once: true });
    });

    node.addEventListener("keydown", (event) => {
      const step = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] }[event.key];
      if (!step) return;
      event.preventDefault();
      const points = curve();
      shift(points, points[index][0] + step[0], points[index][1] + step[1]);
      clearTimeout(later);
      later = setTimeout(save, 400);
    });
    return node;
  }

  const ALL = "";
  const choose = (id) => {
    if (unsaved) save(); // to jeszcze zmiana poprzedniego wentylatora
    pick = id === ALL ? null : id;
    show();
  };
  /** Wiersz wyboru z podpisem, do czego należą te wentylatory. */
  const group = (name) => {
    const [row, list] = [el("div", "pick"), chips(name, choose)];
    row.append(el("small", "", { textContent: name }), list.box);
    return { ...list, row };
  };
  const [ofCard, ofBoard] = [group("Karta graficzna"), group("Płyta główna")];
  const picks = el("div", "picks");
  picks.append(ofCard.row, ofBoard.row);
  const ears = chips("Temperatura, której słucha wentylator", (id) => {
    const heard = chosen()[0].sensors;
    const sensors = sources().map((sensor) => sensor.id).filter((one) => heard.includes(one) !== (one === id));
    if (!sensors.length) return; // jakiejś musi słuchać
    edit({ sensors });
    const some = chosen();
    // Czujniki wysyła się razem z krzywą, więc wentylatory z różnymi krzywymi dostają je osobno, każdy ze swoją.
    if (some.every((fan) => same(fan.curve, some[0].curve))) keep({ fan: pick, points: some[0].curve, sensors });
    else keep(...some.map((fan) => ({ fan: fan.id, points: fan.curve, sensors })));
  });

  const reset = el("button", "quiet", { textContent: "Przywróć zwykłą" });
  reset.addEventListener("click", () => {
    edit({}); // odpowiedź na wcześniejszy zapis już tej zmiany nie zdejmie
    keep({ fan: pick, points: null, sensors: null });
  });
  const title = el("div", "title");
  title.append(el("h2", "", { textContent: "Krzywa wentylatora" }), reset);
  const heard = el("div", "heard");
  heard.append(el("span", "", { textContent: "Słucha temperatury" }), ears.box, el("small", "", { textContent: "Liczy się najwyższa z zaznaczonych" }));
  const about = el("p", "about", { textContent: "Po wyłączeniu, zamknięciu albo awarii Dockyarda karta wraca do swoich ustawień." });
  const none = el("p", "none");

  /* ---- całość ---- */

  function show() {
    const [list, plugs] = [fans(), sockets()];
    if (![...list, ...plugs].some(({ id }) => id === pick) && !(pick === null && list.length > 1)) {
      // Wybrany wentylator zniknął. Niezapisanej zmiany nie wolno przenieść na inny.
      if (unsaved) {
        unsaved = false;
        clearTimeout(later);
        edits.delete(pick);
      }
      if (list.length) pick = list.length > 1 && list.every((fan) => same(fan.curve, list[0].curve)) ? null : list[0].id;
      else pick = plugs[0]?.id;
    }
    const some = chosen();
    for (const node of [title, chart, about]) node.hidden = !some.length;
    none.hidden = !state || some.length > 0;
    put(none, state?.support ?? "Nie znaleziono wentylatora, którym można sterować");
    heard.hidden = !some.length || sources().length < 2;
    picks.hidden = list.length + plugs.length < 2;
    ofCard.row.hidden = !list.length;
    ofBoard.row.hidden = !plugs.length;
    showControl();
    showReadings();
    chart.classList.toggle("idle", Boolean(plugged() && !plug.input.checked));
    put(about, `Po wyłączeniu, zamknięciu albo awarii Dockyarda ${plugged() ? "gniazda płyty wracają do ustawień z BIOS-u" : "karta wraca do swoich ustawień"}.`);
    if (!some.length) return;
    showCurve();
    const all = list.length > 1 ? [{ id: ALL, name: "Wszystkie" }] : [];
    ofCard.fill([...all, ...list.map(({ id, name, device }) => ({ id, name, title: device }))], (id) => id === (pick ?? ALL));
    ofBoard.fill(plugs.map(({ id, name }) => ({ id, name })), (id) => id === pick);
    const now = some[0].sensors;
    ears.fill(sources().map(({ id, name }) => ({ id, name })), (id) => now.includes(id));
    for (const button of ears.box.children) button.ariaDisabled = String(now.length < 2 && button.ariaPressed === "true");
  }

  let turn = 0; // numer włączenia; spóźniona odpowiedź z poprzedniego nic już nie zmienia
  /** Pyta w kółko. Karta z Windows i wentylatory mają osobne kółka, żeby jedno nie czekało na drugie. */
  async function measure(mine, read) {
    if (mine !== turn) return;
    try {
      await read();
    } catch (reason) {
      console.error(reason);
    }
    if (mine !== turn) return;
    show();
    setTimeout(measure, EVERY, mine, read);
  }

  const part = (...nodes) => {
    const box = el("div", "part");
    box.append(...nodes);
    return box;
  };

  show();
  return {
    // Dwie części: w szerokim oknie stoją obok siebie.
    nodes: [part(readings, el("h2", "", { textContent: "Sterowanie i odczyt" }), controls, games, inside, spots), part(title, picks, plug.box, hint, chart, heard, none, about)],
    /** Mierzy tylko wtedy, gdy ktoś na to patrzy. */
    start() {
      turn += 1;
      measure(turn, async () => ({ gpu } = await invoke("load_state")));
      measure(turn, () => ask().then(() => (lost = false), (reason) => {
        lost = true;
        throw reason;
      }));
    },
    flush: () => unsaved && save(),
    stop() {
      if (unsaved) save();
      sure = 0;
      turn += 1;
    },
  };
}
