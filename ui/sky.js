/** Ruchome ikony i nazwy pogody według kodów WMO, których używa Open-Meteo. */
import { LAZY, pace } from "./pace.js";
import { t } from "./words.js";

// Każda warstwa to osobny obrazek, bo wtedy ruch liczy karta graficzna i ikona może żyć na pasku cały dzień.
const layer = (name, body) => `<svg class="${name}" viewBox="0 0 24 24">${body}</svg>`;

const shape = '<path class="cloud" d="M7 18.5h9.6a3.9 3.9 0 0 0 .5-7.8 5.6 5.6 0 0 0-10.8-1A4.4 4.4 0 0 0 7 18.5Z"/>';
const cloud = layer("near", shape);
const far = layer("far", `<g transform="translate(8.6 -1.6) scale(.62)">${shape}</g>`);
const lifted = layer("near", `<g transform="translate(0 -3)">${shape}</g>`);
const disc = '<circle class="sun" cx="12" cy="12" r="4.2"/>';
const rays = '<path class="ray" d="M12 3.2v2M12 18.8v2M3.2 12h2M18.8 12h2M5.8 5.8l1.4 1.4M16.8 16.8l1.4 1.4M18.2 5.8l-1.4 1.4M7.2 16.8l-1.4 1.4"/>';
const crescent = '<path class="sun" d="M18.5 14.6A7.2 7.2 0 0 1 9.4 5.5a7.2 7.2 0 1 0 9.1 9.1Z"/>';
const behind = (body) => `<g transform="translate(5.6 -3.4) scale(.74)">${body}</g>`;
const falling = (name, paths) => paths.map((path, i) => layer(`fall n${i}`, `<path class="${name}" d="${path}"/>`)).join("");
const drops = falling("drop", ["m8.6 18-1 2.8", "m12.5 18-1 2.8", "m16.4 18-1 2.8"]);

const kinds = {
  clear: (day) => (day
    ? layer("rays", rays) + layer("", disc)
    : layer("moon", crescent) + layer("star", '<path class="glint" d="M17.6 5.2h.01"/>') + layer("star late", '<path class="glint" d="M20.4 9.6h.01"/>')),
  partly: (day) => (day ? layer("rays aside", behind(rays)) + layer("", behind(disc)) : layer("moon", behind(crescent))) + cloud,
  cloudy: () => far + cloud,
  fog: () => lifted + layer("mist", '<path class="drop" d="M5 18.4h14"/>') + layer("mist back", '<path class="drop" d="M7.5 21.2h9"/>'),
  rain: () => lifted + drops,
  snow: () => lifted + falling("flake", ["M8 19h.01", "M12 20h.01", "M16 19h.01"]),
  storm: () => lifted + layer("flash", '<path class="bolt" d="m12.6 15.8-2.4 3.4h3l-2 3"/>') + falling("drop", ["m8 18-1 2.8", "m17.4 18-1 2.8"]),
};

// Ostatnia liczba to siła opadu od 1 do 3.
const codes = [
  [[0], "clear", t("Bezchmurnie", "Clear")], [[1], "partly", t("Pogodnie", "Fair")], [[2], "partly", t("Częściowe zachmurzenie", "Partly cloudy")],
  [[3], "cloudy", t("Pochmurno", "Cloudy")], [[45, 48], "fog", t("Mgła", "Fog")], [[51, 53, 55], "rain", t("Mżawka", "Drizzle"), 1],
  [[56, 57, 66, 67], "rain", t("Marznący deszcz", "Freezing rain"), 2], [[61], "rain", t("Słaby deszcz", "Light rain"), 1], [[63], "rain", t("Deszcz", "Rain"), 2],
  [[65], "rain", t("Ulewny deszcz", "Heavy rain"), 3], [[71], "snow", t("Słaby śnieg", "Light snow"), 1], [[73], "snow", t("Śnieg", "Snow"), 2],
  [[75, 77], "snow", t("Intensywny śnieg", "Heavy snow"), 3], [[80, 81, 82], "rain", t("Przelotny deszcz", "Showers"), 2],
  [[85, 86], "snow", t("Przelotny śnieg", "Snow showers"), 2], [[95], "storm", t("Burza", "Storm"), 3], [[96, 99], "storm", t("Burza z gradem", "Storm with hail"), 3],
];

export function describe(code, day = 1) {
  const [, kind, text, force = 0] = codes.find(([list]) => list.includes(code)) ?? [[], "cloudy", t("Brak opisu", "No description")];
  return { text, kind, force, day: Boolean(day), icon: `<span class="sky force-${force}" aria-hidden="true">${kinds[kind](Boolean(day))}</span>` };
}

/** Niebo za bieżącą pogodą: chmury płyną, pada tak mocno jak na dworze, w nocy migają gwiazdy. */
export function scene({ kind, force, day }) {
  const many = (name, count) => Array.from({ length: count }, (_, i) => {
    const part = document.createElement("i");
    part.className = name;
    // Rozrzut bez losowania: kolejne wielokrotności takich liczb nigdy nie układają się w rzędy.
    const spread = (step) => (i * step + step) % 1;
    part.style.cssText = `--x:${(spread(0.7549) * 100).toFixed(1)}%; --y:${(spread(0.5698) * 100).toFixed(1)}%; --t:${spread(0.618).toFixed(2)}`;
    return part;
  });
  const parts = {
    clear: () => (day ? many("shine", 1) : many("spark", 16)),
    partly: () => [...(day ? many("shine", 1) : many("spark", 9)), ...many("puff", 2)],
    cloudy: () => many("puff", 4),
    fog: () => many("haze", 4),
    rain: () => [...many("puff", 3), ...many("rain", force * 12)],
    snow: () => [...many("puff", 3), ...many("snow", force * 12)],
    storm: () => [...many("puff", 3), ...many("rain", 36), ...many("lightning", 1)],
  };
  return parts[kind]();
}

let halt = () => {};
/** Zwraca to, co zatrzymuje ruch.
 *  Porusza ikoną we wspólnym rytmie paska: krople, błyski i gwiazdy gęsto, a płynące chmury i słońce rzadko.
 *  Ruchy zbieramy przy każdej klatce od nowa. Przeniesiony albo na chwilę schowany widget dostaje świeże, a te same z siebie
 *  rysowałyby się z każdym odświeżeniem ekranu; zanim do nich dojdziemy, trzyma je `.paced` w sky.css. */
export function slowly(box) {
  halt();
  box.classList.add("paced");
  const starts = new WeakMap();
  const since = performance.now();
  halt = pace((now) => {
    for (const move of box.getAnimations({ subtree: true })) {
      if (!move.effect?.target.closest(".sky")) continue; // podskok przy najechaniu rusza się po swojemu
      if (!starts.has(move)) starts.set(move, (move.pause(), move.currentTime ?? 0));
      move.currentTime = starts.get(move) + now - since;
    }
  }, box.querySelector(".fall, .flash, .star") ? undefined : LAZY);
  return halt;
}

let fahrenheit = false;
/** Jednostka dla całej strony, z odpowiedzi `weather` albo `place_kept`. Prognoza jest zawsze w stopniach Celsjusza i km/h. */
export const useUnit = (unit) => (fahrenheit = unit === "fahrenheit");

/** Prawdziwy minus zamiast łącznika i bez „−0”. */
export const degrees = (value) => `${String(Math.round(fahrenheit ? value * 1.8 + 32 : value) || 0).replace("-", "−")}°`;
export const wind = (value) => (fahrenheit ? `${Math.round(value / 1.609344)} mph` : `${Math.round(value)} km/h`);

/** Co może stać obok stopni na pasku; klucze jak `Beside` w src/weather.rs. Czego serwis nie podał, tego tu nie ma. */
export function facts({ place, data: { current: now, daily } }) {
  const [low, high, rain] = ["temperature_2m_min", "temperature_2m_max", "precipitation_probability_max"].map((key) => daily?.[key]?.[0] ?? null);
  return {
    text: describe(now.weather_code, now.is_day).text,
    feels: t(`Odczuwalna ${degrees(now.apparent_temperature)}`, `Feels like ${degrees(now.apparent_temperature)}`),
    place: place.name,
    range: low === null || high === null ? null : t(`od ${degrees(low)} do ${degrees(high)}`, `${degrees(low)} to ${degrees(high)}`),
    rain: rain === null ? null : t(`Opady ${rain}%`, `Rain ${rain}%`),
  };
}

/** Napis obok stopni. `nothing` to celowo pusty, a brakującą liczbę zastępuje opis. */
export const beside = (weather, known = facts(weather)) => (weather.options?.beside === "nothing" ? "" : known[weather.options?.beside] ?? known.text);
