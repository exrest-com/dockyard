/** Karteczki przy pasku: agent odpowiedział, czeka na człowieka albo skończył pracę. Znikają same, chyba że ktoś trzyma na nich kursor. */
import { el, invoke, listen } from "./common.js";
import { faceOf, onFaces } from "./openbot-faces.js";
import { lively } from "./openbot-life.js";
import { t } from "./words.js";

const box = document.getElementById("notes");
const STAY = { answer: 10_000, needsPerson: 20_000, failed: 10_000, finished: 6_000 };
const LEAVE = 160;
const move = lively(box);
const shown = new Map(); // numer karteczki → { node, timer }
let over = false;

function words({ kind, text }) {
  switch (kind) {
    case "answer": return text ?? t("Gotowe", "Done");
    case "needsPerson": return t("Czeka na Ciebie w OpenBocie", "Needs you in OpenBot");
    case "failed": return t("Zadanie nie zostało skończone", "The task was not finished");
    default: return t("Praca skończona", "Finished working");
  }
}

/** Okno dopasowuje się do karteczek; zero je chowa. */
const shape = () => invoke("openbot_notes_shape", { height: shown.size || box.childElementCount ? box.offsetHeight : 0 });

function count(number, wait) {
  const one = shown.get(number);
  clearTimeout(one.timer);
  one.timer = over ? 0 : setTimeout(() => invoke("openbot_note_gone", { number }), wait);
}

/** Kto odpowiedział albo skończył, ten się cieszy. Kropki tu nie ma, bo wszystko mówi zdanie obok. */
function face({ id, kind }) {
  const node = faceOf({ id });
  node.dataset.status = { needsPerson: "needsPerson", failed: "" }[kind] ?? "finished";
  return node;
}

function card(note) {
  const node = el("article", `note ${note.kind}`);
  const open = el("button", "open", { type: "button" });
  const side = el("span");
  side.append(el("b", "", { textContent: note.name ?? t("Agent bez nazwy", "Unnamed agent") }), el("span", "words", { textContent: words(note) }));
  open.append(face(note), side);
  const shut = el("button", "shut", { type: "button", title: t("Zamknij", "Close"), ariaLabel: t("Zamknij", "Close"), innerHTML: '<svg viewBox="0 0 14 14" aria-hidden="true"><path d="m3 3 8 8M11 3l-8 8"/></svg>' });
  open.addEventListener("click", () => {
    const { x, y, width, height } = node.getBoundingClientRect();
    invoke("openbot_show", { agent: note.id, area: { x, y, width, height } });
    invoke("openbot_note_gone", { number: note.number });
  });
  shut.addEventListener("click", () => invoke("openbot_note_gone", { number: note.number }));
  node.append(open, shut);
  return node;
}

function draw(notes) {
  for (const [number, { node, timer }] of shown) {
    if (notes.some((note) => note.number === number)) continue;
    clearTimeout(timer);
    shown.delete(number);
    node.classList.add("gone");
    setTimeout(() => {
      node.remove();
      if (!box.childElementCount) over = false; // schowane okno nie powie, że kursor je opuścił
      shape();
    }, LEAVE);
  }
  for (const note of notes) {
    if (shown.has(note.number)) continue;
    const node = card(note);
    shown.set(note.number, { node, note, timer: 0 });
    box.append(node);
    count(note.number, STAY[note.kind] ?? STAY.finished);
  }
  shape();
  move(shown.size > 0);
}

box.addEventListener("pointerenter", () => {
  over = true;
  for (const one of shown.values()) clearTimeout(one.timer);
});
box.addEventListener("pointerleave", () => {
  over = false;
  for (const number of shown.keys()) count(number, 3000);
});
onFaces(() => {
  for (const { node, note } of shown.values()) node.querySelector(".bot-face").replaceWith(face(note));
  move(shown.size > 0);
});

let told = false;
await listen("openbot-notes", ({ payload }) => {
  told = true;
  draw(payload);
});
const first = await invoke("openbot_notes");
if (!told) draw(first ?? []);
