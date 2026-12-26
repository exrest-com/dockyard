/** Dział „Wentylatory”, strona jednego wentylatora: jego liczby, kto nim steruje, krzywa i temperatury, których słucha.
 *  Karta z kilkoma wentylatorami ma też wspólną stronę dla wszystkich. */
import { el } from "./common.js";
import { asks, chips, control, draw, FAN, holder, hottest, least, put, reading, reason, sources, span, stranger, turning, within } from "./heat-common.js";
import { createCurve } from "./heat-curve.js";
import { sameRules } from "./heat-overview.js";

const ALL = ""; // wybór „Wszystkie”; w `pick` to null

/** `model` to heat.js, a `overview` daje przełącznik karty i jej stan. */
export function createFan({ model, overview, order, back, step }) {
  let now = null;
  let some = []; // pokazane wentylatory; kilka, gdy to cała karta
  let title = ""; // zostaje, gdy wentylator zniknie

  /* ---- góra ---- */

  const icon = (path) => draw(`<g>${path}</g>`);
  const home = el("button", "quiet home", { innerHTML: `${icon('<path d="m11.5 5-5 5 5 5"/>')}<span>Wentylatory</span>` });
  home.addEventListener("click", back);
  const name = el("h2", "who", { tabIndex: -1 });
  const reset = el("button", "quiet", { textContent: "Przywróć zwykłą", title: "Przywraca krzywą, od której zaczyna Dockyard" });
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
    spin.write("Obroty teraz", ...turning(some, now));
    const wishes = span(some.map((fan) => asks(fan, now).speed), "%");
    // Powód pierwszego, którym rządzi coś innego niż krzywa. Wspólna krzywa daje pozostałym to samo.
    const odd = some.find((fan) => holder(fan, now).who === "full") ?? some.find((fan) => holder(fan, now).who === "other") ?? some[0];
    wish.write("Według krzywej", now.old ? "–" : wishes, reason(odd, now));
  }

  /* ---- kto steruje ---- */

  const plug = control("Steruje Dockyard", FAN);
  plug.box.classList.add("plug");
  const socket = () => some[0]?.kind === "socket" && some[0];
  plug.input.addEventListener("change", () => {
    const on = plug.input.checked;
    if (socket()) order("socket", plug, "fans_socket", { fan: some[0].id, on }, "Przełączam…");
    else overview.flip(on, plug);
  });
  const whirl = el("button", "quiet", { textContent: "Rozkręć na chwilę", title: "Pełne obroty przez 6 sekund, żeby usłyszeć, który to wentylator" });
  // Bez `disabled`, bo przycisk zgubiłby klawiaturę.
  whirl.addEventListener("click", () => whirl.ariaDisabled !== "true" && order("socket", plug, "fans_spin", { fan: some[0].id }, null));
  const pump = el("button", "quiet", { textContent: "To pompka", title: "Pompka nigdy nie zejdzie poniżej 60%" });
  pump.addEventListener("click", () => pump.ariaDisabled !== "true" && order("socket", plug, "fans_pump", { fan: some[0].id, on: pump.ariaPressed !== "true" }, null));
  plug.input.before(pump, whirl);
  const [differs, hint] = [el("p", "about differs"), el("p", "about hint")];
  put(differs, "Te wentylatory mają różne ustawienia. Widać krzywą pierwszego, a każda zmiana punktu ustawi ją wszystkim.");

  function showPlug() {
    const [fan, one, { busy }] = [some[0], socket(), now];
    const mine = one ? busy?.what === "socket" && busy.fan === one.id : busy?.what === "card";
    const on = mine && busy.about ? busy.on : fan.runs;
    plug.input.checked = on;
    plug.input.disabled = Boolean(busy || (!one && now.support && !on));
    plug.input.ariaLabel = one ? "Dockyard steruje tym gniazdem" : "Dockyard steruje kartą graficzną";
    plug.box.classList.toggle("off", !on);
    // Między kliknięciem a odpowiedzią wiadomo tylko, czego chce człowiek.
    const held = mine && busy.about ? { who: "own" } : some.map((fan) => holder(fan, now)).sort((a, b) => (b.who === "other") - (a.who === "other"))[0];
    put(plug.title, held.who === "other" ? `Steruje ${held.name}` : on ? "Steruje Dockyard" : one ? "Steruje BIOS" : held.who === "own" ? "Steruje karta" : "Sterowanie wyłączone");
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
    put(whirl, one.spinning ? "Rozkręcam…" : "Rozkręć na chwilę");
    const { rival, trouble } = now.machine;
    const why = { full: "Teraz pełne obroty, dla bezpieczeństwa", other: rival ? `Zamknij ${stranger(now)}, a Dockyard przejmie gniazdo` : "Coś innego zmienia te obroty, więc Dockyard ustępuje", curve: "Obroty idą według krzywej niżej" }[one.driven] ?? trouble ?? "Przejmuję gniazdo…";
    put(plug.about, (mine && busy.about) || (now.old ? overview.why() : held.who === "trial" ? "Pełne obroty przez chwilę. Posłuchaj, który to" : on || one.spinning ? why : "Krzywa niżej zadziała po włączeniu"));
    const silent = one.quieted ? "Płyta przestała dostawać stąd sygnał obrotów. Sprawdź, czy wentylator się kręci." : "Płyta nie dostaje stąd sygnału obrotów. Wentylator może tu być, np. na rozdzielaczu, a sterować nim i tak można.";
    const care = one.pump ? "Pompka nigdy nie zejdzie poniżej 60%." : "Jeśli jest tu pompka, zaznacz „To pompka”.";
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
  const ears = chips("Temperatura, której słucha wentylator", (id) => {
    const heard = some[0].sensors;
    const sensors = sources(some[0], now).map((sensor) => sensor.id).filter((one) => heard.includes(one) !== (one === id));
    if (sensors.length) model.listen(sensors); // jakiejś musi słuchać
  });
  const heard = el("div", "heard");
  heard.append(el("span", "", { textContent: "Słucha temperatury" }), ears.box, el("small", "", { textContent: "Liczy się najwyższa z zaznaczonych" }));
  const about = el("p", "about");
  const gone = el("p", "none");

  const choice = chips("Wentylatory karty", (id) => model.choose(id || null));
  choice.box.classList.add("picks");

  const box = el("div", "fan", { hidden: true });
  box.append(head, choice.box, readings, plug.box, differs, curve.chart, curve.numbers, hint, heard, about, gone);
  return {
    box,
    /** `pick` to wybrany wentylator, a `near` nazwy poprzedniego i następnego. */
    show(next, chosen, pick, near) {
      [now, some] = [next, chosen];
      const [card] = some;
      if (card) title = card.kind === "socket" ? card.name : some.length > 1 ? "Wentylatory karty" : `${card.name} karty`;
      put(name, title);
      for (const node of [readings, plug.box, curve.chart, curve.numbers, about, reset]) node.hidden = !card;
      steps.hidden = !card || !near;
      gone.hidden = Boolean(card);
      choice.box.hidden = card?.kind !== "card" || now.fans.length < 2;
      if (!card) {
        differs.hidden = hint.hidden = heard.hidden = true;
        // Wentylator zniknął, np. na czas gry. Strona zostaje i mówi czemu, bo zwykle za chwilę wraca.
        return put(gone, `Tego wentylatora teraz nie widać. ${pick?.startsWith("board/") ? overview.why() : (now.support ?? overview.status())}`);
      }
      if (near) [before, after].forEach((button, i) => (button.title = button.ariaLabel = `${i ? "Następny" : "Poprzedni"}: ${near[i]}`));
      choice.fill([{ id: ALL, name: "Wszystkie" }, ...now.fans.map(({ id, name, device }) => ({ id, name, title: device }))], (id) => id === (pick ?? ALL));
      works = showPlug();
      showReadings();
      curve.show();
      const list = sources(card, now);
      heard.hidden = list.length < 2;
      ears.fill(list.map(({ id, name }) => ({ id, name })), (id) => card.sensors.includes(id));
      for (const button of ears.box.children) button.ariaDisabled = String(card.sensors.length < 2 && button.ariaPressed === "true");
      put(about, `Po wyłączeniu, zamknięciu albo awarii Dockyarda ${card.kind === "socket" ? "gniazda płyty wracają do ustawień z BIOS-u" : "karta wraca do swoich ustawień"}.`);
    },
    focus: () => home.focus({ preventScroll: true }),
    /** Punkty na ekranie, już w granicach tego wentylatora. */
    points: () => read().points,
    settle: curve.settle,
    undo: curve.undo,
  };
}
