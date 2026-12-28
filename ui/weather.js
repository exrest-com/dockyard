import { el, invoke, listen, onOpen } from "./common.js";
import { createFinder } from "./find-place.js";
import { locale, t } from "./words.js";
import { degrees, describe, scene, useUnit, wind } from "./sky.js";

const $ = (id) => document.getElementById(id);
const weekday = new Intl.DateTimeFormat(locale, { weekday: "long" });

function say(text, blocked = false) {
  $("note").textContent = text;
  $("allow").hidden = !blocked;
}

/* ---- prognoza ---- */

function sky(code, day) {
  const box = el("span", "");
  box.innerHTML = describe(code, day).icon;
  return box;
}

let drawn = "";

function showReport({ place, show_place, options, data }) {
  if (!$("finder").hidden) return; // nie przerywamy wpisywania miejscowości
  $("report").hidden = false;
  const fresh = JSON.stringify([place.name, show_place, options, data]);
  if (fresh === drawn) return; // ta sama prognoza nie zaczyna ruchu od nowa
  drawn = fresh;
  useUnit(options?.unit);
  for (const part of ["details", "hours", "days"]) $(part).hidden = options?.[part] === false;
  const { current: now, hourly, daily } = data;
  const sight = describe(now.weather_code, now.is_day);
  const { icon, text } = sight;
  $("scene").replaceChildren(...scene(sight));
  $("place-name").textContent = show_place ? place.name : t("Pogoda", "Weather");
  $("icon").innerHTML = icon;
  $("temp").textContent = degrees(now.temperature_2m);
  $("text").textContent = text;
  $("details").textContent = t(
    `Odczuwalna ${degrees(now.apparent_temperature)} · wiatr ${wind(now.wind_speed_10m)} · wilgotność ${now.relative_humidity_2m}%`,
    `Feels like ${degrees(now.apparent_temperature)} · wind ${wind(now.wind_speed_10m)} · humidity ${now.relative_humidity_2m}%`,
  );

  // Co druga godzina z najbliższych dwunastu.
  $("hours").replaceChildren(...hourly.time.filter((_, i) => i % 2 === 0).map((time, n) => {
    const i = n * 2;
    const item = el("li", "");
    item.append(
      el("time", "", { textContent: time.slice(11, 16) }),
      sky(hourly.weather_code[i], hourly.is_day[i]),
      el("span", "", { textContent: degrees(hourly.temperature_2m[i]) }),
    );
    return item;
  }));

  const lowest = Math.min(...daily.temperature_2m_min);
  const width = Math.max(...daily.temperature_2m_max) - lowest || 1;
  $("days").replaceChildren(...daily.time.map((date, i) => {
    const [low, high] = [daily.temperature_2m_min[i], daily.temperature_2m_max[i]];
    const wet = daily.precipitation_probability_max[i];
    const item = el("li", "");
    const range = el("span", "range");
    const fill = el("i", "");
    fill.style.setProperty("--from", `${((low - lowest) / width) * 100}%`);
    fill.style.setProperty("--span", `${((high - low) / width) * 100}%`);
    range.append(fill);
    item.append(
      el("span", "", { textContent: i === 0 ? t("dzisiaj", "today") : weekday.format(new Date(`${date}T12:00`)) }),
      sky(daily.weather_code[i], 1),
      el("span", "wet", { textContent: wet >= 10 ? `${wet}%` : "", title: t("Szansa opadów", "Chance of rain") }),
      el("span", "low", { textContent: degrees(low) }),
      range,
      el("span", "high", { textContent: degrees(high) }),
    );
    return item;
  }));
}

/* ---- wybór miejscowości ---- */

let known = false; // jest już wybrana miejscowość, więc z szukania można wrócić
const forget = createFinder({ form: $("finder"), input: $("search"), here: $("here"), places: $("places"), say, saved: load });

function openFinder() {
  $("report").hidden = true;
  $("finder").hidden = false;
  $("naming").hidden = !known;
  forget();
  say(known ? "" : t("Wpisz swoją miejscowość, a pokażę prognozę.", "Type your place and I will show the forecast."));
  $("search").focus();
}

$("allow").addEventListener("click", () => invoke("open_from_popup", { target: "ms-settings:privacy-location" }));
$("credit").addEventListener("click", () => invoke("open_from_popup", { target: "https://open-meteo.com/" }));
$("place").addEventListener("click", openFinder);
$("show-place").addEventListener("change", async ({ target }) => {
  try {
    await invoke("show_place", { on: target.checked });
  } catch (reason) {
    target.checked = !target.checked;
    say(String(reason));
  }
});
addEventListener("keydown", (event) => {
  if (event.key !== "Escape") return;
  if (known && !$("finder").hidden) {
    forget();
    load();
  } else invoke("close_popup");
});

async function load() {
  $("finder").hidden = true;
  $("report").hidden = !drawn; // ostatnia prognoza zostaje na ekranie, aż przyjdzie nowsza
  refresh();
}

let forecasts = 0;
async function refresh() {
  const turn = (forecasts += 1);
  say(drawn ? "" : t("Pobieram prognozę…", "Getting the forecast…"));
  try {
    const weather = await invoke("weather");
    if (turn !== forecasts || !$("finder").hidden) return; // tymczasem coś się zmieniło albo otwarto wybór miejscowości i to on teraz mówi
    say("");
    known = Boolean(weather.place);
    $("show-place").checked = weather.show_place;
    if (weather.data) showReport(weather);
    else openFinder();
  } catch (reason) {
    if (turn === forecasts && $("finder").hidden) say(String(reason));
  }
}

load();
// Miejsce i wygląd można zmienić też w Centrum, a ono bywa otwarte obok.
listen("place", () => $("finder").hidden && refresh());
onOpen(load);
// Otwarte okno samo dociąga nową prognozę, ale nie przerywa wpisywania miejscowości.
setInterval(() => !document.documentElement.classList.contains("asleep") && known && $("finder").hidden && refresh(), 5 * 60_000);
