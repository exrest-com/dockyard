/** Dział „Wentylatory”: rozmowa z Rustem, niezapisane zmiany krzywych i przechodzenie między widokiem ogólnym a stroną wentylatora.
 *  Samym sprzętem steruje Rust. Co pokazują strony, jest w heat-overview.js i heat-fan.js, a co znaczą dane, w heat-common.js. */
import { el, invoke } from "./common.js";
import { createFan } from "./heat-fan.js";
import { createOverview, sameRules } from "./heat-overview.js";
import { same } from "./heat-common.js";
import { t } from "./words.js";

const EVERY = 2000; // ms między odczytami
const STALE = 8000; // ms; starszy odczyt nie mówi już, co jest teraz
const TAKES = 6000; // ms; tyle po wyłączeniu karta może jeszcze stać w trybie ręcznym po nas
const calm = matchMedia("(prefers-reduced-motion: reduce)");

/** `say` pokazuje kłopot u góry strony. */
export function createHeat(say) {
  let state = null; // ostatnia odpowiedź o wentylatorach
  let heardAt = -Infinity; // kiedy przyszła
  let load = null; // karta i procesor według Windows, także karta, którą nie umiemy sterować
  let loadedAt = -Infinity;
  let begun = 0; // od kiedy ktoś na to patrzy
  let failed = false; // nie udało się zapytać o wentylatory
  let left = -Infinity; // kiedy wyłączono sterowanie kartą
  let busy = null; // polecenie, na które czekamy: `{ what, on, fan, about }`
  let opened = false; // czy otwarta jest strona wentylatora
  let pick = null; // którego; null to wszystkie na karcie
  const edits = new Map(); // wentylator → zmiana, której Rust jeszcze nie potwierdził
  const spun = new Set(); // gniazda, z których przyszedł już sygnał obrotów
  const saved = new Map(); // wentylator → kiedy zapisano mu krzywą

  /** Wszystko, co wiadomo teraz. Odczyt, który się zestarzał, traci liczby, a nie udaje obecnego. */
  function snapshot() {
    const time = performance.now();
    const old = failed || time - heardAt > STALE;
    const blank = (sensors) => (old ? sensors.map((sensor) => ({ ...sensor, heat: null })) : sensors);
    const look = (kind, runs, plug) => (fan) => {
      // Zaraz po zapisie usługa może jeszcze liczyć według poprzedniej krzywej.
      const known = asked - (saved.get(fan.id) ?? -Infinity) > 300;
      return {
        ...fan, kind, plug, runs, edited: edits.has(fan.id), wish: known ? fan.wish : null,
        silent: plug && fan.rpm === 0 && !spun.has(fan.id), quieted: plug && fan.rpm === 0 && spun.has(fan.id),
        ...(old && { speed: null, rpm: null, wish: null }), ...edits.get(fan.id),
      };
    };
    const machine = state?.machine;
    const reads = machine?.on && !machine.game;
    const known = (state?.fans ?? []).map(look(state?.support ? "gauge" : "card", state?.on, false)); // kartą bez sterowania nie ma czego otwierać
    const fans = known.filter(({ kind }) => kind === "card");
    const plugs = reads ? machine.fans.map((fan) => look(fan.can ? "socket" : "gauge", fan.on, true)(fan)).filter((fan) => fan.kind === "socket" || fan.rpm !== 0 || fan.quieted) : [];
    const fine = time - loadedAt <= STALE;
    const gpu = fine ? (load?.gpu ?? null) : null;
    // Karta, której wentylatora nie znamy bliżej, ale Windows podaje jego obroty.
    const spare = !known.length && gpu && gpu.fan !== null ? [{ id: "windows/gpu", kind: "gauge", plug: false, name: t("Wentylator karty", "Card fan"), rpm: gpu.fan, speed: null }] : [];
    return {
      known: Boolean(state), old, lost: failed || time - Math.max(heardAt, begun) > STALE, leaving: time - left < TAKES, busy,
      on: Boolean(state?.on), status: state?.status, trouble: state?.trouble ?? null, support: state?.support ?? null, installed: Boolean(state?.installed), outdated: Boolean(state?.outdated),
      sensors: blank(state?.sensors ?? []), machine: machine ? { ...machine, sensors: reads ? blank(machine.sensors) : [] } : null,
      fans, sockets: plugs.filter(({ kind }) => kind === "socket"), plugs, cards: known.length ? known : spare,
      gpu, loaded: fine, cpu: fine && !machine?.on ? (load?.cpu_heat ?? null) : null,
    };
  }

  const pickFrom = (now) => {
    const socket = now.sockets.filter(({ id }) => id === pick);
    return socket.length ? socket : now.fans.filter(({ id }) => pick === null || id === pick);
  };
  const chosen = () => (opened ? pickFrom(snapshot()) : []);

  /* ---- rozmowa z Rustem ---- */

  // Odpowiedzi przychodzą w dowolnej kolejności. Zapytanie wysłane, zanim skończyło się jakieś polecenie, może go nie znać.
  let clock = 0;
  let settled = 0; // kiedy skończyło się ostatnie polecenie
  let newest = 0; // kiedy zadano pytanie, z którego jest `state`
  let asked = -Infinity; // to samo w milisekundach
  let aging = 0;

  function take(answer, when) {
    if (state?.on && !answer.on) left = performance.now();
    if (state?.machine?.on && !answer.machine?.on && load) load.cpu_heat = null; // ta temperatura mogła być jeszcze z naszego odczytu
    for (const { id, rpm } of answer.machine?.fans ?? []) if (rpm > 0) spun.add(id);
    [state, heardAt, asked, failed] = [answer, performance.now(), when, false];
    age();
  }
  /** Gdy następna odpowiedź się spóźnia, liczby trzeba zdjąć z ekranu także bez niej. */
  function age() {
    clearTimeout(aging);
    aging = setTimeout(show, STALE + 50);
  }

  async function ask() {
    const [mine, when] = [(clock += 1), performance.now()];
    const answer = await invoke("fans_state");
    if (mine < Math.max(settled, newest)) return;
    newest = mine;
    take(answer, when);
  }

  /** Zwraca, czy się udało. */
  async function send(command, args) {
    const [mine, when] = [(clock += 1), performance.now()];
    let [answer, trouble] = [null, ""];
    try {
      answer = await invoke(command, args);
    } catch (reason) {
      trouble = String(reason);
    }
    const late = mine < settled;
    settled = clock += 1;
    say(trouble);
    if (answer && !late) take(answer, when);
    else await ask().catch(console.error);
    return !trouble;
  }

  /** Polecenie, które blokuje przełączniki. `from` to karta z przełącznikiem, z której wyszło. */
  async function order(what, from, command, args, about) {
    const place = document.activeElement;
    busy = { what, on: Boolean(args?.on), fan: args?.fan, about };
    show();
    await send(command, args);
    busy = null;
    show();
    // Zablokowany albo schowany przycisk gubi klawiaturę.
    if (from.box.contains(place) && document.activeElement === document.body) from.input.focus();
  }

  /* ---- zmiany krzywej i czujników ---- */

  let unsaved = null; // wentylatory, których punkty na ekranie są nowsze niż wysłane
  let later = 0;

  function edit(change) {
    for (const { id } of chosen()) edits.set(id, { ...edits.get(id), ...change });
    if (change.curve) unsaved = chosen().map(({ id }) => id);
    show();
  }

  /** Dopóki nie ma odpowiedzi na ostatnią zmianę, na ekranie jest ona, a nie to, co mówi Rust. */
  async function keep(...rules) {
    clearTimeout(later);
    unsaved = null;
    const sent = chosen().map(({ id }) => [id, edits.get(id)]);
    for (const rule of rules) if (!(await send("fans_rule", rule))) break;
    for (const [id, change] of sent) {
      saved.set(id, performance.now());
      if (edits.get(id) === change) edits.delete(id);
    }
    show();
  }
  const save = () => {
    const some = chosen();
    if (some.length) keep({ fan: pick, points: page.points(), sensors: null });
  };
  const flush = () => {
    page.settle();
    if (unsaved) save();
  };

  const model = {
    chosen,
    edit,
    flush: () => unsaved && save(),
    hold: () => clearTimeout(later),
    soon() {
      clearTimeout(later);
      later = setTimeout(save, 400);
    },
    /** Czujniki wysyła się razem z krzywą, więc wentylatory z różnymi krzywymi dostają je osobno, każdy ze swoją. */
    listen(sensors) {
      edit({ sensors });
      const some = chosen();
      if (some.every((fan) => same(fan.curve, some[0].curve))) keep({ fan: pick, points: some[0].curve, sensors });
      else keep(...some.map((fan) => ({ fan: fan.id, points: fan.curve, sensors })));
    },
    reset() {
      edit({}); // odpowiedź na wcześniejszy zapis już tej zmiany nie zdejmie
      keep({ fan: pick, points: null, sensors: null });
    },
    choose(id) {
      flush(); // to jeszcze zmiana poprzedniego wentylatora
      pick = id;
      show();
    },
  };

  /* ---- widok ogólny i strona wentylatora ---- */

  const overview = createOverview({ order, say, open });
  const page = createFan({ model, overview, order, back, step });
  const box = el("div", "heat");
  box.append(overview.box, page.box);
  let from = null; // kafelek, z którego ktoś wszedł
  let scrolled = 0;

  /** Wentylatory karty z tą samą krzywą otwierają się razem. */
  const whole = (now) => now.fans.length > 1 && sameRules(now.fans);
  const shared = (id, now) => (whole(now) && now.fans.some((fan) => fan.id === id) ? null : id);
  /** Strony po kolei, tak jak kafelki. */
  const stops = (now) => [
    ...(whole(now) ? [{ id: null, name: t("Wentylatory karty", "Card fans") }] : now.fans.map(({ id, name }) => ({ id, name: t(`${name} karty`, `${name} on the card`) }))),
    ...now.sockets.filter(({ silent }) => !silent), ...now.sockets.filter(({ silent }) => silent),
  ];
  /** Na którym przystanku stoimy. Jeden wentylator ze wspólnej strony karty to wciąż ten sam przystanek. */
  const spot = (list, now) => Math.max(0, list.findIndex(({ id }) => id === (shared(pick, now) ?? (whole(now) ? null : now.fans[0]?.id))));

  function turnTo(inside, way) {
    opened = inside;
    show();
    const scroller = box.closest("#page");
    if (scroller) {
      if (inside) scrolled = scroller.scrollTop;
      scroller.scrollTop = inside ? 0 : scrolled;
    }
    const view = inside ? page.box : overview.box;
    if (way && !calm.matches) view.animate([{ opacity: 0, transform: `translateX(${way * 22}px)` }, { opacity: 1, transform: "none" }], { duration: 240, easing: "cubic-bezier(.22, 1, .36, 1)" });
  }
  function open(id) {
    from = id;
    pick = shared(id, snapshot());
    turnTo(true, 1);
    page.focus();
  }
  function back() {
    if (!opened) return;
    flush();
    turnTo(false, -1);
    overview.focus(from);
  }
  function step(by) {
    flush();
    const now = snapshot();
    const list = stops(now);
    const { id } = list[(spot(list, now) + by + list.length) % list.length];
    pick = id;
    from = id ?? now.fans[0].id;
    show();
    if (!calm.matches) page.box.animate([{ opacity: 0, transform: `translateX(${by * 22}px)` }, { opacity: 1, transform: "none" }], { duration: 220, easing: "cubic-bezier(.22, 1, .36, 1)" });
  }

  // Escape i „wstecz” na myszy cofają o jeden krok. Łapiemy je wcześniej niż Centrum, bo tam Escape zamyka całe okienko.
  const here = () => opened && box.isConnected;
  addEventListener("keydown", (event) => {
    if (event.key !== "Escape" || !here()) return;
    event.stopImmediatePropagation();
    if (!page.undo()) back();
  }, { capture: true });
  addEventListener("mouseup", (event) => {
    if (event.button !== 3 || !here()) return;
    event.preventDefault();
    back();
  });
  // Menu z boku prowadzi zawsze do widoku ogólnego, także z tego samego działu.
  addEventListener("click", ({ target }) => {
    if (!opened || !target.closest?.("#sections")) return;
    flush();
    scrolled = 0;
    turnTo(false, 0);
  }, { capture: true });

  function show() {
    const now = snapshot();
    if (opened && pick === null && now.fans.length === 1) pick = now.fans[0].id;
    const some = opened ? pickFrom(now) : [];
    if (unsaved && !some.length) {
      // Wentylator zniknął. Niezapisanej zmiany nie wolno przenieść na inny.
      for (const id of unsaved) edits.delete(id);
      unsaved = null;
      clearTimeout(later);
    }
    overview.box.hidden = opened;
    page.box.hidden = !opened;
    overview.show(now);
    if (!opened) return;
    const list = stops(now);
    const place = spot(list, now);
    page.show(now, some, pick, list.length > 1 && [-1, 1].map((by) => list[(place + by + list.length) % list.length].name));
  }

  /* ---- odczyty ---- */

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

  show();
  return {
    nodes: [box],
    /** Mierzy tylko wtedy, gdy ktoś na to patrzy. */
    start() {
      turn += 1;
      [begun, failed] = [performance.now(), false];
      show(); // to, co widać, mogło się zestarzeć, gdy nikt nie patrzył
      age();
      measure(turn, async () => {
        const answer = await invoke("load_state").catch((reason) => console.error(reason));
        [load, loadedAt] = [answer ?? null, performance.now()];
      });
      measure(turn, () => ask().catch((reason) => {
        failed = true;
        throw reason;
      }));
    },
    flush,
    stop() {
      flush();
      overview.stop();
      turn += 1;
      clearTimeout(aging);
    },
  };
}
