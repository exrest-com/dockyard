/** Słowa okna „Pliki”: rozmiary, daty, kolejność i podział na dni. */
import { count } from "./changes.js";
import { english, locale, plural, t } from "./words.js";

export { count };
/** Jak `localeCompare("pl", { numeric: true })`, ale przy tysiącach plików wielokrotnie szybciej. */
const order = new Intl.Collator(locale, { numeric: true });
const byName = (a, b) => order.compare(a.name, b.name) || order.compare(a.path, b.path);

const SORTS = {
  name: byName,
  changed: (a, b) => (a.changed ?? 0) - (b.changed ?? 0),
  size: (a, b) => (a.size ?? 0) - (b.size ?? 0),
  kind: (a, b) => order.compare(a.kind, b.kind),
};

/** Foldery zawsze pierwsze. Rozmiaru nie mają, więc wtedy stoją po nazwie. */
export function sorted(entries, { sort, down }) {
  const turn = down ? -1 : 1;
  const by = (a, b) => turn * (SORTS[sort] ?? byName)(a, b) || byName(a, b);
  const [folders, files] = [entries.filter((entry) => entry.folder), entries.filter((entry) => !entry.folder)];
  folders.sort(sort === "size" ? byName : by);
  return [...folders, ...files.sort(by)];
}

/** Rozszerzenie z ścieżki, bo nazwa skrótu go nie pokazuje. */
export function ending({ path, folder }) {
  const file = path.slice(path.lastIndexOf("\\") + 1);
  const dot = file.lastIndexOf(".");
  return folder || dot < 1 ? "" : file.slice(dot + 1).toLowerCase();
}

/* ---- ścieżki ---- */

export const COMPUTER = "computer:";
export const BIN = "bin:";
export const RECENT = "recent:";
export const isSpecial = (path) => /^[a-z]{3,}:$/i.test(path);
const bare = (path) => path.toLowerCase().replace(/\\+$/, "");
export const same = (a, b) => bare(a) === bare(b);
/** Czy `path` to `folder` albo coś w nim. */
export const under = (folder, path) => same(folder, path) || bare(path).startsWith(`${bare(folder)}\\`);
/** Folder wyżej; nad dyskiem i nad miejscami specjalnymi jest „Ten komputer”. */
export function above(path) {
  const short = path.replace(/\\+$/, "");
  const cut = short.lastIndexOf("\\");
  if (isSpecial(path) || cut < 0 || (short.startsWith("\\\\") && short.split("\\").length <= 4)) return COMPUTER;
  const up = short.slice(0, cut);
  return up.endsWith(":") ? `${up}\\` : up;
}
/** Nazwa miejsca, którego program jeszcze nie opisał. */
export const nameOf = (path) => ({ [RECENT]: t("Ostatnie", "Recent"), [BIN]: t("Kosz", "Recycle Bin"), [COMPUTER]: t("Ten komputer", "This PC") })[path] ?? (path.replace(/\\+$/, "").split("\\").at(-1) || path);
/** Droga do folderu z samej ścieżki. */
export function steps(path) {
  const list = [{ name: nameOf(path), path }];
  for (let up = above(path); up !== COMPUTER; up = above(up)) list.unshift({ name: nameOf(up), path: up });
  return list;
}
/** Dysk albo komputer w sieci: od niego zależy, czy upuszczenie przenosi, czy kopiuje. */
export const disk = (path) => (path.startsWith("\\\\") ? path.split("\\").slice(0, 4).join("\\") : path.slice(0, 2)).toLowerCase();

/* ---- rozmiary i daty ---- */

const UNITS = ["B", "KB", "MB", "GB", "TB", "PB"];
const tenth = new Intl.NumberFormat(locale, { maximumFractionDigits: 1 });
export function bytes(size) {
  if (size === null || size === undefined) return "";
  let unit = 0;
  while (size >= 999.5 && unit < UNITS.length - 1) [size, unit] = [size / 1024, unit + 1];
  return `${tenth.format(size < 10 && unit ? size : Math.round(size))} ${UNITS[unit]}`;
}

/** Długość nagrania: 0:42, 1:03:20. */
export function length(seconds) {
  const all = Math.round(seconds);
  const two = (n) => String(n).padStart(2, "0");
  const [h, m, s] = [Math.floor(all / 3600), Math.floor(all / 60) % 60, all % 60];
  return h ? `${h}:${two(m)}:${two(s)}` : `${m}:${two(s)}`;
}

const clock = new Intl.DateTimeFormat(locale, { hour: "numeric", minute: "2-digit" });
const long = new Intl.DateTimeFormat(locale, { day: "numeric", month: "long", year: "numeric" });
const short = new Intl.DateTimeFormat(locale, { day: "numeric", month: "short", year: "numeric" });
const month = new Intl.DateTimeFormat(locale, { month: "long", year: "numeric" });
const midnight = (date) => new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
const daysAgo = (date, now) => Math.round((midnight(now) - midnight(date)) / 86_400_000);

function moment(at, format) {
  if (at === null || at === undefined) return "";
  const date = new Date(at);
  const days = daysAgo(date, new Date());
  return `${days === 0 ? t("dzisiaj", "today") : days === 1 ? t("wczoraj", "yesterday") : format.format(date)}, ${clock.format(date)}`;
}
export const when = (at) => moment(at, long);
export const whenShort = (at) => moment(at, short);

/** Nagłówek grupy: Dzisiaj, Wczoraj, W tym tygodniu, W tym miesiącu, a dawniej nazwa miesiąca. */
export function group(at, now = new Date()) {
  if (at === null || at === undefined) return t("Bez daty", "No date");
  const date = new Date(at);
  const days = daysAgo(date, now);
  if (days <= 0) return t("Dzisiaj", "Today");
  if (days === 1) return t("Wczoraj", "Yesterday");
  if (days <= (now.getDay() + 6) % 7) return t("W tym tygodniu", "This week"); // tydzień zaczyna się w poniedziałek
  if (date.getMonth() === now.getMonth() && date.getFullYear() === now.getFullYear()) return t("W tym miesiącu", "This month");
  const name = month.format(date);
  return name.charAt(0).toUpperCase() + name.slice(1);
}

export const things = (n) => `${n} ${plural(n, ["pozycja", "pozycje", "pozycji"], ["item", "items"])}`;
export const quoted = (name) => (english ? `“${name}”` : `„${name}”`); // bez tłumaczenia
/** Odrzucone obietnice niosą zdanie po polsku; błąd samej strony już nie. */
export const said = (reason) => (typeof reason === "string" && reason ? reason : reason?.message ?? t("Nie udało się tego zrobić.", "That did not work."));
