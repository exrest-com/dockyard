/** Wygląd agentów OpenBota, w Centrum. OpenBot go nie podaje, więc człowiek wskazuje folder z obrazkami dla wszystkich,
 *  a pojedynczemu agentowi wkleja zrzut ekranu albo wybiera plik.
 *
 *  const faces = createFaces({ row, say, changed });
 *  faces.ask();          // przy każdym otwarciu działu: w folderze mogło się coś zmienić
 *  `changed(są)` woła, gdy pojawią się albo znikną agenci */
import { el, invoke, listen } from "./common.js";
import { cutout } from "./cutout.js";
import { faceOf, load, onFaces } from "./openbot-faces.js";
import { lively } from "./openbot-life.js";
import { t } from "./words.js";

const FOLDER = '<path d="M3 6.200a1.700 1.700 0 0 1 1.700-1.700h3l1.700 2h5.900A1.700 1.700 0 0 1 17 8.200v5.600a1.700 1.700 0 0 1-1.700 1.700H4.700A1.700 1.700 0 0 1 3 13.800Z"/><path d="M8 10.600v.8M12 10.600v.8"/>';

export function createFaces({ row, say, changed }) {
  const node = el("div", "faces-look");
  const grid = el("div", "faces-grid", { role: "radiogroup", ariaLabel: t("Agent", "Agent") });
  const pick = el("button", "quiet", { type: "button", textContent: t("Wybierz plik", "Choose a file") });
  const back = el("button", "quiet", { type: "button", textContent: t("Usuń ten obrazek", "Remove this picture") });
  const tip = el("p", "tip", { textContent: t(
    "OpenBot nie podaje, jak wyglądają jego agenci. Folder da obrazek każdemu, także nowym: plik nazwany jak agent trafi do niego, a pozostali dostaną po jednym, zawsze tym samym. Jednego agenta zmienisz tutaj: zrób zrzut postaci w OpenBocie (Win+Shift+S), wybierz agenta i naciśnij Ctrl+V. Jednolite tło zniknie samo.",
    "OpenBot does not say what its agents look like. A folder gives everyone a picture, new agents too: a file named after an agent goes to that agent, and each of the others gets one that stays the same. To change a single agent, take a screenshot of the character in OpenBot (Win+Shift+S), select the agent here and press Ctrl+V. A plain background goes away by itself.",
  ) });
  const move = lively(grid);
  const acts = el("div", "faces-acts");
  acts.append(pick, back);

  /* ---- folder dla wszystkich ---- */

  const choose = el("button", "quiet", { type: "button" });
  const drop = el("button", "quiet", { type: "button", textContent: t("Nie używaj", "Stop using") });
  const both = el("div", "faces-folder");
  both.append(drop, choose);
  const shared = row(t("Obrazki z folderu", "Pictures from a folder"), "", FOLDER, both);
  const about = shared.querySelector("small");
  about.setAttribute("role", "status");
  const panel = el("div", "panel");
  panel.append(shared);
  let own = []; // kto ma obrazek wybrany przez człowieka
  let folder; // `undefined`: jeszcze nie wiadomo
  let asking = false;
  let turn = 0;
  async function learnFolder() {
    const mine = (turn += 1);
    const [from, chosenBy] = await Promise.all([invoke("openbot_folder"), invoke("openbot_faces_own")]).catch(() => [folder ?? null, own]);
    if (mine !== turn) return;
    [folder, own] = [from, chosenBy ?? []];
    dressFolder();
    draw();
  }
  function dressFolder() {
    panel.hidden = folder === undefined;
    const count = folder?.count;
    about.textContent = !folder ? t("Każdy agent dostanie z niego swój, także nowy", "Every agent gets its own from it, new ones too") : count ? `${folder.name}, ${t(`obrazki: ${count}`, count === 1 ? "1 picture" : `${count} pictures`)}` : `${folder.name}: ${t("nie ma tam teraz obrazków PNG", "there are no PNG pictures there now")}`;
    shared.title = folder?.path ?? "";
    choose.textContent = folder ? t("Zmień", "Change") : t("Wybierz folder", "Choose a folder");
    drop.hidden = !folder;
    for (const one of [choose, pick]) one.ariaDisabled = String(asking); // wyłączony guzik zgubiłby klawiaturę
  }
  async function change(command) {
    if (asking) return; // okno wyboru jest już otwarte
    asking = true;
    say("");
    dressFolder();
    await invoke(command).catch((reason) => say(String(reason)));
    asking = false;
    await learnFolder();
    if (drop.hidden && document.activeElement === document.body) choose.focus({ preventScroll: true });
  }
  choose.addEventListener("click", () => change("openbot_folder_pick"));
  drop.addEventListener("click", () => change("openbot_folder_drop"));
  dressFolder();
  node.append(grid, acts, panel, tip);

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
        one.addEventListener("click", () => select(agent.id));
        return one;
      }));
      if (held) queueMicrotask(() => current()?.focus({ preventScroll: true }));
    }
    for (const one of grid.children) {
      one.ariaChecked = String(one.dataset.id === chosen);
      one.tabIndex = one.dataset.id === chosen ? 0 : -1;
    }
    back.hidden = !own.includes(chosen);
    // Folder da się zmienić także wtedy, gdy OpenBot jest wyłączony i nikogo nie widać.
    grid.hidden = acts.hidden = !agents.length;
    move();
    changed(agents.length > 0 || Boolean(folder));
  }
  const current = () => [...grid.children].find((one) => one.dataset.id === chosen);
  function select(id) {
    chosen = id;
    draw();
    current()?.focus({ preventScroll: true });
  }

  const send = (id, image) => invoke("openbot_face", { id, image }).then(() => say(""), (reason) => say(String(reason)));
  /** Obrazek może się długo wczytywać, a ktoś wybierze w tym czasie innego agenta. */
  async function take(from, id = chosen) {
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
    select(agents[(at + way + agents.length) % agents.length].id);
  });
  /** Okno wyboru otwiera program, bo tylko on zobaczy, czy obok obrazka leżą oczy i miny. Taką postać zapisuje sam. */
  pick.addEventListener("click", async () => {
    const id = chosen;
    if (asking || !id) return;
    asking = true;
    say("");
    dressFolder();
    const still = await invoke("openbot_face_pick", { id }).catch((reason) => say(String(reason)));
    asking = false;
    dressFolder();
    if (!still) return;
    const text = atob(still);
    // Zdjęcia przeglądarka poznaje sama, a SVG tylko po nazwie rodzaju.
    const type = /^(\xef\xbb\xbf)?\s*</.test(text) ? "image/svg+xml" : "";
    take(new Blob([Uint8Array.from(text, (letter) => letter.charCodeAt(0))], { type }), id);
  });
  back.addEventListener("click", () => {
    send(chosen, null);
    current()?.focus({ preventScroll: true });
  });
  addEventListener("paste", (event) => {
    if (!node.checkVisibility() || event.target.closest?.("input, textarea")) return;
    const image = [...(event.clipboardData?.files ?? [])].find(({ type }) => type.startsWith("image/"));
    if (!image) return say(t("W schowku nie ma obrazka.", "There is no picture in the clipboard."));
    event.preventDefault();
    take(image);
  });

  onFaces(() => draw(true));
  listen("openbot-faces", learnFolder);
  learnFolder();
  let told = false;
  const learn = (view) => {
    agents = [...(view?.agents ?? [])].sort((a, b) => named(a).localeCompare(named(b)));
    draw();
  };
  listen("openbot", ({ payload }) => {
    told = true;
    learn(payload);
  }).then(() => invoke("openbot_state")).then((view) => told || learn(view), () => {});
  return {
    node,
    ask() {
      load();
      learnFolder();
    },
  };
}
