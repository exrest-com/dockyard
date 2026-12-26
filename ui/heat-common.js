/** Wspólne dla działu „Wentylatory”: co naprawdę znaczą dane z Rusta i małe klocki strony.
 *  `now` to migawka z heat.js. Wentylator ma w niej `kind`: card (karta), socket (gniazdo płyty, którym umiemy sterować)
 *  albo gauge (tylko odczyt), `runs`, czyli czy człowiek oddał go Dockyardowi, `edited`, gdy zmiany nie zna jeszcze Rust,
 *  `silent`, gdy gniazdo nie dało dotąd sygnału obrotów, i `quieted`, gdy dawało, a przestało. */
import { el } from "./common.js";

/* ---- strona ---- */

export const draw = (path) => `<svg viewBox="0 0 20 20" aria-hidden="true">${path}</svg>`;
export const FAN = '<circle cx="10" cy="10" r="1.6"/><path d="M10 8.4C9 5.6 10 3 12.2 3.2c2 .3 1.7 3.4-.9 5.6M11.6 10c2.8-1 5.4 0 5.2 2.2-.3 2-3.4 1.7-5.6-.9M10 11.6c1 2.8 0 5.4-2.2 5.2-2-.3-1.7-3.4.9-5.6M8.4 10c-2.8 1-5.4 0-5.2-2.2.3-2 3.4-1.7 5.6.9"/>';
export const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
export const clamp = (value, low, high) => Math.min(high, Math.max(low, value));
/** Co 2 s odświeża się wszystko, więc zmieniamy tylko to, co jest inne: czytnik ekranu nie powtarza tego samego. */
export const put = (node, text) => node.textContent !== text && (node.textContent = text);

/** Rząd małych przycisków. Buduje się od nowa dopiero z inną listą, żeby nie gubić miejsca klawiatury. */
export function chips(name, run) {
  const box = el("div", "chips", { role: "group", ariaLabel: name });
  let shown = [];
  return {
    box,
    fill(list, pressed) {
      if (!same(list, shown)) {
        box.replaceChildren(...list.map(({ id, name, title = "" }) => {
          const button = el("button", "quiet", { textContent: name, title });
          button.addEventListener("click", () => run(id));
          return button;
        }));
        shown = list;
      }
      list.forEach(({ id }, i) => (box.children[i].ariaPressed = String(pressed(id))));
    },
  };
}

/** Karta z przełącznikiem, taka jak w reszcie Centrum. */
export function control(name, icon) {
  const box = el("label", "card");
  const input = el("input", "", { type: "checkbox", ariaLabel: name, disabled: true });
  input.setAttribute("role", "switch");
  const [text, about] = [el("span"), el("small", "", { role: "status" })];
  const title = el("b", "", { textContent: name });
  text.append(title, about);
  box.innerHTML = draw(icon);
  box.append(text, input);
  return { box, input, title, about };
}

/** Liczba z podpisami nad nią i pod nią. */
export function reading() {
  const box = el("div", "reading");
  box.append(el("small"), el("b"), el("span"));
  return { box, write: (...texts) => texts.forEach((text, i) => put(box.children[i], text)) };
}

/* ---- krzywa ---- */

/** Ile obrotów daje krzywa przy tylu stopniach. Między punktami rosną równo, a poza nimi się nie zmieniają. */
export function speedAt(points, heat) {
  const next = points.findIndex(([at]) => at >= heat);
  if (next === 0) return points[0][1];
  if (next < 0) return points.at(-1)[1];
  const [[fromHeat, from], [toHeat, to]] = [points[next - 1], points[next]];
  return Math.round(from + ((heat - fromHeat) / (toHeat - fromHeat)) * (to - from));
}

/** Najmniejsze obroty, na które pozwala krzywa. Niżej karta decyduje sama, o ile umie, a pompka nie zwalnia nigdy. */
export const rests = (fan) => fan.rest && !fan.pump;
export const least = (fan) => (rests(fan) ? 0 : fan.min);
export const within = (points, low, high) => points.map(([at, speed]) => [at, clamp(speed, low, high)]);

/* ---- co jest teraz ---- */

/** Temperatury, których może słuchać wentylator. Gniazdo płyty słucha także karty. */
export const sources = (fan, now) => (fan.kind === "socket" ? [...now.machine.sensors, ...now.sensors] : now.sensors);

/** Temperatura, której słucha wentylator: najwyższa z zaznaczonych. */
export function hottest(fan, now) {
  const heard = sources(fan, now).filter(({ id }) => fan.sensors.includes(id));
  const top = heard.filter(({ heat }) => heat !== null).sort((a, b) => b.heat - a.heat)[0] ?? heard[0];
  const place = (id) => id.slice(0, id.lastIndexOf("/"));
  const own = fan.kind === "card" && top && place(top.id) === place(fan.id); // czujnik tej samej karty
  // Wyłączone sterowanie może nie mierzyć. Wtedy tę samą kartę zna też Windows.
  const spare = own && !now.on && now.gpu?.name === fan.device ? now.gpu.heat : null;
  const heat = top?.heat ?? spare;
  const about = now.old ? "brak świeżego odczytu" : !top ? "wybranego czujnika teraz nie ma" : heat === null ? "nie podaje temperatury"
    : heard.length > 1 ? "najwyższa z wybranych" : own ? fan.device : "według niej działa krzywa";
  return { name: top?.name ?? "Temperatura", heat, about };
}

/** Inny program, który trzyma gniazdo. Z nazwy znamy tylko kilka. */
export const stranger = (now) => now.machine?.rival ?? "inny program";

/** Kto teraz steruje wentylatorem. Kafelek, przełącznik i podpis pod liczbą biorą to stąd, więc zawsze mówią to samo.
 *  `who`: us, own (BIOS albo sama karta), other, full, trial, wait, gauge, unknown; `name` to jego nazwa na kafelku. */
export function holder(fan, now) {
  const is = (who, name) => ({ who, name });
  if (fan.kind === "gauge") return is("gauge", "tylko odczyt");
  if (now.old) return is("unknown", "nie wiadomo");
  if (fan.kind === "socket") {
    // Dopóki usługa go nie wzięła, na próbę też się nie kręci.
    if (fan.spinning && fan.driven && fan.driven !== "other") return is("trial", "na próbę");
    // Sam tryb ręczny nikogo nie zdradza: niektóre płyty mają w nim gniazda od startu.
    if (fan.driven === "other" || (!fan.runs && !fan.driven && fan.manual === true && now.machine.rival)) return is("other", stranger(now));
    if (!fan.runs) return is("own", "BIOS");
  } else if (!fan.runs) {
    // Tryb ręczny karty zaraz po wyłączeniu to jeszcze ślad po nas.
    if (fan.hands === "manual") return now.leaving ? is("wait", "oddaję karcie…") : is("other", "inny program");
    return fan.hands === "auto" ? is("own", "karta") : is("unknown", "nie wiadomo");
  }
  if (fan.driven === "full") return is("full", "pełne obroty, dla bezpieczeństwa");
  if (fan.driven === "other") return is("other", "inny program");
  if (fan.driven === "auto") return is("own", "karta");
  if (fan.driven) return is("us", "Dockyard");
  return (fan.kind === "socket" ? now.machine.trouble : now.trouble) ? is("unknown", "nie wiadomo") : is("wait", "przejmuję…");
}

/** Czego chce krzywa. `speed` liczy usługa, o ile zna już tę krzywą, a `at` to miejsce na wykresie przy obecnej temperaturze.
 *  Na próbę usługa dostaje krzywą z samych setek, więc wtedy jej liczba nie jest odpowiedzią. */
export function asks(fan, now) {
  const { heat } = hottest(fan, now);
  const at = heat === null ? null : speedAt(within(fan.curve, least(fan), fan.max), heat);
  const told = fan.runs && !fan.edited && !fan.spinning ? fan.wish : null;
  return { heat, at, speed: told === null ? at : Math.min(told, fan.max) };
}

/** Czemu wentylator kręci się tak, a nie według krzywej; bez powodu mówi, skąd wzięła się liczba. */
export function reason(fan, now) {
  const [{ who, name }, { heat, at, speed }] = [holder(fan, now), asks(fan, now)];
  if (who === "trial") return "teraz rozkręcony na próbę";
  if (who === "full") return "teraz pełne obroty, dla bezpieczeństwa";
  if (who === "other" || (who === "own" && !fan.runs)) return `teraz steruje ${name}`;
  if (who === "own") return "karta decyduje sama";
  if (who === "wait") return fan.runs ? "Dockyard jeszcze nie steruje" : "Dockyard oddaje wentylator karcie";
  if (who === "unknown") return now.old ? "" : "nie wiadomo, kto teraz steruje";
  if (rests(fan) && speed !== null && speed < fan.min) return fan.edited ? "karta decyduje sama" : "za chwilę zdecyduje sama karta";
  if (heat === null) return speed === null ? "" : "według ostatniej znanej temperatury";
  return speed === at ? `obrotów przy ${heat}°C` : "Dockyard pomija drobne wahania";
}

/** Kilka wentylatorów naraz: jedna liczba, gdy jest wspólna, a inaczej od najmniejszej do największej. */
export function span(values, unit = "") {
  const known = values.filter((value) => value !== null).sort((a, b) => a - b);
  if (!known.length || known.length < values.length) return "–"; // z jednej nie wynika, co robią pozostałe
  const [low, high] = [known[0], known.at(-1)].map((value) => value.toLocaleString("pl"));
  return `${low === high ? low : `${low}–${high}`}${unit}`;
}

/** Obroty słowami: `[liczba, podpis]`. `speed` to obroty zadane, a nie zmierzone; zmierzone są tylko `rpm`.
 *  Zero z gniazda płyty znaczy brak sygnału, a z karty, że wentylator stoi. */
export function turning(list, now) {
  const [rpms, speeds] = [list.map(({ rpm }) => rpm), list.map(({ speed }) => speed)];
  const [rpm, speed] = [span(rpms), span(speeds, "%")];
  const set = speed === "–" ? "" : ` · ustawione ${speed}`;
  if (now.old) return ["–", "brak świeżego odczytu"];
  if (list[0].kind === "socket" && list[0].rpm === 0) return [speed, list[0].quieted ? "ustawione, a sygnał obrotów zniknął" : "ustawione, bez sygnału obrotów"];
  if (rpm === "–") return speed === "–" ? ["–", "nie podaje obrotów"] : [speed, "ustawione, obrotów nie podaje"];
  if (rpms.every((one) => one === 0)) return [list.length > 1 ? "Stoją" : "Stoi", `0 obrotów na minutę${speeds.some(Boolean) ? set : ""}`];
  return [rpm, `obrotów na minutę${set}`];
}
