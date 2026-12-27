/**
 * Twarze agentów OpenBota, wspólne dla paska i okienka. OpenBot nie mówi, jak wyglądają u niego, więc rysujemy własne:
 * kształt, kolor i oczy wynikają z numeru agenta, dlatego ten sam agent wygląda wszędzie i zawsze tak samo.
 * Człowiek może wkleić w Centrum obrazek agenta albo wskazać folder z obrazkami i wtedy widać obrazek (src/openbot/faces.rs).
 */
import { el, invoke, listen } from "./common.js";
import { pace } from "./pace.js";

const BODIES = [
  '<circle cx="12" cy="12" r="10"/>',
  '<rect x="2.5" y="2.5" width="19" height="19" rx="6.5"/>',
  '<path d="M2.500 12a9.500 9.500 0 0 1 19 0v6.500a3 3 0 0 1-3 3h-13a3 3 0 0 1-3-3z"/>',
  '<path d="M10 3.200a4 4 0 0 1 4 0l5 2.900a4 4 0 0 1 2 3.500v4.800a4 4 0 0 1-2 3.500l-5 2.900a4 4 0 0 1-4 0l-5-2.900a4 4 0 0 1-2-3.500V9.600a4 4 0 0 1 2-3.500z"/>',
  '<rect x="1.500" y="4.500" width="21" height="15" rx="7.500"/>',
  '<path d="M9.200 3.200a4 4 0 0 1 5.600 0l6 6a4 4 0 0 1 0 5.600l-6 6a4 4 0 0 1-5.600 0l-6-6a4 4 0 0 1 0-5.600z"/>',
];
const EYES = [
  '<path d="M9 10.600v2.800M15 10.600v2.800"/>',
  '<path d="M9 12h.01M15 12h.01"/>',
  '<path d="M7.900 12.800q1.100-2 2.200 0M13.900 12.800q1.100-2 2.200 0"/>',
  '<path d="M8.200 12h1.600M14.200 12h1.600"/>',
];
const COLORS = ["#6ea8fe", "#4fc7b4", "#b08cf0", "#ef8fb7", "#7ccf7a", "#5cc3e8", "#8f97f5", "#d29be0"];

/** Liczba z numeru agenta. `salt` sprawia, że kształt, kolor i oczy nie idą w parze. */
function pick(list, id, salt) {
  let sum = salt;
  for (const letter of id) sum = (sum * 31 + letter.codePointAt(0)) % 1_000_003;
  return list[sum % list.length];
}

let pictures = {};
const watching = new Set();
let turn = 0;
/** Pyta o obrazki jeszcze raz. Gdy w folderze coś się zmieniło, Rust powie o tym pozostałym stronom. */
export async function load() {
  const mine = (turn += 1);
  const found = await invoke("openbot_faces").catch(() => null);
  if (mine !== turn || !found || JSON.stringify(found) === JSON.stringify(pictures)) return;
  pictures = found;
  for (const tell of watching) tell();
}
listen("openbot-faces", load);
load();

/** Woła `tell` po każdej zmianie obrazków. */
export const onFaces = (tell) => watching.add(tell);
const hasPicture = (id) => Object.hasOwn(pictures, id);

export function faceOf({ id, status }) {
  if (hasPicture(id)) {
    const face = el("span", `bot-face picture ${status ?? ""}`);
    face.append(el("img", "", { src: pictures[id], alt: "", draggable: false }));
    return face;
  }
  const face = el("span", `bot-face ${status ?? ""}`, { innerHTML: `<svg viewBox="0 0 24 24" aria-hidden="true"><g class="body">${pick(BODIES, id, 7)}</g><g class="look">${pick(EYES, id, 101)}</g></svg>` });
  face.style.setProperty("--skin", pick(COLORS, id, 53));
  return face;
}

const GLANCES = ["-1.6px", "0px", "1.6px", "0px"];
const calm = matchMedia("(prefers-reduced-motion: reduce)");

/**
 * Pracujący agenci rozglądają się, a zwrócona funkcja sprawdza, czy jest komu i po co. Gdy pudełka nie widać, ruch
 * kończy się sam i wraca przy następnym sprawdzeniu. Oczy przeskakują co chwilę, zamiast płynąć, bo płynny ruch rysowałby się bez przerwy.
 */
export function lively(box) {
  let stop = null;
  let step = 0;
  const isSeen = () => box.checkVisibility({ visibilityProperty: true });
  function check(open = true) {
    const wanted = open && !calm.matches && isSeen() && Boolean(box.querySelector(".bot-face.working"));
    if (wanted === Boolean(stop)) return;
    stop?.();
    stop = wanted ? pace(glance, 1200) : null;
    if (!stop) box.style.removeProperty("--glance");
  }
  function glance() {
    if (isSeen()) box.style.setProperty("--glance", GLANCES[step++ % GLANCES.length]);
    else check(false);
  }
  return check;
}
