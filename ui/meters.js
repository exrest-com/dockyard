/** Zegary obciążenia komputera: na pasku albo w okienku z ukrytymi ikonami. */
import { el, invoke } from "./common.js";

const gigabytes = new Intl.NumberFormat("pl", { maximumFractionDigits: 0 });
const precise = new Intl.NumberFormat("pl", { maximumFractionDigits: 1 });
const size = (bytes) => {
  const value = bytes / 2 ** 30;
  return value < 1000 ? `${(value < 100 ? precise : gigabytes).format(value)} GB` : `${precise.format(value / 1024)} TB`;
};
const share = ({ used, total }) => (total ? Math.round((used / total) * 100) : 0);

const CIRCLE = `<svg viewBox="0 0 54 54" aria-hidden="true"><circle class="track" cx="27" cy="27" r="24"/><circle class="arc none" cx="27" cy="27" r="24" pathLength="100"/></svg>`;
const PLUG = `<svg class="plug" viewBox="0 0 20 20" aria-hidden="true"><path d="M10 3v6.5M6.2 5.3a6.2 6.2 0 1 0 7.6 0"/></svg>`;

/** `warm` i `hot` to progi, od których kółko zmienia kolor. `calm`: liczba zmienia się od razu, bez odliczania. */
function meter(name, { unit = "%", warm = 85, hot = 95, low = 0, high = 100, heat = false, calm = false } = {}) {
  const node = el("button", "meter");
  if (heat) node.classList.add("heat");
  node.innerHTML = `<div class="ring">${CIRCLE}<b></b></div><span>${name}</span>`;
  const [arc, number] = [node.querySelector(".arc"), node.querySelector("b")];
  let shown = null;
  let run = 0;
  const write = (value) => {
    delete number.dataset.miss;
    number.innerHTML = `${value}<small>${unit}</small>`;
  };

  /** Liczba dochodzi do nowej razem z łukiem. */
  function count(value) {
    cancelAnimationFrame(run);
    const [from, start] = [shown ?? 0, performance.now()];
    shown = value;
    if (calm || matchMedia("(prefers-reduced-motion: reduce)").matches) return write(value);
    const step = (now) => {
      const part = Math.min(1, Math.max(0, now - start) / 420);
      write(Math.round(from + (value - from) * (1 - (1 - part) ** 3)));
      if (part < 1) run = requestAnimationFrame(step);
    };
    step(start);
  }

  return {
    node,
    set(value, title) {
      node.title = title;
      node.ariaLabel = `${name}: ${title}`;
      node.classList.toggle("warm", value !== null && value >= warm && value < hot);
      node.classList.toggle("hot", value !== null && value >= hot);
      const part = value === null ? 0 : Math.min(100, Math.max(0, ((value - low) / (high - low)) * 100));
      arc.classList.toggle("none", part < 1);
      node.style.setProperty("--part", part.toFixed(1));
      if (value !== null && value !== shown) count(value);
    },
    /** Brak odczytu: kreska albo znak, że da się go włączyć. */
    miss(plug) {
      cancelAnimationFrame(run);
      shown = null;
      const wanted = plug ? PLUG : "–";
      if (number.dataset.miss !== wanted) number.innerHTML = number.dataset.miss = wanted;
    },
    reset() {
      shown = null;
      delete number.dataset.miss;
      node.style.setProperty("--part", 0);
    },
  };
}

const HEAT = { unit: "°", low: 25, high: 100, heat: true };

/** `names` to podpisy: procesor, pamięć, dysk, temperatura procesora i karty. `open` otwiera program z zegara. */
export function createMeters(names, { every, open, calm = false }) {
  const [cpu, memory, disk, cpuHeat, gpuHeat] = [
    meter(names[0], { calm }),
    meter(names[1], { calm }),
    meter(names[2], { calm }),
    meter(names[3], { ...HEAT, warm: 85, hot: 92, calm }),
    meter(names[4], { ...HEAT, warm: 80, hot: 88, calm }),
  ];
  const all = [cpu, memory, disk, cpuHeat, gpuHeat];
  cpuHeat.node.classList.add("first-heat");
  for (const one of [cpu, memory]) one.node.addEventListener("click", () => invoke("system", { action: "tasks" }));
  disk.node.addEventListener("click", () => open("ms-settings:storagesense"));
  let helper = null;
  cpuHeat.node.addEventListener("click", () => helper && open(helper));

  function show(load) {
    helper = load.helper;
    cpu.set(load.cpu, `Procesor pracuje na ${load.cpu}%`);
    memory.set(share(load.memory), `Pamięć: zajęte ${size(load.memory.used)} z ${size(load.memory.total)}`);

    const lines = load.disks.map((one) => `${one.letter}: zajęte ${share(one)}%, wolne ${size(one.total - one.used)}`);
    const system = load.disks.find(({ letter }) => letter === "C") ?? load.disks[0];
    if (system) disk.set(share(system), lines.join("\n"));

    if (load.cpu_heat !== null) cpuHeat.set(load.cpu_heat, `Temperatura procesora: ${load.cpu_heat}°C`);
    else {
      cpuHeat.set(null, helper ? "Temperaturę procesora podaje MSI Afterburner. Kliknij, aby go włączyć." : "Windows nie podaje temperatury tego procesora");
      cpuHeat.miss(helper);
    }
    if (load.gpu) gpuHeat.set(load.gpu.heat, `Temperatura ${load.gpu.name}: ${load.gpu.heat}°C`);
    else {
      gpuHeat.set(null, "Karta graficzna nie podaje temperatury");
      gpuHeat.miss(false);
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
