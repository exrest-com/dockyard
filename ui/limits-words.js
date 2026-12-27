/** Limity, wspólne dla paska, okienka i Centrum: znak, nazwy i terminy słowami. Liczby podaje src/limits.rs. */
import { locale, t } from "./words.js";

/** Znak limitów w Centrum: dwa złączone pierścienie. */
export const SIGN = '<path d="M10 2.800a7.200 7.200 0 1 1-6.700 4.600"/><path d="M10 6.300a3.700 3.700 0 1 1-3.500 4.900"/>';

/** Nazwa u kogoś i program, który podaje jego limity. */
export const MAKERS = { claude: ["Claude", "Claude Code"], codex: ["Codex", "Codex"], gemini: ["Gemini", "Antigravity CLI"] };

/** Numer konta dodanego w Dockyard (`claude-2`, `codex-1`); `null` przy zwykłym koncie programu. */
export const added = (id) => id.match(/-(\d+)$/)?.[1] ?? null;

/** Czyje to limity, gdy konto nie podało adresu. */
export const owner = ({ id, kind, who }) => who ?? (added(id) ? t(`Konto dodane w Dockyard, nr ${added(id)}`, `Account ${added(id)} added in Dockyard`) : id === "claude" ? t("Konto z Claude Code", "Claude Code's account") : MAKERS[kind][1]);

/** Podpisy obu okien. Zwykle to 5 godzin i tydzień, ale plan może mieć inne. */
export function spans(usage) {
  const [hours, days] = [usage?.hours ?? 5, usage?.days ?? 7];
  return {
    session: { short: t(`${hours} godz.`, `${hours} h`), full: t(hours === 1 ? "Godzina" : hours % 10 > 1 && hours % 10 < 5 && (hours < 10 || hours > 20) ? `${hours} godziny` : `${hours} godzin`, hours === 1 ? "1 hour" : `${hours} hours`) },
    week: days === 7 ? { short: t("Tydz.", "Week"), full: t("Tydzień", "Week") } : { short: t(`${days} dni`, `${days} d`), full: t(`${days} dni`, `${days} days`) },
  };
}

/** Poziom, od którego kółko zmienia kolor. `value` to tyle, ile zostało, a progi programy podają od drugiej strony. */
export const tone = (value, usage) => (value === null || !usage || value > 100 - usage.warning ? "" : value > 100 - usage.critical ? "warm" : "hot");

const clock = new Intl.DateTimeFormat(locale, { hour: "numeric", minute: "2-digit" });
const date = new Intl.DateTimeFormat(locale, { day: "numeric", month: "long" });
const short = new Intl.DateTimeFormat(locale, { weekday: "short" });
const DAYS = t(
  ["w niedzielę", "w poniedziałek", "we wtorek", "w środę", "w czwartek", "w piątek", "w sobotę"],
  ["on Sunday", "on Monday", "on Tuesday", "on Wednesday", "on Thursday", "on Friday", "on Saturday"],
);

const midnight = (when) => new Date(when.getFullYear(), when.getMonth(), when.getDate());
const daysTo = (when, now) => Math.round((midnight(when) - midnight(now)) / 86_400_000);

/** „o 11:20”, „jutro o 4:00”, „w sobotę o 4:00”, a za tydzień i dalej także z datą. */
export function moment(seconds, now = new Date()) {
  const when = new Date(seconds * 1000);
  const [days, time] = [daysTo(when, now), `${t("o", "at")} ${clock.format(when)}`];
  if (days === 0) return time;
  if (days === 1) return `${t("jutro", "tomorrow")} ${time}`;
  if (days === -1) return `${t("wczoraj", "yesterday")} ${time}`;
  if (days > 1 && days < 7) return `${DAYS[when.getDay()]} ${time}`;
  return `${days === 7 ? `${DAYS[when.getDay()]}, ` : ""}${date.format(when)} ${time}`;
}

/** „za 2 godz. 5 min”; dalej niż dobę wystarcza sam dzień. */
function left(seconds, now) {
  const minutes = Math.ceil((seconds * 1000 - now) / 60_000);
  if (minutes >= 24 * 60) return "";
  const [hours, rest] = [Math.floor(minutes / 60), minutes % 60];
  return minutes <= 1 ? t("za chwilę", "in a moment") : `${t("za", "in")} ${[hours && t(`${hours} godz.`, `${hours} h`), rest && `${rest} min`].filter(Boolean).join(" ")}`;
}

/** Ile procent zostało; `null`, gdy nie wiadomo. Po odnowieniu stara liczba jest już nieprawdą. */
export const remaining = (window, now = Date.now()) => (!window || window.used === null || (window.resets && window.resets * 1000 <= now) ? null : Math.min(100, Math.max(0, 100 - window.used)));

/** Kiedy limit się odnowi, całym zdaniem. */
export function renewal(window, now = new Date()) {
  if (!window) return t("Program nie podaje tego limitu", "The program does not report this limit");
  if (!window.resets) return window.used === 0 ? t("Jeszcze nic nie poszło", "Nothing used yet") : t("Nie wiadomo, kiedy się odnowi", "Not known when it resets");
  if (window.resets * 1000 <= now) return `${t("Limit odnowił się", "Limit reset")} ${moment(window.resets, now)}`;
  return `${t("Odnowi się", "Resets")} ${[moment(window.resets, now), left(window.resets, now)].filter(Boolean).join(", ")}`;
}

/** Termin tak krótki, żeby zmieścił się na pasku zamiast podpisu: „o 11:20” albo „sob. 4:00”. */
export function brief(seconds, now = new Date()) {
  const when = new Date(seconds * 1000);
  return `${daysTo(when, now) === 0 ? t("o", "at") : short.format(when)} ${clock.format(when)}`;
}

/** Dlaczego nie ma liczb: krótko i co można z tym zrobić. */
export function why({ id, kind, trouble }) {
  const program = MAKERS[kind][1];
  switch (trouble) {
    case "missing": return [t(`Brak programu ${program}`, `${program} is missing`), t(`Limity podaje ${program}. Zainstaluj go i zaloguj się, a liczby pojawią się tutaj.`, `${program} reports the limits. Install it and sign in, and the numbers will appear here.`)];
    case "signedOut": return added(id)
      ? [t("To konto się wylogowało", "This account has signed out"), t("Usuń je w Centrum Dockyard, przy limitach, i dodaj jeszcze raz.", "Remove it in Dockyard Center, next to the limits, and add it again.")]
      : [t(`${program} czeka na logowanie`, `${program} is waiting to sign in`), t(`Uruchom ${program}, zaloguj się na swoje konto i sprawdź jeszcze raz.`, `Start ${program}, sign in to your account and check again.`)];
    case "noLimits": return [t("To konto nie ma limitów", "This account has no limits"), t("Limity mają plany. Z\u00a0kluczem API płaci się za użycie.", "Limits apply to plans. With an API key you pay for use.")];
    case "offline": return [t("Brak połączenia", "No connection"), t("Nie udało się pobrać limitów. Sprawdź internet i spróbuj jeszcze raz.", "The limits could not be fetched. Check your internet and try again.")];
    case "silent": return [t(`${program} nie odpowiada`, `${program} is not responding`), t("Spróbuj jeszcze raz za chwilę.", "Try again in a moment.")];
    default: return [t("Nie da się odczytać limitów", "The limits cannot be read"), t(`Zaktualizuj ${program} i sprawdź jeszcze raz. Jeśli to nie pomoże, trzeba poczekać na nowszy Dockyard.`, `Update ${program} and check again. If that does not help, wait for a newer Dockyard.`)];
  }
}
