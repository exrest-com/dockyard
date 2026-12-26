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
    .map(({ name, routines, unsure }) => {
      const active = routines.filter(({ active }) => active)
        .map(({ name, next }) => ({ name: name ?? t("Zadanie bez nazwy", "Unnamed routine"), next: next * 1000 > now ? next : null }))
        .sort((a, b) => nearest(a.next, b.next));
      return { name: name ?? t("Agent bez nazwy", "Unnamed agent"), active, paused: routines.length - active.length, next: active[0]?.next ?? null, unsure: !!unsure };
    })
    .sort((a, b) => nearest(a.next, b.next));
}

export const crew = (count) => `${count} ${plural(count, ["agent", "agentów", "agentów"], ["agent", "agents"])}`;

/** Jedno słowo: czy jest i czy działa. */
export const status = (view) => (!view ? "" : !view.installed ? t("Nie zainstalowany", "Not installed") : view.running ? t("Działa", "Running") : t("Wyłączony", "Closed"));

/** Bez godzin choćby jednego agenta nie wiadomo, które zadanie jest następne. */
export const isSure = (list) => !list.some(({ unsure }) => unsure);

/** Drugi wiersz na pasku. */
export function line(view, now = new Date()) {
  const list = plans(view, now);
  if (!list.length) return status(view);
  return `${crew(list.length)}${list[0].next && isSure(list) ? `, ${t("następne", "next")} ${brief(list[0].next, now)}` : ""}`;
}

/** Cały dymek nad widgetem. */
export function about(view, now = new Date()) {
  const plan = plans(view, now).filter(({ next }) => next).slice(0, 4);
  return [["OpenBot", view?.version].filter(Boolean).join(" "), status(view), ...plan.map(({ name, active, next }) => `${name}: ${active[0].name}, ${moment(next, now)}`)].filter(Boolean).join("\n");
}
