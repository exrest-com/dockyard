/**
 * Wspólny rytm wszystkiego, co na pasku rusza się przez cały dzień. Sam z siebie ruch rysowałby się z każdym
 * odświeżeniem ekranu, czyli nawet 280 razy na sekundę, a każda część osobno. Tu zmieniają się w tych samych klatkach.
 */
const FRAME = 60; // milisekundy
/** Dla ruchu tak powolnego, że między klatkami przesuwa się o ułamek punktu. */
export const LAZY = FRAME * 4;
/** Dla drobiazgów na pasku, które ruszają się cały dzień: połowa kosztu, a ruch nadal widać. */
export const CALM = FRAME * 2;

const moves = new Map(); // ruch → { gap, last }
let resting = false;
let timer = 0;
let step = 0;

function tune() {
  const wanted = resting || !moves.size ? 0 : Math.min(...[...moves.values()].map(({ gap }) => gap));
  if (wanted === step) return;
  clearInterval(timer);
  step = wanted;
  if (step) timer = setInterval(beat, step);
}

function beat() {
  const now = performance.now();
  for (const [move, turn] of [...moves]) {
    if (now - turn.last < turn.gap - step / 2) continue; // najbliższe uderzenie; gęstsze, gdy obok coś płynie, nie przyspiesza reszty
    turn.last = now;
    move(now);
  }
}

/** Wywołuje `move` co `gap` milisekund. Zwraca funkcję, która to kończy. */
export function pace(move, gap = FRAME) {
  moves.set(move, { gap, last: 0 });
  tune();
  return () => {
    moves.delete(move);
    tune();
  };
}

/** Schowany pasek, na przykład podczas gry, nie rusza niczym. */
export function rest(on) {
  resting = on;
  tune();
}

const SMOOTH = 33; // milisekundy
const reduced = matchMedia("(prefers-reduced-motion: reduce)");

/**
 * Płynna zmiana liczby na pasku. `draw(liczba)` dostaje kolejne wartości, a `from` to pierwsza; bez niej pierwszy cel
 * widać od razu. Przejście w CSS rysowałoby się z każdym odświeżeniem ekranu i kosztowało kilka razy więcej, a oko
 * tego nie zobaczy: krótka zmiana ma tu tylko tyle klatek, żeby każda przesunęła się o `grain`. `null` kończy ruch i zapomina.
 */
export function glide(draw, { from = null, time = 600, grain = 0.5 } = {}) {
  let now = from;
  let stop = null;
  return (goal) => {
    stop?.();
    stop = null;
    if (goal === null) return (now = from);
    const [begin, far] = [now, goal - now];
    const count = Math.min(Math.round(time / SMOOTH), Math.ceil(Math.abs(far) / grain));
    if (begin === null || count < 2 || reduced.matches || resting) return draw((now = goal));
    const start = performance.now();
    stop = pace((at) => {
      const part = Math.min(1, (at - start) / time);
      if (part === 1) {
        stop();
        stop = null;
      }
      draw((now = part === 1 ? goal : begin + far * (1 - (1 - part) ** 3)));
    }, time / count);
  };
}
