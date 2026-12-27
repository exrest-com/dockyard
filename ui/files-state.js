/** Stan okna „Pliki”: gdzie jesteśmy, co wczytano, co zaznaczono i dokąd prowadzi „wstecz”. Rysuje kto inny: `onTell`. */
import { invoke } from "./common.js";
import { plain } from "./match.js";
import { above, BIN, COMPUTER, isSpecial, RECENT, said, same, sorted, under } from "./files-words.js";

export const state = {
  look: "tiles", // albo "columns": wygląd okna, zależny od stylu
  options: { tiles: "grid", columns: "columns", sort: "name", down: false, hidden: false, side: true, folded: [] },
  places: { favorites: [], drives: [], binned: null }, // panel boczny; `binned` to liczba rzeczy w Koszu, gdy program ją zna
  path: "",
  root: "", // od tego folderu zaczynają się kolumny
  selected: new Set(), // ścieżki
  cursor: null, // tu jest klawiatura
  anchor: null, // stąd liczy się Shift
  find: null, // { query, path, turn, entries, done, all, fresh, trouble }
  naming: null, // { path, text, from, to }
  cut: new Set(),
};

/** Co się zmieniło: "place", "list", "choice", "options", "places", "naming", "cut". */
const ears = new Set();
export const onTell = (ear) => ears.add(ear);
export function tell(what) {
  for (const ear of ears) ear(what);
}

/* ---- wczytane foldery ---- */

const FOLDERS = 12; // tyle ostatnich zostaje, żeby „wstecz” było od razu
const folders = new Map(); // ścieżka małymi literami → { path, listing, trouble, turn, asked, order }
const known = (path) => folders.get(path.toLowerCase());
export const listing = (path = state.path) => known(path)?.listing ?? null;
export const trouble = (path = state.path) => known(path)?.trouble ?? null;
export const isKnown = (path) => Boolean(known(path)?.listing || known(path)?.trouble);

function record(path) {
  const key = path.toLowerCase();
  const old = folders.get(key) ?? { path, listing: null, trouble: null, turn: 0 };
  folders.delete(key);
  folders.set(key, old);
  return old;
}

function forget() {
  const seen = new Set(shown().map((path) => path.toLowerCase()));
  for (const key of folders.keys()) {
    if (folders.size <= FOLDERS) return;
    if (!seen.has(key)) folders.delete(key);
  }
}

/** Czyta folder. Liczy się tylko ostatnie pytanie, więc spóźniona odpowiedź niczego nie nadpisze. */
export function load(path) {
  const folder = record(path);
  const turn = ++folder.turn;
  folder.asked = (async () => {
    let [fresh, wrong] = [null, null];
    try {
      fresh = await invoke("files_list", { path });
    } catch (reason) {
      wrong = said(reason);
    }
    if (turn !== folder.turn) return folder.asked;
    folder.trouble = wrong;
    // Ten sam wynik zostawia stary obiekt, żeby nie układać i nie rysować wszystkiego od nowa.
    if (fresh && JSON.stringify(fresh) !== JSON.stringify(folder.listing)) folder.listing = fresh;
    if (fresh) weigh(fresh);
    return folder;
  })();
  return folder.asked;
}

/* ---- kolejność ---- */

/** Pobrane i Ostatnie zaczynają od najnowszych; wybór zrobiony tam nie rusza innych folderów. */
const own = new Map();
const isOwn = (path) => path === RECENT || state.places.favorites.some((place) => place.id === "downloads" && same(place.path, path));
const HUNT = "find:";

export function orderOf(path = state.path) {
  if (state.find) return own.get(HUNT) ?? { sort: null, down: false };
  if (isOwn(path)) return own.get(path.toLowerCase()) ?? { sort: "changed", down: true };
  return state.options;
}

export function setOrder(sort, down) {
  const old = orderOf();
  const next = { sort, down: down ?? (old.sort === sort ? !old.down : sort === "changed" || sort === "size") };
  if (state.find) own.set(HUNT, next);
  else if (isOwn(state.path)) own.set(state.path.toLowerCase(), next);
  else return setOptions(next);
  tell("options");
}

export function setOptions(change) {
  Object.assign(state.options, change);
  invoke("files_options", { options: state.options }).catch((reason) => console.error(reason));
  tell("options");
}

/** Co widać w folderze, w kolejności na ekranie. */
export function entriesOf(path = state.path) {
  const { hidden } = state.options;
  if (state.find && same(path, state.path)) {
    const { entries } = state.find;
    const { sort, down } = orderOf();
    return sort ? sorted(entries, { sort, down }) : [...entries.filter((entry) => entry.folder), ...entries.filter((entry) => !entry.folder)];
  }
  const folder = known(path);
  if (!folder?.listing || folder.trouble) return [];
  const { sort, down } = orderOf(path);
  const key = `${sort} ${down} ${hidden}`;
  if (path === COMPUTER) return drivesOf(folder);
  if (folder.order?.key !== key || folder.order.of !== folder.listing) {
    const entries = folder.listing.entries.filter((entry) => hidden || !entry.hidden);
    folder.order = { key, of: folder.listing, entries: sorted(entries, { sort, down }) };
  }
  return folder.order.entries;
}

/** Dyski stoją po literach i nazywają się tak jak w panelu bocznym: jego nazwa bywa nowsza niż lista. */
function drivesOf(folder) {
  if (folder.order?.of !== folder.listing || folder.order.places !== state.places) {
    const entries = folder.listing.entries.map((entry) => ({ ...entry, name: driveOf(entry.path)?.name ?? entry.name })).sort((a, b) => a.path.localeCompare(b.path));
    folder.order = { of: folder.listing, places: state.places, entries };
  }
  return folder.order.entries;
}

/** Dysk, którego to jest korzeń. */
export const driveOf = (path) => state.places.drives.find((drive) => same(drive.path, path));

/** Czy widać same dyski, a nie wyniki szukania w całym komputerze. */
export const isDrives = () => state.path === COMPUTER && !state.find;

export const chosen = () => entriesOf().filter((entry) => state.selected.has(entry.path));

/* ---- widok ---- */

export function mode() {
  const wanted = state.options[state.look];
  return state.find && wanted === "columns" ? "list" : wanted;
}

/** Foldery w kolumnach: od miejsca z panelu bocznego do otwartego folderu, a za nim podgląd zaznaczonego. */
export function chain() {
  const crumbs = listing()?.crumbs ?? [];
  const from = crumbs.findIndex((crumb) => same(crumb.path, state.root));
  const list = from < 0 ? [state.path] : crumbs.slice(from).map((crumb) => crumb.path);
  if (state.selected.size === 1 && state.path !== BIN) {
    const [only] = state.selected;
    if (entriesOf().some((entry) => entry.folder && entry.path === only)) list.push(only);
  }
  return list;
}

export const shown = () => (state.path ? (mode() === "columns" ? chain() : [state.path]) : []);

let watched = "";
/** Program pilnuje tego, co widać; miejsc specjalnych nie ma na dysku. */
export function watch() {
  forget();
  const paths = shown().filter((path) => !isSpecial(path));
  if (paths.join("|") === watched) return;
  watched = paths.join("|");
  invoke("files_watch", { paths }).catch((reason) => console.error(reason));
}

/* ---- zaznaczenie ---- */

let hand = 0;
/** Numer ostatniego wyboru: rośnie przy każdym zaznaczeniu, przejściu i szukaniu. Kto kończy pracę po czasie, porównuje go z numerem
    z początku i przy innym niczego nie zaznacza, bo następny klawisz trafiłby w nie ten plik. Odświeżenie go nie zmienia. */
export const moves = () => hand;

export function choose(paths, cursor = paths.at(-1) ?? null, anchor = cursor) {
  hand++;
  state.selected = new Set(paths);
  [state.cursor, state.anchor] = [cursor, anchor];
  tell("choice");
}

/** Kliknięcie albo klawisz na pozycji `index` z listy `entries`. */
export function pick(entries, index, { ctrl = false, shift = false } = {}) {
  const { path } = entries[index];
  if (shift) {
    const from = Math.max(0, entries.findIndex((entry) => entry.path === state.anchor));
    const range = entries.slice(Math.min(from, index), Math.max(from, index) + 1).map((entry) => entry.path);
    return choose(ctrl ? [...state.selected, ...range] : range, path, entries[from].path);
  }
  if (!ctrl) return choose([path]);
  const paths = new Set(state.selected);
  if (!paths.delete(path)) paths.add(path);
  choose([...paths], path);
}

/** Po odświeżeniu znika z zaznaczenia to, czego już nie ma. */
function prune(before) {
  const entries = entriesOf();
  const here = new Set(entries.map((entry) => entry.path));
  const left = [...state.selected].filter((path) => here.has(path));
  if (state.naming && !here.has(state.naming.path) && !shown().some((path) => entriesOf(path).some((entry) => entry.path === state.naming.path))) state.naming = null;
  if (left.length === state.selected.size && (!state.cursor || here.has(state.cursor))) return;
  let { cursor } = state;
  if (cursor && !here.has(cursor)) cursor = entries[Math.min(before.findIndex((entry) => entry.path === cursor), entries.length - 1)]?.path ?? null;
  state.selected = new Set(left);
  [state.cursor, state.anchor] = [cursor, here.has(state.anchor) ? state.anchor : cursor];
}

/** Pliki, które mają się zaznaczyć, gdy pojawią się na liście: bywają nowsze niż to, co o folderze pamiętamy. */
let awaited = null; // { hand, paths małymi literami }

function meet() {
  if (!awaited) return;
  if (awaited.hand !== hand) return void (awaited = null);
  const paths = entriesOf().filter((entry) => awaited.paths.has(entry.path.toLowerCase())).map((entry) => entry.path);
  if (!paths.length) return;
  awaited = null;
  state.selected = new Set(paths);
  state.cursor = state.anchor = paths.at(-1);
  scroll.wanted = { at: null };
}

/* ---- chodzenie po folderach ---- */

let trail = []; // { path, root, selected, cursor, at }
let at = -1;
let wanted = null; // dokąd właśnie idziemy: { step }
let turns = 0;
/** Widok podaje tu przewinięcie i dostaje je z powrotem po „wstecz”: { at }, a z `null` przewija do zaznaczonego. */
export const scroll = { read: () => 0, wanted: null };

/** Program pilnuje tylko dysków w komputerze; o zmianach na pendrivie, w sieci i w miejscach specjalnych nie powie. */
const isWatched = (path) => state.places.drives.some((drive) => drive.kind === "fixed" && under(drive.path, path));

const step = () => wanted?.step ?? at;
export const canBack = () => step() > 0;
export const canNext = () => step() < trail.length - 1;

/** Najbliższe miejsce z panelu bocznego, w którym leży folder. */
function nearest(path) {
  if (state.root && under(state.root, path)) return state.root;
  const places = [...state.places.favorites, ...state.places.drives].filter((place) => under(place.path, path));
  return places.sort((a, b) => b.path.length - a.path.length)[0]?.path ?? path;
}

/** Przechodzi do folderu, gdy tylko go znamy. `select` to ścieżki do zaznaczenia, `root` początek kolumn. */
export async function go(path, { select = null, root = null, to = null } = {}) {
  if (!path) return;
  const turn = ++turns;
  hand++;
  wanted = { step: to ?? at + 1 };
  let there = false;
  const arrive = (real = path) => {
    if (there) return;
    there = true;
    wanted = null;
    if (trail[at]) Object.assign(trail[at], { selected: state.selected, cursor: state.cursor, at: scroll.read() });
    const back = to === null ? null : trail[to];
    if (back) at = to;
    else if (!trail[at] || !same(trail[at].path, real)) {
      trail = [...trail.slice(0, at + 1), { path: real }].slice(-100);
      at = trail.length - 1;
    }
    stopFind();
    Object.assign(state, { path: real, root: back?.root ?? (root && !same(root, path) ? root : root && real) ?? nearest(real), naming: null, selected: new Set(select ? [] : back?.selected), cursor: select ? null : back?.cursor ?? null });
    state.anchor = state.cursor;
    trail[at].root = state.root;
    scroll.wanted = { at: back?.at ?? 0 };
    awaited = select && { hand, paths: new Set(select.map((each) => each.toLowerCase())) };
    meet();
  };
  if (isKnown(path) && !trouble(path)) {
    const seen = isWatched(path) && shown().some((each) => same(each, path)); // jest aktualny
    arrive(listing(path).path);
    tell("place");
    if (seen && !awaited) return;
  }
  const slow = setTimeout(() => {
    if (turn !== turns) return;
    arrive();
    tell("place");
  }, 220);
  const folder = await load(path);
  clearTimeout(slow);
  if (turn !== turns) return;
  const real = folder.listing && !folder.trouble ? folder.listing.path : path;
  if (real !== path && folder.listing) {
    folders.delete(path.toLowerCase());
    folders.set(real.toLowerCase(), folder);
    if (there) {
      if (same(state.root, path)) state.root = trail[at].root = real;
      state.path = trail[at].path = real;
    }
  }
  const first = !there;
  arrive(real);
  prune([]);
  meet();
  tell(first ? "place" : "list");
}

export const back = () => canBack() && go(trail[step() - 1].path, { to: step() - 1 });
export const next = () => canNext() && go(trail[step() + 1].path, { to: step() + 1 });
export const upper = (path = state.path) => (path === COMPUTER ? null : listing(path)?.up ?? above(path));
export const up = () => upper() && go(upper(), { select: [state.path] });

/** Czyta jeszcze raz to, co widać, i nie rusza zaznaczenia ani przewinięcia. */
export async function refresh(paths = shown()) {
  const before = entriesOf();
  const now = state.path;
  await Promise.all(paths.map(load));
  if (now === state.path) {
    prune(before);
    meet();
  }
  tell("list");
}

/* ---- panel boczny ---- */

let readings = 0;
const late = new Map(); // ścieżka → odpowiedź dysku, która wyprzedziła listę

/** Liczy się ostatnie pytanie. Dysk, który milczy, jest na liście bez liczb i odezwie się przez `heardDrive`. */
export async function readPlaces(ask = () => invoke("files_places")) {
  const turn = ++readings;
  late.clear();
  const places = await ask().catch(() => null);
  if (!places || turn !== readings) return;
  const drives = places.drives.flatMap((drive) => (drive.asked && late.has(drive.path) ? late.get(drive.path) ?? [] : [drive]));
  setPlaces({ ...places, drives: [...late.values()].reduce(joined, drives) });
}

/** Czytnik, który przed chwilą był pusty, nie ma go na liście, dopóki karta się nie odezwie. */
const joined = (drives, drive) => (!drive || drive.total === null || drives.some(({ path }) => path === drive.path) ? drives : [...drives, drive].sort((a, b) => a.path.localeCompare(b.path)));

function setPlaces(places) {
  if (JSON.stringify(places) === JSON.stringify(state.places)) return;
  state.places = places;
  tell("places");
}

const swap = (old, drive) => setPlaces({ ...state.places, drives: state.places.drives.flatMap((each) => (each === old ? drive ?? [] : [each])) });

/** Spóźniona odpowiedź. Bez dysku znaczy: to czytnik, w którym nic nie ma. `true`: przybył dysk, którego nie było na liście. */
export function heardDrive({ path, drive }) {
  late.set(path, drive);
  const old = state.places.drives.find((each) => each.path === path);
  if (old) return void swap(old, drive);
  const drives = joined(state.places.drives, drive), more = drives !== state.places.drives;
  if (more) setPlaces({ ...state.places, drives });
  return more;
}

export const heardBin = ({ count }) => setPlaces({ ...state.places, binned: count });

/** Folder przy okazji mówi, ile zostało miejsca na jego dysku. Inny rozmiar całości ma dysk podpięty jako folder. */
function weigh({ path, free, total }) {
  const drive = state.places.drives.find((each) => under(each.path, path));
  if (drive && total !== null && drive.total === total && drive.free !== free) swap(drive, { ...drive, free });
}

/* ---- szukanie ---- */

let hunt = 0;
let typing = 0;

function stopFind() {
  clearTimeout(typing);
  if (!state.find) return;
  state.find = null;
  own.delete(HUNT);
  invoke("files_find", { path: state.path, query: "", hidden: false, turn: ++hunt }).catch(() => {});
}

export function seek(text, now = false) {
  clearTimeout(typing);
  if (state.find) state.find.first = null; // ktoś pisze dalej
  const query = text.trim();
  if (query === (state.find?.query ?? "") && !now) return;
  if (query) return void (typing = setTimeout(start, now ? 0 : 180, query));
  hand++;
  stopFind();
  prune([]);
  tell("place");
}

/** Enter w szukaniu: szuka od razu, a pierwszy wynik zaznacza dopiero, gdy przyjdą wyniki właśnie tego szukania. */
export function seekFirst(text, then) {
  const query = text.trim();
  clearTimeout(typing);
  const old = query === state.find?.query && !state.find.fresh;
  if (query && query !== state.find?.query) start(query);
  if (state.find) state.find.first = { hand, then, old };
  land();
}

function land() {
  const { first, fresh, done } = state.find ?? {};
  if (!first || fresh) return;
  const [entry] = entriesOf();
  if (!entry && !done) return;
  state.find.first = null;
  if (!entry || first.hand !== hand) return;
  if (!first.old || !chosen().length) choose([entry.path]); // w gotowych wynikach zostaje to, co ktoś w nich wybrał
  first.then();
}

function start(query) {
  const { path } = state;
  const turn = ++hunt;
  hand++;
  // Dopóki nie ma nowych trafień, zostają poprzednie, żeby lista nie mrugała przy każdej literze.
  state.find = { query, path, turn, entries: state.find?.entries ?? [], done: false, all: true, fresh: true, trouble: null };
  if (path === RECENT || path === BIN) {
    const words = plain(query).split(/\s+/);
    const entries = (listing()?.entries ?? []).filter((entry) => words.every((word) => plain(entry.name).includes(word)));
    found({ turn, entries, done: true, all: true });
  } else {
    invoke("files_find", { path, query, hidden: state.options.hidden, turn }).catch((reason) => {
      if (state.find?.turn !== turn) return;
      Object.assign(state.find, { trouble: said(reason), entries: [], done: true });
      tell("list");
    });
  }
  tell("place");
}

export function found({ turn, entries, done, all }) {
  const { find } = state;
  if (find?.turn !== turn) return;
  if (find.fresh) [find.entries, find.fresh] = [[], false];
  find.entries.push(...entries);
  Object.assign(find, { done, all });
  prune([]);
  tell("list");
  land();
}
