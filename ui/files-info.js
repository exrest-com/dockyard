/** Szczegóły zaznaczonego: panel z boku, podgląd za kolumnami, scena galerii i duży podgląd pod spacją. */
import { source } from "./code.js";
import { el, invoke } from "./common.js";
import { t } from "./words.js";
import { copy, open, share, trash } from "./files-acts.js";
import { facts, icon, MEDIA, paint, PHOTOS } from "./files-art.js";
import { choose, driveOf, entriesOf, isDrives, listing, state } from "./files-state.js";
import { BIN, bytes, COMPUTER, ending, length, nameOf, RECENT, things, when } from "./files-words.js";

/** Drugi wiersz: rodzaj i rozmiar. */
const about = (entry) => [entry.kind, !entry.folder && bytes(entry.size)].filter(Boolean).join(", ");

function table(rows) {
  const list = el("dl", "");
  for (const [name, value] of rows) {
    if (value) list.append(el("dt", "", { textContent: name }), el("dd", "", { textContent: value, title: value }));
  }
  return list;
}

const roomRows = (place) => [[t("Wolne miejsce", "Free space"), bytes(place?.free)], [t("Cały dysk", "Whole drive"), bytes(place?.total)]];

function rowsOf(entry, info, side) {
  return [
    ...(isDrives() ? roomRows(driveOf(entry.path)) : []),
    side && [t("Rozmiar", "Size"), !entry.folder && bytes(entry.size)],
    [t("Zawartość", "Contents"), info?.items != null && things(info.items)],
    [t("Wymiary", "Dimensions"), info?.dimensions && info.dimensions.join(" × ")],
    [t("Długość", "Length"), info?.duration && length(info.duration)],
    [side ? t("Dodano", "Added") : t("Utworzono", "Created"), when(info?.created)],
    [t("Zmieniono", "Changed"), when(entry.changed) !== when(info?.created) && when(entry.changed)],
    [state.path === BIN ? t("Było w", "Was in") : t("Miejsce", "Place"), entry.place],
    [t("Prowadzi do", "Points to"), info?.target],
  ].filter(Boolean);
}

function button(name, shape, text, action, className = "") {
  const node = el("button", className, { title: name, ariaLabel: name, innerHTML: shape ? icon(shape) : "" });
  if (text) node.append(text);
  node.addEventListener("click", action);
  return node;
}

/** Trzy miejsca, ta sama treść. `kind`: "side" (panel Dockyard), "see" (za kolumnami), "stage" (nad galerią). */
export function createInfo(kind) {
  const node = el("aside", kind, { ariaLabel: t("Szczegóły", "Details") });
  const picture = el("div", "picture");
  const [title, line, rows, tools] = [el("h3", ""), el("p", ""), el("div", "rows"), el("div", "tools")];
  node.append(picture, title, line, rows, tools);
  let key = null;
  let entries = [];
  let stops = [];
  const large = { side: 340, see: 640, stage: 900 }[kind];
  const small = kind === "side" ? 72 : 96;
  if (kind === "side") {
    tools.append(button(t("Otwórz", "Open"), "", t("Otwórz", "Open"), () => open(entries), "main"), button(t("Udostępnij", "Share"), "share", "", () => share(entries)), button(t("Do kosza", "Recycle Bin"), "bin", "", () => trash(entries)));
  } else if (kind === "see") {
    tools.append(button(t("Udostępnij", "Share"), "share", t("Udostępnij", "Share"), () => share(entries)), button(t("Kopiuj", "Copy"), "copy", t("Kopiuj", "Copy"), () => copy(entries)), button(t("Do kosza", "Recycle Bin"), "bin", t("Do kosza", "Recycle Bin"), () => trash(entries)));
  }

  /** Nic nie jest zaznaczone, więc mówimy o samym folderze. */
  function here() {
    const place = listing();
    if (state.path === BIN || state.path === RECENT) picture.innerHTML = icon(state.path === BIN ? "bin" : "recent");
    else paint(picture, { path: state.path, folder: true }, { large, small }, state.path === COMPUTER ? {} : driveOf(state.path));
    title.textContent = place?.name ?? nameOf(state.path);
    line.textContent = place ? things(entriesOf().length) : "";
    rows.replaceChildren(table(roomRows(place)));
  }

  function many() {
    picture.replaceChildren(el("b", "pile", { textContent: entries.length }));
    title.textContent = things(entries.length);
    const [files, folders] = [entries.filter((entry) => !entry.folder), entries.filter((entry) => entry.folder)];
    line.textContent = bytes(files.reduce((sum, { size }) => sum + (size ?? 0), 0));
    rows.replaceChildren(table(folders.length && files.length ? [[t("Foldery", "Folders"), String(folders.length)], [t("Pliki", "Files"), String(files.length)]] : []));
  }

  function one(entry) {
    stops.push(paint(picture, entry, { large, small }, isDrives() ? driveOf(entry.path) : null));
    title.textContent = entry.name;
    line.textContent = kind === "side" ? entry.kind : about(entry);
    const write = (info) => rows.replaceChildren(table(rowsOf(entry, info, kind === "side")));
    write(null);
    stops.push(facts(entry, (info) => info && write(info)));
  }

  return {
    node,
    show(next) {
      const place = listing();
      const now = JSON.stringify([next, isDrives() && next.map((entry) => driveOf(entry.path)), next.length ? "" : [state.path, place?.name, entriesOf().length, place?.free]]);
      if (now === key) return;
      key = now;
      entries = next;
      for (const stop of stops.splice(0)) stop();
      if (kind !== "side") node.classList.toggle("none", !entries.length);
      tools.hidden = !entries.length || state.path === BIN || isDrives();
      if (entries.length > 1) many();
      else if (entries.length) one(entries[0]);
      else if (kind === "side") here();
      title.title = title.textContent;
    },
    close: () => stops.splice(0).forEach((stop) => stop()),
  };
}

/* ---- podgląd pod spacją ---- */

const box = document.getElementById("peek");
let turn = 0;
let from = null; // dokąd wraca klawiatura
let stop = () => {};
export const isPeeking = () => !box.hidden;

export function closePeek() {
  if (box.hidden) return;
  turn++;
  stop();
  box.hidden = true;
  box.replaceChildren();
  from?.focus({ preventScroll: true });
}

/** Pokazuje plik, na którym stoi klawiatura. Woła się też po strzałce, gdy podgląd jest otwarty. */
export async function peek() {
  const entry = entriesOf().find(({ path }) => path === state.cursor) ?? entriesOf().find(({ path }) => state.selected.has(path));
  if (!entry) return closePeek();
  const mine = ++turn;
  stop();
  stop = () => {};
  if (box.hidden) from = document.activeElement;
  const card = el("div", "leaf glass", { role: "dialog", ariaModal: "true", ariaLabel: t(`Podgląd: ${entry.name}`, `Preview: ${entry.name}`), tabIndex: -1 });
  const [head, body] = [el("header", ""), el("div", "body")];
  const words = el("span", "words");
  const small = el("small", "", { textContent: about(entry) });
  words.append(el("b", "", { textContent: entry.name }), small);
  head.append(button(t("Zamknij podgląd", "Close preview"), "close", "", closePeek, "round"), words);
  if (state.path !== BIN) head.append(button(t("Otwórz", "Open"), "", t("Otwórz", "Open"), () => (closePeek(), open([entry])), "main"));
  card.append(head, body);
  box.replaceChildren(card);
  box.hidden = false;
  card.focus({ preventScroll: true });

  const plain = () => {
    body.className = "body plain";
    const art = el("div", "picture");
    const rows = el("div", "rows");
    body.replaceChildren(art, rows);
    const stops = [paint(art, entry, { large: 256, small: 96 }, isDrives() ? driveOf(entry.path) : null), facts(entry, (info) => rows.replaceChildren(table(rowsOf(entry, info, true))))];
    stop = () => stops.forEach((each) => each());
  };
  const late = () => mine !== turn;
  const image = async () => {
    const uri = await invoke("files_image", { path: entry.path, size: 1600, kind: "thumb" }).catch(() => null);
    if (late()) return true;
    if (uri) body.replaceChildren(el("img", "", { src: uri, alt: entry.name, draggable: false }));
    return Boolean(uri);
  };
  const text = async () => {
    const found = await invoke("files_text", { path: entry.path }).catch(() => null);
    if (late()) return true;
    if (!found) return false;
    body.className = "body text";
    body.replaceChildren(found.text ? source(found.text, entry.name) : el("p", "quiet", { textContent: t("Ten plik jest pusty.", "This file is empty.") }));
    if (found.cut) body.append(el("p", "quiet", { textContent: t("To tylko początek. Resztę pokaże program, w którym otwiera się ten plik.", "This is only the start. The program that opens this file will show the rest.") }));
    return true;
  };
  if (entry.folder) return plain();
  facts(entry, (info) => {
    if (!late() && info) small.textContent = [about(entry), info.dimensions?.join(" × "), info.duration && length(info.duration)].filter(Boolean).join(", ");
  });
  const seen = PHOTOS.has(ending(entry)) || MEDIA.has(ending(entry));
  for (const way of seen ? [image] : [text, image]) if (await way()) return;
  if (!late()) plain();
}

box.addEventListener("click", (event) => event.target === box && closePeek());

/** Podgląd zawsze dotyczy zaznaczonego, więc bez wyboru zaczyna od pierwszego pliku. */
export function togglePeek() {
  if (isPeeking()) return closePeek();
  if (!state.cursor && !state.selected.size && entriesOf().length) choose([entriesOf()[0].path]);
  peek();
}
