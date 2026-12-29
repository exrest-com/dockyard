/** Dzień w wyspie: duży zegar nad miesiącem i pogoda obok niego. W pozostałych stylach okienko pod zegarem tego nie ma. */
import { el, invoke, onLook } from "./common.js";
import { degrees, describe, facts, useUnit } from "./sky.js";
import { locale, t } from "./words.js";

const $ = (id) => document.getElementById(id);
const time = new Intl.DateTimeFormat(locale, { hour: "2-digit", minute: "2-digit" });
const weekday = new Intl.DateTimeFormat(locale, { weekday: "short" });
const SPACE = "http://www.w3.org/2000/svg";
const [WIDE, HIGH, EDGE] = [320, 58, 16]; // rysunek temperatury i miejsce na liczby nad nim

/** Gładka linia przez wszystkie punkty. */
const smooth = (points) => points.reduce((path, [x, y], i) => {
  if (!i) return `M${x} ${y}`;
  const [a, b] = points[i - 1];
  const half = (a + x) / 2;
  return `${path} C${half} ${b} ${half} ${y} ${x} ${y}`;
}, "");

export function createToday() {
  let on = false; // styl jest wyspą
  let open = false;
  let drawn = "";
  let minute = 0;
  let turn = 0;

  function tick() {
    clearTimeout(minute);
    if (!on || !open) return;
    const now = new Date();
    $("clock").textContent = time.format(now);
    minute = setTimeout(tick, 60_010 - (now % 60_000));
  }

  function hours({ time: times, temperature_2m: heat }) {
    const list = times.map((when, i) => [when, heat[i]]).slice(0, 13);
    const [low, high] = [Math.min(...list.map(([, one]) => one)), Math.max(...list.map(([, one]) => one))];
    const spots = list.map(([, one], i) => [Math.round(EDGE + (i / (list.length - 1)) * (WIDE - 2 * EDGE)), Math.round(18 + (1 - (one - low) / (high - low || 1)) * (HIGH - 24))]);
    const line = smooth(spots);
    $("curve").innerHTML = `<path class="under" d="${line} L${spots.at(-1)[0]} ${HIGH} L${spots[0][0]} ${HIGH} Z"/><path class="line" d="${line}"/>`;
    const labels = list.flatMap(([, one], i) => {
      if (i % 3) return [];
      const text = document.createElementNS(SPACE, "text");
      text.setAttribute("x", spots[i][0]);
      text.setAttribute("y", spots[i][1] - 6);
      text.textContent = degrees(one);
      return [text];
    });
    $("curve").append(...labels);
    $("times").replaceChildren(...list.flatMap(([when], i) => {
      if (i % 3) return [];
      const hour = el("time", "", { textContent: when.slice(11, 16) });
      hour.style.left = `${(spots[i][0] / WIDE) * 100}%`; // dokładnie pod swoim punktem
      return [hour];
    }));
  }

  function draw(weather) {
    const { place, show_place, options, data } = weather;
    const key = JSON.stringify([place, show_place, options, data]);
    if (key === drawn) return;
    drawn = key;
    useUnit(options?.unit);
    const { current: now, hourly, daily } = data;
    const { icon, text } = describe(now.weather_code, now.is_day);
    const known = facts(weather);
    $("sky").innerHTML = icon;
    $("heat").textContent = degrees(now.temperature_2m);
    $("air").replaceChildren(el("b", "", { textContent: text }), el("small", "", { textContent: [known.feels, show_place && place.name].filter(Boolean).join(", ") }));
    if (hourly) hours(hourly);
    $("ahead").replaceChildren(...(daily?.time ?? []).slice(1, 6).map((date, i) => {
      const item = el("li", "");
      const sky = el("span", "", { innerHTML: describe(daily.weather_code[i + 1], 1).icon });
      item.append(el("span", "", { textContent: weekday.format(new Date(`${date}T12:00`)).replace(".", "") }), sky, el("b", "", { textContent: degrees(daily.temperature_2m_max[i + 1]) }), el("small", "", { textContent: degrees(daily.temperature_2m_min[i + 1]) }));
      return item;
    }));
  }

  async function refresh() {
    if (!on) return;
    const mine = (turn += 1);
    const weather = await invoke("weather").catch(() => null); // bez sieci zostaje ostatnia prognoza
    if (mine !== turn) return;
    if (weather?.data) draw(weather);
    $("outside").hidden = !on || !drawn;
  }

  $("credit").addEventListener("click", () => invoke("open_from_popup", { target: "https://open-meteo.com/" }));
  $("credit").title = "https://open-meteo.com";
  $("outside").ariaLabel = t("Pogoda", "Weather");
  onLook(({ style }) => {
    on = Boolean(style.bar.island);
    $("clock").hidden = !on;
    if (!on) $("outside").hidden = true;
    tick();
    refresh();
  });

  return {
    open() {
      open = true;
      tick();
      refresh();
    },
    close() {
      open = false;
      clearTimeout(minute);
    },
  };
}
