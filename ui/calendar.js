import { day } from "./agenda.js";
import { el, invoke, label, listen, onOpen } from "./common.js";
import { createEvents } from "./events.js";
import { locale, plural, t } from "./words.js";
import { monthDays } from "./month.js";
import { createToday } from "./today.js";

const $ = (id) => document.getElementById(id);
const format = (options) => new Intl.DateTimeFormat(locale, options);
const heading = format({ month: "long", year: "numeric" });
const full = format({ dateStyle: "full" });
const short = format({ weekday: "short" });
const months = (date) => date.getFullYear() * 12 + date.getMonth();
let offset = 0; // miesiące od bieżącego
let drawn = "";
const events = createEvents({ changed: draw });
const today = createToday();

function draw() {
  const now = new Date();
  const shown = new Date(now.getFullYear(), now.getMonth() + offset, 1);
  $("today").textContent = full.format(now);
  $("month").textContent = heading.format(shown);
  const days = monthDays(shown.getFullYear(), shown.getMonth());
  events.month(days[0], day(days.at(-1), 1));
  // Te same wieści przychodzą po kilka razy, a podmieniony dzień zgubiłby rozpoczęte kliknięcie.
  const key = JSON.stringify([+shown, +day(now), events.on, events.chosen, events.on && days.map((date) => [events.of(date).length, events.tones(date)])]);
  if (key === drawn) return;
  drawn = key;
  const held = document.activeElement?.dataset.day;
  $("dates").replaceChildren(
    ...days.slice(0, 7).map((day) => el("span", "weekday", { textContent: short.format(day).replace(".", "") })),
    ...days.map((day) => {
      const node = el(events.on ? "button" : "span", "", { textContent: day.getDate(), title: full.format(day) });
      node.classList.toggle("other", day.getMonth() !== shown.getMonth());
      node.classList.toggle("sunday", day.getDay() === 0);
      node.classList.toggle("now", day.toDateString() === now.toDateString());
      if (events.on) dress(node, day);
      return node;
    }),
  );
  if (!events.on) return;
  // Tabulator zatrzymuje się na jednym dniu, a po pozostałych chodzi się strzałkami.
  const stop = cell(held) ?? cell(events.chosen) ?? $("dates").querySelector(".now") ?? cell(shown);
  stop.tabIndex = 0;
  if (held) stop.focus({ preventScroll: true });
}

const cell = (date) => date && $("dates").querySelector(`[data-day="${+date}"]`);

/** Z połączonym kalendarzem dzień da się wybrać, a kropki mówią, czy coś w nim jest. */
function dress(node, day) {
  const count = events.of(day).length;
  const chosen = +day === +events.chosen;
  node.dataset.day = +day;
  node.tabIndex = -1;
  node.classList.toggle("chosen", chosen);
  node.ariaPressed = String(chosen);
  node.ariaLabel = [full.format(day), count && `${count} ${plural(count, ["wydarzenie", "wydarzenia", "wydarzeń"], ["event", "events"])}`].filter(Boolean).join(", ");
  if (node.classList.contains("now")) node.ariaCurrent = "date";
  if (!count) return;
  const dots = el("span", "dots");
  dots.append(...events.tones(day).map((tone) => el("i", tone)));
  node.append(dots);
}

function turn(by) {
  offset = by ? offset + by : 0;
  draw();
}

/** Strzałki na wybranym dniu; za brzegiem miesiąca przechodzą do następnego. */
function step(from, by) {
  const to = day(from, by);
  offset = months(to) - months(new Date());
  draw();
  const node = cell(to);
  $("dates").querySelectorAll("[data-day]").forEach((one) => (one.tabIndex = one === node ? 0 : -1));
  node.focus({ preventScroll: true });
}

$("back").addEventListener("click", () => turn(-1));
$("forward").addEventListener("click", () => turn(1));
$("month").addEventListener("click", () => turn(0));
$("dates").addEventListener("wheel", ({ deltaY }) => turn(Math.sign(deltaY) || 1), { passive: true });
$("dates").addEventListener("click", ({ target }) => {
  const node = target.closest("[data-day]");
  if (node) events.choose(new Date(+node.dataset.day));
});
$("notifications").addEventListener("click", () => invoke("open_popup", { name: "notices", area: { x: 0, y: 0, width: innerWidth, height: innerHeight } }));
addEventListener("keydown", (event) => {
  const { key, target } = event;
  const by = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -7, ArrowDown: 7 }[key];
  if (key === "Escape") invoke("close_popup");
  else if (by && target.dataset?.day) {
    event.preventDefault();
    step(new Date(+target.dataset.day), by);
  } else if (key === "ArrowLeft") turn(-1);
  else if (key === "ArrowRight") turn(1);
});

/** Okno przycina się do karty. Rosnącą widać od razu, bo na czas zmiany działa całe. */
let settled = 0;
function fit() {
  if (!settled) invoke("quick_fit", { height: null });
  clearTimeout(settled);
  settled = setTimeout(() => {
    settled = 0;
    invoke("quick_fit", { height: document.body.offsetHeight });
  }, 120);
}
new ResizeObserver(fit).observe(document.body);

let timer = 0;
draw();
await listen("close", () => (clearInterval(timer), today.close()), { target: { kind: "AnyLabel", label } });
onOpen(() => {
  clearTimeout(settled);
  settled = 0;
  fit();
  events.open();
  today.open();
  turn(0);
  clearInterval(timer);
  timer = setInterval(events.draw, 20_000); // to, co się skończyło, schodzi z listy, a to, co się zaczęło, się wyróżnia
});
