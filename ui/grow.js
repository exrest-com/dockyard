/** W wyspie okienko wyrasta z pigułki i do niej wraca. Oba okna mają to samo szkło z tapety, więc wyglądają jak jeden kształt.
 *  Skąd ma wyrosnąć, mówi program zdarzeniem `grow` tuż przed `open` (src/pill.rs). To, co ma `data-fly`, przelatuje:
 *  okładka i godzina z pigułki na swoje miejsce w karcie. */
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const { label } = window.__TAURI_INTERNALS__.metadata.currentWindow;

const DROP = 10; // miejsca w pigułce liczą się od krawędzi ekranu, a karta stoi tyle pod nią
const GROW = 460;
const SHUT = 210; // krócej niż FADE w src/pill.rs
const SPRING = "linear(0, .018 2.5%, .07 5%, .239 10%, .443 15%, .641 20%, .806 25%, .927 30%, 1.004 35%, 1.044 40%, 1.056 45%, 1.05 50%, 1.036 55%, 1.02 60%, 1.007 65%, .999 70%, .995 77%, .996 85%, 1)";
const SMOOTH = "cubic-bezier(.22, 1, .3, 1)";
const calm = matchMedia("(prefers-reduced-motion: reduce)");

let seed = null; // { width, height, top, aside, rest, marks }
let moves = [];
export const listening = listen("grow", ({ payload }) => (seed = payload), { target: { kind: "AnyLabel", label } });

/** Czy to okienko stoi na pigułce. */
export const grown = () => seed !== null;
/** Strona wczytała się już po otwarciu, więc zdarzenie ją ominęło. */
export const ask = async () => (seed ??= await invoke("pill_seed"));

const run = (node, frames, options) => {
  const move = node.animate(frames, { fill: "both", ...options });
  moves.push(move);
  return move;
};

/** Karta przycięta do pigułki; `null` to cała razem z cieniem. */
function cut(body, from) {
  if (!from) return "inset(-14px -12px -16px round var(--radius-large))";
  const side = (body.offsetWidth - from.width) / 2;
  const [left, right] = [side + (from.aside ?? 0), side - (from.aside ?? 0)].map((far) => Math.max(0, far));
  return `inset(${from.top}px ${right}px ${body.offsetHeight - from.top - from.height}px ${left}px round ${from.height / 2}px)`;
}

/** Przesunięcie, przy którym element leży tam, gdzie jego odpowiednik w pigułce. */
function flights(body) {
  const card = body.getBoundingClientRect();
  return [...body.querySelectorAll("[data-fly]")].flatMap((node) => {
    const mark = seed.marks?.[node.dataset.fly];
    const to = node.getBoundingClientRect();
    if (!mark || !to.width || !node.checkVisibility()) return [];
    const [x, y, , height] = mark;
    const scale = height / to.height;
    return [{ node, away: `translate(${x + card.width / 2 - (to.left - card.left)}px, ${y - DROP - (to.top - card.top)}px) scale(${scale})` }];
  });
}

/** Kończy ruch i zdejmuje to, co po nim zostało, na przykład przycięcie do pigułki. */
export function forget() {
  for (const move of moves) move.cancel();
  moves = [];
  document.documentElement.classList.remove("grown");
}

export function grow() {
  const { body } = document;
  forget();
  document.documentElement.classList.add("grown");
  if (calm.matches) return run(body, [{ opacity: 0 }, { opacity: 1 }], { duration: 120 });
  const flying = flights(body);
  run(body, [{ opacity: 0 }, { opacity: 1 }], { duration: 70 });
  run(body, [{ clipPath: cut(body, seed) }, { clipPath: cut(body) }], { duration: GROW, easing: SMOOTH });
  run(body, [{ transform: "none" }, { transform: "scale(1.011)", offset: 0.42 }, { transform: "scale(.998)", offset: 0.72 }, { transform: "none" }], { duration: GROW + 120, easing: "ease-in-out" });
  for (const node of body.children) {
    if (node.matches("script, canvas") || flying.some((one) => node.contains(one.node))) continue;
    run(node, [{ opacity: 0, translate: "0 -10px" }, { opacity: 1, translate: "0 0" }], { duration: 300, delay: 60, easing: SMOOTH, fill: "backwards" });
  }
  // Obok lecącej okładki reszta jej części wchodzi tak samo, tylko ona sama się nie rozjaśnia.
  for (const { node, away } of flying) {
    node.style.transformOrigin = "0 0";
    run(node, [{ transform: away }, { transform: "none" }], { duration: 620, easing: SPRING, fill: "backwards" });
    for (let one = node; one !== body; one = one.parentElement) {
      for (const other of one.parentElement.children) {
        if (other !== one && !other.matches("script, canvas") && !other.querySelector("[data-fly]")) run(other, [{ opacity: 0 }, { opacity: 1 }], { duration: 260, delay: 90, fill: "backwards" });
      }
    }
  }
}

export function shrink() {
  const { body } = document;
  if (calm.matches) {
    seed = null;
    return run(body, [{ opacity: 0 }], { duration: 90, fill: "forwards" });
  }
  // Zamknięte w połowie drogi: cel liczy się od miejsca na karcie, a ruch zaczyna tam, gdzie rzecz właśnie widać.
  const held = new Map([...body.querySelectorAll("[data-fly]")].map((node) => [node, getComputedStyle(node).transform]));
  for (const move of moves) if (held.has(move.effect.target)) move.cancel();
  for (const { node, away } of flights(body)) run(node, [{ transform: held.get(node) }, { transform: away }], { duration: SHUT, easing: SMOOTH, fill: "forwards" });
  // Rozwinięta pigułka zdążyła się pod okienkiem zwinąć, więc wraca się do niej w spoczynku.
  const home = { ...seed, width: Math.min(seed.width, seed.rest ?? Infinity), aside: 0 };
  run(body, [{ clipPath: cut(body, home) }], { duration: SHUT, easing: "cubic-bezier(.4, 0, .2, 1)", fill: "forwards" });
  for (const node of body.children) if (!node.matches("script, canvas") && !node.querySelector("[data-fly]")) run(node, [{ opacity: 0 }], { duration: 110, fill: "forwards" });
  run(body, [{ opacity: 1 }, { opacity: 0 }], { duration: 60, delay: SHUT - 60, fill: "forwards" });
  seed = null; // następnym razem styl może być inny
}
