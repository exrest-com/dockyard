/** OpenBot na pasku: same twarze agentów, tyle, ile się zmieści. Co robią, mówi dymek. Gdy agentów nie widać, jest znak z kropką, a obok nazwa i czy działa. */
import { el, invoke, listen } from "./common.js";
import { faceOf, onFaces } from "./openbot-faces.js";
import { lively } from "./openbot-life.js";
import { about, alive, doing, line, SIGN, urgency } from "./openbot-words.js";
import { t } from "./words.js";

/** Połowa odstępu między twarzami (`gap` w ui/panel.css). */
const AROUND = 2;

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
  let unread = []; // kto odpowiedział, a nikt tego jeszcze nie widział
  let seen = []; // agenci w kolejności twarzy
  let turns = []; // które miejsce ma każdy z nich, gdy wszyscy się nie mieszczą
  let shown = new Set(); // czyje twarze widać
  let talking = null; // o kim jest teraz otwarte okienko
  const nodes = [];
  const more = el("i", "", { hidden: true });
  const known = { key: "", list: [] };

  /** Szerokości z coraz mniejszą liczbą twarzy: najpierw wszystkie, na końcu jedna i „+4”. Bez agentów `null`. `key` zmienia się z wyglądem paska. */
  function widths(key) {
    if (!nodes.length) return null;
    if (known.key !== key) {
      show(nodes.length);
      const whole = box.getBoundingClientRect().width;
      known.list = [whole];
      if (nodes.length > 1) {
        const step = nodes[1].offsetLeft - nodes[0].offsetLeft;
        show(nodes.length - 1);
        const count = box.getBoundingClientRect().width - whole + step + (nodes.length > 10 ? 7 : 0); // „+12” jest szersze od „+1”
        for (let gone = 1; gone < nodes.length; gone += 1) known.list.push(Math.ceil(whole - gone * step + count));
      }
      known.key = key;
    }
    return known.list;
  }

  /** Pokazuje `count` najpilniejszych twarzy, każdą na jej stałym miejscu. Sama jedna twarz (`alone`) nie ma obok liczby. */
  function show(count, alone = false) {
    nodes.forEach((node, i) => (node.hidden = turns[i] >= count));
    shown = new Set(seen.filter((agent, i) => turns[i] < count).map(({ id }) => id));
    more.hidden = alone || count >= nodes.length;
    more.textContent = `+${nodes.length - count}`;
  }

  /** Zwraca, czy coś się zmieniło, a z tym być może szerokość. */
  function drawFaces() {
    // Twarze stoją według nazw i nie zamieniają się miejscami, gdy ktoś zaczyna albo kończy pracę: inaczej rozmowa otwarta nad twarzą zostałaby nad cudzą.
    // Gdy wszystkie się nie mieszczą, kto już stoi, zostaje. Miejsca ustępuje tylko pilniejszemu, a ten, z kim się rozmawia, nikomu.
    const list = [...(view?.agents ?? [])].sort((a, b) => (a.name ?? "").localeCompare(b.name ?? "") || a.id.localeCompare(b.id));
    const rank = (agent) => (agent.id === talking ? -1 : unread.includes(agent.id) ? 0 : urgency(agent));
    const urgent = [...list].sort((a, b) => rank(a) - rank(b) || shown.has(b.id) - shown.has(a.id));
    seen = list;
    turns = list.map((agent) => urgent.indexOf(agent));
    const now = new Date();
    const next = list.map(({ id, status }) => `${id} ${status} ${unread.includes(id)}`).join("\n");
    const changed = next !== drawn;
    if (changed) {
      drawn = next;
      list.forEach((agent, i) => (nodes[i] = faceOf(agent)).style.setProperty("--turn", Math.min(i, 8)));
      list.forEach(({ id }, i) => nodes[i].classList.toggle("unread", unread.includes(id)));
      nodes.length = list.length;
      faces.replaceChildren(...nodes, more);
      [faces.hidden, bot.hidden, names.hidden] = [!list.length, Boolean(list.length), Boolean(list.length)];
      known.key = "";
    }
    // Każdy agent ma własny dymek.
    list.forEach((agent, i) => {
      const title = [agent.name ?? t("Agent bez nazwy", "Unnamed agent"), doing(agent, now), unread.includes(agent.id) && t("nowa odpowiedź", "new answer")].filter(Boolean).join(", ");
      if (nodes[i].title !== title) nodes[i].title = title;
    });
    return changed;
  }

  function draw() {
    const now = new Date();
    box.classList.toggle("running", alive(view));
    const title = about(view, now);
    if (box.title !== title) [box.title, box.ariaLabel] = [title, title.replaceAll("\n", ". ")];
    box.classList.toggle("away", Boolean(view?.trouble));
    const [name, what] = ["OpenBot", view?.agents?.length ? "" : line(view, now)];
    const same = !drawFaces() && name === who.textContent && what === text.textContent;
    if (!same) {
      [who.textContent, text.textContent] = [name, what];
      resized();
    }
    move();
  }

  onFaces(() => {
    drawn = "";
    draw();
  });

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
  let heard = false;
  const count = (list) => {
    unread = list ?? [];
    draw();
  };
  listen("openbot-unread", ({ payload }) => {
    heard = true;
    count(payload);
  }).then(() => invoke("openbot_unread")).then((list) => heard || count(list), () => {});

  listen("openbot-about", ({ payload }) => {
    talking = payload;
    draw();
    resized();
  });

  /** Kliknięty agent i jego twarz, bo rozmowa staje właśnie przy niej. Liczy się też kawałek pola nad twarzą, pod nią i obok.
   *  Agenci z tego komputera poleceń stąd nie przyjmują. */
  function faceAt({ target, clientX, detail }) {
    if (!view?.server) return null;
    let at = nodes.findIndex((node) => node.contains(target));
    // `detail` klawiatury to zero i wtedy miejsce nic nie znaczy.
    if (at < 0 && detail) at = nodes.findIndex((node) => {
      const { left, right, width } = node.getBoundingClientRect();
      return width && clientX >= left - AROUND && clientX < right + AROUND;
    });
    return at < 0 ? null : { id: seen[at].id, node: nodes[at] };
  }
  return { draw, widths, show, faceAt, move };
}
