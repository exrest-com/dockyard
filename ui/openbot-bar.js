/** OpenBot na pasku: znak z kropką, gdy działa, a obok nazwa i to, co ruszy jako następne. */
import { el, invoke, listen } from "./common.js";
import { about, line, SIGN } from "./openbot-words.js";

/** `resized` woła, gdy zmienił się napis, a z nim szerokość. */
export function createOpenbot(box, resized) {
  const bot = el("span", "bot", { innerHTML: `<svg viewBox="0 0 20 20" aria-hidden="true">${SIGN}</svg>` });
  const text = el("small");
  const names = el("span", "names");
  names.append(el("b", "", { textContent: "OpenBot" }), text);
  box.append(bot, names);
  let view = null;

  function draw() {
    const now = new Date();
    box.classList.toggle("running", Boolean(view?.running));
    const title = about(view, now);
    if (box.title !== title) [box.title, box.ariaLabel] = [title, title.replaceAll("\n", ". ")];
    const next = line(view, now);
    if (next === text.textContent) return;
    text.textContent = next;
    resized();
  }

  let told = false; // zdarzenie jest nowsze od pierwszego odczytu
  const take = (next) => {
    view = next;
    draw();
  };
  listen("openbot", ({ payload }) => {
    told = true;
    take(payload);
  }).then(() => invoke("openbot_state")).then((first) => told || take(first), (reason) => console.error(reason));
  return { draw };
}
