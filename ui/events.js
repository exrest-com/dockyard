/** Wydarzenia w okienku pod zegarem: kropki przy dniach i lista pod miesiącem. Bez połączonego kalendarza nic z tego nie widać.
 *
 *  const events = createEvents({ changed });
 *  events.open();            // okienko się otworzyło
 *  events.month(from, to);   // te dni widać teraz w siatce
 *  events.on                 // czy jest co pokazywać
 *  events.of(day)            // wydarzenia tego dnia
 *  events.tones(day)         // kolory kropek
 *  events.choose(day)        // `null`: dziś i najbliższe
 *  `changed` woła się, gdy siatkę trzeba narysować od nowa. */
import { events as load, day, hours, lasts, name, on, over } from "./agenda.js";
import { el, invoke, listen } from "./common.js";
import { gear } from "./gear.js";
import { moment } from "./limits-words.js";
import { locale, t } from "./words.js";

const $ = (id) => document.getElementById(id);
const DOTS = 3; // więcej nie mieści się pod liczbą
const SOON = 14; // tyle dni naprzód sięga lista najbliższych
const ENOUGH = 4; // po tylu wierszach nie zaczyna następnego dnia
const CAMERA = '<svg viewBox="0 0 20 20" aria-hidden="true"><rect x="2.500" y="5.500" width="10" height="9" rx="2.400"/><path d="m12.500 9 4.500-2.500v7L12.500 11"/></svg>';
const heading = new Intl.DateTimeFormat(locale, { weekday: "long", day: "numeric", month: "long" });
const upper = (text) => text.charAt(0).toUpperCase() + text.slice(1);

export function createEvents({ changed }) {
  const [box, list, fault] = [$("events"), $("agenda"), $("fault")];
  let view = null; // połączone kalendarze
  let range = null; // dni w siatce
  let [grid, soon] = [[], []];
  let chosen = null;
  let drawn = "";
  let turn = 0;

  const shown = () => view?.calendars.filter(({ on }) => on) ?? [];
  const tone = (id) => `tone-${view.calendars.find((one) => one.id === id)?.color ?? "accent"}`;

  /** Odpowiedź sprzed zmiany miesiąca już się nie liczy. */
  async function fetch() {
    const mine = (turn += 1);
    if (!shown().length) return;
    const today = day(new Date());
    const found = await Promise.all([range ? load(...range) : [], load(today, day(today, SOON))]).catch(() => null);
    if (mine !== turn || !found) return;
    [grid, soon] = found;
    changed();
    draw();
  }

  function take(now) {
    if (!now) return;
    const before = shown().length > 0;
    view = now;
    box.hidden = !shown().length;
    if (box.hidden) {
      [grid, soon] = [[], []];
      settle(null);
      if (before) changed();
    } else if (!before) changed();
    draw();
    fetch();
  }

  /** Dni z wydarzeniami do pokazania: wybrany albo dzisiejszy i kilka następnych. */
  function days(now) {
    if (chosen) return [[chosen, grid.filter((event) => on(event, chosen))]];
    const today = day(now);
    const groups = [];
    for (let more = 0, rows = 0; more < SOON && rows < ENOUGH; more += 1) {
      const date = day(today, more);
      const some = soon.filter((event) => on(event, date) && !over(event, now));
      if (some.length) groups.push([date, some]);
      rows += some.length;
    }
    return groups;
  }

  function title(date, now) {
    const [today, tomorrow] = [day(now), day(now, 1)].map(Number);
    return +date === today ? t("Dziś", "Today") : +date === tomorrow ? t("Jutro", "Tomorrow") : upper(heading.format(date));
  }

  function draw() {
    if (box.hidden) return;
    const now = new Date();
    const groups = days(now);
    const waits = shown().some(({ seen, busy, trouble }) => !seen && (busy || !trouble));
    const blind = shown().every(({ seen }) => !seen); // nie ma żadnych danych, więc „brak wydarzeń” byłoby zgadywaniem
    const troubles = shown().filter(({ trouble }) => trouble);
    // Lista rysuje się od nowa tylko wtedy, gdy coś się w niej zmieniło, bo ktoś może ją właśnie przewijać.
    const key = JSON.stringify([+day(now), chosen, waits, view.calendars, groups.map(([date, some]) => [date, some.map((event) => [event, lasts(event, now), over(event, now)])])]);
    if (key === drawn) return;
    drawn = key;
    $("when").textContent = chosen ? title(chosen, now) : t("Najbliższe", "Upcoming");
    $("near").hidden = !chosen;
    const empty = waits ? t("Wczytuję wydarzenia…", "Loading events…") : blind ? "" : chosen ? t("Brak wydarzeń", "No events") : t("Brak wydarzeń w najbliższych dwóch tygodniach", "No events in the next two weeks");
    const nodes = groups.flatMap(([date, some]) => [...(chosen ? [] : [el("h3", "", { textContent: title(date, now) })]), ...some.map((event) => row(event, date, now))]);
    list.replaceChildren(...(groups.some(([, some]) => some.length) ? nodes : empty ? [el("p", "", { textContent: empty })] : []));
    fault.hidden = !troubles.length;
    fault.replaceChildren(...troubles.map(({ name, trouble, seen }) => el("span", "", { textContent: `${name}: ${trouble}${seen ? `. ${t("Ostatnio wczytany", "Last loaded")} ${moment(seen)}` : ""}` })));
  }

  /** Tytuł i miejsce pisze ktoś obcy, więc są zawsze zwykłym tekstem. */
  function row(event, date, now) {
    const node = el("article", tone(event.calendar));
    const goes = lasts(event, now);
    node.classList.toggle("goes", goes);
    node.classList.toggle("over", +day(now) === +date && over(event, now)); // w minionym dniu skończyło się wszystko
    const [time, text] = [el("time"), el("div")];
    time.append(...hours(event, date).map((part) => el("span", "", { textContent: part })));
    text.append(el("b", "", { textContent: name(event), title: name(event) }));
    const more = [goes && t("Trwa", "Now"), event.place].filter(Boolean).join(", ");
    if (more) text.append(el("small", "", { textContent: more, title: event.place ?? "" }));
    node.append(time, text);
    if (event.meeting && !over(event, now)) {
      const join = el("button", "join", { innerHTML: CAMERA, title: t("Otwórz spotkanie w Google Meet", "Open the Google Meet call") });
      join.append(t("Dołącz", "Join"));
      join.setAttribute("aria-label", `${t("Dołącz", "Join")}: ${name(event)}`);
      join.addEventListener("click", () => invoke("calendar_join", { address: event.meeting }).catch(() => {})); // o kłopocie mówi sam program
      node.append(join);
    }
    return node;
  }

  /** Karta stoi przy pasku, więc każda zmiana jej wysokości przesuwałaby dni pod palcem. Lista dnia ma tyle miejsca, ile najbliższe. */
  function settle(date) {
    chosen = date;
    list.style.height = date ? list.style.height || `${list.offsetHeight}px` : "";
  }

  function choose(date) {
    settle(date && +date !== +chosen ? date : null);
    changed();
    draw();
    list.scrollTop = 0;
  }

  let told = 0;
  async function ask() {
    const before = told;
    const now = await invoke("calendars_state").catch(() => null);
    if (before === told) take(now); // zdarzenie, które przyszło w tym czasie, jest nowsze
    return shown().length > 0;
  }

  $("near").addEventListener("click", () => choose(null));
  gear($("setup"), "calendar");
  listen("calendars", ({ payload }) => {
    told += 1;
    take(payload);
  });
  ask(); // okienko powstaje przed kliknięciem, więc otworzy się już z wydarzeniami

  return {
    get on() {
      return shown().length > 0;
    },
    get chosen() {
      return chosen;
    },
    choose,
    draw,
    of: (date) => grid.filter((event) => on(event, date)),
    tones: (date) => view.calendars.filter(({ id }) => grid.some((event) => event.calendar === id && on(event, date))).slice(0, DOTS).map(({ id }) => tone(id)),
    month(from, to) {
      if (range && +range[0] === +from && +range[1] === +to) return;
      range = [from, to];
      if (chosen && !(chosen >= from && chosen < to)) settle(null);
      fetch();
    },
    async open() {
      settle(null);
      if (await ask()) invoke("calendars_check");
    },
  };
}
