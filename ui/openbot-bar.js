/** OpenBot na pasku: twarze agentów i to, co robią. Gdy ich nie widać, znak z kropką, a obok nazwa i czy działa. */
import { el, invoke, listen } from "./common.js";
import { faceOf, lively } from "./openbot-faces.js";
import { about, byUrgency, headline, SIGN } from "./openbot-words.js";

/** Tyle twarzy naraz. Resztę liczy „+2”. */
const SHOWN = 3;

/** `resized` woła, gdy zmienił się napis, a z nim szerokość, a `ready`, gdy już wiadomo, czy OpenBot działa. */
export function createOpenbot(box, resized, ready) {
  const bot = el("span", "bot", { innerHTML: `<svg viewBox="0 0 20 20" aria-hidden="true">${SIGN}</svg>` });
  const faces = el("span", "faces", { hidden: true });
  const who = el("b", "", { textContent: "OpenBot" });
  const text = el("small");
  const names = el("span", "names");
  names.append(who, text);
  box.append(bot, faces, names);
  const move = lively(box);
  let view = null;
  let drawn = "";

  /** Zwraca, czy coś się zmieniło, a z tym być może szerokość. */
  function drawFaces() {
    const list = byUrgency(view?.agents ?? []);
    const next = list.map(({ id, status }) => `${id} ${status}`).join("\n");
    if (next === drawn) return false;
    drawn = next;
    const rest = list.length - SHOWN;
    faces.replaceChildren(...list.slice(0, SHOWN).map(faceOf), ...(rest > 0 ? [el("i", "", { textContent: `+${rest}` })] : []));
    [faces.hidden, bot.hidden] = [!list.length, Boolean(list.length)];
    return true;
  }

  function draw() {
    const now = new Date();
    box.classList.toggle("running", Boolean(view?.running));
    const title = about(view, now);
    if (box.title !== title) [box.title, box.ariaLabel] = [title, title.replaceAll("\n", ". ")];
    const [name, what] = headline(view, now);
    const same = !drawFaces() && name === who.textContent && what === text.textContent;
    if (!same) {
      [who.textContent, text.textContent] = [name, what];
      box.classList.toggle("busy", name !== "OpenBot");
      resized();
    }
    move();
  }

  let told = false; // zdarzenie jest nowsze od pierwszego odczytu
  const take = (next) => {
    view = next;
    draw();
    if (view) ready();
  };
  listen("openbot", ({ payload }) => {
    told = true;
    take(payload);
  }).then(() => invoke("openbot_state")).then((first) => told || take(first), (reason) => console.error(reason));
  return { draw };
}
