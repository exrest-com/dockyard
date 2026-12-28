/** Wygląd agentów OpenBota, w Centrum. OpenBot go nie podaje, więc człowiek wkleja zrzut ekranu albo wybiera plik.
 *
 *  const faces = createFaces({ say, changed });
 *  `changed(są)` woła, gdy pojawią się albo znikną agenci */
import { el, invoke, listen } from "./common.js";
import { cutout } from "./cutout.js";
import { faceOf, hasPicture, onFaces } from "./openbot-faces.js";
import { t } from "./words.js";

export function createFaces({ say, changed }) {
  const node = el("div", "faces-look");
  const grid = el("div", "faces-grid", { role: "radiogroup", ariaLabel: t("Agent", "Agent") });
  const file = el("input", "", { type: "file", accept: "image/*", hidden: true });
  const pick = el("button", "quiet", { type: "button", textContent: t("Wybierz plik", "Choose a file") });
  const back = el("button", "quiet", { type: "button", textContent: t("Przywróć rysunek", "Use the drawing again") });
  const tip = el("p", "tip", { textContent: t(
    "OpenBot nie podaje, jak wyglądają jego agenci. Zrób więc zrzut postaci w OpenBocie (Win+Shift+S), wybierz tu agenta i naciśnij Ctrl+V. Jednolite tło zniknie samo.",
    "OpenBot does not say what its agents look like. So take a screenshot of the character in OpenBot (Win+Shift+S), select the agent here and press Ctrl+V. A plain background goes away by itself.",
  ) });
  const acts = el("div", "faces-acts");
  acts.append(pick, back, file);
  node.append(grid, acts, tip);

  let agents = [];
  let chosen = null;
  let drawn = "";
  const named = (agent) => agent.name ?? t("Agent bez nazwy", "Unnamed agent");

  function draw(force = false) {
    if (!agents.some(({ id }) => id === chosen)) chosen = agents[0]?.id ?? null;
    const key = agents.map((agent) => `${agent.id} ${named(agent)}`).join("\n");
    if (force || key !== drawn) {
      drawn = key;
      const held = grid.contains(document.activeElement);
      grid.replaceChildren(...agents.map((agent) => {
        const one = el("button", "face-pick", { type: "button", title: named(agent) });
        one.setAttribute("role", "radio");
        one.dataset.id = agent.id;
        one.append(faceOf({ id: agent.id }), el("span", "", { textContent: named(agent) }));
        one.addEventListener("click", () => choose(agent.id));
        return one;
      }));
      if (held) queueMicrotask(() => current()?.focus({ preventScroll: true }));
    }
    for (const one of grid.children) {
      one.ariaChecked = String(one.dataset.id === chosen);
      one.tabIndex = one.dataset.id === chosen ? 0 : -1;
    }
    back.hidden = !chosen || !hasPicture(chosen);
    changed(agents.length > 0);
  }
  const current = () => [...grid.children].find((one) => one.dataset.id === chosen);
  function choose(id) {
    chosen = id;
    draw();
    current()?.focus({ preventScroll: true });
  }

  const send = (id, image) => invoke("openbot_face", { id, image }).then(() => say(""), (reason) => say(String(reason)));
  async function take(from) {
    const id = chosen; // obrazek może się długo wczytywać, a ktoś wybierze w tym czasie innego agenta
    if (!from || !id) return;
    try {
      await send(id, await cutout(from));
    } catch (reason) {
      say(String(reason));
    }
  }

  grid.addEventListener("keydown", (event) => {
    const way = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[event.key];
    if (!way) return;
    event.preventDefault();
    const at = agents.findIndex(({ id }) => id === chosen);
    choose(agents[(at + way + agents.length) % agents.length].id);
  });
  pick.addEventListener("click", () => file.click());
  back.addEventListener("click", () => {
    send(chosen, null);
    current()?.focus({ preventScroll: true });
  });
  file.addEventListener("change", () => {
    const [one] = file.files;
    file.value = "";
    take(one);
  });
  addEventListener("paste", (event) => {
    if (!node.checkVisibility() || event.target.closest?.("input, textarea")) return;
    const image = [...(event.clipboardData?.files ?? [])].find(({ type }) => type.startsWith("image/"));
    if (!image) return say(t("W schowku nie ma obrazka.", "There is no picture in the clipboard."));
    event.preventDefault();
    take(image);
  });

  onFaces(() => draw(true));
  let told = false;
  const learn = (view) => {
    agents = [...(view?.agents ?? [])].sort((a, b) => named(a).localeCompare(named(b)));
    draw();
  };
  listen("openbot", ({ payload }) => {
    told = true;
    learn(payload);
  }).then(() => invoke("openbot_state")).then((view) => told || learn(view), () => {});
  return { node };
}
