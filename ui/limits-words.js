/** Limity Claude, wspólne dla paska i okienka: ich znak i terminy słowami. Liczby podaje src/limits.rs. */

/** Klepsydra. Po najechaniu się przewraca. */
export const HOURGLASS = '<path d="M5 3h10M5 17h10M6.3 3v2.4c0 2.2 3.7 3 3.7 4.6s-3.7 2.4-3.7 4.6V17M13.7 3v2.4c0 2.2-3.7 3-3.7 4.6s3.7 2.4 3.7 4.6V17"/><path fill="currentColor" stroke-width="1" d="M8.2 15.6 10 13.7l1.8 1.9Z"/>';
export const SAND = `<svg class="sand" viewBox="0 0 20 20" aria-hidden="true">${HOURGLASS}</svg>`;

const clock = new Intl.DateTimeFormat("pl", { hour: "numeric", minute: "2-digit" });
const date = new Intl.DateTimeFormat("pl", { day: "numeric", month: "long" });
const short = new Intl.DateTimeFormat("pl", { weekday: "short" });
const DAYS = ["w niedzielę", "w poniedziałek", "we wtorek", "w środę", "w czwartek", "w piątek", "w sobotę"];

const midnight = (when) => new Date(when.getFullYear(), when.getMonth(), when.getDate());
const daysTo = (when, now) => Math.round((midnight(when) - midnight(now)) / 86_400_000);

/** „o 11:20”, „jutro o 4:00”, „w sobotę o 4:00”, a za tydzień i dalej także z datą. */
export function moment(seconds, now = new Date()) {
  const when = new Date(seconds * 1000);
  const [days, time] = [daysTo(when, now), `o ${clock.format(when)}`];
  if (days === 0) return time;
  if (days === 1) return `jutro ${time}`;
  if (days === -1) return `wczoraj ${time}`;
  if (days > 1 && days < 7) return `${DAYS[when.getDay()]} ${time}`;
  return `${days === 7 ? `${DAYS[when.getDay()]}, ` : ""}${date.format(when)} ${time}`;
}

/** „za 2 godz. 5 min”; dalej niż dobę wystarcza sam dzień. */
function left(seconds, now) {
  const minutes = Math.ceil((seconds * 1000 - now) / 60_000);
  if (minutes >= 24 * 60) return "";
  const [hours, rest] = [Math.floor(minutes / 60), minutes % 60];
  return minutes <= 1 ? "za chwilę" : `za ${[hours && `${hours} godz.`, rest && `${rest} min`].filter(Boolean).join(" ")}`;
}

/** Ile poszło; `null`, gdy nie wiadomo. Po odnowieniu stara liczba jest już nieprawdą. */
export const used = (window, now = Date.now()) => (!window || (window.resets && window.resets * 1000 <= now) ? null : window.used);

/** Kiedy limit się odnowi, całym zdaniem. */
export function renewal(window, now = new Date()) {
  if (!window) return "Claude Code nie podaje tego limitu";
  if (!window.resets) return window.used === 0 ? "Jeszcze nic nie poszło" : "Nie wiadomo, kiedy się odnowi";
  if (window.resets * 1000 <= now) return `Limit odnowił się ${moment(window.resets, now)}`;
  return `Odnowi się ${[moment(window.resets, now), left(window.resets, now)].filter(Boolean).join(", ")}`;
}

/** Termin tak krótki, żeby zmieścił się na pasku zamiast podpisu: „o 11:20” albo „sob. 4:00”. */
export function brief(seconds, now = new Date()) {
  const when = new Date(seconds * 1000);
  return `${daysTo(when, now) === 0 ? "o" : short.format(when)} ${clock.format(when)}`;
}

/** Dlaczego nie ma liczb: krótko i co można z tym zrobić. */
export const TROUBLES = {
  missing: ["Nie ma Claude Code", "Limity podaje program Claude Code. Zainstaluj go i zaloguj się, a liczby pojawią się tutaj."],
  signedOut: ["Claude Code czeka na logowanie", "Uruchom Claude Code, zaloguj się na swoje konto i sprawdź jeszcze raz."],
  noLimits: ["To konto nie ma limitów", "Limity mają plany takie jak Pro, Max i Team. Z\u00a0kluczem API płaci się za użycie."],
  offline: ["Brak połączenia", "Nie udało się pobrać limitów. Sprawdź internet i spróbuj jeszcze raz."],
  silent: ["Claude Code nie odpowiada", "Spróbuj jeszcze raz za chwilę."],
  unclear: ["Nie da się odczytać limitów", "Zaktualizuj Claude Code i sprawdź jeszcze raz. Jeśli to nie pomoże, trzeba poczekać na nowszy Dockyard."],
};
