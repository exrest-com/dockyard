// Dymek z podpowiedzią przy pasku, półce i doku. Okno jest większe od dymku, a program przycina je do niego (src/tip.rs).
import { invoke, listen } from "./common.js";
import { bubble, fill } from "./tips.js";

const GAP = 8; // między paskiem a dymkiem
const EDGE = 6; // od brzegu ekranu
const calm = matchMedia("(prefers-reduced-motion: reduce)");
const node = bubble();
document.body.append(node);
let shown = 0;

function show(view) {
  if (!view || view.number < shown) return; // odpowiedź na pytanie mogła przyjść po nowszym zdarzeniu
  const fresh = performance.now();
  shown = view.number;
  fill(node, view.text);
  const { width, height } = node.getBoundingClientRect();
  const along = (middle, size, room) => Math.max(EDGE, Math.min(middle - size / 2, room - EDGE - size));
  const x = view.side === "left" ? GAP : view.side === "right" ? view.width - GAP - width : along(view.x, width, view.width);
  const y = view.side === "top" ? GAP : view.side === "bottom" ? view.height - GAP - height : along(view.y, height, view.height);
  Object.assign(node.style, { left: `${x}px`, top: `${y}px` });
  if (!calm.matches && fresh - (show.last ?? -1000) > 500) node.animate([{ opacity: 0 }, { opacity: 1 }], 110);
  show.last = fresh;
  invoke("tip_drawn", { number: view.number, frame: { x, y, width, height } });
}

await listen("tip", ({ payload }) => show(payload));
show(await invoke("tip_state"));
