/** Krzywa wentylatora: wykres do przeciągania, te same punkty jako liczby do wpisania i jej mały obrazek na kafelek. */
import { el } from "./common.js";
import { clamp, put, speedAt } from "./heat-common.js";
import { t } from "./words.js";

const GAP = 3; // tyle stopni zostaje między punktami, żeby dało się każdy złapać
const [COOL, HOT] = [20, 100]; // zakres stopni, ten sam w crates/fans/src/curve.rs

/** Przesuwa punkt. Sąsiedzi nie dają się minąć, ale obroty podnosi i opuszcza razem z nimi: krzywa nigdy nie opada.
 *  `least` i `most` to obroty, poza które punkt nie wyjdzie. */
export function move(points, index, heat, speed, least = 0, most = 100) {
  const [low, high] = room(points, index);
  const to = clamp(Math.round(speed), least, most);
  return points.map(([at, was], i) => {
    if (i === index) return [clamp(Math.round(heat), low, high), to];
    return [at, i < index ? Math.min(was, to) : Math.max(was, to)];
  });
}
/** Między ilu stopniami mieści się punkt. */
const room = (points, index) => [index ? points[index - 1][0] + GAP : COOL, index < points.length - 1 ? points[index + 1][0] - GAP : HOT];

/* ---- podpisy punktów ---- */

const [WIDE, TALL] = [34, 27]; // podpis: obroty, a pod nimi stopnie
/** Miejsca podpisu względem punktu, od najlepszego. Krzywa rośnie, więc nad punktem i po lewej jest wolno, tak samo jak pod nim i po prawej. */
const SPOTS = [0, 1, 2, 3].flatMap((far) => [[0, -25 - far * 28], [-27 - far * 12, -17 - far * 26], [27 + far * 12, 17 + far * 26], [0, 25 + far * 28], [-33 - far * 34, 0], [33 + far * 34, 0], [27 + far * 12, -17 - far * 26], [-27 - far * 12, 17 + far * 26]]);
const meets = (a, b) => a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
const around = (x, y, w, h = w) => ({ left: x - w / 2, right: x + w / 2, top: y - h / 2, bottom: y + h / 2 });

/** Układa podpisy tak, żeby nie zasłaniały siebie, punktów ani `taken`. Zwraca numery miejsc; `last` to poprzednie,
 *  bo podpis nie ma przeskakiwać bez potrzeby. `spots` to punkty na wykresie, a `frame` pole, z którego podpis nie wychodzi. */
export function arrange(spots, frame, taken = [], last = []) {
  const placed = [...taken, ...spots.map(([x, y]) => around(x, y, 15))];
  return spots.map(([x, y], i) => {
    const cost = SPOTS.map(([dx, dy], n) => {
      const box = around(x + dx, y + dy, WIDE, TALL);
      const out = box.left < frame.left || box.right > frame.right || box.top < frame.top || box.bottom > frame.bottom;
      // Kreski krzywej podpis może dotknąć, ale woli nie.
      const crossed = spots.slice(1).some(([toX, toY], k) => [.2, .4, .6, .8].some((part) => meets(box, around(spots[k][0] + (toX - spots[k][0]) * part, spots[k][1] + (toY - spots[k][1]) * part, 3))));
      return (out ? 1e6 : 0) + placed.filter((other) => meets(box, other)).length * 1000 + (crossed ? 12 : 0) + n - (last[i] === n ? 6 : 0);
    });
    const best = cost.indexOf(Math.min(...cost));
    placed.push(around(x + SPOTS[best][0], y + SPOTS[best][1], WIDE, TALL));
    return best;
  });
}

/* ---- obrazek na kafelek ---- */

/** Krzywa bez podpisów i punkt, w którym wentylator jest teraz. */
export function thumb() {
  const [w, h] = [58, 30];
  const x = (heat) => 3 + ((clamp(heat, COOL, HOT) - COOL) / (HOT - COOL)) * (w - 6);
  const y = (speed) => h - 3 - (speed / 100) * (h - 6);
  const node = el("span", "thumbnail", { innerHTML: `<svg viewBox="0 0 ${w} ${h}" aria-hidden="true"><path class="under"/><path class="line"/><circle r="3"/></svg>` });
  const [under, line, dot] = node.firstElementChild.children;
  return {
    node,
    show(points, heat) {
      const path = `M3 ${y(points[0][1])}${points.map(([at, speed]) => `L${x(at)} ${y(speed)}`).join("")}H${w - 3}`;
      line.setAttribute("d", path);
      under.setAttribute("d", `${path}V${h}H3Z`);
      dot.toggleAttribute("hidden", heat === null);
      if (heat === null) return;
      dot.setAttribute("cx", x(heat));
      dot.setAttribute("cy", y(speedAt(points, heat)));
    },
  };
}

/* ---- wykres i liczby ---- */

/** `read` podaje to, co teraz widać: `{ key, points, floor, roof, border, heat, idle }`, a gdy krzywej nie ma, null.
 *  `change` dostaje nowe punkty, `soon` zapisuje je za chwilę, a `drop` od razu. `hold` wstrzymuje zapis, gdy punkt jest w ręku. */
export function createCurve({ read, change, soon, drop, hold }) {
  const [LEFT, TOP, EDGE, FOOT] = [44, 28, 12, 26]; // odstępy pola wykresu od brzegów; nad nim jest pasek z obecną temperaturą
  let [width, height] = [820, 300];
  let seen = null; // co jest narysowane
  let places = []; // gdzie stały podpisy
  const right = () => width - EDGE;
  const bottom = () => height - FOOT;
  const x = (heat) => LEFT + ((heat - COOL) / (HOT - COOL)) * (right() - LEFT);
  const y = (speed) => bottom() - (speed / 100) * (bottom() - TOP);

  const chart = el("div", "curve");
  chart.innerHTML = `<svg>
    <defs><linearGradient id="warmth" gradientUnits="userSpaceOnUse" y1="0" y2="0"><stop class="cool" offset=".3"/><stop class="warm" offset=".68"/><stop class="hot" offset=".92"/></linearGradient></defs>
    <g class="low"><rect/><path/></g><g class="scale"></g><path class="area"/><path class="line"/><text class="why" text-anchor="end"></text>
    <g class="now" hidden><path/><circle r="4.5"/><rect y="3" height="19" rx="9.5"/><text y="16.500" text-anchor="middle"></text></g><g class="points"></g></svg>`;
  const svg = chart.firstElementChild;
  const [warmth, low, scale, area, line, why, now, handles] = ["#warmth", ".low", ".scale", ".area", ".line", ".why", ".now", ".points"].map((name) => svg.querySelector(name));

  /** Tło zależy tylko od wielkości. Rysujemy w prawdziwych pikselach, żeby napisy nie rosły razem z oknem. */
  function lay() {
    svg.setAttribute("viewBox", `0 0 ${width} ${height}`);
    warmth.setAttribute("x1", LEFT);
    warmth.setAttribute("x2", right());
    const rows = [0, 25, 50, 75, 100].map((speed) => `<path class="grid" d="M${LEFT} ${y(speed)}H${right()}"/><text x="${LEFT - 9}" y="${y(speed) + 4}" text-anchor="end">${speed}%</text>`);
    const columns = [20, 40, 60, 80, 100].map((at) => `<text x="${x(at)}" y="${bottom() + 18}" text-anchor="${at === HOT ? "end" : "middle"}">${at}°C</text>`);
    scale.innerHTML = rows.join("") + columns.join("");
  }
  lay();
  new ResizeObserver(([{ contentRect }]) => {
    if (!contentRect.width || (contentRect.width === width && contentRect.height === height)) return;
    [width, height] = [contentRect.width, contentRect.height];
    places = [];
    lay();
    show();
  }).observe(chart);

  function show() {
    seen = read();
    if (!seen) return;
    const { points, floor, roof, border, heat, idle } = seen;
    chart.classList.toggle("idle", idle);
    const path = `M${LEFT} ${y(points[0][1])}${points.map(([at, speed]) => `L${x(at)} ${y(speed)}`).join("")}H${right()}`;
    line.setAttribute("d", path);
    area.setAttribute("d", `${path}V${bottom()}H${LEFT}Z`);
    for (const [name, value] of Object.entries({ x: LEFT, y: y(border), width: right() - LEFT, height: bottom() - y(border) })) low.firstElementChild.setAttribute(name, value);
    low.lastElementChild.setAttribute("d", `M${LEFT} ${y(border)}H${right()}`);
    put(why, !border ? "" : floor ? t(`Najmniej ${border}%`, `At least ${border}%`) : t("Karta decyduje sama", "The card decides"));
    why.setAttribute("x", right() - 12);
    why.setAttribute("y", bottom() - 10);

    now.toggleAttribute("hidden", heat === null);
    let pill = null;
    if (heat !== null) {
      const across = x(clamp(heat, COOL, HOT));
      const [ray, dot, back, label] = now.children;
      const middle = clamp(across, LEFT + 38, right() - 38);
      ray.setAttribute("d", `M${across} 22V${bottom()}`);
      dot.setAttribute("cx", across);
      dot.setAttribute("cy", y(speedAt(points, heat)));
      back.setAttribute("x", middle - 38);
      back.setAttribute("width", 76);
      label.setAttribute("x", middle);
      put(label, `${t("teraz", "now")} ${heat}°C`);
      pill = around(middle, 12.5, 80, 22);
    }

    if (handles.childElementCount !== points.length) {
      handles.replaceChildren(...points.map((_, i) => handle(i)));
      numbers.replaceChildren(...points.map((_, i) => cell(i)));
      places = [];
    }
    const note = why.textContent && around(right() - 12 - why.textContent.length * 3.2, bottom() - 14, why.textContent.length * 6.4 + 8, 18);
    places = arrange(points.map(([at, speed]) => [x(at), y(speed)]), { left: LEFT + 2, right: width - 1, top: 1, bottom: bottom() - 1 }, [pill, note].filter(Boolean), places);
    points.forEach(([at, speed], i) => {
      const node = handles.children[i];
      const auto = speed < border ? t(", karta decyduje sama", ", the card decides itself") : "";
      const looks = { transform: `translate(${x(at)} ${y(speed)})`, "aria-valuemin": floor, "aria-valuemax": roof, "aria-valuenow": speed, "aria-valuetext": t(`${at}°C: ${speed}% obrotów${auto}`, `${at}°C: ${speed}% speed${auto}`) };
      for (const [name, value] of Object.entries(looks)) node.setAttribute(name, value);
      const [dx, dy] = SPOTS[places[i]];
      const [lead, label] = [node.querySelector(".lead"), node.querySelector("text")];
      lead.setAttribute("d", Math.hypot(dx, dy) > 40 ? `M0 0L${dx} ${dy}` : ""); // daleki podpis łączy z punktem kreska
      label.setAttribute("transform", `translate(${dx} ${dy})`);
      put(label.children[0], `${speed}%`);
      put(label.children[1], `${at}°`);
      numbers.children[i].tell(points, i);
    });
  }

  const shift = (points, index, heat, speed) => change(move(points, index, heat, speed, seen.floor, seen.roof));
  /** Ten sam punkt świeci na wykresie i wśród liczb. */
  function light(node, index) {
    const mark = (on) => [handles, numbers].forEach((box) => box.children[index]?.classList.toggle("lit", on));
    for (const name of ["pointerenter", "focusin"]) node.addEventListener(name, () => mark(true));
    for (const name of ["pointerleave", "focusout"]) node.addEventListener(name, () => mark(false));
  }

  function handle(index) {
    const node = document.createElementNS("http://www.w3.org/2000/svg", "g");
    node.innerHTML = '<path class="lead"/><circle class="grip" r="17"/><circle r="6"/><text text-anchor="middle"><tspan x="0" y="-1"></tspan><tspan x="0" y="11"></tspan></text>';
    for (const [name, value] of Object.entries({ tabindex: 0, role: "slider", "aria-label": t(`Punkt ${index + 1}`, `Point ${index + 1}`) })) node.setAttribute(name, value);
    light(node, index);

    node.addEventListener("pointerdown", (event) => {
      if (event.button) return;
      typing()?.take(); // inaczej ruch zacząłby od krzywej sprzed wpisania
      node.setPointerCapture(event.pointerId);
      hold();
      const { key, points: before } = seen; // liczymy od początku ruchu, więc podniesieni sąsiedzi wracają na miejsce
      const frame = svg.getBoundingClientRect();
      const zoom = width / frame.width;
      const drag = ({ clientX, clientY }) => {
        if (read()?.key !== key) return; // gniazdo może zniknąć w trakcie ruchu, np. na czas gry
        const at = COOL + (((clientX - frame.left) * zoom - LEFT) / (right() - LEFT)) * (HOT - COOL);
        shift(before, index, at, ((bottom() - (clientY - frame.top) * zoom) / (bottom() - TOP)) * 100);
      };
      const leave = () => {
        node.classList.remove("held");
        node.removeEventListener("pointermove", drag);
        drop();
      };
      node.classList.add("held");
      node.addEventListener("pointermove", drag);
      node.addEventListener("lostpointercapture", leave, { once: true });
    });

    node.addEventListener("keydown", (event) => {
      const step = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] }[event.key];
      if (!step) return;
      event.preventDefault();
      const [at, speed] = seen.points[index];
      shift(seen.points, index, at + step[0], speed + step[1]);
      soon();
    });
    return node;
  }

  /* Te same punkty jako liczby. */
  const numbers = el("div", "numbers", { role: "group", ariaLabel: t("Punkty krzywej", "Points of the curve") });

  /** Pole z liczbą. Strzałki działają od razu, a wpisywana liczba dopiero po Enterze albo po wyjściu z pola: „7” na drodze do „75” to jeszcze nie zmiana. */
  function field(index, part, name, unit) {
    const box = el("label", "entry", { title: name });
    const input = el("input", "", { type: "number", step: 1, ariaLabel: t(`Punkt ${index + 1}: ${name.toLowerCase()}`, `Point ${index + 1}: ${name.toLowerCase()}`) });
    let typed = false;
    const take = () => {
      const [value, now] = [input.valueAsNumber, seen.points[index]];
      typed = false;
      if (Number.isFinite(value) && Math.round(value) !== now[part]) {
        shift(seen.points, index, part ? now[0] : value, part ? value : now[1]);
        soon();
      }
      write(seen.points[index][part]);
    };
    const write = (value) => input.value !== String(value) && (input.value = value);
    input.addEventListener("input", ({ inputType }) => (inputType ? (typed = true) : take()));
    input.addEventListener("change", take);
    input.addEventListener("focus", () => input.select());
    input.addEventListener("keydown", ({ key }) => key === "Enter" && (take(), input.select()));
    input.addEventListener("wheel", () => input.blur(), { passive: true }); // kółko ma przewijać stronę, a nie zmieniać obroty
    box.append(input, el("span", "", { textContent: unit }));
    return {
      box,
      input,
      take: () => typed && take(),
      undo() {
        const was = typed;
        typed = false;
        if (was) write(seen.points[index][part]);
        return was;
      },
      tell(value, low, high) {
        [input.min, input.max] = [low, high];
        if (!typed) write(value);
      },
    };
  }

  function cell(index) {
    const node = el("div", "cell");
    const [heat, speed] = [field(index, 0, t("Temperatura", "Temperature"), "°C"), field(index, 1, t("Obroty", "Speed"), "%")];
    node.append(heat.box, speed.box);
    light(node, index);
    node.fields = [heat, speed];
    node.tell = (points, i) => {
      heat.tell(points[i][0], ...room(points, i));
      speed.tell(points[i][1], seen.floor, seen.roof);
    };
    return node;
  }
  const typing = () => [...numbers.children].flatMap(({ fields }) => fields).find(({ input }) => input === document.activeElement);

  return {
    chart,
    numbers,
    show,
    /** Liczba, której nie zatwierdzono, też ma się zapisać, gdy strona znika. */
    settle: () => seen && typing()?.take(),
    /** Porzuca wpisywaną liczbę. Zwraca, czy było co porzucać. */
    undo: () => Boolean(typing()?.undo()),
  };
}
