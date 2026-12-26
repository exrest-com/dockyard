/** Dział „Wentylatory”, strona jednego wentylatora: jego liczby, kto nim steruje, krzywa i temperatury, których słucha.
 *  Karta z kilkoma wentylatorami ma też wspólną stronę dla wszystkich. */
import { el } from "./common.js";
import { asks, chips, control, draw, FAN, holder, hottest, least, put, reading, reason, sources, span, stranger, turning, within } from "./heat-common.js";
import { createCurve } from "./heat-curve.js";
import { sameRules } from "./heat-overview.js";
import { t } from "./words.js";

const ALL = ""; // wybór „Wszystkie”; w `pick` to null

/** `model` to heat.js, a `overview` daje przełącznik karty i jej stan. */
export function createFan({ model, overview, order, back, step }) {
  let now = null;
  let some = []; // pokazane wentylatory; kilka, gdy to cała karta
  let title = ""; // zostaje, gdy wentylator zniknie

  /* ---- góra ---- */

  const icon = (path) => draw(`<g>${path}</g>`);
  const home = el("button", "quiet home", { innerHTML: `${icon('<path d="m11.5 5-5 5 5 5"/>')}<span>${t("Wentylatory", "Fans")}</span>` });
  home.addEventListener("click", back);
  const name = el("h2", "who", { tabIndex: -1 });
  const reset = el("button", "quiet", { textContent: t("Przywróć zwykłą", "Restore the usual"), title: t("Przywraca krzywą, od której zaczyna Dockyard", "Restores the curve Dockyard starts with") });
  reset.addEventListener("click", () => model.reset());
  const arrow = (by, path) => {
    const button = el("button", "round", { innerHTML: icon(path) });
    button.addEventListener("click", () => step(by));
    return button;
  };
  const [before, after] = [arrow(-1, '<path d="m12 5-5 5 5 5"/>'), arrow(1, '<path d="m8 5 5 5-5 5"/>')];
  const steps = el("span", "steps");
  steps.append(before, after);
  const head = el("div", "title");
  head.append(home, name, reset, steps);

  /* ---- liczby ---- */

  const [warm, spin, wish] = [reading(), reading(), reading()];
  const readings = el("div", "readings");
  readings.append(warm.box, spin.box, wish.box);

  function showReadings() {
    const { name, heat, about } = hottest(some[0], now);
    warm.write(name, heat === null ? "–" : `${heat}°C`, about);
    spin.write(t("Obroty teraz", "Speed now"), ...turning(some, now));
    const wishes = span(some.map((fan) => asks(fan, now).speed), "%");
    // Powód pierwszego, którym rządzi coś innego niż krzywa. Wspólna krzywa daje pozostałym to samo.
    const odd = some.find((fan) => holder(fan, now).who === "full") ?? some.find((fan) => holder(fan, now).who === "other") ?? some[0];
    wish.write(t("Według krzywej", "By the curve"), now.old ? "–" : wishes, reason(odd, now));
  }

  /* ---- kto steruje ---- */

  const plug = control(t("Steruje Dockyard", "Dockyard controls"), FAN);
  plug.box.classList.add("plug");
  const socket = () => some[0]?.kind === "socket" && some[0];
  plug.input.addEventListener("change", () => {
    const on = plug.input.checked;
    if (socket()) order("socket", plug, "fans_socket", { fan: some[0].id, on }, t("Przełączam…", "Switching…"));
    else overview.flip(on, plug);
  });
  const whirl = el("button", "quiet", { textContent: t("Rozkręć na chwilę", "Spin up for a moment"), title: t("Pełne obroty przez 6 sekund, żeby usłyszeć, który to wentylator", "Full speed for 6 seconds, so you can hear which fan it is") });
  // Bez `disabled`, bo przycisk zgubiłby klawiaturę.
  whirl.addEventListener("click", () => whirl.ariaDisabled !== "true" && order("socket", plug, "fans_spin", { fan: some[0].id }, null));
  const pump = el("button", "quiet", { textContent: t("To pompka", "This is a pump"), title: t("Pompka nigdy nie zejdzie poniżej 60%", "A pump never goes below 60%") });
  pump.addEventListener("click", () => pump.ariaDisabled !== "true" && order("socket", plug, "fans_pump", { fan: some[0].id, on: pump.ariaPressed !== "true" }, null));
  plug.input.before(pump, whirl);
  const [differs, hint] = [el("p", "about differs"), el("p", "about hint")];
  put(differs, t("Te wentylatory mają różne ustawienia. Widać krzywą pierwszego, a każda zmiana punktu ustawi ją wszystkim.", "These fans have different settings. The curve of the first one is shown, and any change to a point sets it for all of them."));

  function showPlug() {
    const [fan, one, { busy }] = [some[0], socket(), now];
    const mine = one ? busy?.what === "socket" && busy.fan === one.id : busy?.what === "card";
    const on = mine && busy.about ? busy.on : fan.runs;
    plug.input.checked = on;
    plug.input.disabled = Boolean(busy || (!one && now.support && !on));
    plug.input.ariaLabel = one ? t("Dockyard steruje tym gniazdem", "Dockyard controls this header") : t("Dockyard steruje kartą graficzną", "Dockyard controls the graphics card");
    plug.box.classList.toggle("off", !on);
    // Między kliknięciem a odpowiedzią wiadomo tylko, czego chce człowiek.
    const held = mine && busy.about ? { who: "own" } : some.map((fan) => holder(fan, now)).sort((a, b) => (b.who === "other") - (a.who === "other"))[0];
    put(plug.title, held.who === "other" ? t(`Steruje ${held.name}`, `Controlled by ${held.name}`) : on ? t("Steruje Dockyard", "Controlled by Dockyard") : one ? t("Steruje BIOS", "Controlled by BIOS") : held.who === "own" ? t("Steruje karta", "Controlled by card") : t("Sterowanie wyłączone", "Control off"));
    pump.hidden = !one || (one.pump && !one.marked); // tu wiadomo to z opisu płyty
    whirl.hidden = !one;
    hint.hidden = !one;
    differs.hidden = sameRules(some);
    if (!one) {
      put(plug.about, overview.status());
      return on;
    }
    pump.ariaPressed = String(Boolean(one.marked));
    pump.ariaDisabled = String(Boolean(busy));
    whirl.ariaDisabled = String(Boolean(busy || one.spinning));
    put(whirl, one.spinning ? t("Rozkręcam…", "Spinning up…") : t("Rozkręć na chwilę", "Spin up for a moment"));
    const { rival, trouble } = now.machine;
    const why = { full: t("Teraz pełne obroty, dla bezpieczeństwa", "Now full speed, for safety"), other: rival ? t(`Zamknij ${stranger(now)}, a Dockyard przejmie gniazdo`, `Close ${stranger(now)}, and Dockyard takes the header`) : t("Coś innego zmienia te obroty, więc Dockyard ustępuje", "Something else changes these speeds, so Dockyard steps back"), curve: t("Obroty idą według krzywej niżej", "Speeds follow the curve below") }[one.driven] ?? trouble ?? t("Przejmuję gniazdo…", "Taking over the header…");
    put(plug.about, (mine && busy.about) || (now.old ? overview.why() : held.who === "trial" ? t("Pełne obroty przez chwilę. Posłuchaj, który to", "Full speed for a moment. Listen to which one it is") : on || one.spinning ? why : t("Krzywa niżej zadziała po włączeniu", "The curve below works once it is on")));
    const silent = one.quieted ? t("Płyta przestała dostawać stąd sygnał obrotów. Sprawdź, czy wentylator się kręci.", "The board stopped getting a speed signal from here. Check whether the fan spins.") : t("Płyta nie dostaje stąd sygnału obrotów. Wentylator może tu być, np. na rozdzielaczu, a sterować nim i tak można.", "The board does not get a speed signal from here. The fan may be here, for example on a splitter, and it can still be controlled.");
    const care = one.pump ? t("Pompka nigdy nie zejdzie poniżej 60%.", "A pump never goes below 60%.") : t("Jeśli jest tu pompka, zaznacz „To pompka”.", "If there is a pump here, tick “This is a pump”.");
    put(hint, `${one.rpm === 0 ? `${silent} ` : ""}${care}`);
    return on;
  }

  /* ---- krzywa i temperatury ---- */

  let works = true; // krzywa coś zmienia, a nie dopiero czeka na włączenie
  const floor = () => Math.max(...some.map(least));
  const roof = () => Math.min(...some.map(({ max }) => max));
  function read() {
    some = model.chosen(); // zmiana w trakcie ruchu jest nowsza niż ostatnie `show`
    if (!some.length) return null;
    const [low, high] = [floor(), roof()];
    return { key: some.map(({ id }) => id).join(), points: within(some[0].curve, low, high), floor: low, roof: high, border: Math.max(...some.map(({ min }) => min)), heat: hottest(some[0], now).heat, idle: !works };
  }
  const curve = createCurve({
    read,
    change: (points) => model.edit({ curve: points }),
    soon: model.soon,
    drop: model.flush,
    hold: model.hold,
  });
  const ears = chips(t("Temperatura, której słucha wentylator", "Temperature the fan listens to"), (id) => {
    const heard = some[0].sensors;
    const sensors = sources(some[0], now).map((sensor) => sensor.id).filter((one) => heard.includes(one) !== (one === id));
    if (sensors.length) model.listen(sensors); // jakiejś musi słuchać
  });
  const heard = el("div", "heard");
  heard.append(el("span", "", { textContent: t("Słucha temperatury", "Listens to") }), ears.box, el("small", "", { textContent: t("Liczy się najwyższa z zaznaczonych", "The highest of the ticked ones counts") }));
  const about = el("p", "about");
  const gone = el("p", "none");

  const choice = chips(t("Wentylatory karty", "Card fans"), (id) => model.choose(id || null));
  choice.box.classList.add("picks");

  const box = el("div", "fan", { hidden: true });
  box.append(head, choice.box, readings, plug.box, differs, curve.chart, curve.numbers, hint, heard, about, gone);
  return {
    box,
    /** `pick` to wybrany wentylator, a `near` nazwy poprzedniego i następnego. */
    show(next, chosen, pick, near) {
      [now, some] = [next, chosen];
      const [card] = some;
      if (card) title = card.kind === "socket" ? card.name : some.length > 1 ? t("Wentylatory karty", "Card fans") : t(`${card.name} karty`, `${card.name} on the card`);
      put(name, title);
      for (const node of [readings, plug.box, curve.chart, curve.numbers, about, reset]) node.hidden = !card;
      steps.hidden = !card || !near;
      gone.hidden = Boolean(card);
      choice.box.hidden = card?.kind !== "card" || now.fans.length < 2;
      if (!card) {
        differs.hidden = hint.hidden = heard.hidden = true;
        // Wentylator zniknął, np. na czas gry. Strona zostaje i mówi czemu, bo zwykle za chwilę wraca.
        return put(gone, `${t("Tego wentylatora teraz nie widać.", "This fan is not visible now.")} ${pick?.startsWith("board/") ? overview.why() : (now.support ?? overview.status())}`);
      }
      if (near) [before, after].forEach((button, i) => (button.title = button.ariaLabel = `${i ? t("Następny", "Next") : t("Poprzedni", "Previous")}: ${near[i]}`));
      choice.fill([{ id: ALL, name: t("Wszystkie", "All") }, ...now.fans.map(({ id, name, device }) => ({ id, name, title: device }))], (id) => id === (pick ?? ALL));
      works = showPlug();
      showReadings();
      curve.show();
      const list = sources(card, now);
      heard.hidden = list.length < 2;
      ears.fill(list.map(({ id, name }) => ({ id, name })), (id) => card.sensors.includes(id));
      for (const button of ears.box.children) button.ariaDisabled = String(card.sensors.length < 2 && button.ariaPressed === "true");
      put(about, `${t("Po wyłączeniu, zamknięciu albo awarii Dockyarda", "After Dockyard is turned off, closed or crashes")} ${card.kind === "socket" ? t("gniazda płyty wracają do ustawień z BIOS-u", "the board's headers go back to the BIOS settings") : t("karta wraca do swoich ustawień", "the card goes back to its own settings")}.`);
    },
    focus: () => home.focus({ preventScroll: true }),
    /** Punkty na ekranie, już w granicach tego wentylatora. */
    points: () => read().points,
    settle: curve.settle,
    undo: curve.undo,
  };
}
