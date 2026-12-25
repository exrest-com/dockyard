/** Dział „Temperatury”: odczyty karty graficznej i krzywa jej wentylatora. Krzywa na razie tylko się zapisuje. */
import { el, invoke } from "./common.js";

const EVERY = 2000; // ms między odczytami
const GAP = 3; // tyle stopni zostaje między punktami, żeby dało się każdy złapać
const [COOL, HOT] = [20, 100]; // zakres stopni, ten sam w src/curve.rs

/* ---- wykres ---- */

const [WIDTH, LEFT, TOP, RIGHT, BOTTOM] = [820, 44, 14, 806, 334];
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

/** Przesuwa punkt. Sąsiedzi nie dają się minąć, ale obroty podnosi i opuszcza razem z nimi: krzywa nigdy nie opada. */
export function move(points, index, heat, speed) {
  const low = index ? points[index - 1][0] + GAP : COOL;
  const high = index < points.length - 1 ? points[index + 1][0] - GAP : HOT;
  const to = clamp(Math.round(speed), 0, 100);
  return points.map(([at, was], i) => {
    if (i === index) return [clamp(Math.round(heat), low, high), to];
    return [at, i < index ? Math.min(was, to) : Math.max(was, to)];
  });
}

/** `say` pokazuje kłopot u góry strony. */
export function createHeat(say) {
  let points = [];
  let kept = points; // to, co jest zapisane
  let heat = null; // ostatnia temperatura karty

  const reading = (name) => {
    const box = el("div", "reading");
    box.append(el("small", "", { textContent: name }), el("b", "", { textContent: "–" }), el("span"));
    return box;
  };
  const write = (box, value, about) => {
    box.querySelector("b").textContent = value;
    box.querySelector("span").textContent = about;
  };
  const [card, fan, wish] = [reading("Karta graficzna"), reading("Wentylator karty"), reading("Według krzywej")];
  const readings = el("div", "readings");
  readings.append(card, fan, wish);

  const chart = el("div", "curve");
  const rows = [0, 25, 50, 75, 100].map((speed) => `<path class="grid" d="M${LEFT} ${y(speed)}H${RIGHT}"/><text x="${LEFT - 10}" y="${y(speed) + 4}" text-anchor="end">${speed}%</text>`);
  const columns = [20, 40, 60, 80, 100].map((at) => `<text x="${x(at)}" y="${BOTTOM + 22}" text-anchor="middle">${at}°</text>`);
  chart.innerHTML = `<svg viewBox="0 0 ${WIDTH} ${BOTTOM + 30}">
    <defs><linearGradient id="warmth" gradientUnits="userSpaceOnUse" x1="${LEFT}" x2="${RIGHT}" y1="0" y2="0"><stop class="cool" offset=".3"/><stop class="warm" offset=".68"/><stop class="hot" offset=".92"/></linearGradient></defs>
    ${rows.join("")}${columns.join("")}<path class="area"/><path class="line"/>
    <g class="now" hidden><path/><circle r="4"/></g><g class="points"></g></svg>`;
  const svg = chart.firstElementChild;
  const [area, line, now, handles] = [".area", ".line", ".now", ".points"].map((name) => svg.querySelector(name));

  function draw() {
    const path = `M${LEFT} ${y(points[0][1])}${points.map(([at, speed]) => `L${x(at)} ${y(speed)}`).join("")}H${RIGHT}`;
    line.setAttribute("d", path);
    area.setAttribute("d", `${path}V${BOTTOM}H${LEFT}Z`);
    if (handles.childElementCount !== points.length) handles.replaceChildren(...points.map((_, i) => handle(i)));
    points.forEach(([at, speed], i) => {
      const node = handles.children[i];
      node.setAttribute("transform", `translate(${x(at)} ${y(speed)})`);
      node.setAttribute("aria-valuenow", speed);
      node.setAttribute("aria-valuetext", `${at}°C: ${speed}% obrotów`);
      const label = node.querySelector("text");
      label.textContent = `${at}° · ${speed}%`;
      label.setAttribute("y", speed > 88 ? 26 : -16); // u samej góry podpis schodzi pod punkt
      label.setAttribute("text-anchor", at > 92 ? "end" : at < 26 ? "start" : "middle");
    });
    mark();
  }

  function mark() {
    const known = heat !== null && points.length > 0;
    now.toggleAttribute("hidden", !known);
    const speed = known ? speedAt(points, heat) : null;
    write(wish, known ? `${speed}%` : "–", known ? `obrotów przy ${heat}°C` : "");
    if (!known) return;
    const at = x(clamp(heat, COOL, HOT));
    now.querySelector("path").setAttribute("d", `M${at} ${TOP}V${BOTTOM}`);
    now.querySelector("circle").setAttribute("cx", at);
    now.querySelector("circle").setAttribute("cy", y(speed));
  }

  /* ---- przesuwanie punktów ---- */

  let moved = 0; // numer ruchu; odpowiedź na wcześniejszy zapis nie cofa późniejszego
  let later = 0;
  async function save(next) {
    clearTimeout(later);
    const mine = (moved += 1);
    let trouble = "";
    const answer = await invoke("curve_set", { points: next }).catch((reason) => {
      trouble = String(reason);
      return invoke("curve");
    });
    if (mine !== moved) return;
    points = kept = answer;
    say(trouble);
    draw();
  }

  function handle(index) {
    const node = document.createElementNS("http://www.w3.org/2000/svg", "g");
    node.innerHTML = '<circle class="grip" r="17"/><circle r="6"/><text></text>';
    for (const [name, value] of Object.entries({ tabindex: 0, role: "slider", "aria-label": `Punkt ${index + 1}`, "aria-valuemin": 0, "aria-valuemax": 100 })) node.setAttribute(name, value);

    node.addEventListener("pointerdown", (event) => {
      if (event.button) return;
      node.setPointerCapture(event.pointerId);
      moved += 1;
      clearTimeout(later);
      const before = points; // liczymy od początku ruchu, więc podniesieni sąsiedzi wracają na miejsce
      const frame = svg.getBoundingClientRect();
      const scale = WIDTH / frame.width;
      const drag = ({ clientX, clientY }) => {
        const at = COOL + (((clientX - frame.left) * scale - LEFT) / (RIGHT - LEFT)) * (HOT - COOL);
        const speed = ((BOTTOM - (clientY - frame.top) * scale) / (BOTTOM - TOP)) * 100;
        points = move(before, index, at, speed);
        draw();
      };
      const drop = () => {
        node.classList.remove("held");
        node.removeEventListener("pointermove", drag);
        if (points !== kept) save(points);
      };
      node.classList.add("held");
      node.addEventListener("pointermove", drag);
      node.addEventListener("lostpointercapture", drop, { once: true });
    });

    node.addEventListener("keydown", (event) => {
      const step = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] }[event.key];
      if (!step) return;
      event.preventDefault();
      const [at, speed] = points[index];
      points = move(points, index, at + step[0], speed + step[1]);
      moved += 1;
      draw();
      clearTimeout(later);
      later = setTimeout(() => save(points), 400);
    });
    return node;
  }

  const reset = el("button", "quiet", { textContent: "Przywróć zwykłą" });
  reset.addEventListener("click", () => save(null));
  const title = el("div", "title");
  title.append(el("h2", "", { textContent: "Krzywa wentylatora" }), reset);
  const about = el("p", "about");
  about.append(el("b", "", { textContent: "W przygotowaniu" }), "Przeciągnij punkty tak, jak chcesz. Dockyard zapamięta krzywą, ale jeszcze nie steruje nią wentylatorem.");

  /* ---- odczyty ---- */

  function show({ gpu }) {
    heat = gpu?.heat ?? null;
    write(card, gpu ? `${gpu.heat}°C` : "–", gpu?.name ?? "nie podaje temperatury");
    const speed = gpu?.fan ?? null;
    write(fan, speed === null ? "–" : speed ? speed.toLocaleString("pl") : "Stoi", speed === null ? "nie podaje obrotów" : speed ? "obrotów na minutę" : "0 obrotów na minutę");
    if (points.length) mark();
  }

  let turn = 0; // numer włączenia; spóźniona odpowiedź z poprzedniego nic już nie zmienia
  let timer = 0;
  async function measure(mine) {
    try {
      const load = await invoke("load_state");
      if (mine === turn) show(load);
    } catch (reason) {
      console.error(reason);
    }
    if (mine === turn) timer = setTimeout(measure, EVERY, mine);
  }

  return {
    nodes: [readings, title, chart, about],
    /** Mierzy tylko wtedy, gdy ktoś na to patrzy. */
    async start() {
      clearTimeout(timer);
      measure((turn += 1));
      if (points.length) return;
      points = kept = await invoke("curve");
      draw();
    },
    stop() {
      if (points !== kept) save(points);
      turn += 1;
      clearTimeout(timer);
    },
  };
}
