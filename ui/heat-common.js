/** Wspólne dla działu „Wentylatory”: co naprawdę znaczą dane z Rusta i małe klocki strony.
 *  `now` to migawka z heat.js. Wentylator ma w niej `kind`: card (karta), socket (gniazdo płyty, którym umiemy sterować)
 *  albo gauge (tylko odczyt), `runs`, czyli czy człowiek oddał go Dockyardowi, `edited`, gdy zmiany nie zna jeszcze Rust,
 *  `silent`, gdy gniazdo nie dało dotąd sygnału obrotów, i `quieted`, gdy dawało, a przestało. */
import { el } from "./common.js";
import { locale, t } from "./words.js";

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
  const about = now.old ? t("brak świeżego odczytu", "no fresh reading") : !top ? t("wybranego czujnika teraz nie ma", "the chosen sensor is not there now") : heat === null ? t("nie podaje temperatury", "does not report a temperature")
    : heard.length > 1 ? t("najwyższa z wybranych", "the highest of the chosen") : own ? fan.device : t("według niej działa krzywa", "the curve follows it");
  return { name: top?.name ?? t("Temperatura", "Temperature"), heat, about };
}

/** Inny program, który trzyma gniazdo. Z nazwy znamy tylko kilka. */
export const stranger = (now) => now.machine?.rival ?? t("inny program", "another program");

/** Kto teraz steruje wentylatorem. Kafelek, przełącznik i podpis pod liczbą biorą to stąd, więc zawsze mówią to samo.
 *  `who`: us, own (BIOS albo sama karta), other, full, trial, wait, gauge, unknown; `name` to jego nazwa na kafelku. */
export function holder(fan, now) {
  const is = (who, name) => ({ who, name });
  if (fan.kind === "gauge") return is("gauge", t("tylko odczyt", "read only"));
  if (now.old) return is("unknown", t("nie wiadomo", "unknown"));
  if (fan.kind === "socket") {
    // Dopóki usługa go nie wzięła, na próbę też się nie kręci.
    if (fan.spinning && fan.driven && fan.driven !== "other") return is("trial", t("na próbę", "trial run"));
    // Sam tryb ręczny nikogo nie zdradza: niektóre płyty mają w nim gniazda od startu.
    if (fan.driven === "other" || (!fan.runs && !fan.driven && fan.manual === true && now.machine.rival)) return is("other", stranger(now));
    if (!fan.runs) return is("own", "BIOS");
  } else if (!fan.runs) {
    // Tryb ręczny karty zaraz po wyłączeniu to jeszcze ślad po nas.
    if (fan.hands === "manual") return now.leaving ? is("wait", t("oddaję karcie…", "handing back to the card…")) : is("other", t("inny program", "another program"));
    return fan.hands === "auto" ? is("own", t("karta", "card")) : is("unknown", t("nie wiadomo", "unknown"));
  }
  if (fan.driven === "full") return is("full", t("pełne obroty, dla bezpieczeństwa", "full speed, for safety"));
  if (fan.driven === "other") return is("other", t("inny program", "another program"));
  if (fan.driven === "auto") return is("own", t("karta", "card"));
  if (fan.driven) return is("us", "Dockyard");
  return (fan.kind === "socket" ? now.machine.trouble : now.trouble) ? is("unknown", t("nie wiadomo", "unknown")) : is("wait", t("przejmuję…", "taking over…"));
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
  if (who === "trial") return t("teraz rozkręcony na próbę", "now spinning up on a trial run");
  if (who === "full") return t("teraz pełne obroty, dla bezpieczeństwa", "now at full speed, for safety");
  if (who === "other" || (who === "own" && !fan.runs)) return `${t("teraz steruje", "now controlled by")} ${name}`;
  if (who === "own") return t("karta decyduje sama", "the card decides itself");
  if (who === "wait") return fan.runs ? t("Dockyard jeszcze nie steruje", "Dockyard does not control it yet") : t("Dockyard oddaje wentylator karcie", "Dockyard hands the fan back to the card");
  if (who === "unknown") return now.old ? "" : t("nie wiadomo, kto teraz steruje", "not known who controls it now");
  if (rests(fan) && speed !== null && speed < fan.min) return fan.edited ? t("karta decyduje sama", "the card decides itself") : t("za chwilę zdecyduje sama karta", "the card will decide in a moment");
  if (heat === null) return speed === null ? "" : t("według ostatniej znanej temperatury", "by the last known temperature");
  return speed === at ? `${t("obrotów przy", "speed at")} ${heat}°C` : t("Dockyard pomija drobne wahania", "Dockyard ignores small swings");
}

/** Kilka wentylatorów naraz: jedna liczba, gdy jest wspólna, a inaczej od najmniejszej do największej. */
export function span(values, unit = "") {
  const known = values.filter((value) => value !== null).sort((a, b) => a - b);
  if (!known.length || known.length < values.length) return "–"; // z jednej nie wynika, co robią pozostałe
  const [low, high] = [known[0], known.at(-1)].map((value) => value.toLocaleString(locale));
  return `${low === high ? low : `${low}–${high}`}${unit}`;
}

/** Obroty słowami: `[liczba, podpis]`. `speed` to obroty zadane, a nie zmierzone; zmierzone są tylko `rpm`.
 *  Zero z gniazda płyty znaczy brak sygnału, a z karty, że wentylator stoi. */
export function turning(list, now) {
  const [rpms, speeds] = [list.map(({ rpm }) => rpm), list.map(({ speed }) => speed)];
  const [rpm, speed] = [span(rpms), span(speeds, "%")];
  const set = speed === "–" ? "" : ` · ${t("ustawione", "set to")} ${speed}`;
  if (now.old) return ["–", t("brak świeżego odczytu", "no fresh reading")];
  if (list[0].kind === "socket" && list[0].rpm === 0) return [speed, list[0].quieted ? t("ustawione, a sygnał obrotów zniknął", "set, but the speed signal is gone") : t("ustawione, bez sygnału obrotów", "set, no speed signal")];
  if (rpm === "–") return speed === "–" ? ["–", t("nie podaje obrotów", "does not report speed")] : [speed, t("ustawione, obrotów nie podaje", "set, does not report speed")];
  if (rpms.every((one) => one === 0)) return [t(list.length > 1 ? "Stoją" : "Stoi", "Stopped"), `${t("0 obrotów na minutę", "0 rpm")}${speeds.some(Boolean) ? set : ""}`];
  return [rpm, `${t("obrotów na minutę", "rpm")}${set}`];
}
