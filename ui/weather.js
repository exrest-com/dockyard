import { el, invoke, onOpen } from "./common.js";
import { locale, t } from "./words.js";
import { degrees, describe, scene } from "./sky.js";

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

function showReport({ place, show_place, data }) {
  if (!$("finder").hidden) return; // nie przerywamy wpisywania miejscowości
  $("report").hidden = false;
  const fresh = JSON.stringify([place.name, show_place, data]);
  if (fresh === drawn) return; // ta sama prognoza nie zaczyna ruchu od nowa
  drawn = fresh;
  const { current: now, hourly, daily } = data;
  const sight = describe(now.weather_code, now.is_day);
  const { icon, text } = sight;
  $("scene").replaceChildren(...scene(sight));
  $("place-name").textContent = show_place ? place.name : t("Pogoda", "Weather");
  $("icon").innerHTML = icon;
  $("temp").textContent = degrees(now.temperature_2m);
  $("text").textContent = text;
  $("details").textContent = t(
    `Odczuwalna ${degrees(now.apparent_temperature)} · wiatr ${Math.round(now.wind_speed_10m)} km/h · wilgotność ${now.relative_humidity_2m}%`,
    `Feels like ${degrees(now.apparent_temperature)} · wind ${Math.round(now.wind_speed_10m)} km/h · humidity ${now.relative_humidity_2m}%`,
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
let asked = 0;
let choice = 0; // ostatni wybór miejsca unieważnia wcześniejsze
let timer = 0;

function openFinder() {
  $("report").hidden = true;
  $("finder").hidden = false;
  $("search").value = "";
  $("naming").hidden = !known;
  $("places").replaceChildren();
  say(known ? "" : t("Wpisz swoją miejscowość, a pokażę prognozę.", "Type your place and I will show the forecast."));
  $("search").focus();
}

async function find() {
  const query = $("search").value.trim();
  const turn = ++asked;
  if (query.length < 2) return $("places").replaceChildren();
  try {
    const places = await invoke("find_place", { query });
    if (turn !== asked) return; // w międzyczasie wpisano coś innego
    say(places.length ? "" : t(`Nie znam miejscowości „${query}”.`, `I do not know a place called “${query}”.`));
    $("places").replaceChildren(...places.map((place) => {
      const button = el("button", "", { type: "button" });
      button.append(place.name, el("small", "", { textContent: place.region }));
      button.addEventListener("click", () => choose(place));
      return button;
    }));
  } catch (reason) {
    if (turn === asked) say(String(reason));
  }
}

async function choose(place) {
  choice += 1;
  try {
    await invoke("set_place", { place });
    await load();
  } catch (reason) {
    say(String(reason));
  }
}

$("here").addEventListener("click", async () => {
  const turn = ++choice;
  say(t("Ustalam położenie…", "Finding your location…"));
  try {
    const place = await invoke("my_location");
    if (turn === choice) await choose(place);
  } catch (reason) {
    if (turn === choice) say(String(reason), true);
  }
});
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
$("search").addEventListener("input", () => {
  clearTimeout(timer);
  asked += 1; // Enter nie może wybrać wyniku dla poprzedniego tekstu
  $("places").replaceChildren();
  timer = setTimeout(find, 250);
});
$("finder").addEventListener("submit", (event) => {
  event.preventDefault();
  $("places").firstElementChild?.click();
});
addEventListener("keydown", (event) => {
  if (event.key !== "Escape") return;
  if (known && !$("finder").hidden) load();
  else invoke("close_popup");
});

async function load() {
  $("finder").hidden = true;
  $("report").hidden = !drawn; // ostatnia prognoza zostaje na ekranie, aż przyjdzie nowsza
  refresh();
}

async function refresh() {
  say(drawn ? "" : t("Pobieram prognozę…", "Getting the forecast…"));
  try {
    const weather = await invoke("weather");
    if (!$("finder").hidden) return; // tymczasem otwarto wybór miejscowości i to on teraz mówi
    say("");
    known = Boolean(weather.place);
    $("show-place").checked = weather.show_place;
    if (weather.data) showReport(weather);
    else openFinder();
  } catch (reason) {
    if ($("finder").hidden) say(String(reason));
  }
}

load();
onOpen(async () => {
  if (!(await invoke("place_wanted"))) return load();
  // Prosto z ustawień w Centrum Dockyard.
  const kept = await invoke("place_kept");
  known = Boolean(kept.place);
  $("show-place").checked = kept.show_place;
  openFinder();
});
// Otwarte okno samo dociąga nową prognozę, ale nie przerywa wpisywania miejscowości.
setInterval(() => !document.documentElement.classList.contains("asleep") && known && $("finder").hidden && refresh(), 5 * 60_000);
