/** Działania na plikach: kopiowanie, przenoszenie, Kosz, nazwy, półka i pasek „Cofnij”. */
import { el, invoke } from "./common.js";
import { t } from "./words.js";
import { choose, chosen, entriesOf, go, isDrives, listing, moves, readPlaces, refresh, seek, setOptions, state, tell } from "./files-state.js";
import { sure } from "./files-sure.js";
import { reveal } from "./files-view.js";
import { above, BIN, isSpecial, quoted, said, same, things, under } from "./files-words.js";

/* ---- pasek na dole ---- */

const toast = document.getElementById("toast");
let fading = 0;

export function say(text, { button = "", action = null, wrong = false } = {}) {
  clearTimeout(fading);
  toast.className = wrong ? "wrong" : "";
  toast.replaceChildren(el("span", "", { textContent: text }));
  if (button) {
    const node = el("button", "", { textContent: button });
    node.addEventListener("click", () => {
      hush();
      action();
    });
    toast.append(node);
  }
  toast.hidden = false;
  const wait = button || wrong ? 8000 : 4000;
  const leave = () => (fading = setTimeout(hush, wait));
  toast.onpointerenter = () => clearTimeout(fading); // nie znika, gdy ktoś właśnie po niego sięga
  toast.onpointerleave = leave;
  leave();
}

function hush() {
  clearTimeout(fading);
  toast.hidden = true;
}

const wrong = (reason) => say(said(reason), { wrong: true });
const ask = (name, args) => invoke(name, args).catch(wrong);

/* ---- zmiany na dysku ---- */

/** Robi zmianę, odświeża widok i zaznacza to, co powstało, o ile od chwili `since` nikt niczego nie wybrał.
    Zwraca `null`, gdy się nie udało. */
async function change(act, since = moves()) {
  let done = null;
  try {
    done = await invoke("files_act", { act });
  } catch (reason) {
    wrong(reason);
  }
  if (done && state.find && state.path !== BIN) mend(act, done);
  await refresh();
  seekBin();
  if (!done) return null;
  const made = new Set(done.made.map((path) => path.toLowerCase()));
  const paths = entriesOf().filter((entry) => made.has(entry.path.toLowerCase())).map((entry) => entry.path);
  if (paths.length && !state.naming && since === moves()) {
    choose(paths);
    reveal();
  }
  const rest = !done.stopped ? "" : act.what === "undo" ? t("Cofnięto tylko część zmian.", "Only some of the changes were undone.") : t("Część została na swoim miejscu.", "Some stayed where they were.");
  if (done.undo) say([done.undo, rest].filter(Boolean).join(". "), { button: t("Cofnij", "Undo"), action: undo });
  else if (rest) say(rest);
  readPlaces(); // zmieniło się wolne miejsce
  return done;
}

/** Szukanie w Koszu przegląda gotową listę, więc idzie dopiero po jej odświeżeniu. */
const seekBin = () => state.find && state.path === BIN && seek(state.find.query, true);

/** Wyników szukania nikt nie pilnuje, więc poprawiamy je sami, a gdy nie wiadomo jak, szukamy jeszcze raz. */
function mend({ what, paths, path, name }, { made: [made], stopped }) {
  const { find } = state;
  const moved = (old) => (old && under(path, old) ? made + old.slice(path.length) : old);
  if (what === "rename" && made) find.entries = find.entries.map((entry) => ({ ...entry, path: moved(entry.path), place: moved(entry.place), name: entry.path === path ? name : entry.name }));
  else if ((what === "delete" || what === "move") && !stopped) find.entries = find.entries.filter((entry) => !paths.some((gone) => under(gone, entry.path)));
  else seek(find.query, true);
}

export async function undo() {
  const done = await change({ what: "undo" });
  if (done && !done.undo && !done.stopped) say(t("Cofnięto.", "Undone."));
}

/** Folder nie może trafić do siebie samego ani do czegoś, co w nim leży. */
export const isInside = (paths, to) => paths.some((path) => under(path, to));

/** Przenosi albo kopiuje do folderu; do Kosza usuwa. */
export async function put(paths, to, how, since = moves()) {
  if (to === BIN) return trashPaths(paths);
  if (how === "move" && paths.every((path) => same(above(path), to))) return; // już tam jest
  if (isInside(paths, to)) return say(t("Folderu nie da się włożyć do niego samego.", "A folder cannot be put inside itself."), { wrong: true });
  return change({ what: how, paths, to }, since);
}

export function trash(entries = chosen()) {
  if (state.path === BIN) return erase(entries);
  if (!isDrives()) trashPaths(entries.map((entry) => entry.path));
}

let binning = false;
/** Zawsze do Kosza i bez pytania, bo można to cofnąć. Jedno naraz, bo do końca pierwszego lista jest nieaktualna. */
async function trashPaths(paths) {
  if (!paths.length) return;
  if (binning) return say(t("Poprzednie usuwanie jeszcze trwa.", "The previous delete is still running."));
  binning = true;
  try {
    await toBin(paths);
  } finally {
    binning = false;
  }
}

async function toBin(paths) {
  const before = entriesOf();
  const gone = new Set(paths);
  // Klawiatura zostaje w tym miejscu listy: na następnym pliku, a po ostatnim na poprzednim.
  const last = before.findLastIndex((entry) => gone.has(entry.path));
  const next = before.slice(last + 1).find((entry) => !gone.has(entry.path)) ?? before.slice(0, Math.max(0, last)).findLast((entry) => !gone.has(entry.path));
  const since = moves();
  const done = await change({ what: "delete", paths });
  if (done && since === moves() && next && !state.selected.size && entriesOf().some((entry) => entry.path === next.path)) {
    choose([next.path]);
    reveal();
  }
}

export async function restore(entries = chosen()) {
  if (!entries.length || binning) return; // drugi klik nie znalazłby już tego w Koszu i zakrył „Cofnij” błędem
  binning = true;
  try {
    await change({ what: "restore", paths: entries.map((entry) => entry.path) });
  } finally {
    binning = false;
  }
}

/* ---- na zawsze ---- */

/** Usuwa z Kosza na stałe. Tego nie da się cofnąć, więc zawsze najpierw pytamy, a ścieżki są z chwili pytania. */
export async function erase(entries = chosen()) {
  if (!entries.length || binning) return;
  const [{ name }] = entries;
  const what = entries.length === 1 ? quoted(name) : things(entries.length);
  const yes = await sure(t(`Usunąć na zawsze: ${what}?`, `Delete ${what} permanently?`), t("Tego nie da się cofnąć.", "This can't be undone."), t("Usuń na zawsze", "Delete permanently"));
  if (!yes) return;
  await clear(async () => {
    const { gone, stopped } = await invoke("files_erase", { paths: entries.map((entry) => entry.path) });
    say([t(`Usunięto na zawsze: ${gone}`, `Permanently deleted: ${gone}`), stopped && t("Reszta została w Koszu.", "The rest stayed in the Recycle Bin.")].filter(Boolean).join(". "));
  });
}

/** Cały Kosz, ze wszystkich dysków. Pyta o to Windows. */
export const empty = () => clear(() => invoke("files_empty"));

async function clear(work) {
  if (binning) return say(t("Poprzednie usuwanie jeszcze trwa.", "The previous delete is still running."));
  binning = true;
  try {
    await work();
  } catch (reason) {
    wrong(reason);
  } finally {
    binning = false;
  }
  await refresh();
  seekBin();
  readPlaces();
}

/* ---- nazwy ---- */

const FORBIDDEN = /[\\/:*?"<>|]/;

/** Bez `path` zmienia nazwę jedynego zaznaczonego. `name` to tekst na początek, gdy poprzedni nie przeszedł. */
export function startNaming(path = null, name = null) {
  if (path && !(state.selected.size === 1 && state.selected.has(path))) {
    if (!entriesOf().some((entry) => entry.path === path)) return;
    choose([path]);
  }
  const [entry, more] = chosen();
  if (!entry || more || state.path === BIN || isDrives()) return;
  name ??= entry.name;
  // Bez rozszerzenia, bo rzadko się je zmienia. Skrót go nie pokazuje, a w nazwie folderu kropka nic nie znaczy.
  const dot = name.lastIndexOf(".");
  const whole = entry.folder || dot < 1 || !entry.path.toLowerCase().endsWith(name.slice(dot).toLowerCase());
  state.naming = { path: entry.path, text: name, from: 0, to: whole ? name.length : dot };
  reveal();
  tell("naming");
}

/** `stay`: nazwę zatwierdził Enter, więc klawiatura zostaje przy tym pliku. Po kliknięciu obok jest już gdzie indziej. */
export async function rename(entry, name, stay) {
  if (!name || name === entry.name) return;
  const since = stay ? moves() : -1;
  const again = () => since === moves() && startNaming(entry.path, name);
  if (FORBIDDEN.test(name)) {
    say(t('W nazwie nie może być znaków \\ / : * ? " < > |', 'A name cannot contain \\ / : * ? " < > |'), { wrong: true });
    return again();
  }
  const done = await change({ what: "rename", path: entry.path, name }, since);
  if (!done) return again();
  if (state.cut.delete(entry.path)) tell("cut");
}

export async function newFolder() {
  if (!canPut()) return;
  const done = await change({ what: "folder", at: state.path, name: null });
  const [only, more] = chosen();
  if (done?.made.length && only && !more && same(only.path, done.made[0]) && !state.naming) startNaming();
}

/** Czy da się tu coś włożyć. */
export const canPut = () => Boolean(listing()?.writable && !state.find);

/* ---- schowek ---- */

export async function copy(entries = chosen(), cut = false) {
  if (!entries.length || state.path === BIN || isDrives()) return;
  const paths = entries.map((entry) => entry.path);
  try {
    await invoke("files_copy", { paths, cut });
  } catch (reason) {
    return wrong(reason);
  }
  state.cut = new Set(cut ? paths : []);
  tell("cut");
}

export const clipboard = () => invoke("files_clipboard").catch(() => null);

export async function paste(to = state.path) {
  if (isSpecial(to) || (same(to, state.path) && !canPut())) return say(t("Tutaj nie da się nic wkleić.", "Nothing can be pasted here."));
  const [since, { cut }] = [moves(), state];
  const clip = await clipboard();
  if (!clip?.paths.length) return say(t("W schowku nie ma plików.", "There are no files in the clipboard."));
  await put(clip.paths, to, clip.cut ? "move" : "copy", since);
  if (clip.cut && cut === state.cut) forgetCut(); // w tym czasie można było wyciąć coś innego
}

function forgetCut() {
  if (!state.cut.size) return;
  state.cut = new Set();
  tell("cut");
}

/** Ktoś mógł w tym czasie skopiować coś innego. */
export async function checkCut() {
  if (!state.cut.size) return;
  const clip = await clipboard();
  if (!clip?.cut || !clip.paths.some((path) => state.cut.has(path))) forgetCut();
}

export async function copyPath(paths) {
  const text = paths.join("\r\n");
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    const field = document.body.appendChild(el("textarea", "", { value: text }));
    field.select();
    document.execCommand("copy");
    field.remove();
  }
  say(paths.length === 1 ? t("Skopiowano ścieżkę.", "Path copied.") : t(`Skopiowano ścieżki: ${paths.length}.`, `${paths.length} paths copied.`));
}

/* ---- otwieranie i reszta ---- */

const MANY = 12; // tyle programów naraz nikt nie chce uruchomić przez pomyłkę

export async function open(entries = chosen()) {
  if (!entries.length) return;
  if (state.path === BIN) return say(t("Pliki z Kosza otworzysz po przywróceniu.", "You can open files from the Recycle Bin after restoring them."), { button: t("Przywróć", "Restore"), action: () => restore(entries) });
  const [first] = entries;
  if (entries.length === 1 && first.folder && !first.link) return go(first.path);
  if (entries.length > MANY) return say(t(`Zaznaczono ${things(entries.length)}. Naraz otworzę najwyżej ${MANY}.`, `${things(entries.length)} selected. I can open at most ${MANY} at once.`));
  const since = moves();
  for (const entry of entries) {
    if (entry.folder && entries.length > 1) continue;
    const place = await ask("files_run", { path: entry.path });
    if (place && entries.length === 1 && since === moves()) go(place);
  }
}

export const share = (entries = chosen()) => {
  const files = entries.filter((entry) => !entry.folder);
  if (!files.length) return say(t("Udostępnić można pliki, a nie całe foldery.", "Only files can be shared, not whole folders."));
  ask("files_share", { paths: files.map((entry) => entry.path) });
};
export const openWith = (entry) => ask("files_with", { path: entry.path });
export const properties = (paths) => ask("files_properties", { paths });
export const revealOutside = (path) => ask("files_reveal", { path });
export const showPlace = (entry) => go(above(entry.path), { select: [entry.path] });

export async function pin({ path, name }, on) {
  try {
    await invoke("files_pin", { path, name });
    say(on ? t(`Dodano do półki: ${quoted(name)}.`, `Added to the shelf: ${quoted(name)}.`) : t(`Zdjęto z półki: ${quoted(name)}.`, `Removed from the shelf: ${quoted(name)}.`));
  } catch (reason) {
    wrong(reason);
  }
}

export function toggleHidden() {
  setOptions({ hidden: !state.options.hidden });
  if (state.find) seek(state.find.query, true);
  say(state.options.hidden ? t("Widać też ukryte pliki.", "Hidden files are shown too.") : t("Ukryte pliki są schowane.", "Hidden files are hidden."));
}
