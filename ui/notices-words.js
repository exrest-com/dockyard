/** Słowa i znak powiadomień, wspólne dla okienka, paska i Centrum. */
import { locale, plural, t } from "./words.js";

/** Dzwonek i osobno serce, żeby kołysały się każde po swojemu. */
export const BELL = '<path class="bell" d="M10 3a4.700 4.700 0 0 0-4.700 4.700c0 3.500-1.500 4.500-1.500 5.800h12.400c0-1.300-1.500-2.300-1.500-5.800A4.700 4.700 0 0 0 10 3Z"/><path class="clapper" d="M8.200 16.100a2.050 2.050 0 0 0 3.600 0"/>';

const [MINUTE, DAY] = [60_000, 86_400_000];
const clock = new Intl.DateTimeFormat(locale, { hour: "2-digit", minute: "2-digit" });
const weekday = new Intl.DateTimeFormat(locale, { weekday: "short" });
const date = new Intl.DateTimeFormat(locale, { day: "numeric", month: "short" });
const dated = new Intl.DateTimeFormat(locale, { day: "numeric", month: "short", year: "numeric" });
const full = new Intl.DateTimeFormat(locale, { dateStyle: "full", timeStyle: "short" });

/** Ile północy dzieli te chwile. Doba przy zmianie czasu ma 23 albo 25 godzin, stąd zaokrąglenie. */
const midnight = (when) => new Date(when.getFullYear(), when.getMonth(), when.getDate());
const days = (when, now) => Math.round((midnight(now) - midnight(when)) / DAY);

/** Kiedy przyszło: „przed chwilą”, „12 min temu”, „14:05”, „wczoraj 18:20”, „pon. 9:10”, „3 gru”. */
export function moment(at, now) {
  const when = new Date(at);
  const minutes = Math.floor((now - when) / MINUTE);
  if (minutes < 1) return t("przed chwilą", "just now"); // także z przyszłości, po cofnięciu zegara
  if (minutes < 60) return t(`${minutes} min temu`, `${minutes} min ago`);
  const ago = days(when, now);
  if (ago < 1) return clock.format(when);
  if (ago === 1) return `${t("wczoraj", "yesterday")} ${clock.format(when)}`;
  if (ago < 7) return `${weekday.format(when)} ${clock.format(when)}`;
  return (when.getFullYear() === now.getFullYear() ? date : dated).format(when);
}

export const exact = (at) => full.format(new Date(at));

export const more = (count) => t(`jeszcze ${count}`, `${count} more`);

/** Dymek dzwonka. */
export function summary({ fresh, total }) {
  if (fresh) return `${t("Powiadomienia", "Notifications")}: ${fresh} ${plural(fresh, ["nowe", "nowe", "nowych"], ["new", "new"])}`;
  return total ? `${t("Powiadomienia", "Notifications")}: ${total}` : t("Nie ma nowych powiadomień", "No new notifications");
}

/** Liczba na znaczku; dłuższa by się nie zmieściła. */
export const short = (count) => (count > 99 ? "99+" : String(count));
