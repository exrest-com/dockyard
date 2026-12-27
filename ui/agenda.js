/** Wydarzenia z połączonych kalendarzy, dla okienka pod zegarem i dla paska. Podaje je src/calendars.rs. */
import { invoke } from "./common.js";
import { locale, t } from "./words.js";

const hour = new Intl.DateTimeFormat(locale, { hour: "2-digit", minute: "2-digit" });

/** Dzień o tyle dalej. Doba miewa 23 albo 25 godzin, więc nie wolno dodawać godzin. */
export const day = (date, more = 0) => new Date(date.getFullYear(), date.getMonth(), date.getDate() + more);

/** Wydarzenia od dnia `from` do dnia przed `to`, od najwcześniejszego; całodniowe stoją przed innymi z tego dnia. */
export async function events(from, to) {
  const found = await invoke("calendar_events", { from: from / 1000, to: to / 1000 });
  return (found ?? [])
    .map((event) => ({ ...event, start: new Date(event.start), end: new Date(event.end) }))
    .filter((event) => touches(event, from, to))
    .sort((a, b) => b.whole - a.whole || a.start - b.start || a.end - b.end || (a.title ?? "").localeCompare(b.title ?? "", locale));
}

/** Czy wydarzenie choć na chwilę wypada między tymi chwilami. */
const touches = ({ start, end }, from, to) => start < to && (end > from || start >= from);

export const on = (event, date) => touches(event, day(date), day(date, 1));

/** Całodniowe trwa cały dzień, ale nikt nie „jest w trakcie” urodzin. */
export const lasts = ({ start, end, whole }, now) => !whole && start <= now && end > now;
export const over = ({ start, end }, now) => end <= now && start < now;

/** Godziny wydarzenia tego dnia, w dwóch wierszach. Długie zaczyna się albo kończy innego dnia. */
export function hours({ start, end, whole }, date) {
  const [before, after] = [start < day(date), end > day(date, 1)];
  if (whole || (before && after)) return [t("Cały", "All"), t("dzień", "day")];
  if (before) return [t("do", "until"), hour.format(end)];
  if (after) return [t("od", "from"), hour.format(start)];
  return [hour.format(start), ...(end > start ? [hour.format(end)] : [])];
}

export const name = ({ title }) => title ?? t("Bez tytułu", "No title");

/** Następne wydarzenie dzisiaj, jednym zdaniem; pusto, gdy dziś nic już się nie zacznie. */
export function next(list, now) {
  const event = list.find((event) => !event.whole && event.start > now && on(event, now));
  return event ? `${t("Następne", "Next")}: ${hour.format(event.start)} ${name(event)}` : "";
}
