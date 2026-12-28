/** Żywe tło pigułki, pasa i okienek (`life` w stylu): Fala, Zorza, Latarnia albo prawdziwa Pogoda. Rysuje na płótnie pod treścią,
 *  w tym samym rytmie co reszta paska (pace.js), a gdy nic się nie dzieje, stoi i nic nie kosztuje: Fala rusza się tylko,
 *  gdy coś gra, a bezchmurny dzień wcale. Fala nie słucha dźwięku, bo to wymagałoby nagrywania; sama udaje rytm. */
import { invoke, listen, onLook } from "./common.js";
import { CALM, LAZY, pace } from "./pace.js";
import { follow } from "./player.js";

const SWIFT = 40; // w otwartym okienku, na które ktoś patrzy
const calm = matchMedia("(prefers-reduced-motion: reduce)");
const { sin, cos, max, min, PI } = Math;

/* ---- Fala ---- */

/** Odcień, nasycenie i jasność koloru stylu. Fala jest w nim, a nie zawsze niebieska. */
function tone(hex) {
  const [r, g, b] = [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16) / 255);
  const [high, low] = [max(r, g, b), min(r, g, b)];
  const far = high - low;
  if (!far) return { hue: 210, rich: 0 };
  const hue = high === r ? (g - b) / far : high === g ? 2 + (b - r) / far : 4 + (r - g) / far;
  return { hue: (hue * 60 + 360) % 360, rich: 1 };
}

/** Od najgłębszej: odcień, nasycenie, jasność, krycie, prędkość, długość i o ile niżej leży. */
const LAYERS = [[12, 62, 57, 0.3, 1, 210, 15], [-4, 80, 66, 0.3, -0.8, 150, 7], [-6, 100, 83, 0.24, 1.3, 110, 0]];

function wave(brush, { width, height, time, power, accent }) {
  const size = min(1, height / 110);
  const water = min(26 + size * 8, height * (height < 60 ? 0.3 : 0.2));
  LAYERS.forEach(([turn, rich, light, alpha, speed, long, low], index) => {
    const line = (x) => {
      const big = sin((x / long) * PI * 1.2 + time * speed) * (3 + 7.5 * power);
      const small = sin((x / long) * PI * 2.6 - time * speed * 1.7 + index) * (1.5 + 5 * power);
      return height - water + low * size + (big + small) * (0.14 + 0.86 * size);
    };
    const color = (part) => `hsl(${accent.hue + turn} ${rich * accent.rich}% ${light}% / ${part})`;
    const deep = brush.createLinearGradient(0, height - water - 12 * size, 0, height);
    deep.addColorStop(0, color(1));
    deep.addColorStop(1, color(0.12));
    brush.globalAlpha = alpha;
    brush.beginPath();
    brush.moveTo(0, line(0));
    for (let x = 6; x < width + 6; x += 6) brush.lineTo(x, line(x));
    if (index === LAYERS.length - 1) {
      brush.save();
      brush.globalAlpha = 0.5 + 0.3 * power;
      brush.strokeStyle = `hsl(${accent.hue - 4} ${100 * accent.rich}% 92%)`;
      brush.lineWidth = 1.2;
      brush.stroke();
      brush.restore();
    }
    brush.lineTo(width + 6, height);
    brush.lineTo(0, height);
    brush.fillStyle = deep;
    brush.fill();
  });
}

/* ---- Zorza ---- */

let sheet = null; // mały obraz, który rozciągnięty sam się rozmywa
function aurora(brush, { width, height, time, power }) {
  sheet ??= Object.assign(document.createElement("canvas"), { width: 64, height: 20 });
  const small = sheet.getContext("2d");
  small.clearRect(0, 0, 64, 20);
  for (let x = 0; x < 64; x++) {
    const sum = sin(x * 0.16 + time * 0.5) + sin(x * 0.07 - time * 0.33) + 0.6 * sin(x * 0.37 + time * 0.9);
    const part = max(0, sum / 2.6 + 0.46);
    const low = 9 + 8 * sin(x * 0.11 + time * 0.4);
    const hue = 172 + 88 * (0.5 + 0.5 * sin(x * 0.06 + time * 0.21));
    const veil = small.createLinearGradient(0, 0, 0, low + 6);
    veil.addColorStop(0, `hsl(${hue} 78% 66% / ${part * (0.52 + 0.3 * power)})`);
    veil.addColorStop(1, `hsl(${hue + 26} 70% 56% / 0)`);
    small.fillStyle = veil;
    small.fillRect(x, 0, 1, 20);
  }
  brush.imageSmoothingQuality = "high";
  brush.drawImage(sheet, -8, 0, width + 16, min(height * 1.25, 230));
}

/* ---- Latarnia ---- */

function light(brush, { width, height, time, from, wide }) {
  const turn = time * 0.95;
  const [side, front] = [cos(turn), max(0, sin(turn))];
  const [x, y] = [from - 14, height < 60 ? height / 2 : height - 10];
  if (side > 0.02) {
    const far = wide * 1.1 * side;
    const [tilt, open] = [height < 60 ? 0 : -0.2, 0.07 + 0.16 * (1 - side)];
    const beam = brush.createRadialGradient(x, y, 0, x, y, max(1, far));
    beam.addColorStop(0, "rgb(255 226 176 / 40%)");
    beam.addColorStop(0.35, "rgb(255 214 156 / 20%)");
    beam.addColorStop(1, "rgb(255 214 156 / 0)");
    brush.fillStyle = beam;
    brush.globalAlpha = (0.35 + 0.65 * side) / 4;
    for (const part of [1, 0.8, 0.58, 0.34]) { // kilka klinów w sobie, więc brzeg snopa jest miękki
      brush.beginPath();
      brush.moveTo(x, y);
      brush.arc(x, y, far, tilt - open * part, tilt + open * part);
      brush.fill();
    }
  }
  brush.globalAlpha = 1;
  const round = min(height, 80) * (0.6 + front ** 5);
  const glow = brush.createRadialGradient(x, y, 0, x, y, round);
  glow.addColorStop(0, `rgb(255 232 190 / ${0.22 + 0.3 * front ** 5})`);
  glow.addColorStop(1, "rgb(255 232 190 / 0)");
  brush.fillStyle = glow;
  brush.fillRect(x - round, y - round, 2 * round, 2 * round);
}

/* ---- Pogoda ---- */

/** Te same „losowe” liczby za każdym razem, więc nic nie przeskakuje po zmianie rozmiaru. */
const chance = (index, salt) => {
  const value = sin(index * 127.1 + salt * 311.7) * 43758.5453;
  return value - Math.floor(value);
};
const loop = (value) => value - Math.floor(value);

/** Z kodu pogody Open-Meteo: jakie niebo i co z niego leci. */
export function skyOf(code, day) {
  if (code >= 95) return { kind: "storm", day };
  if ((code >= 71 && code <= 77) || code === 85 || code === 86) return { kind: "snow", day };
  if (code >= 51) return { kind: "rain", day };
  if (code === 45 || code === 48) return { kind: "fog", day };
  return { kind: code <= 1 ? "clear" : code === 2 ? "part" : "cloudy", day };
}

function snow(brush, { width, height, time }) {
  const count = min(90, 9 + (width * height) / 5600);
  brush.fillStyle = "#e8f3ff";
  for (let index = 0; index < count; index++) {
    const round = 0.7 + chance(index, 3) * 1.4;
    const x = loop(chance(index, 1) + (sin(time * 0.8 + index) * 7 + time * 3) / width) * width;
    const y = loop(chance(index, 2) + (time * (0.5 + chance(index, 4)) * 15) / max(height, 70)) * (height + 6) - 3;
    brush.globalAlpha = 0.2 + 0.26 * (round / 1.4);
    brush.beginPath();
    brush.arc(x, y, round, 0, 2 * PI);
    brush.fill();
  }
  const bank = height < 60 ? 3 : 7;
  brush.globalAlpha = 0.66;
  brush.beginPath();
  brush.moveTo(0, height);
  for (let x = 0; x <= width + 8; x += 8) brush.lineTo(x, height - bank * (0.6 + 0.4 * sin(x * 0.045)));
  brush.lineTo(width + 8, height);
  brush.fill();
}

function rain(brush, { width, height, time }, heavy) {
  const count = min(80, 10 + (width * height) / (heavy ? 3600 : 5200));
  const long = height < 60 ? 7 : 13;
  brush.strokeStyle = "#a9cdf5";
  brush.lineWidth = 1.1;
  brush.lineCap = "round";
  for (let index = 0; index < count; index++) {
    const y = loop(chance(index, 2) + (time * (110 + 60 * chance(index, 4))) / (height + 30)) * (height + 30) - 15;
    const x = chance(index, 1) * (width + 20) - y * 0.16;
    brush.globalAlpha = 0.14 + 0.24 * chance(index, 3);
    brush.beginPath();
    brush.moveTo(x, y);
    brush.lineTo(x - long * 0.16, y + long);
    brush.stroke();
  }
}

/** Rozmyte pasma chmur albo mgły, które powoli płyną. */
function clouds(brush, { width, height, time, dark }, { count, alpha, low }) {
  for (let index = 0; index < count; index++) {
    const wide = (90 + 130 * chance(index, 5)) * (height < 60 ? 0.7 : 1.2);
    const x = loop(chance(index, 1) + (time * (2 + 3 * chance(index, 4))) / (width + 2 * wide)) * (width + 2 * wide) - wide;
    const y = height * low * (0.4 + chance(index, 2));
    brush.save();
    brush.translate(x, y);
    brush.scale(1, height < 60 ? 0.16 : 0.26);
    const puff = brush.createRadialGradient(0, 0, 0, 0, 0, wide);
    puff.addColorStop(0, `rgb(${dark ? "212 224 240" : "120 138 164"} / ${alpha})`);
    puff.addColorStop(1, `rgb(${dark ? "212 224 240" : "120 138 164"} / 0)`);
    brush.fillStyle = puff;
    brush.fillRect(-wide, -wide, 2 * wide, 2 * wide);
    brush.restore();
  }
}

function heaven(brush, { width, height, time }, day) {
  const [x, y, round] = [width - (height < 60 ? 26 : 60), height < 60 ? height * 0.2 : 34, height < 60 ? 90 : 210];
  const glow = brush.createRadialGradient(x, y, 0, x, y, round);
  glow.addColorStop(0, day ? "rgb(255 214 132 / 34%)" : "rgb(178 200 255 / 20%)");
  glow.addColorStop(1, day ? "rgb(255 214 132 / 0)" : "rgb(178 200 255 / 0)");
  brush.fillStyle = glow;
  brush.fillRect(0, 0, width, height);
  if (day) return;
  brush.fillStyle = "#e6eeff";
  for (let index = 0; index < min(60, 12 + (width * height) / 6000); index++) {
    brush.globalAlpha = 0.16 + 0.4 * chance(index, 3) * (0.6 + 0.4 * sin(time * (0.5 + chance(index, 4)) + index));
    brush.beginPath();
    brush.arc(chance(index, 1) * width, chance(index, 2) * height, 0.5 + 0.6 * chance(index, 5), 0, 2 * PI);
    brush.fill();
  }
}

function weather(brush, view) {
  const { kind, day } = view.sky ?? { kind: "clear", day: true };
  if (kind === "clear") return heaven(brush, view, day);
  if (kind === "part") heaven(brush, view, day);
  if (kind === "fog") return clouds(brush, view, { count: 9, alpha: 0.2, low: 0.75 });
  brush.globalAlpha = 1;
  clouds(brush, view, { count: kind === "part" ? 4 : 7, alpha: kind === "part" ? 0.16 : 0.2, low: 0.2 });
  if (kind === "snow") snow(brush, view);
  if (kind === "rain" || kind === "storm") rain(brush, view, kind === "storm");
  const flash = kind === "storm" ? max(0, 1 - loop(view.time / 9) * 14) : 0; // co dziewięć sekund
  if (!flash) return;
  brush.globalAlpha = 0.22 * flash;
  brush.fillStyle = "#dfe9ff";
  brush.fillRect(0, 0, view.width, view.height);
}

/* ---- razem ---- */

const PAINTERS = { wave, aurora, light, weather };

/** `open`: okienko, na które ktoś patrzy, więc płynniej. `span()` to [lewy brzeg, szerokość] tego, co widać z płótna. */
export function createLife(canvas, { open = false, span = null } = {}) {
  const brush = canvas.getContext("2d");
  let name = null;
  let on = false; // czy to w ogóle widać
  let playing = false;
  let sky = null;
  let accent = tone("#8cc8ff");
  let dark = true;
  let stop = null;
  let gap = 0;
  let last = 0;
  let time = 20; // w sekundach; stoi razem z ruchem
  let power = 0;
  let [from, wide] = [0, 0];

  function paint() {
    const [width, height] = [canvas.clientWidth, canvas.clientHeight];
    if (!width || !height || !name) return;
    const scale = min(devicePixelRatio, open && width * height > 120_000 ? 1 : 2);
    const [w, h] = [Math.round(width * scale), Math.round(height * scale)];
    if (canvas.width !== w || canvas.height !== h) [canvas.width, canvas.height] = [w, h];
    brush.setTransform(scale, 0, 0, scale, 0, 0);
    brush.clearRect(0, 0, width, height);
    brush.globalAlpha = 1;
    const [left, seen] = span?.() ?? [0, width];
    [from, wide] = wide ? [from + (left - from) * 0.35, wide + (seen - wide) * 0.35] : [left, seen];
    PAINTERS[name](brush, { width, height, time, power, accent, dark, sky, from, wide });
    brush.globalAlpha = 1;
  }

  /** Fala bez muzyki powoli zamiera, a potem już nie rysuje niczego. */
  function still() {
    if (name === "wave") return !playing && power < 0.01;
    return name === "weather" && (!sky || (sky.kind === "clear" && sky.day));
  }

  function beat(now) {
    const passed = min(0.3, (now - last) / 1000);
    last = now;
    const goal = playing ? 0.45 + 0.33 * sin(now / 460) + 0.22 * sin(now / 270 + 1) : 0;
    power += (goal - power) * min(1, passed * (playing ? 4 : 2.4));
    // W pigułce między klatkami mija więcej czasu, więc wszystko płynie wolniej: krok ma być niewidoczny.
    time += passed * (open ? 1 : 0.55) * (name === "wave" ? 0.35 + 0.65 * min(1, power * 2) : 1);
    paint();
    if (still()) tune();
  }

  function tune() {
    const moves = on && name && !calm.matches && !still();
    const next = !moves ? 0 : open ? SWIFT : name === "aurora" || (name === "weather" && !["rain", "storm", "snow"].includes(sky.kind)) ? LAZY : CALM;
    if (next === gap) return;
    stop?.();
    gap = next;
    last = performance.now();
    stop = next ? pace(beat, next) : null;
  }
  calm.addEventListener("change", tune);
  matchMedia("(prefers-color-scheme: light)").addEventListener("change", () => (read(), paint()));

  function read() {
    const color = getComputedStyle(document.documentElement).getPropertyValue("--accent").trim();
    if (/^#[\da-f]{6}$/i.test(color)) accent = tone(color);
    dark = !matchMedia("(prefers-color-scheme: light)").matches;
  }

  const after = (change) => (...given) => {
    change(...given);
    tune();
    paint();
  };
  return {
    use: after((style) => {
      name = style.life in PAINTERS ? style.life : null;
      read();
    }),
    show: after((next) => (on = next)),
    play: after((next) => (playing = next)),
    sky: after((next) => (sky = next)),
    paint,
    get name() {
      return name;
    },
  };
}

/** Tło okienka: płótno pod treścią. O muzykę i pogodę pyta tylko wtedy, gdy są potrzebne. */
export function backdrop() {
  const canvas = Object.assign(document.createElement("canvas"), { id: "life", ariaHidden: "true" });
  const life = createLife(canvas, { open: true });
  let shown = false;
  const heard = new Set();
  /** Każdego słuchamy dopiero, gdy jest potrzebny, i tylko raz. */
  const once = (name, start) => heard.has(name) || (heard.add(name), start());

  async function gaze() {
    const { data } = await invoke("weather");
    if (data) life.sky(skyOf(data.current.weather_code, Boolean(data.current.is_day)));
  }
  function ask() {
    if (!shown) return;
    if (life.name === "wave") once("wave", () => follow(({ track }) => life.play(Boolean(track?.playing))));
    if (life.name !== "weather") return;
    once("place", () => listen("place", ask));
    gaze().catch(() => {}); // przy każdym otwarciu, bo okienko czeka gotowe całymi dniami; bez prognozy zostaje poprzednie niebo
  }
  onLook(({ style }) => {
    if (style.life !== "none" && !canvas.isConnected) document.body.prepend(canvas);
    life.use(style);
    ask();
  });
  return (next) => {
    shown = next;
    life.show(next);
    ask();
  };
}
