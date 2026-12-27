/** Głośność i jasność: suwak, kółko myszy i głośnik, wspólne dla paska, Centrum sterowania i okienka muzyki. */

/** Kształty głośnika. Fale i krzyżyk pokazuje `data-level` (player.css). */
export const SPEAKER = '<path d="M3 8v4h2.8L9.5 15V5L5.8 8Z"/><path class="low" d="M12.2 7.8a3.2 3.2 0 0 1 0 4.4"/><path class="high" d="M14.5 5.6a6.2 6.2 0 0 1 0 8.8"/><path class="mute" d="m12.6 8 4 4m0-4-4 4"/>';
export const waves = ({ level, muted }) => (muted || level === 0 ? "mute" : level < 50 ? "low" : "high");

/** Liczy pełne procenty z ruchów kółka. Resztę dolicza do następnego ruchu. */
export function notches() {
  let rest = 0;
  return (event) => {
    rest += event.wheelDeltaY / 60; // ząbek myszy to zawsze 120, czyli 2%; gładzik daje drobniejsze ruchy
    const by = Math.trunc(rest);
    rest -= by;
    return by;
  };
}

const LINGER = 1200; // tyle po ostatnim ruchu widać głośność zamiast zwykłej treści

/** Kółko nad `box` wysyła zmianę przez `send(o ile)`. Na ten czas `box` ma klasę `turning`, a `changed` dowiaduje się o obu końcach.
 *  Oddaje funkcję, która porzuca ruchy jeszcze niewysłane. */
export function onWheel(box, send, changed = () => {}) {
  let turn = 0; // ruch, który jeszcze nie poszedł
  let sending = false;
  /** W drodze jest najwyżej jedno polecenie, a ruchy z tego czasu idą razem jako następne. */
  const sendTurn = async () => {
    if (sending) return;
    sending = true;
    while (turn) {
      const by = Math.max(-100, Math.min(100, turn));
      turn = 0;
      await send(by).catch((reason) => console.error(reason));
    }
    sending = false;
  };
  const count = notches();
  let timer = 0;
  const settle = () => {
    clearTimeout(timer);
    box.classList.remove("turning");
    changed();
  };
  box.addEventListener("pointerdown", settle); // kto klika, chce już przycisków, a nie głośności
  box.addEventListener("wheel", (event) => {
    event.preventDefault();
    const by = count(event);
    if (!by) return;
    turn += by;
    box.classList.add("turning");
    clearTimeout(timer);
    timer = setTimeout(settle, LINGER);
    changed();
    sendTurn();
  }, { passive: false });
  return () => (turn = 0);
}

const ENDS = ["pointerup", "pointercancel", "lostpointercapture", "change", "blur", "popup-close"];
/** Ręka na suwaku, choćby stała w miejscu: `taken()` i `released()`. Puścić można go daleko od suwaka, poza oknem
 *  albo po schowaniu okienka, dlatego końca pilnuje całe okno. Inne przyciski niż lewy suwaka nie ruszają. */
export function onGrip(range, taken, released) {
  const end = () => {
    for (const name of ENDS) removeEventListener(name, end, true);
    released();
  };
  range.addEventListener("pointerdown", ({ button }) => {
    if (button) return;
    for (const name of ENDS) addEventListener(name, end, true);
    taken();
  });
}

const QUIET = 400; // tyle po ruchu ręki nie słuchamy wartości, które właśnie do nas wracają

/** Zachowanie suwaka od 0 do 100. `show({ level, muted })` ustawia go z zewnątrz, `send(level)` wysyła ruch,
 *  a `draw(level, muted)` rysuje to, co ma być widać. Ruch suwaka zdejmuje wyciszenie, chyba że `held`.
 *  `mute()` przełącza to, co widać, i wysyła przez `silence(muted)`, w tej samej kolejce co suwak.
 *  `replace(state)` jest dla głośności kogoś innego: niewysłane ruchy przepadają, a ręka zaczyna od nowa. */
export function slides(range, { draw, send, silence, held = false }) {
  let muted = false;
  const paint = () => draw(range.valueAsNumber, muted);

  // W drodze jest najwyżej jedno polecenie; kolejne ruchy czekają, a liczy się ostatni z nich.
  let wanted = null;
  let hush = null; // kliknięte po ostatnim ruchu suwaka
  let busy = false;
  async function push() {
    if (busy) return;
    busy = true;
    while (wanted !== null || hush !== null) {
      const [work, value] = wanted !== null ? [send, wanted] : [silence, hush];
      if (work === send) wanted = null;
      else hush = null;
      try {
        await work(value);
      } catch (reason) {
        console.error(reason); // błąd nie może zatrzymać następnych ruchów
      }
    }
    busy = false;
    moved = performance.now(); // potwierdzenie tej zmiany może być jeszcze w drodze
  }

  let gripped = false;
  let foreign = false; // ręka trzyma suwak jeszcze po poprzednim właścicielu
  onGrip(range, () => (gripped = true), () => (gripped = foreign = false));

  let moved = -QUIET;
  let latest = null;
  let timer = 0;
  function show(state) {
    latest = state;
    clearTimeout(timer);
    const wait = busy || gripped ? QUIET : moved + QUIET - performance.now();
    if (wait > 0) return void (timer = setTimeout(() => show(latest), wait));
    put(state);
  }
  function put(state) {
    muted = Boolean(state.muted);
    range.value = state.level;
    paint();
  }
  function replace(state) {
    clearTimeout(timer);
    wanted = hush = null;
    foreign ||= gripped;
    gripped = false;
    moved = -QUIET;
    latest = state;
    if (state) put(state);
  }
  function mute() {
    moved = performance.now();
    muted = !muted;
    paint();
    hush = muted;
    push();
  }

  range.addEventListener("input", () => {
    if (foreign) return void (latest && put(latest));
    moved = performance.now();
    muted = muted && (held || range.valueAsNumber === 0);
    paint();
    wanted = range.valueAsNumber;
    hush = null; // głośność i tak zdejmuje wyciszenie
    push();
  });
  return { show, replace, mute };
}
