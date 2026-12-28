/** Pogoda w dziale Widgety: miejsce, próbka taka jak na pasku, co stoi obok stopni, jednostka i co pokazuje okienko. */
import { segment } from "./center-tabs.js";
import { el, invoke } from "./common.js";
import { createFinder } from "./find-place.js";
import { beside, degrees, describe, facts, slowly, useUnit } from "./sky.js";
import { t } from "./words.js";

const PIN = '<path d="M10 17s5.2-4.7 5.2-8.7a5.2 5.2 0 0 0-10.4 0C4.8 12.3 10 17 10 17Z"/><circle cx="10" cy="8.3" r="1.8"/>';
const HEAT = '<path d="M8 11.4V4.8a2 2 0 1 1 4 0v6.6a3.3 3.3 0 1 1-4 0Z"/><path d="M10 8v5"/>';
/** Co może stać obok stopni. Klucze zna też `Beside` w src/weather.rs. */
const BESIDE = [
  ["nothing", t("Nic", "Nothing")], ["text", t("Opis pogody", "Description")], ["feels", t("Odczuwalna", "Feels like")],
  ["place", t("Miejscowość", "Place")], ["range", t("Zakres na dziś", "Range for today")], ["rain", t("Szansa opadów", "Chance of rain")],
];
/** Części okienka, każda z przełącznikiem. */
const PARTS = {
  details: [t("Szczegóły", "Details"), t("Odczuwalna, wiatr i wilgotność", "Feels like, wind and humidity"), '<path d="M3 7.5h8.2a2 2 0 1 0-1.9-2.7M3 10.500h11.300a2.200 2.200 0 1 1-2.100 3M3 13.500h5.500"/>'],
  hours: [t("Godziny", "Hours"), t("Najbliższe pół doby", "The next twelve hours"), '<circle cx="10" cy="10" r="6.8"/><path d="M10 6v4.200l2.700 1.600"/>'],
  days: [t("Dni", "Days"), t("Cały tydzień", "The whole week"), '<rect x="3.2" y="4.5" width="13.6" height="12" rx="2.2"/><path d="M3.2 8.5h13.6M7 3v3M13 3v3"/>'],
  place: [t("Nazwa miejscowości", "Place name"), t("U góry okienka i w dymku", "At the top of the pop-up and in the hint"), '<path d="M4 6V4.5h12V6M10 4.5v11M7.5 15.5h5"/>'],
};

/** `row`, `group` i `option` to klocki z center.js, a `say` pisze o kłopotach pod menu. Zwraca `node` i `ask`, które pyta o stan od nowa. */
export function createWeather({ row, group, option, say }) {
  let kept = null; // to, co jest w ustawieniach
  let weather = null; // ostatnia prognoza
  let trouble = "";
  let turn = 0;
  let changing = 0;

  /* ---- próbka ---- */

  const [icon, now, words] = [el("span", "sample-icon"), el("b"), el("span", "sample-words")];
  const pill = el("div", "sample-pill");
  pill.append(icon, now, words);
  const why = el("small");
  const sample = el("div", "weather-sample");
  sample.append(pill, why);

  let drawn = "";
  let inView = false;
  let still = () => {};
  /** Rusza ikoną tylko wtedy, gdy ktoś na nią patrzy. */
  function move() {
    still();
    still = inView && !document.documentElement.classList.contains("asleep") ? slowly(icon) : () => {};
  }
  new IntersectionObserver((seen) => {
    inView = seen.at(-1).isIntersecting;
    move();
  }).observe(sample);
  addEventListener("popup-close", () => still());

  /* ---- miejsce ---- */

  const change = el("button", "quiet", { type: "button", ariaExpanded: "false" });
  const placeRow = row(t("Miejscowość", "Place"), "", PIN, change);
  const finder = el("form", "weather-finder", { role: "search", hidden: true });
  const input = el("input", "", { type: "text", placeholder: t("Wpisz miejscowość", "Type a place"), ariaLabel: t("Miejscowość", "Place"), autocomplete: "off", spellcheck: false });
  const here = el("button", "quiet here", { type: "button", innerHTML: '<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M17 3 3 9l6 2 2 6Z"/></svg>' });
  here.append(t("Moja lokalizacja", "My location"));
  const places = el("div", "found");
  const note = el("p");
  note.setAttribute("role", "status");
  const allow = el("button", "quiet", { type: "button", hidden: true, textContent: t("Otwórz ustawienia lokalizacji", "Open location settings") });
  allow.addEventListener("click", () => invoke("open_from_popup", { target: "ms-settings:privacy-location" }));
  const source = el("small", "", { textContent: t("Prognozę podaje Open-Meteo.com, nazwy GeoNames.org", "Forecast by Open-Meteo.com, place names from GeoNames.org") });
  finder.append(input, here, note, allow, places, source);

  function tell(text, blocked = false) {
    note.textContent = text;
    allow.hidden = !blocked;
  }
  const forget = createFinder({
    form: finder, input, here, places, say: tell,
    saved() {
      search(false);
      return ask();
    },
  });
  function search(on) {
    const inside = finder.contains(document.activeElement);
    forget();
    tell("");
    finder.hidden = !on;
    change.ariaExpanded = String(on);
    button();
    if (on) input.focus();
    else if (inside) change.focus();
  }
  const button = () => (change.textContent = !finder.hidden ? t("Zamknij", "Close") : kept?.place ? t("Zmień", "Change") : t("Wybierz", "Choose"));
  change.addEventListener("click", () => search(finder.hidden));

  /* ---- na pasku ---- */

  const tiles = BESIDE.map(([value, name]) => {
    const [tile, example] = [el("button", "fact", { type: "button", ariaPressed: "false", disabled: true }), el("small")];
    tile.append(el("b", "", { textContent: name }), example);
    tile.addEventListener("click", () => set({ beside: value }));
    return { value, tile, example };
  });
  const facings = el("div", "facts", { role: "group", ariaLabel: t("Obok stopni", "Next to the degrees") });
  facings.append(...tiles.map(({ tile }) => tile));
  const unit = segment(t("Jednostka", "Unit"), [["celsius", "°C"], ["fahrenheit", "°F"]], (value) => set({ unit: value }));
  const unitRow = row(t("Jednostka", "Unit"), "", HEAT, unit.node);

  /* ---- w okienku ---- */

  const inputs = Object.fromEntries(Object.entries(PARTS).map(([key, [name]]) => [key, option(name)]));
  for (const [key, one] of Object.entries(inputs)) {
    one.addEventListener("change", () => (key === "place" ? send("show_place", { on: one.checked }, () => (kept.show_place = one.checked)) : set({ [key]: one.checked })));
  }

  /* ---- stan ---- */

  function show() {
    const options = kept?.options;
    useUnit(options?.unit);
    placeRow.querySelector("small").textContent = !kept?.place ? t("Nie wybrano", "None chosen") : [kept.place, kept.auto ? t("z lokalizacji Windows", "from Windows location") : kept.region].filter(Boolean).join(" · ");
    button();

    const data = kept?.place ? weather?.data : null;
    const known = data ? facts(weather) : {};
    const { icon: picture } = describe(data?.current.weather_code ?? 2, data?.current.is_day ?? 1);
    if (picture !== drawn) {
      icon.innerHTML = drawn = picture;
      move();
    }
    now.textContent = data ? degrees(data.current.temperature_2m) : "";
    words.textContent = data ? beside({ ...weather, options }, known) : kept?.place ? t("Pogoda", "Weather") : t("Ustaw pogodę", "Set the weather");
    why.textContent = data ? "" : trouble;

    for (const { value, tile, example } of tiles) {
      tile.disabled = !options;
      tile.ariaPressed = String(options?.beside === value);
      example.textContent = !data ? "" : value === "nothing" ? t("Same stopnie", "Only the degrees") : known[value] ?? t("Teraz brak danych", "No data now");
    }
    unit.set(options?.unit);
    unitRow.querySelector("small").textContent = options?.unit === "fahrenheit" ? t("Wiatr w milach na godzinę", "Wind in miles per hour") : t("Wiatr w kilometrach na godzinę", "Wind in kilometres per hour");
    for (const [key, one] of Object.entries(inputs)) {
      one.disabled = !options;
      one.checked = Boolean(key === "place" ? kept?.show_place : options?.[key]);
    }
  }

  async function ask() {
    if (changing) return; // zapytamy, gdy zmiana dojdzie; wcześniej przyszłoby jeszcze to, co było
    const mine = (turn += 1);
    const forecast = invoke("weather").then((answer) => [answer, ""], (reason) => [null, String(reason)]);
    const saved = await invoke("place_kept").catch(() => null);
    if (mine !== turn) return;
    // Do nowej prognozy zostaje poprzednia, ale widać, że już nieaktualna.
    sample.classList.toggle("late", Boolean(weather?.data) && saved?.place !== kept?.place);
    kept = saved;
    show();
    const [answer, reason] = await forecast;
    if (mine !== turn) return;
    if (answer) weather = answer;
    trouble = reason;
    sample.classList.remove("late");
    show();
  }

  const set = (one) => send("weather_option", { change: one }, () => Object.assign(kept.options, one));
  /** Zmianę widać od razu, a potem i tak pytamy, co naprawdę zostało zapisane. */
  async function send(command, args, apply) {
    changing += 1;
    turn += 1;
    apply();
    show();
    let refusal = "";
    await invoke(command, args).catch((reason) => (refusal = String(reason)));
    say(refusal);
    changing -= 1;
    await ask();
  }

  const top = el("div", "panel weather-top");
  top.append(sample, placeRow, finder);
  const onBar = group(t("Obok stopni", "Next to the degrees"), [facings, unitRow], "weather-side");
  const inPopup = group(t("W okienku", "In the pop-up"), Object.entries(PARTS).map(([key, [name, about, icon]]) => row(name, about, icon, inputs[key])), "panel");
  const pair = el("div", "weather-pair");
  pair.append(onBar, inPopup);
  const node = el("div", "weather-set");
  node.append(top, pair);
  // Escape zamyka najpierw szukanie, a dopiero potem okienko.
  node.addEventListener("keydown", (event) => {
    if (event.key !== "Escape" || finder.hidden) return;
    event.stopPropagation();
    search(false);
  });
  show();

  return {
    node,
    ask() {
      move(); // okienko właśnie się otworzyło
      return ask();
    },
  };
}
