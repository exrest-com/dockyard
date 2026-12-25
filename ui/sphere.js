/** Asystent w rozmowie: kula z kropek. Słuchając, stroszy się od głosu, myśląc, zwija się w wirujący pierścień, a mówiąc, faluje. */
import { el } from "./common.js";

const calm = matchMedia("(prefers-reduced-motion: reduce)");
const light = matchMedia("(prefers-color-scheme: light)");
const TURN = Math.PI * 2;
const FRAME = 14; // ms; na szybkim monitorze 60 klatek na sekundę w zupełności wystarcza
/** Barwy asystenta od lewej do prawej: niebieski, fiolet, róż. Te same co w poświacie (agent.css). */
const HUES = { dark: [[92, 188, 255], [170, 128, 255], [255, 112, 184]], light: [[0, 122, 232], [122, 62, 224], [214, 38, 124]] };
const moods = ["idle", "listen", "think", "speak"];

const mix = (a, b, share) => a + (b - a) * share;
/** Do celu zbliża się tak samo szybko przy każdej liczbie klatek na sekundę. */
const reach = (now, goal, ms, pace) => mix(now, goal, 1 - Math.exp(-ms / pace));

/** Barwa dla miejsca 0–1 w poprzek kuli. */
function hue(at, stops) {
  const spot = Math.min(Math.max(at, 0), .9999) * (stops.length - 1);
  const from = Math.floor(spot);
  return stops[from].map((v, i) => Math.round(mix(v, stops[from + 1][i], spot - from)));
}

/** Równo rozłożone punkty na kuli (spirala Fibonacciego). */
const points = (count) => Array.from({ length: count }, (_, i) => {
  const y = 1 - (2 * (i + .5)) / count;
  const angle = i * Math.PI * (3 - Math.sqrt(5));
  // `tube` nie może iść w parze z kątem, bo pierścień ułożyłby się w kreski.
  return { y, ring: Math.sqrt(1 - y * y), angle, seed: (i * .618034) % 1, tube: ((i * .7548777) % 1) * TURN };
});

/**
 * `size` to bok w pikselach. Zwraca `{ node, mood(name), level(0–1), wake() }`.
 * Rysuje tylko wtedy, gdy ją widać. Schowane okno ma klasę `asleep`, a po otwarciu trzeba zawołać `wake()`.
 */
export function sphere(size, count = 420) {
  const node = el("canvas", "sphere", { ariaHidden: "true" });
  node.style.width = node.style.height = `${size}px`;
  const paint = node.getContext("2d");
  const dots = points(count);
  const dot = (size / 220) ** .6 * Math.sqrt(420 / count); // w małej kuli kropki muszą być względnie większe
  const share = { idle: 1, listen: 0, think: 0, speak: 0 }; // stany się przenikają, nigdy nie przeskakują
  let mood = "idle";
  let goal = 0;
  let level = 0;
  let turn = 0;
  let time = 0;
  let before = 0;
  let frame = 0;
  let seen = false;

  function draw() {
    const scale = devicePixelRatio;
    if (node.width !== Math.round(size * scale)) node.width = node.height = Math.round(size * scale);
    paint.setTransform(scale, 0, 0, scale, 0, 0);
    paint.clearRect(0, 0, size, size);
    const stops = light.matches ? HUES.light : HUES.dark;
    const [middle, radius] = [size / 2, size * .335];
    const breath = 1 + Math.sin(time * 1.6) * .012 * (1 - share.think);
    const tilt = mix(.32, .95, share.think);
    const [sin, cos] = [Math.sin(tilt), Math.cos(tilt)];

    // Łuna za kulą rośnie razem z głosem.
    const glow = paint.createRadialGradient(middle, middle, radius * .3, middle, middle, size / 2);
    const [r, g, b] = hue(.35 + .3 * Math.sin(time * .5), stops);
    const strength = (.1 + level * .34 + share.think * .1) * (1 - share.idle * .5);
    glow.addColorStop(0, `rgb(${r} ${g} ${b} / ${strength})`);
    glow.addColorStop(1, `rgb(${r} ${g} ${b} / 0)`);
    paint.fillStyle = glow;
    paint.fillRect(0, 0, size, size);

    for (const { y, ring, angle, seed, tube } of dots) {
      const around = angle + turn;
      // Kula → pierścień: kropki spływają z niej na powierzchnię obwarzanka.
      const height = mix(y, Math.sin(tube) * .2, share.think);
      const wide = mix(ring, .93 + Math.cos(tube) * .2, share.think);
      const jump = Math.max(0, Math.sin(time * 9 + seed * 40)) * level * .34 * share.listen;
      const wave = Math.sin(y * 7 - time * 6.5) * (.035 + level * .13) * share.speak;
      const out = radius * breath * (1 + jump + wave + level * .06);
      const x = Math.cos(around) * wide * out;
      const z = Math.sin(around) * wide * out;
      const [top, depth] = [height * out * cos - z * sin, height * out * sin + z * cos];
      const near = (depth / radius + 1) / 2; // 0 z tyłu, 1 z przodu
      const chase = Math.max(0, Math.cos(angle + turn * .2 - time * 3.4)) ** 3 * share.think; // światło biegnące po pierścieniu
      const lit = Math.min(1, .3 * share.idle + (jump + Math.abs(wave)) * 3.2 + .6 * (1 - share.idle) + chase);
      const [cr, cg, cb] = hue(.5 + (x / radius) * .5, stops);
      const rest = light.matches ? 40 : 236;
      const color = [cr, cg, cb].map((v) => Math.round(mix(rest, v, lit)));
      paint.fillStyle = `rgb(${color.join(" ")} / ${Math.min(1, mix(.12, .95, near) * (1 + chase * .5))})`;
      paint.beginPath();
      paint.arc(middle + x, middle + top, dot * mix(.5, 1.5, near) * (1 + (jump + chase * .5) * .9), 0, TURN);
      paint.fill();
    }
  }

  function step(now) {
    frame = 0;
    if (now - before < FRAME) return go();
    const ms = Math.min(now - (before || now), 60);
    before = now;
    for (const name of moods) share[name] = reach(share[name], Number(name === mood), ms, 130);
    level = reach(level, goal, ms, goal > level ? 55 : 170); // szybko w górę, spokojnie w dół
    time += ms / 1000;
    turn += (ms / 1000) * (.22 + share.think * 2.1 + level * .5);
    draw();
    go();
  }

  function go() {
    if (calm.matches) return still();
    if (seen && !document.documentElement.classList.contains("asleep")) frame ||= requestAnimationFrame(step);
    else before = 0;
  }

  /** Bez ruchu: po jednym nieruchomym obrazie na stan. */
  function still() {
    for (const name of moods) share[name] = Number(name === mood);
    level = mood === "listen" || mood === "speak" ? .4 : 0;
    draw();
  }

  new IntersectionObserver((entries) => {
    seen = entries.at(-1).intersectionRatio >= .01; // zwinięty pojemnik styka się z ekranem, choć nic nie widać
    before = 0;
    go();
  }, { threshold: [0, .01] }).observe(node);
  light.addEventListener("change", draw);
  draw();

  return {
    node,
    mood(next) {
      if (next === mood) return;
      mood = next;
      if (mood === "idle" || mood === "think") goal = 0;
      go();
    },
    level(next) {
      goal = Math.min(Math.max(next, 0), 1);
    },
    wake: go,
  };
}

/** Stan kuli dla fazy rozmowy, którą podaje program. */
export const moodOf = (phase) => ({ listening: "listen", dictating: "listen", thinking: "think", speaking: "speak" })[phase] ?? "idle";
