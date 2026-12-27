/** Zegary obciążenia komputera: na pasku albo w okienku z ukrytymi ikonami. */
import { el, invoke, listen } from "./common.js";
import { glide } from "./pace.js";
import { locale, t } from "./words.js";

const gigabytes = new Intl.NumberFormat(locale, { maximumFractionDigits: 0 });
const precise = new Intl.NumberFormat(locale, { maximumFractionDigits: 1 });
const size = (bytes) => {
  const value = bytes / 2 ** 30;
  return value < 1000 ? `${(value < 100 ? precise : gigabytes).format(value)} GB` : `${precise.format(value / 1024)} TB`;
};
const share = ({ used, total }) => (total ? Math.round((used / total) * 100) : 0);

const CIRCLE = `<svg viewBox="0 0 54 54" aria-hidden="true"><circle class="track" cx="27" cy="27" r="24"/><circle class="arc none" cx="27" cy="27" r="24" pathLength="100"/></svg>`;

/** `warm` i `hot` to progi, od których kółko zmienia kolor. `calm`: na pasku, gdzie zegar zmienia się cały dzień, rusza się oszczędniej (`glide`). */
export function meter(name, { unit = "%", warm = 85, hot = 95, low = 0, high = 100, heat = false, calm = false, tag = "button" } = {}) {
  const node = el(tag, "meter");
  if (heat) node.classList.add("heat");
  node.innerHTML = `<div class="ring">${CIRCLE}<b></b></div><span>${name}</span>`;
  const [arc, number] = [node.querySelector(".arc"), node.querySelector("b")];
  let shown = null;
  let run = 0;
  let written = null;
  const write = (value) => {
    if (value === written) return;
    written = value;
    number.innerHTML = `${value}<small>${unit}</small>`;
  };
  const partOf = (value) => (value === null ? 0 : Math.min(100, Math.max(0, ((value - low) / (high - low)) * 100)));
  const move = calm && glide((value) => {
    write(Math.round(value));
    node.style.setProperty("--part", partOf(value).toFixed(1));
  }, { from: low });

  /** Liczba dochodzi do nowej razem z łukiem. */
  function count(value) {
    cancelAnimationFrame(run);
    const [from, start] = [shown ?? 0, performance.now()];
    shown = value;
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) return write(value);
    const step = (now) => {
      const part = Math.min(1, Math.max(0, now - start) / 420);
      write(Math.round(from + (value - from) * (1 - (1 - part) ** 3)));
      if (part < 1) run = requestAnimationFrame(step);
    };
    step(start);
  }

  return {
    node,
    /** `limits` to progi, gdy nie są stałe: limity Claude podaje sam Claude Code. */
    set(value, title, limits) {
      const [from, over] = limits ?? [warm, hot];
      node.title = title;
      node.ariaLabel = `${name}: ${title}`;
      node.classList.toggle("warm", value !== null && value >= from && value < over);
      node.classList.toggle("hot", value !== null && value >= over);
      const part = partOf(value);
      arc.classList.toggle("none", part < 1);
      if (move) {
        if (value !== shown) move((shown = value));
        if (value !== null) return;
      }
      node.style.setProperty("--part", part.toFixed(1));
      if (value !== null && value !== shown) count(value);
    },
    miss() {
      cancelAnimationFrame(run);
      shown = written = null;
      number.textContent = "–";
    },
    reset() {
      shown = null;
      node.style.setProperty("--part", 0);
    },
  };
}

const HEAT = { unit: "°", low: 25, high: 100, heat: true };

/** `names` to podpisy: procesor, pamięć, dysk, temperatura procesora i karty. `open` otwiera miejsce, którego
 *  dotyczy zegar, a `resized` woła, gdy przybyło lub ubyło zegara. */
export function createMeters(names, { every, open, resized = () => {}, calm = false }) {
  const [cpu, memory, disk, cpuHeat, gpuHeat] = [
    meter(names[0], { calm }),
    meter(names[1], { calm }),
    meter(names[2], { calm }),
    meter(names[3], { ...HEAT, warm: 85, hot: 92, calm }),
    meter(names[4], { ...HEAT, warm: 80, hot: 88, calm }),
  ];
  const all = [cpu, memory, disk, cpuHeat, gpuHeat];
  for (const one of [cpu, memory]) one.node.addEventListener("click", () => invoke("system", { action: "tasks" }));
  disk.node.addEventListener("click", () => open("ms-settings:storagesense"));
  // Temperatury procesora Windows zwykle nie zdradza, a zegar bez odczytu tylko zajmowałby miejsce.
  let known = false;
  let wanted = {}; // nazwa zegara z src/load.rs → czy ma być widoczny
  const gauges = { cpu, memory, disk, cpu_heat: cpuHeat, gpu_heat: gpuHeat };
  function dress() {
    let changed = false;
    for (const [name, { node }] of Object.entries(gauges)) {
      const hidden = wanted[name] === false || (name === "cpu_heat" && !known);
      changed ||= node.hidden !== hidden;
      node.hidden = hidden;
    }
    return changed;
  }
  dress();
  const choose = (next) => {
    wanted = next ?? {};
    if (dress()) resized();
  };
  let told = false; // zdarzenie jest nowsze od pierwszego odczytu
  listen("gauges", ({ payload }) => {
    told = true;
    choose(payload);
  }).then(() => invoke("gauges_state")).then((first) => told || choose(first), (reason) => console.error(reason));

  function show(load) {
    cpu.set(load.cpu, t(`Procesor pracuje na ${load.cpu}%`, `Processor at ${load.cpu}%`));
    memory.set(share(load.memory), t(`Pamięć: zajęte ${size(load.memory.used)} z ${size(load.memory.total)}`, `Memory: ${size(load.memory.used)} used of ${size(load.memory.total)}`));

    const lines = load.disks.map((one) => t(`${one.letter}: zajęte ${share(one)}%, wolne ${size(one.total - one.used)}`, `${one.letter}: ${share(one)}% used, ${size(one.total - one.used)} free`));
    const system = load.disks.find(({ letter }) => letter === "C") ?? load.disks[0];
    if (system) disk.set(share(system), lines.join("\n"));

    known = load.cpu_heat !== null;
    if (known) cpuHeat.set(load.cpu_heat, t(`Temperatura procesora: ${load.cpu_heat}°C`, `Processor temperature: ${load.cpu_heat}°C`));
    if (dress()) resized();
    if (load.gpu) gpuHeat.set(load.gpu.heat, t(`Temperatura ${load.gpu.name}: ${load.gpu.heat}°C`, `${load.gpu.name} temperature: ${load.gpu.heat}°C`));
    else {
      gpuHeat.set(null, t("Karta graficzna nie podaje temperatury", "The graphics card does not report a temperature"));
      gpuHeat.miss();
    }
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
    if (mine === turn) timer = setTimeout(measure, every, mine);
  }

  return {
    nodes: all.map(({ node }) => node),
    start() {
      clearTimeout(timer);
      measure((turn += 1));
    },
    stop() {
      turn += 1;
      clearTimeout(timer);
    },
    reset: () => all.forEach((one) => one.reset()),
  };
}
