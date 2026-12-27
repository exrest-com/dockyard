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
    if (now - turn.last < turn.gap - FRAME / 2) continue;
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
