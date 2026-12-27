/** OpenBot, wspólne dla paska, okienka i Centrum: znak i to, co o nim wiadomo, słowami. Stan podaje src/openbot.rs. */
import { moment } from "./limits-words.js";
import { locale, plural, t } from "./words.js";

/** Własny rysunek: głowa robota z antenką. */
export const SIGN = '<path class="mast" d="M10 6.3V4.4"/><circle class="mast" cx="10" cy="3.2" r="1.2"/><rect x="3.9" y="6.3" width="12.2" height="9.7" rx="3.4"/><path d="M1.9 10v2.4M18.1 10v2.4"/><path class="eyes" d="M7.7 10.1v1.9M12.3 10.1v1.9"/>';

const clock = new Intl.DateTimeFormat(locale, { hour: "numeric", minute: "2-digit" });
const weekday = new Intl.DateTimeFormat(locale, { weekday: "short" });
const date = new Intl.DateTimeFormat(locale, { day: "numeric", month: "short" });

/** Termin na pasek: „9:00”, „pon. 9:00” albo „3 sty 9:00”. */
function brief(seconds, now) {
  const when = new Date(seconds * 1000);
  const days = Math.round((new Date(when).setHours(0, 0, 0, 0) - new Date(now).setHours(0, 0, 0, 0)) / 86_400_000);
  return `${days === 0 ? "" : `${(days < 7 ? weekday : date).format(when)} `}${clock.format(when)}`;
}

const nearest = (a, b) => (a ?? Infinity) - (b ?? Infinity) || 0; // bez terminu na koniec, a dwa takie zostają na swoich miejscach

/** Agenci od tego, którego zadanie ruszy najwcześniej. Wstrzymane zadania są tylko policzone, a termin, który minął, nic już nie mówi. */
export function plans(view, now = new Date()) {
  return (view?.agents ?? [])
    .map(({ id, name, status, since, routines, unsure }) => {
      const active = routines.filter(({ active }) => active)
        .map(({ name, next }) => ({ name: name ?? t("Zadanie bez nazwy", "Unnamed routine"), next: next * 1000 > now ? next : null }))
        .sort((a, b) => nearest(a.next, b.next));
      return { id, status: status ?? null, since: since ?? null, name: name ?? t("Agent bez nazwy", "Unnamed agent"), active, paused: routines.length - active.length, next: active[0]?.next ?? null, unsure: !!unsure };
    })
    .sort((a, b) => nearest(a.next, b.next));
}

export const crew = (count) => `${count} ${plural(count, ["agent", "agentów", "agentów"], ["agent", "agents"])}`;

/** Od najpilniejszego. Kto nic nie robi, zostaje w kolejności OpenBota. */
const URGENT = ["needsPerson", "working", "queued"];
const urgency = ({ status }) => (URGENT.indexOf(status) + 1 || URGENT.length + 1);
export const byUrgency = (list) => [...list].sort((a, b) => urgency(a) - urgency(b));

/** Co robi agent. O wolnym nie ma czego pisać. Po polsku pasuje też do „2 agentów”. */
export function doing({ status, since }, now) {
  const minutes = since ? Math.floor((now / 1000 - since) / 60) : 0;
  const long = minutes < 60 ? `${minutes} min` : `${Math.floor(minutes / 60)} ${t("godz.", "h")}`;
  switch (status) {
    case "needsPerson": return t("czeka na Ciebie", "needs you");
    case "working": return minutes > 0 ? t(`pracuje od ${long}`, `working for ${long}`) : t("pracuje", "working");
    case "queued": return t("ma coś w kolejce", "has work queued");
    default: return "";
  }
}

/** Dwa napisy na pasku: kto i co. Najpierw ten, kto czeka na człowieka, potem ci, co pracują. */
export function headline(view, now = new Date()) {
  const list = view?.agents ?? [];
  for (const status of URGENT) {
    const busy = list.filter((agent) => agent.status === status);
    if (!busy.length) continue;
    const many = busy.length > 1;
    // Bez czasu, bo widget zmieniałby szerokość co minutę. Czas jest w dymku i w okienku.
    const what = many && status === "needsPerson" ? t("czeka na Ciebie", "need you") : many && status === "queued" ? t("ma coś w kolejce", "have work queued") : doing({ status }, now);
    return [many ? crew(busy.length) : (busy[0].name ?? t("Agent bez nazwy", "Unnamed agent")), what];
  }
  return ["OpenBot", line(view, now)];
}

/** Czy jest kogo pokazywać: działa tutaj albo odpowiada serwer. */
export const alive = (view) => Boolean(view?.server ? view.agents && !view.trouble : view?.running);

/** To samo o OpenBocie na serwerze. */
const far = ({ agents, trouble }) => {
  if (trouble === "refused" || trouble === "notAllowed") return t("Brak dostępu", "No access");
  if (trouble === "away") return t("Serwer nie odpowiada", "The server does not answer");
  if (trouble) return t("Niezrozumiała odpowiedź serwera", "The server's answer is not clear");
  return agents ? t("Połączony z serwerem", "Connected to the server") : t("Łączę z serwerem…", "Connecting to the server…");
};

/** Jedno słowo: czy jest i czy działa. */
export const status = (view) => (!view ? "" : view.server ? far(view)
  : !view.installed ? t("Nie zainstalowany", "Not installed") : view.running ? t("Działa", "Running") : t("Wyłączony", "Closed"));

/** Bez godzin choćby jednego agenta nie wiadomo, które zadanie jest następne. */
export const isSure = (list) => !list.some(({ unsure }) => unsure);

/** Drugi wiersz na pasku. */
export function line(view, now = new Date()) {
  const list = plans(view, now);
  if (!list.length || (view.server && view.trouble)) return status(view);
  return `${crew(list.length)}${list[0].next && isSure(list) ? `, ${t("następne", "next")} ${brief(list[0].next, now)}` : ""}`;
}

/** Cały dymek nad widgetem. */
export function about(view, now = new Date()) {
  const list = plans(view, now);
  const busy = byUrgency(list).map((agent) => [agent.name, doing(agent, now)]).filter(([, what]) => what).slice(0, 4).map((pair) => pair.join(" "));
  const plan = list.filter(({ next }) => next).slice(0, 4);
  return [["OpenBot", !view?.server && view?.version].filter(Boolean).join(" "), status(view), ...busy, ...plan.map(({ name, active, next }) => `${name}: ${active[0].name}, ${moment(next, now)}`)].filter(Boolean).join("\n");
}

/** Nazwy ustawień są takie jak w OpenBocie; on też ma polską wersję. */
export const HOW = t(
  "Jeśli chcesz widzieć tu agentów i ich zadania, otwórz w OpenBocie ustawienia agenta, dział „Dostęp”, i włącz „Lokalne skrypty”. Po angielsku to „Permissions” i „Local scripts”.",
  "If you want to see agents and their routines here, open the agent's settings in OpenBot, go to Permissions and turn on Local scripts.",
);
