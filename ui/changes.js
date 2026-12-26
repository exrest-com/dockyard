/** Zmiany z GitHuba, wspólne dla paska i okienka: jak je nazwać, kiedy przyszły i jaki mają znak. */
import { locale, plural, t } from "./words.js";

export const GITHUB = `<svg class="mark" viewBox="0 0 16 16" aria-hidden="true"><path d="M8 0c4.42 0 8 3.58 8 8a8.013 8.013 0 0 1-5.45 7.59c-.4.08-.55-.17-.55-.38 0-.27.01-1.13.01-2.2 0-.75-.25-1.23-.54-1.48 1.78-.2 3.65-.88 3.65-3.95 0-.88-.31-1.59-.82-2.15.08-.2.36-1.02-.08-2.12 0 0-.67-.22-2.2.82-.64-.18-1.32-.27-2-.27-.68 0-1.36.09-2 .27-1.53-1.03-2.2-.82-2.2-.82-.44 1.1-.16 1.92-.08 2.12-.51.56-.82 1.28-.82 2.15 0 3.06 1.86 3.75 3.64 3.95-.23.2-.44.55-.51 1.07-.46.21-1.61.55-2.33-.66-.15-.24-.6-.83-1.23-.82-.67.01-.27.38.01.53.34.19.73.9.82 1.13.16.45.68 1.31 2.69.94 0 .67.01 1.3.01 1.49 0 .21-.15.45-.55.38A7.995 7.995 0 0 1 0 8c0-4.42 3.58-8 8-8Z"/></svg>`;

const sign = (inside) => `<svg viewBox="0 0 20 20" aria-hidden="true">${inside}</svg>`;
export const SIGNS = {
  merged: sign('<circle cx="6" cy="5" r="2"/><circle cx="6" cy="15" r="2"/><circle cx="14" cy="11" r="2"/><path d="M6 7v6M6 7c.4 2.6 2.6 4 6 4"/>'),
  commit: sign('<circle cx="10" cy="10" r="3"/><path d="M2.8 10H7m6 0h4.2"/>'),
  opened: sign('<circle cx="6" cy="5" r="2"/><circle cx="6" cy="15" r="2"/><circle cx="14" cy="15" r="2"/><path d="M6 7v6m8 0V8a2.4 2.4 0 0 0-2.4-2.4H10m1.7-2-2 2 2 2"/>'),
  release: sign('<path d="M4 4.8v4.4l7.2 7.2 5.2-5.2L9.2 4H4.8a.8.8 0 0 0-.8.8Z"/><circle cx="7.3" cy="7.3" r=".7"/>'),
  broken: sign('<circle cx="10" cy="10" r="6.6"/><path d="m7.8 7.8 4.4 4.4m0-4.4-4.4 4.4"/>'),
  fixed: sign('<circle cx="10" cy="10" r="6.6"/><path d="m7 10.2 2.1 2.1 4-4.3"/>'),
};

/** `count(3, "zmiana", "zmiany", "zmian", ["change", "changes"])` → „3 zmiany” albo „3 changes”. Bez angielskich form zostaje polski. */
export const count = (n, one, few, many, english = [one, many]) => `${n} ${plural(n, [one, few, many], english)}`;

/** Co się stało, np. „Weszło #41”. Zmiana testów mówi za siebie samym tytułem. */
export function what({ kind, number, into, count: n }) {
  const tail = number ? ` #${number}` : "";
  if (kind === "merged") return into ? t(`Weszło do ${into}${tail}`, `Merged into ${into}${tail}`) : t(`Weszło${tail}`, `Merged${tail}`);
  if (kind === "opened") return `${t("Nowy PR", "New PR")}${tail}`;
  if (kind === "commit") return n > 1 ? count(n, "commit", "commity", "commitów", ["commit", "commits"]) : "Commit";
  return kind === "release" ? t("Nowa wersja", "New version") : "";
}

/** Całość w jednym wierszu: „Weszło #41: Logowanie przez Google”. */
export const sentence = (change) => [what(change), change.title].filter(Boolean).join(": ");

const short = new Intl.DateTimeFormat(locale, { day: "numeric", month: "short" });
/** „teraz”, „5 min”, „3 godz.”, „2 dni”, a dawniej niż tydzień temu sama data. */
export function ago(when, now = Date.now()) {
  const minutes = Math.floor((now - Date.parse(when)) / 60_000);
  if (Number.isNaN(minutes)) return "";
  if (minutes < 1) return t("teraz", "now");
  if (minutes < 60) return `${minutes} min`;
  if (minutes < 24 * 60) return `${Math.floor(minutes / 60)} ${t("godz.", "h")}`;
  const days = Math.floor(minutes / (24 * 60));
  return days < 7 ? count(days, "dzień", "dni", "dni", ["day", "days"]) : short.format(new Date(when));
}

const weekday = new Intl.DateTimeFormat(locale, { weekday: "long", day: "numeric", month: "long" });
const midnight = (date) => new Date(date.getFullYear(), date.getMonth(), date.getDate());
/** Nagłówek dnia: „Dzisiaj”, „Wczoraj” albo „wtorek, 22 grudnia”. */
export function day(when, now = new Date()) {
  const date = new Date(when);
  const days = Math.round((midnight(now) - midnight(date)) / 86_400_000);
  return days <= 0 ? t("Dzisiaj", "Today") : days === 1 ? t("Wczoraj", "Yesterday") : weekday.format(date);
}

export const TESTS = { good: t("Testy przechodzą", "Tests pass"), bad: t("Testy nie przechodzą", "Tests fail"), busy: t("Testy trwają", "Tests running") };

/** Obrazek konta, a dopóki go nie ma, pierwsza litera. */
export function face(login, avatar) {
  const box = Object.assign(document.createElement("span"), { className: "face", textContent: login.charAt(0).toUpperCase() });
  if (!avatar) return box;
  const image = Object.assign(new Image(), { alt: "", draggable: false });
  image.addEventListener("load", () => box.replaceChildren(image));
  image.src = avatar;
  return box;
}
