/**
 * Życie agentów OpenBota: mrugają, rozglądają się i podskakują, a po tym, jak się ruszają, widać, co robią. Pracujący
 * wodzi oczami i kiwa się, czekający na człowieka patrzy prosto i podskakuje, a ten, kto właśnie skończył, się cieszy.
 * Oczy idą też za kursorem. Obrazek bez osobnych oczu tylko się porusza.
 *
 * Nic nie płynie tu bez przerwy: każdy ruch jest krótki, rysuje się w rytmie paska (ui/pace.js), a między ruchami strona nie robi nic.
 */
import { pace } from "./pace.js";

const MOVING = 33; // milisekundy między klatkami ruchu
const RESTING = 240; // i między pytaniami, czy pora na następny
const MOST = 24; // tylu naraz się rusza, reszta stoi
const GLANCE = 140;
const BLINK = 200;
const SHUT = 0.35; // w tej części mrugnięcia oczy są zamknięte i wtedy zmienia się mina
const CHEER = 4500; // tyle cieszy się ten, kto skończył

const AROUND = [[0.9, -0.3], [-0.9, -0.3], [0.8, 0.5], [-0.8, 0.5], [0, -0.9]];
const BUSY = [[0.9, -0.9], [-0.9, -0.8], [0.8, 0.5], [-0.8, 0.5]];
const MOODS = { working: "working", needsPerson: "waiting", finished: "happy" };

const wave = (part, turns = 1) => Math.sin(part * Math.PI * turns);
/** Ruchy całej postaci. `part` idzie od 0 do 1, a na końcu wszystko wraca na miejsce. */
const BODY = {
  hop: { time: 520, at: (part) => part < 0.2 ? { tall: 1 - wave(part / 0.2) * 0.12 } : part < 0.75 ? { lift: wave((part - 0.2) / 0.55) * 20, tall: 1 + wave((part - 0.2) / 0.55) * 0.05 } : { tall: 1 - wave((part - 0.75) / 0.25) * 0.09 } },
  nod: { time: 460, at: (part) => ({ tall: 1 - wave(part) * 0.08 }) },
  sway: { time: 1100, at: (part) => ({ tilt: wave(part, 2) * 7 }) },
  lean: { time: 900, at: (part) => ({ tilt: wave(part) * 8 }) },
};

const calm = matchMedia("(prefers-reduced-motion: reduce)");
const between = (from, to) => from + Math.random() * (to - from);
/** Los, który nie odmawia dwa razy z rzędu, więc ruch nigdy nie ginie na długo. */
function lucky(agent, what, odds) {
  agent.missed[what] = !agent.missed[what] && Math.random() >= odds;
  return !agent.missed[what];
}
const one = (list) => list[Math.floor(Math.random() * list.length)];
const round = (number) => Math.round(number * 100) / 100;

function look(agent, to, now) {
  if (agent.to[0] === to[0] && agent.to[1] === to[1]) return;
  agent.from = gaze(agent, now);
  agent.to = to;
  agent.turned = now;
}
function gaze({ from, to, turned }, now) {
  const part = 1 - (1 - Math.min(1, (now - turned) / GLANCE)) ** 3;
  return from.map((start, i) => start + (to[i] - start) * part);
}
const blink = (agent, now) => (agent.eyes ? (agent.blinked = now) : move(agent, "nod", now));
const move = (agent, kind, now) => (agent.body = { ...BODY[kind], start: now });

/** Co agent zrobi teraz i kiedy znowu przyjdzie na niego pora. */
function plan(agent, now) {
  const away = agent.to[0] || agent.to[1];
  if (agent.status === "finished" || now < agent.cheer) {
    look(agent, [0, 0], now);
    move(agent, Math.random() < 0.7 ? "hop" : "sway", now);
    agent.next = now + between(900, 1500);
  } else if (agent.status === "working") {
    look(agent, one(BUSY.filter((to) => to !== agent.to)), now);
    if (lucky(agent, "nod", 0.4)) move(agent, "nod", now);
    if (Math.random() < 0.3) blink(agent, now);
    agent.next = now + between(700, 1500);
  } else if (agent.status === "needsPerson") {
    look(agent, [0, 0], now);
    if (lucky(agent, "hop", 0.5)) move(agent, "hop", now);
    else blink(agent, now);
    agent.next = now + between(1500, 2800);
  } else {
    const what = Math.random();
    if (what < 0.4) blink(agent, now);
    else look(agent, away ? [0, 0] : one(AROUND), now);
    if (agent.eyes ? what > 0.8 : what > 0.4) move(agent, one(["sway", "lean"]), now);
    agent.next = now + between(1300, 3600);
  }
}

/** Mina, a gdy ktoś jej nie narysował, zwykłe oczy. */
function wear(agent, mood) {
  agent.mood = mood;
  const all = [...(agent.eyes?.querySelectorAll("img") ?? [])];
  const has = all.some((image) => image.dataset.mood === mood);
  for (const image of all) image.hidden = image.dataset.mood !== (has ? mood : "usual");
}

const moodOf = ({ status }) => MOODS[status] ?? "usual";

function paint(agent, now) {
  const blinking = (now - agent.blinked) / BLINK;
  const mood = now < agent.cheer ? "happy" : moodOf(agent);
  if (mood !== agent.mood) {
    if (blinking < SHUT) { /* oczy właśnie się zamykają */ }
    else if (blinking < 1 || !agent.eyes) wear(agent, mood);
    else agent.blinked = now; // mina zmienia się pod powiekami
  }
  const part = (now - agent.blinked) / BLINK;
  const lid = part >= 1 ? 1 : part < SHUT ? 1 - (part / SHUT) * 0.92 : 0.08 + ((part - SHUT) / (1 - SHUT)) * 0.92;
  const step = agent.body ? (now - agent.body.start) / agent.body.time : 1;
  if (step >= 1) agent.body = null;
  const { lift = 0, tilt = 0, tall = 1 } = agent.body?.at(step) ?? {};
  const [x, y] = gaze(agent, now);
  // Przysiad rozszerza, a wyskok zwęża, bo pluszowej postaci nie ubywa.
  put(agent.whole, lift || tilt || tall !== 1 ? `translateY(${round(-lift)}%) rotate(${round(tilt)}deg) scale(${round(2 - tall)}, ${round(tall)})` : "");
  if (agent.eyes) put(agent.eyes, x || y || lid !== 1 ? `translate(${round(x * 6)}%, ${round(y * 4.5)}%) scaleY(${round(lid)})` : "");
  return part < 1 || Boolean(agent.body) || now - agent.turned < GLANCE;
}
function put(node, transform) {
  if (node.style.transform !== transform && node.written !== transform) node.style.transform = node.written = transform;
}

/**
 * Ożywia twarze w pudełku (`faceOf` w ui/openbot-faces.js). Zwraca funkcję, którą woła się po każdym ich narysowaniu
 * i po otwarciu okienka, a z `false` po zamknięciu. Gdy pudełka nie widać, ruch kończy się sam i wraca, gdy je widać.
 */
export function lively(box) {
  const known = new Map(); // ten sam agent żyje dalej, choć jego twarz została narysowana od nowa
  let crowd = [];
  let stop = null;
  let gap = 0;
  let asked = 0;
  let wanted = true;
  let near = true; // czy pudełko jest na stronie i nie zostało przewinięte
  let pointer = null;
  const isSeen = () => near && !document.hidden && box.checkVisibility({ visibilityProperty: true });

  function run(next) {
    if (next === gap) return;
    stop?.();
    stop = next ? pace(beat, next) : null;
    gap = next;
  }
  function halt() {
    run(0);
    for (const agent of crowd) {
      for (const node of [agent.whole, agent.eyes]) if (node) put(node, "");
      wear(agent, moodOf(agent));
    }
    crowd = [];
    pointer = null;
  }

  function check(open = true) {
    wanted = open;
    if (!open || calm.matches || !isSeen()) return halt();
    const now = performance.now();
    const watched = gap > 0; // co stało się pod nieobecność, to już nie nowość
    const nodes = [...box.querySelectorAll(".bot-face")];
    const here = new Set(nodes.map((node) => node.dataset.agent));
    for (const id of known.keys()) if (!here.has(id)) known.delete(id);
    crowd = nodes.map((node) => {
      const { agent: id, status = "" } = node.dataset;
      const agent = known.get(id) ?? { from: [0, 0], to: [0, 0], turned: 0, blinked: 0, body: null, cheer: 0, mood: "", missed: {}, status, next: now + between(100, 1600) };
      known.set(id, agent);
      if (agent.status !== status) {
        // Kto skończył, ten się cieszy. Bez stanu nie wiadomo nic, bo na przykład serwer nie odpowiada.
        agent.cheer = watched && agent.status === "working" && status === "ready" ? now + CHEER : 0;
        agent.status = status;
        agent.next = now;
      }
      if (agent.node !== node) {
        Object.assign(agent, { node, whole: node.firstElementChild, eyes: node.querySelector(".bot-gaze") });
        wear(agent, agent.mood || moodOf(agent));
      }
      return agent;
    });
    run(crowd.length ? MOVING : 0);
  }

  function beat(now) {
    if (now - asked > 1000) {
      asked = now;
      if (!isSeen()) return halt();
    }
    const seen = crowd.filter(({ node }) => !node.hidden).slice(0, MOST); // kto nie zmieścił się na pasku, ten czeka
    if (pointer?.fresh) {
      pointer.fresh = false;
      const boxes = seen.map(({ node }) => node.getBoundingClientRect()); // najpierw same odczyty, potem zmiany
      seen.forEach((agent, i) => {
        const { left, top, width, height } = boxes[i];
        if (!width || !height) return;
        const way = [(pointer.x - left - width / 2) / width, (pointer.y - top - height / 2) / height].map((far) => Math.round(Math.max(-1, Math.min(1, far)) * 4) / 4);
        look(agent, way, now);
      });
    }
    let moves = false;
    for (const agent of seen) {
      if (now >= agent.next) {
        const { from, to, turned } = agent;
        plan(agent, now);
        if (pointer) Object.assign(agent, { from, to, turned }); // patrzy na kursor
      }
      moves = paint(agent, now) || moves;
    }
    run(moves ? MOVING : RESTING);
  }

  box.addEventListener("pointermove", ({ clientX: x, clientY: y }) => {
    pointer = { x, y, fresh: true };
    if (crowd.length) run(MOVING);
  });
  box.addEventListener("pointerleave", () => {
    pointer = null;
    const now = performance.now();
    for (const agent of crowd) look(agent, [0, 0], now);
    if (crowd.length) run(MOVING);
  });
  const again = () => check(wanted);
  // Twarze bywają narysowane, zanim ktoś pokaże pudełko, na przykład przy starcie paska.
  new IntersectionObserver((seen) => {
    near = seen.at(-1).isIntersecting;
    again();
  }).observe(box);
  document.addEventListener("visibilitychange", again);
  calm.addEventListener("change", again);
  return check;
}
