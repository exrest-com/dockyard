/** Przeciąganie w obie strony. Wyciąganie prowadzi Windows (`files_drag`), a nad oknem działają zwykłe zdarzenia przeglądarki. */
import { el, invoke, label, listen } from "./common.js";
import { t } from "./words.js";
import { isInside, put, say } from "./files-acts.js";
import { chosen, go, isDrives, isKnown, listing, pick, state } from "./files-state.js";
import { calmName, edge } from "./files-view.js";
import { above, BIN, disk, isSpecial, nameOf, quoted, said, same } from "./files-words.js";

const HOLD = 700; // po tylu milisekundach nad folderem otwiera się on sam
const here = { target: { kind: "AnyLabel", label } };
const hint = document.body.appendChild(el("div", "", { id: "hint", hidden: true }));

let mine = null; // ścieżki, które przeciągamy z tego okna
let target = null; // { node, to }
let opening = 0;
let rolling = 0;
let last = null;
const waiting = new Map(); // numer upuszczenia → { to, how }
let turn = 0;

const isFiles = (event) => mine || event.dataTransfer?.types.includes("Files");

/** Pod wskaźnikiem albo wyżej: folder, okruszek, miejsce, dysk, Kosz lub puste miejsce listy. */
function targetAt(node) {
  for (; node && node !== document.body; node = node.parentElement) if (node.drop) return { node, to: node.drop() };
  return null;
}

/** Ten sam dysk przenosi, inny kopiuje; Ctrl i Shift decydują za człowieka. */
function wayOf(paths, to, { ctrl, shift }) {
  if (ctrl) return "copy";
  if (shift) return "move";
  return paths.every((path) => disk(path) === disk(to)) ? "move" : "copy";
}

function allowed({ to }, keys) {
  if (to === BIN) return !(mine && state.path === BIN);
  if (isSpecial(to) || (isKnown(to) && listing(to)?.writable === false)) return false;
  if (!mine) return true;
  if (isInside(mine, to)) return false;
  return wayOf(mine, to, keys) === "copy" || !mine.every((path) => same(above(path), to));
}

/** Co powiedzieć programowi, z którego idą pliki. Cudze przenosimy sami i dopiero po chwili, czasem wcale. Gdyby tamten usłyszał
    „przeniesiono”, mógłby usunąć swoje, więc słyszy zawsze o kopii, a kto na kopię nie pozwala, ten niczego tu nie upuści. */
function effectOf(can) {
  if (/^(all|uninitialized)$|copy/i.test(can)) return "copy";
  return /link/i.test(can) ? "link" : "none";
}

const keysOf = (event) => ({ ctrl: event.ctrlKey, shift: event.shiftKey });
const titleOf = (to) => listing(to)?.name ?? nameOf(to);

function clear() {
  target?.node.classList.remove("over");
  clearTimeout(opening);
  target = null;
  hint.hidden = true;
}

function stop() {
  clear();
  cancelAnimationFrame(rolling);
  rolling = 0;
}

/** Lista pod wskaźnikiem przewija się przy krawędzi. */
function roll() {
  const list = last?.target?.closest?.(".roll, #places");
  if (list) list.scrollBy(...edge(list, last.x, last.y));
  rolling = requestAnimationFrame(roll);
}

function over(event) {
  if (!isFiles(event)) return;
  event.preventDefault();
  last = { target: event.target, x: event.clientX, y: event.clientY };
  rolling ||= requestAnimationFrame(roll);
  const keys = keysOf(event);
  const next = targetAt(event.target);
  const outside = mine ? "" : effectOf(event.dataTransfer.effectAllowed);
  if (!next || outside === "none" || !allowed(next, keys)) {
    clear();
    event.dataTransfer.dropEffect = "none";
    return;
  }
  if (next.node !== target?.node || next.to !== target.to) {
    clear();
    target = next;
    next.node.classList.add("over");
    if (next.to !== BIN && !same(next.to, state.path) && !next.node.matches(".roll")) opening = setTimeout(go, HOLD, next.to);
  }
  const how = next.to === BIN ? "bin" : mine ? wayOf(mine, next.to, keys) : keys.ctrl ? "copy" : keys.shift ? "move" : "";
  event.dataTransfer.dropEffect = outside || (how === "copy" ? "copy" : "move");
  hint.textContent = { bin: t("Do kosza", "Recycle Bin"), copy: t(`Kopiuj do ${quoted(titleOf(next.to))}`, `Copy to ${quoted(titleOf(next.to))}`), move: t(`Przenieś do ${quoted(titleOf(next.to))}`, `Move to ${quoted(titleOf(next.to))}`) }[how] ?? t(`Upuść w ${quoted(titleOf(next.to))}`, `Drop in ${quoted(titleOf(next.to))}`);
  hint.hidden = false;
  const { offsetWidth: w, offsetHeight: h } = hint;
  hint.style.translate = `${Math.min(event.clientX + 16, innerWidth - w - 6)}px ${Math.min(event.clientY + 20, innerHeight - h - 6)}px`;
}

function dropped(event) {
  if (!isFiles(event)) return;
  event.preventDefault();
  const spot = target;
  const keys = keysOf(event);
  stop();
  if (!spot) return;
  if (mine) return void put(mine, spot.to, wayOf(mine, spot.to, keys));
  const { files } = event.dataTransfer;
  if (!files.length || !window.chrome?.webview?.postMessageWithAdditionalObjects) return say(t("Tego nie da się tu upuścić.", "This cannot be dropped here."), { wrong: true });
  waiting.set(++turn, { to: spot.to, keys });
  window.chrome.webview.postMessageWithAdditionalObjects(`files-drop ${turn}`, files); // musi być napisem, zob. `dropped` w src/files.rs
}

async function start(event) {
  const node = event.target.closest?.(".it");
  event.preventDefault();
  calmName();
  if (!node || mine || state.path === BIN || isDrives()) return;
  if (!state.selected.has(node.entry.path)) pick([node.entry], 0);
  mine = chosen().map((entry) => entry.path);
  if (!mine.length) return void (mine = null);
  try {
    await invoke("files_drag", { paths: mine });
  } catch (reason) {
    say(said(reason), { wrong: true });
  }
  mine = null;
  stop();
}

export function listenDrops() {
  addEventListener("dragstart", start);
  addEventListener("dragenter", over);
  addEventListener("dragover", over);
  addEventListener("dragleave", (event) => !event.relatedTarget && stop());
  addEventListener("drop", dropped);
  return listen("files-dropped", ({ payload }) => {
    const spot = waiting.get(payload.turn);
    waiting.delete(payload.turn);
    if (!spot) return;
    if (!payload.paths.length) return say(t("Tego nie da się tu upuścić.", "This cannot be dropped here."), { wrong: true });
    put(payload.paths, spot.to, wayOf(payload.paths, spot.to, spot.keys));
  }, here);
}
