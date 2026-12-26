// The Fans section. The overview: turning control on, states, tiles. A fan's page: its own numbers, the curve as a chart and as numbers, sensors, late answers. Screenshots are f-*.png.
process.env.PREVIEW_LIMIT ??= 150; // most of it is waiting for the page to settle; it has to be set before the next lines
const { sleep, end } = await import("./preview.mjs");
const { centre, fan, fans, machine, seen, usual } = await import("./computer.mjs");
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const ok = (name, good, extra = "") => { console.log(good ? "ok  " : "BAD ", name, good ? "" : JSON.stringify(extra)); if (!good) process.exitCode = 1; };
const is = (name, got, want) => ok(name, same(got, want), { got, want });
const logs = [];

/** What a person sees. Anything hidden is empty. */
const LOOK = `const all = (s) => [...document.querySelectorAll("#page " + s)].filter((n) => n.checkVisibility()), $ = (s) => all(s)[0], text = (n) => n?.textContent ?? "", mark = (n) => (n.ariaPressed === "true" ? "*" : "") + n.textContent;
  const control = (n) => n && { name: text(n.querySelector("b")), on: n.querySelector("input").checked, locked: n.querySelector("input").disabled, says: text(n.querySelector("small")), buttons: [...n.querySelectorAll("button")].filter((b) => b.checkVisibility()).map(text) };
  const tile = (n) => [".name", ".value", ".how"].map((s) => [...n.querySelectorAll(s === ".value" ? ".value > *" : s)].map(text).filter(Boolean).join(" ")).join(" | ");
  const parts = (n) => [...n.children].map(text).join(" | "), [pump, spin] = document.querySelectorAll(".plug button");
  return { inside: Boolean($(".fan")), title: text($(".who")), steps: all(".steps button").map((n) => n.title), note: text(document.querySelector("#note")), none: text($(".none")),
    card: control(all(".rack .card")[0]), board: control(all(".rack .card")[1]), games: all(".about").some((n) => n.textContent.includes("Battlefield 6")),
    heats: all(".heats .reading").map(parts), spots: all(".spot").map((n) => [...n.children].map(text).join(" ")),
    tiles: all(".tile").map(tile), silent: all(".calm .tile").map((n) => text(n.querySelector(".name"))), buttons: all("button.tile").length,
    picks: all(".picks button").map(mark), read: all(".readings .reading").map(parts), plug: control($(".plug")), hint: text($(".hint")), differs: text($(".differs")), spin: $(".plug") && [text(spin), spin.ariaDisabled], pump: pump?.checkVisibility() ? pump.ariaPressed : "none", ears: all(".heard button").map(mark), foot: text(all(".about").at(-1)),
    chart: Boolean($(".curve")), dim: Boolean($(".curve.idle")), why: text($(".why")), now: $(".curve .now") && !$(".curve .now").hasAttribute("hidden") ? text($(".curve .now text")) : "",
    points: all(".points g").map((n) => [n.querySelectorAll("tspan")[1], n.querySelector("tspan")].map((t) => parseInt(t.textContent))), numbers: all(".cell").map((n) => [...n.querySelectorAll("input")].map((i) => i.valueAsNumber)),
    wide: [...document.querySelectorAll("#page, #page :is(.card, .reading, .title, .picks, .chips, .heard, .none, .tile, .tiles, .spot, .numbers, .cell), #page :is(.card, .reading, .tile, .spot) :is(b, small, span, dt, dd, strong)")].filter((n) => n.scrollWidth > n.clientWidth + 1 && n.clientWidth && getComputedStyle(n).display !== "inline").map((n) => n.className + n.textContent) }`;

/** Opens the section and adds shortcuts: what is visible, waiting for it, setting the state at once, clicking by label and the commands sent. */
async function heat(rig, options) {
  const P = await centre(rig, options);
  logs.push(P.log);
  const see = () => P.run(LOOK);
  /** Waits until the page looks like this, however slow the computer is, and says so. */
  const shows = async (name, pick, want, limit = 7000) => {
    for (const from = Date.now(); ; await sleep(60)) {
      const s = await see(), got = pick(s);
      if (same(got, want)) return ok(name, true), s;
      if (Date.now() - from > limit) return ok(name, false, { got, want }), s;
    }
  };
  /** The same with a condition instead of a value. */
  const until = async (name, good, limit = 7000) => {
    for (const from = Date.now(); ; await sleep(60)) {
      const s = await see();
      if (good(s) || Date.now() - from > limit) return ok(name, good(s), s), s;
    }
  };
  /** Changes the made-up computer and asks about it at once. */
  const set = async (more) => {
    const asks = `calls.filter(([n]) => n === "fans_state").length`;
    await P.run(`Object.assign(rig, ${JSON.stringify(more)}); fire("close"); const was = ${asks}; fire("open", "center"); while (${asks} === was) await new Promise((r) => setTimeout(r, 10)); await new Promise((r) => setTimeout(r, 40))`);
    return see();
  };
  const click = (text) => P.run(`[...document.querySelectorAll("#page button")].find((n) => n.checkVisibility() && n.textContent === ${JSON.stringify(text)}).click()`);
  const back = () => P.run(`document.querySelector(".home").click()`);
  /** Opens a fan by its tile, from the overview or from another fan. */
  const open = async (name) => {
    await P.run(`if (document.querySelector(".fan").checkVisibility()) document.querySelector(".home").click(); [...document.querySelectorAll("button.tile")].find((n) => n.querySelector(".name").textContent === ${JSON.stringify(name)}).click()`);
    return see();
  };
  const flip = (which) => P.run(`document.querySelector(${JSON.stringify({ card: ".rack input", board: ".rack ~ .rack input", plug: ".plug input" }[which])}).click()`);
  const sent = (name) => P.run(`return calls.filter(([n]) => n === "${name}").map(([, a]) => a)`);
  const mouse = (type, x, y, button = "left") => P.send("Input.dispatchMouseEvent", { type, x, y, button, buttons: type === "mouseReleased" ? 0 : button === "left" ? 1 : 8, clickCount: 1 });
  const at = (i) => P.run(`const n = document.querySelectorAll(".points g")[${i}]; n.scrollIntoView({ block: "nearest" }); const r = n.querySelector("circle").getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]`);
  const drag = async (i, dx, dy, hold) => { const [x, y] = await at(i); await mouse("mousePressed", x, y); await mouse("mouseMoved", x + dx, y + dy); await hold?.(); await mouse("mouseReleased", x + dx, y + dy); await sleep(80); };
  const key = (key, more = {}) => P.send("Input.dispatchKeyEvent", { type: "keyDown", key, code: key, ...more });
  /** Types into a number: `part` is 0 for the temperature and 1 for the speed. */
  const type = async (i, part, text) => {
    await P.run(`const n = document.querySelectorAll(".cell")[${i}].querySelectorAll("input")[${part}]; n.focus(); n.select()`);
    await P.send("Input.insertText", { text: String(text) });
  };
  await P.run(`[...document.querySelectorAll(".section")].find((n) => n.textContent === "Wentylatory").click()`);
  await until("the section opens on the overview", (s) => !s.inside && s.card && s.card.says !== "Sprawdzam kartę…");
  return { ...P, see, shows, until, set, click, back, open, flip, sent, mouse, drag, key, type };
}
const works = (...more) => ({ on: true, status: "works", installed: true, trouble: null, outdated: false, support: null, fans: [0, 1].map((n) => fan(n, { driven: "curve", wish: 46, hands: "manual", ...(more[n] ?? more[0]) })) });
const PERMIT = "Karta steruje sobą sama. Przy włączeniu Windows zapyta o zgodę administratora";
const card = ({ card }) => [card.on, card.locked, card.says, card.buttons];
const core = (heat) => [{ id: "nvidia/0/core", name: "Karta graficzna", heat }];

{ // turning on, refusal and removal
  const P = await heat();
  let s = await P.see();
  is("off at first and mentions permission", card(s), [false, false, PERMIT, []]);
  is("a tile says what the fan does and who steers it", [s.tiles, s.buttons], [["Wentylator 1 | 1200 obr./min | 41% · karta", "Wentylator 2 | 1260 obr./min | 41% · karta"], 2]);
  await P.run(`window.slow = { fans_switch: 4000 }`); await P.flip("card");
  await P.shows("waits for permission", card, [true, true, "Czekam na zgodę administratora w oknie Windows…", []]); await P.shot("f-waiting");
  s = await P.open("Wentylator 1"); is("same curves open together", [s.title, s.picks], ["Wentylatory karty", ["*Wszystkie", "Wentylator 1", "Wentylator 2"]]);
  await P.drag(3, 0, -30); is("the curve can be changed while waiting too", (await P.sent("fans_rule")).length, 1);
  is("the switch of the card waits here too", [(await P.see()).plug.on, (await P.see()).plug.locked], [true, true]);
  const asked = (await P.sent("fans_state")).length; while ((await P.sent("fans_state")).length === asked) await sleep(50);
  await sleep(50); s = await P.see(); is("refreshing does not turn the switch back", [s.plug.on, s.plug.locked], [true, true]);
  s = await P.shows("works", (s) => [s.plug.name, s.plug.on, s.plug.locked, s.plug.says], ["Steruje Dockyard", true, false, "Działa według krzywej"]);
  ok("the new curve stays after turning on", s.points[3][1] > 70, s.points);
  await P.shot("f-works"); await P.back(); await P.shows("and the overview says the same", (s) => [...card(s), s.tiles[0]], [true, false, "Działa według krzywej", [], "Wentylator 1 | 1200 obr./min | 41% · Dockyard"]); await sleep(260); await P.shot("f-overview");
  await P.run(`slow.fans_switch = 1200; document.querySelector(".rack input").focus()`); await P.flip("card"); await P.shows("turning off", card, [false, true, "Oddaję wentylatory karcie…", []]);
  await P.shows("off, the helper stays", card, [false, false, "Karta steruje sobą sama", ["Usuń pomocnika"]]); await P.shot("f-off");
  is("the keyboard goes back to the switch", await P.run(`return document.activeElement === document.querySelector(".rack input")`), true);
  await P.run(`window.refuse = "Bez zgody administratora nie da się tego zrobić"; slow.fans_switch = 300`); await P.flip("card");
  await P.shows("a refusal turns the switch back and says why", (s) => [s.card.on, s.card.locked, s.note], [false, false, "Bez zgody administratora nie da się tego zrobić"]); await P.shot("f-refused");
  await P.run(`window.refuse = null; slow.fans_remove = 1200; const button = [...document.querySelectorAll("#page button")].find((n) => n.checkVisibility() && n.textContent === "Usuń pomocnika"); button.click(); button.click()`);
  s = await P.see(); is("asks before removing", [s.card.buttons, s.card.says], [["Na pewno?"], "Kliknij jeszcze raz, żeby usunąć pomocnika"]); is("a double-click does not remove", (await P.sent("fans_remove")).length, 0);
  await sleep(750); await P.click("Na pewno?"); await P.shows("removes after the second click", (s) => [s.card.locked, s.card.says], [true, "Usuwam pomocnika. Windows zapyta o zgodę administratora…"]); is("once", (await P.sent("fans_remove")).length, 1);
  await P.shows("removed", card, [false, false, PERMIT, []]);
  await P.set({ installed: true }); await P.click("Usuń pomocnika"); await P.run(`document.querySelector(".rack .quiet:not([hidden])").dispatchEvent(new PointerEvent("pointerleave"))`); is("moving the mouse away takes the question back", (await P.see()).card.buttons, ["Usuń pomocnika"]);

  /* states on the overview */
  s = await P.set({ ...works({ driven: null, wish: null }), status: "starting" }); is("starting", [s.card.says, s.card.locked, s.tiles[0]], ["Uruchamiam sterowanie…", false, "Wentylator 1 | 1200 obr./min | 41% · przejmuję…"]);
  s = await P.set(works({ driven: "auto", wish: 20, speed: 0, rpm: 0 })); is("the card decides", [s.card.says, s.tiles[0]], ["Działa. Jest chłodno, więc karta decyduje sama", "Wentylator 1 | Stoi | 0% · karta"]);
  s = await P.set(works({}, { driven: "full", speed: 100 })); is("full speed of one of them", [s.card.says, s.tiles], ["Pełne obroty: jest za gorąco, zniknął odczyt albo wentylator stanął", ["Wentylator 1 | 1200 obr./min | 41% · Dockyard", "Wentylator 2 | 1260 obr./min | 100% · pełne obroty, dla bezpieczeństwa"]]); is("a long word on a tile fits", s.wide, []);
  s = await P.set(works({ driven: "other", wish: null })); is("another program", [s.card.on, s.card.says, s.tiles[0]], [true, "Steruje inny program, więc Dockyard się nie wtrąca", "Wentylator 1 | 1200 obr./min | 41% · inny program"]);
  s = await P.set({ ...works({ driven: null }), status: "trouble", trouble: "Sterownik karty nie odpowiada. Dockyard spróbuje jeszcze raz za chwilę" }); is("trouble", [s.card.on, s.card.locked, s.card.says, s.tiles[0], s.wide], [true, false, "Sterownik karty nie odpowiada. Dockyard spróbuje jeszcze raz za chwilę", "Wentylator 1 | 1200 obr./min | 41% · nie wiadomo", []]); await P.shot("f-trouble");
  s = await P.set({ ...works(), outdated: true, status: "trouble" }); is("older version", [s.card.says, s.card.buttons], ["Pomocnik jest ze starszej wersji Dockyarda", ["Odśwież"]]); await P.shot("f-outdated");
  await P.run(`slow.fans_switch = 1200`); await P.click("Odśwież"); await P.shows("refreshing asks for permission", card, [true, true, "Czekam na zgodę administratora w oknie Windows…", []]); is("and turns it on again", (await P.sent("fans_switch")).at(-1), { on: true }); await P.shows("refreshed", (s) => s.card.says, "Działa według krzywej");
  s = await P.set({ ...works({ rpm: null, speed: null }), sensors: core(null) }); is("no readings", [s.heats[1], s.tiles[0]], ["Karta graficzna | – | nie podaje temperatury", "Wentylator 1 | – | Dockyard"]);
  s = await P.set({ ...works({ rpm: null }), sensors: core(60) }); is("a card that does not tell the revolutions", s.tiles[0], "Wentylator 1 | 41% | Dockyard");
  await P.set({ ...fans(), sensors: core(null) }); await P.shows("off: Windows knows the temperature", (s) => s.heats[1], "Karta graficzna | 60°C | NVIDIA GeForce RTX 5070");
  // Dockyard is off, but the card is not on its own: MSI Afterburner can hold it by hand.
  s = await P.set({ ...fans(), fans: [0, 1].map((n) => fan(n, { hands: "manual" })) }); await P.shows("off, and another program holds the card", (s) => [s.card.says, s.tiles[0]], ["Wentylatorami karty steruje inny program", "Wentylator 1 | 1200 obr./min | 41% · inny program"], 9000);
  s = await P.set({ ...fans(), support: "Ta karta nie pozwala programom zmieniać obrotów" }); is("a card without control: its fans are only shown", [s.card.locked, s.card.says, s.buttons, s.tiles[0], s.none], [true, "Tą kartą nie da się sterować", 0, "Wentylator 1 | 1200 obr./min | 41% · tylko odczyt", "Ta karta nie pozwala programom zmieniać obrotów"]);
  await P.set({ fans: [], sensors: [], support: "Sterowanie działa na razie tylko z kartami NVIDIA" }); s = await P.shows("no fans, with a reason", (s) => [s.card.locked, s.card.says, s.buttons, s.none, s.heats[1], s.tiles], [true, "Tą kartą nie da się sterować", 0, "Sterowanie działa na razie tylko z kartami NVIDIA", "Karta graficzna | 60°C | NVIDIA GeForce RTX 5070", ["Wentylator karty | Stoi | tylko odczyt"]]); await P.shot("f-none");
  s = await P.set({ support: null }); is("no fans and no reason", s.none, "Nie znaleziono wentylatora, którym można sterować");
}
{ // a fan's page: its numbers say why it turns like this, and never mix with another fan
  const P = await heat(fans(works()));
  await P.open("Wentylator 2");
  const numbers = async (name, more, want) => { await P.set(more); await P.shows(name, (s) => s.read, want); };
  await P.shows("two fans together: from the slowest to the fastest", (s) => s.read, ["Karta graficzna | 60°C | NVIDIA GeForce RTX 5070", "Obroty teraz | 1200–1260 | obrotów na minutę · ustawione 41%", "Według krzywej | 46% | obrotów przy 60°C"]);
  await P.click("Wentylator 2"); await P.shows("one of them: only its own", (s) => [s.title, s.read[1], s.now], ["Wentylator 2 karty", "Obroty teraz | 1260 | obrotów na minutę · ustawione 41%", "teraz 60°C"]);
  const [warm, turns] = ["Karta graficzna | 60°C | NVIDIA GeForce RTX 5070", "Obroty teraz | 1260 | obrotów na minutę · ustawione 41%"];
  await numbers("the service smooths the temperature, so its answer may differ from the chart", works({ wish: 45 }), [warm, turns, "Według krzywej | 45% | Dockyard pomija drobne wahania"]);
  await numbers("the card decides below the lowest speed", works({ driven: "auto", wish: 20, speed: 0, rpm: 0 }), [warm, "Obroty teraz | Stoi | 0 obrotów na minutę", "Według krzywej | 20% | karta decyduje sama"]);
  await numbers("just before the card takes over", works({ wish: 20, speed: 30 }), [warm, "Obroty teraz | 1260 | obrotów na minutę · ustawione 30%", "Według krzywej | 20% | za chwilę zdecyduje sama karta"]);
  await numbers("full speed of the other one is not mine", works({ driven: "full", speed: 100 }, {}), [warm, turns, "Według krzywej | 46% | obrotów przy 60°C"]);
  await numbers("my full speed", works({}, { driven: "full", speed: 100 }), [warm, "Obroty teraz | 1260 | obrotów na minutę · ustawione 100%", "Według krzywej | 46% | teraz pełne obroty, dla bezpieczeństwa"]);
  await numbers("another program", works({ driven: "other", wish: null }), [warm, turns, "Według krzywej | 46% | teraz steruje inny program"]);
  await numbers("not taken over yet", { ...works({ driven: null, wish: null }), status: "starting" }, [warm, turns, "Według krzywej | 46% | Dockyard jeszcze nie steruje"]);
  await numbers("a card that does not go up to 100%", works({ wish: 100, max: 90 }), [warm, turns, "Według krzywej | 90% | Dockyard pomija drobne wahania"]);
  await numbers("no temperature now", { ...works(), sensors: core(null) }, ["Karta graficzna | – | nie podaje temperatury", turns, "Według krzywej | 46% | według ostatniej znanej temperatury"]);
  is("and no line on the chart", (await P.see()).now, "");
  await numbers("no readings at all", { ...works({ rpm: null, speed: null, wish: null }), sensors: core(null) }, ["Karta graficzna | – | nie podaje temperatury", "Obroty teraz | – | nie podaje obrotów", "Według krzywej | – | "]);
  await P.set({ ...works({ driven: null, wish: null, hands: "auto" }), on: false, status: "off", sensors: core(60) }); await P.shows("off: the curve only waits", (s) => [s.plug.name, s.plug.on, s.dim, s.read[2]], ["Steruje karta", false, true, "Według krzywej | 46% | teraz steruje karta"], 9000);
  await P.shot("f-card-off");

  /* the exact numbers */
  await P.set(works()); await P.click("Przywróć zwykłą"); await P.shows("numbers and points are the same", (s) => [s.points, s.numbers], [usual, usual]);
  const last = async () => (await P.sent("fans_rule")).at(-1);
  const saved = async (good) => { for (let i = 0; i < 100 && !good(await last()); i++) await sleep(50); return last(); }; // it goes out a moment after the last step
  await P.type(2, 1, 5); is("a number half typed changes nothing yet", (await P.see()).points, usual); await P.type(2, 1, 55); await P.key("Enter");
  const typed = usual.map(([at, speed], i) => [at, i === 2 ? 55 : speed]); await P.shows("a typed speed moves the point", (s) => [s.points, s.numbers], [typed, typed]); is("and is saved", await saved((rule) => same(rule.points, typed)), { fan: "nvidia/0/fan1", points: typed, sensors: null });
  await P.type(2, 0, 99); await P.key("Enter"); await P.shows("a temperature stops before the next point", (s) => [s.points[2], s.numbers[2]], [[67, 55], [67, 55]]);
  await P.type(4, 1, 40); await P.key("Enter"); await P.shows("lowering a later point lowers the earlier ones, like dragging", (s) => [s.points.map(([, speed]) => speed), s.numbers.map(([, speed]) => speed)], [[20, 30, 40, 40, 40, 100], [20, 30, 40, 40, 40, 100]]);
  await P.type(0, 1, 900); await P.key("Enter"); await P.shows("no more than the fan can do", (s) => s.numbers[0], [30, 100]); await saved(({ points }) => points[0][1] === 100); const count = (await P.sent("fans_rule")).length;
  await P.type(1, 1, 7); await P.key("Escape"); let s = await P.see(); is("Escape drops what is being typed and stays", [s.inside, s.numbers[1][1], s.points[1][1]], [true, 100, 100]);
  await P.type(1, 1, ""); await P.run(`document.activeElement.value = ""; document.activeElement.dispatchEvent(new InputEvent("input", { inputType: "deleteContentBackward" })); document.activeElement.blur()`); await P.shows("an empty number goes back", (s) => s.numbers[1][1], 100); await sleep(500); is("neither saves anything", (await P.sent("fans_rule")).length, count);
  await P.click("Przywróć zwykłą"); await P.shows("the usual numbers are back", (s) => s.numbers, usual); await P.run(`document.querySelectorAll(".cell input")[5].focus()`); await P.key("ArrowUp"); await P.key("ArrowUp"); await P.shows("an arrow steps by one and works at once", (s) => [s.points[2], s.numbers[2]], [[60, 48], [60, 48]]);
  await P.type(3, 0, 74); await P.run(`fire("close")`); await sleep(60); is("closing the pop-up saves also what was only typed", (await last()).points.slice(2, 4), [[60, 48], [74, 68]]); await P.run(`fire("open", "center")`);
  const labels = await P.run(`const box = (n) => n.getBoundingClientRect(), t = [...document.querySelectorAll(".points text, .now text, .why")].filter((n) => n.textContent && n.checkVisibility()).map(box), over = []; t.forEach((a, i) => t.slice(i + 1).forEach((b, j) => a.left < b.right - 1 && b.left < a.right - 1 && a.top < b.bottom - 1 && b.top < a.bottom - 1 && over.push([i, i + 1 + j]))); return [t.length, over]`);
  is("the labels do not lie on each other", labels, [8, []]);
  await P.set({ fans: [fan(0, { driven: "curve", wish: 90 }), fan(1, { driven: "curve", wish: 90, curve: [[55, 88], [58, 89], [61, 90], [64, 91], [67, 92], [70, 93]] })] });
  const tight = await P.run(`const box = (n) => n.getBoundingClientRect(), t = [...document.querySelectorAll(".points text, .now text")].map(box), chart = box(document.querySelector(".curve")); let over = 0; t.forEach((a, i) => t.slice(i + 1).forEach((b) => a.left < b.right - 1 && b.left < a.right - 1 && a.top < b.bottom - 1 && b.top < a.bottom - 1 && over++)); return [over, t.some((r) => r.left < chart.left || r.right > chart.right || r.top < chart.top || r.bottom > chart.bottom)]`);
  is("also with points right next to each other", tight, [0, false]); await P.shot("f-tight");
  is("the whole chart is visible at once", await P.run(`document.querySelector("#page").scrollTop = 0; const r = document.querySelector(".numbers").getBoundingClientRect(), p = document.querySelector("#page").getBoundingClientRect(); return r.bottom <= p.bottom`), true);
}
{ // the ways in and out
  const P = await heat(fans({ ...works(), machine: machine({ on: true, status: "works", ...seen }) }));
  const level = (s) => [s.inside, s.title];
  const focused = () => P.run(`return document.activeElement.querySelector?.(".name")?.textContent ?? document.activeElement.className`);
  await P.open("Obudowa 1"); await P.shows("a tile opens its fan", level, [true, "Obudowa 1"]); is("the keyboard goes along", await focused(), "quiet home");
  await P.key("Escape"); await P.shows("Escape goes back", level, [false, ""]); is("and does not close the pop-up", (await P.sent("close_popup")).length, 0); is("the keyboard goes back to the tile", await focused(), "Obudowa 1");
  await P.key("Escape"); await sleep(50); is("Escape on the overview closes the pop-up", (await P.sent("close_popup")).length, 1);
  await P.open("Obudowa 1"); await P.mouse("mousePressed", 700, 60, "back"); await P.mouse("mouseReleased", 700, 60, "back"); await P.shows("the back button of a mouse", level, [false, ""]);
  let s = await P.open("Wentylator 1"); is("neighbours by name", s.steps, ["Poprzedni: Obudowa 6", "Następny: Wentylator procesora"]);
  const next = (i) => P.run(`document.querySelectorAll(".steps button")[${i}].click()`), round = [];
  for (let i = 0; i < 9; i++) { await next(1); round.push((await P.see()).title); }
  is("the arrows go through all of them in the order of the tiles", round, ["Wentylator procesora", "Obudowa 1", "Obudowa 5", "Pompka", "Obudowa 2", "Obudowa 3", "Obudowa 4", "Obudowa 6", "Wentylatory karty"]);
  await next(0); await P.shows("and back", level, [true, "Obudowa 6"]);
  await P.run(`[...document.querySelectorAll(".section")].find((n) => n.textContent === "Wentylatory").click()`); await P.shows("the menu leads to the overview", level, [false, ""]);
  await P.open("Obudowa 5"); await P.run(`document.querySelectorAll(".points g")[1].focus()`); await P.key("ArrowUp"); await P.back(); await sleep(60); is("leaving saves the change at once, for this fan", [(await P.sent("fans_rule")).map(({ fan, points }) => [fan, points[1]])], [[["board/nct6687d/fan6", [50, 31]]]]);

  /* each page shows its own numbers */
  await P.run(`rig.machine.fans.forEach((fan, i) => Object.assign(fan, { speed: 41 + i, curve: [[30, 30 + i], [60, 60 + i], [90, 90 + i]], sensors: [["cpu/package", "board/nct6687d/heat3", "nvidia/0/core"][i % 3]] }))`); await P.set({});
  for (const [name, i, rpm] of [["Wentylator procesora", 0, "842"], ["Obudowa 1", 2, "732"], ["Obudowa 5", 6, "648"]]) {
    const [sensor, heat] = [["Procesor", 55], ["Chipset", 58], ["Karta graficzna", 60]][i % 3];
    s = await P.open(name); is(`${name}: only its own numbers`, [s.read, s.now, s.points[0], s.numbers[2]], [[`${sensor} | ${heat}°C | według niej działa krzywa`, `Obroty teraz | ${rpm} | obrotów na minutę · ustawione ${41 + i}%`, `Według krzywej | ${heat + i}% | teraz steruje BIOS`], `teraz ${heat}°C`, [30, 30 + i], [90, 90 + i]]);
  }

  /* an old reading must not pretend to be a present one */
  await P.back(); await P.run(`window.slow = { fans_state: 60000, load_state: 60000 }`);
  s = await P.until("when answers stop coming, the numbers go away", (s) => s.card.says === "Nie udało się sprawdzić karty", 14000);
  is("nothing old is left", [s.heats, s.spots, s.tiles[0], s.tiles[2]], [["Procesor | – | brak świeżego odczytu", "Karta graficzna | – | brak świeżego odczytu"], ["Procesor według płyty –", "Płyta główna –", "Sekcja zasilania –", "Chipset –", "Gniazdo procesora –", "Gniazdo PCIe –"], "Wentylator 1 | – | nie wiadomo", "Wentylator procesora | – | nie wiadomo"]); await P.shot("f-stale");
  s = await P.open("Obudowa 1"); is("nor on a fan's page", [s.read, s.now], [["Karta graficzna | – | brak świeżego odczytu", "Obroty teraz | – | brak świeżego odczytu", "Według krzywej | – | "], ""]);
  await P.run(`window.slow = {}`); await P.set({}); await P.shows("and come back with the next answer", (s) => s.now, "teraz 60°C");
}
{ // two fans with different curves, and sensors
  const flat = [[30, 40], [60, 50], [88, 100]], [main, spot, cpu] = ["nvidia/0/core", "nvidia/0/hot", "cpu/0"], rules = () => P.sent("fans_rule");
  const P = await heat({ ...fans(works()), sensors: [{ id: main, name: "Karta graficzna", heat: 47 }, { id: spot, name: "Najgorętsze miejsce", heat: 62 }, { id: cpu, name: "Procesor", heat: 55 }], fans: [fan(0, { driven: "curve", wish: 28 }), fan(1, { driven: "curve", wish: 45, curve: flat, rest: false })] });
  let s = await P.open("Wentylator 1"); is("different curves open one by one", [s.picks, s.points, s.ears, s.why], [["Wszystkie", "*Wentylator 1", "Wentylator 2"], usual, ["*Karta graficzna", "Najgorętsze miejsce", "Procesor"], "Karta decyduje sama"]); await sleep(260); await P.shot("f-different");
  await P.click("Wentylator 2"); s = await P.see(); is("the second has its own curve and limit", [s.points, s.why, s.read[1]], [flat, "Najmniej 30%", "Obroty teraz | 1260 | obrotów na minutę · ustawione 41%"]);
  await P.drag(0, 0, 300); is("the curve stops at the lowest speed", (await rules()).at(-1), { fan: "nvidia/0/fan1", points: [[30, 30], [60, 50], [88, 100]], sensors: null });
  await P.click("Wszystkie"); s = await P.see(); is("all show the curve of the first one, no lower than each may go, and save nothing", [s.points, (await rules()).length], [[[30, 30], ...usual.slice(1)], 1]);
  ok("and says that they differ", s.differs.startsWith("Te wentylatory mają różne ustawienia."), s.differs);
  await P.click("Procesor"); await sleep(80); is("a sensor does not level different curves", (await rules()).slice(1), [{ fan: "nvidia/0/fan0", points: usual, sensors: [main, cpu] }, { fan: "nvidia/0/fan1", points: [[30, 30], [60, 50], [88, 100]], sensors: [main, cpu] }]);
  await P.shows("the highest one counts", (s) => [s.ears, s.read[0]], [["*Karta graficzna", "Najgorętsze miejsce", "*Procesor"], "Procesor | 55°C | najwyższa z wybranych"]);
  await P.click("Karta graficzna"); await sleep(80); await P.click("Procesor"); await sleep(80); s = await P.see(); is("the last sensor cannot be deselected", [s.ears, (await rules()).length, s.read[0]], [["Karta graficzna", "Najgorętsze miejsce", "*Procesor"], 5, "Procesor | 55°C | według niej działa krzywa"]);
  await P.drag(4, 0, 10); const rule = (await rules()).at(-1); is("moving a point saves all at once", [rule.fan, rule.sensors, rule.points.length], [null, null, 6]);
  await P.shows("now they are the same and nothing warns", (s) => s.differs, "");
  await P.click("Wentylator 2"); is("the second now has the same curve", (await P.see()).points, rule.points);
  await P.click("Przywróć zwykłą"); await sleep(80); is("the usual curve only for the selected one", [(await rules()).at(-1), await P.run(`return JSON.stringify(rig.fans[0].curve) !== JSON.stringify(rig.fans[1].curve)`)], [{ fan: "nvidia/0/fan1", points: null, sensors: null }, true]);

  /* late answers */
  await P.click("Wentylator 1"); const before = (await P.see()).points;
  await P.run(`window.slow = { fans_rule: 700 }`); await P.drag(1, 0, -20); const mine = (await P.see()).points; await P.click("Najgorętsze miejsce"); await sleep(100); s = await P.see();
  ok("the change is visible before the answer", !same(mine, before) && same(s.points, mine) && s.ears[1][0] === "*", s);
  await P.run(`slow.fans_rule = 0`); await P.drag(1, 0, -20); const last = (await P.see()).points; await sleep(900); s = await P.see(); is("a slow save does not undo a later one", [s.points, s.ears[1]], [last, "*Najgorętsze miejsce"]);
  await P.run(`window.slow = { fans_state: 500 }; fire("close"); fire("open", "center")`); await sleep(60); await P.drag(1, 0, 15); const newest = (await P.see()).points; await sleep(600); is("an old refresh does not undo the curve", (await P.see()).points, newest);
  await P.run(`window.slow = {}`); let held; await P.drag(1, 0, 25, async () => { held = (await P.see()).points; await sleep(2300); is("refreshing while dragging does not move the curve", (await P.see()).points, held); }); is("and there is one save", (await rules()).at(-1).points, held);
  await P.run(`document.querySelectorAll(".points g")[0].focus()`); await P.key("ArrowUp"); await P.click("Wentylator 2"); await sleep(80); is("changing the fan saves the previous one", [(await rules()).at(-1).fan, (await rules()).at(-1).points[0]], ["nvidia/0/fan0", [30, held[0][1] + 1]]); // one above where the mouse left it, which can differ by 1%
  await P.run(`window.failing = true`); const kept = (await P.see()).points; await P.drag(1, 0, -30); await P.shows("a failed save goes back and says so", (s) => [s.points, s.numbers, s.note], [kept, kept, "Nie udało się zapisać ustawień"]);
}
{ // motherboard and processor
  const P = await heat(), board = ({ board }) => [board.on, board.locked, board.says, board.buttons];
  const turn = (more, rest = {}) => P.set({ ...rest, machine: machine(more) });
  const OFF = "Temperatury, obroty i sterowanie gniazdami płyty", CALM = ["Pompka", "Obudowa 2", "Obudowa 3", "Obudowa 4", "Obudowa 6"];
  let s = await P.see(); is("off but can be turned on, with a warning about games", [...board(s), s.games, s.spots, s.heats[0]], [false, false, `${OFF}. Przy włączeniu Windows zapyta o zgodę administratora`, [], true, [], "Procesor | – | odczyt jest wyłączony"]); await P.shot("f-board-off");
  await P.run(`window.slow = { fans_machine: 1200 }`); await P.flip("board"); await P.shows("waits for permission, and the card waits with it", (s) => [...board(s), s.card.locked, s.card.on], [true, true, "Czekam na zgodę administratora w oknie Windows…", [], true, false]);
  s = await P.shows("works and shows readings", (s) => [...board(s), s.games, s.heats[0], s.spots.length, s.spots[1]], [true, false, "Działa. Gniazdami steruje BIOS", [], false, "Procesor | 55°C | czujnik w procesorze", 6, "Płyta główna 50°C"]);
  is("a header says its revolutions, what is set and who steers", s.tiles.slice(2, 5), ["Wentylator procesora | 842 obr./min | 35% · BIOS", "Obudowa 1 | 732 obr./min | 35% · BIOS", "Obudowa 5 | 648 obr./min | 35% · BIOS"]);
  is("without a speed signal the header stays, after the others", [s.silent, s.tiles[5], s.buttons], [CALM, "Pompka | bez sygnału | 40% · BIOS", 10]);
  is("nothing sticks out", s.wide, []); await P.shot("f-board-works");
  is("the card stays off, and the helper cannot be removed now", [s.card.on, s.card.buttons, (await P.sent("fans_machine")), (await P.sent("fans_switch")).length], [false, [], [{ on: true }], 0]);
  await P.flip("board"); await P.shows("turning off", (s) => s.board.says, "Zamykam odczyt…"); await P.shows("off, the helper stays", (s) => [s.board.on, s.board.says, s.spots, s.tiles.length, s.card.buttons], [false, OFF, [], 2, ["Usuń pomocnika"]]);
  await P.run(`window.refuse = "Bez zgody administratora Dockyard nie może tego zrobić."; slow.fans_machine = 300`); await P.flip("board"); await P.shows("a refusal turns the switch back", (s) => [s.board.on, s.board.locked, s.note], [false, false, "Bez zgody administratora Dockyard nie może tego zrobić."]); await P.run(`window.refuse = null`);
  s = await turn({ missing: "Nie ma sterownika PawnIO." }); is("without the driver it cannot be turned on, and it is clear where to get it", [...board(s), s.heats[0]], [false, true, "Nie ma sterownika PawnIO.", ["Pobierz PawnIO"], "Procesor | – | potrzebny sterownik PawnIO"]); await P.shot("f-board-no-driver");
  await P.click("Pobierz PawnIO"); is("the button opens the driver's page", await P.sent("github_open"), [{ url: "https://pawnio.eu/" }]);
  s = await turn({ on: true, status: "off", game: "Battlefield 6" }); is("a game", [...board(s), s.spots, s.heats[0]], [true, false, "Odłączone na czas gry: Battlefield 6. Gniazdami steruje BIOS", [], [], "Procesor | – | odłączony na czas gry"]); await P.shot("f-board-game");
  const stuck = "Gniazda płyty nie chcą wrócić do BIOS-u. Dockyard próbuje dalej.";
  s = await turn({ on: true, status: "off", game: "Battlefield 6", trouble: stuck }); is("a game, and the headers did not go back", s.board.says, stuck);
  s = await turn({ on: false, status: "off", trouble: stuck }); is("off, and the headers did not go back", s.board.says, stuck);
  s = await turn({ on: true, status: "works", trouble: "Inny program właśnie czyta z płyty głównej." }); is("trouble", [s.board.locked, s.board.says, s.heats[0]], [false, "Inny program właśnie czyta z płyty głównej.", "Procesor | – | odczyt nie działa"]);
  s = await turn({ on: true, status: "starting" }); is("starting", [s.board.says, s.heats[0]], ["Uruchamiam odczyt…", "Procesor | – | uruchamiam odczyt…"]);
  s = await turn({ on: true, status: "trouble", missing: "Nie ma sterownika PawnIO.", trouble: "Nie ma sterownika PawnIO." }); is("the driver is gone: turning off always works", [s.board.locked, s.board.buttons], [false, ["Pobierz PawnIO"]]);
  s = await turn({ on: true, status: "trouble" }, { outdated: true, installed: true }); is("older version with the motherboard alone", [s.board.says, s.board.buttons, s.card.buttons], ["Pomocnik jest ze starszej wersji Dockyarda", ["Odśwież"], []]);
  s = await turn({ on: true, status: "works", ...seen }, { ...works(), on: false, status: "off", trouble: "Karta nie chce wrócić do własnego sterowania." }); is("trouble with the card shows after turning it off too", s.card.says, "Karta nie chce wrócić do własnego sterowania."); await P.set({ trouble: null });
  s = await turn({ on: true, status: "trouble" }, { ...works(), outdated: true, support: "Ta karta nie pozwala programom sterować wentylatorem." }); is("an outdated helper and a card that cannot be controlled", [s.board.buttons, s.card.buttons], [["Odśwież"], []]); await P.set({ support: null });
  await turn({ on: true, status: "works", ...seen, fans: seen.fans.map((fan) => ({ ...fan, rpm: null, speed: null })) }); s = await P.see(); is("a momentary missing reading is not a missing signal", [s.tiles.length, s.tiles[2], s.silent], [10, "Wentylator procesora | – | BIOS", []]);
  await turn({ on: true, status: "works", ...seen, fans: seen.fans.map((fan) => ({ ...fan, can: false })) }); s = await P.see(); is("headers that cannot be controlled are skipped when they have no speed, and are not buttons", [s.tiles.slice(2), s.buttons], [["Wentylator procesora | 842 obr./min | 35% · tylko odczyt", "Obudowa 1 | 732 obr./min | 35% · tylko odczyt", "Obudowa 5 | 648 obr./min | 35% · tylko odczyt"], 2]);
  s = await turn({ on: true, status: "works", ...seen, sensors: [{ id: "cpu/package", name: "Procesor", heat: null }], fans: [] }, { ...works(), outdated: false }); is("the processor alone without a reading, the card works beside it", [s.heats[0], s.spots, s.card.says], ["Procesor | – | nie podaje temperatury", [], "Działa według krzywej"]);
  await turn({ on: true, status: "works", ...seen }); await turn({ on: true, status: "works", ...seen, fans: seen.fans.map((fan) => (fan.name === "Obudowa 1" ? { ...fan, rpm: 0 } : fan)) }); s = await P.see(); is("a fan that lost its signal stays where it was and says so", [s.tiles[3], s.silent], ["Obudowa 1 | sygnał zniknął | 35% · BIOS", CALM]);
  s = await P.open("Obudowa 1"); is("and its page tells to look at it", [s.read[1], s.hint], ["Obroty teraz | 35% | ustawione, a sygnał obrotów zniknął", "Płyta przestała dostawać stąd sygnał obrotów. Sprawdź, czy wentylator się kręci. Jeśli jest tu pompka, zaznacz „To pompka”."]);
}
{ // the processor without our reading: another program may know it
  const P = await heat(undefined, { more: { load_state: { cpu: 9, cpu_heat: 51, memory: { used: 1, total: 2 }, disks: [], gpu: { name: "NVIDIA GeForce RTX 5070", heat: 60, fan: 0 } } } });
  await P.shows("the temperature of the processor names its source", (s) => s.heats[0], "Procesor | 51°C | według MSI Afterburnera");
}
{ // one fan and a pump, light theme
  const P = await heat({ ...fans(works()), fans: [fan(0, { name: "Wentylator", driven: "curve", wish: 60, pump: true, min: 60 })] }, { scheme: "light" });
  is("a single fan of the card is named so", (await P.see()).tiles, ["Wentylator karty | 1200 obr./min | 41% · Dockyard"]);
  let s = await P.open("Wentylator karty"); is("one fan: no choice, the pump does not go lower", [s.title, s.picks, s.why, s.points[0]], ["Wentylator karty", [], "Najmniej 60%", [30, 60]]);
  await P.drag(0, 0, 200); is("saved with the fan's name", [(await P.sent("fans_rule")).at(-1).fan, (await P.sent("fans_rule")).at(-1).points[0]], ["nvidia/0/fan0", [30, 60]]);
  await P.set({ sensors: [...core(47), { id: "nvidia/0/hot", name: "Najgorętsze miejsce", heat: 62 }], ...works() }); await P.run(`document.querySelector("#page").scrollTop = 999`); await P.shot("f-l-sensors");
  s = await P.set({ installed: true, on: false, status: "off" }); is("nothing sticks out at the sides", s.wide, []); await P.back(); await P.shows("nor on the overview", (s) => s.wide, []); await sleep(260); await P.shot("f-l-off");
  await P.set({ fans: [], support: "Sterowanie działa na razie tylko z kartami NVIDIA" }); await P.shot("f-l-none");
}
{ // motherboard headers
  const P = await heat(fans({ ...works(), machine: machine({ on: true, status: "works", ...seen }) }));
  const kept = () => P.run(`return JSON.stringify(rig.fans.map((fan) => [fan.curve, fan.sensors]))`), rules = () => P.sent("fans_rule");
  const board = async () => { await P.back(); const { board } = await P.see(); return board.says; };
  let s = await P.see(); await sleep(300); await P.shot("f-both");
  is("the card and the headers, each with its tile", [s.tiles.length, s.buttons, s.silent.length, s.wide], [10, 10, 5, []]);
  const untouched = await kept(), lifted = usual.map(([heat, speed]) => [heat, Math.max(30, speed)]);

  s = await P.open("Obudowa 1");
  is("a header opened: the BIOS is in control, the curve is dimmed", [s.title, s.plug.name, s.plug.on, s.plug.says, s.dim, s.hint, s.picks], ["Obudowa 1", "Steruje BIOS", false, "Krzywa niżej zadziała po włączeniu", true, "Jeśli jest tu pompka, zaznacz „To pompka”.", []]);
  is("readings and sensors of the header", [s.read, s.ears.length, s.ears[0], s.ears.at(-1), s.points, s.foot.includes("BIOS")], [["Procesor | 55°C | według niej działa krzywa", "Obroty teraz | 732 | obrotów na minutę · ustawione 35%", "Według krzywej | 38% | teraz steruje BIOS"], 8, "*Procesor", "Karta graficzna", lifted, true]);
  await sleep(260); await P.shot("f-header-bios");
  await P.run(`window.slow = { fans_socket: 250 }; document.querySelector(".plug input").focus()`); await P.flip("plug"); await P.shows("turning on waits", (s) => [s.plug.on, s.plug.says, s.plug.locked], [true, "Przełączam…", true]);
  await P.shows("on", (s) => [s.plug.name, s.plug.on, s.plug.locked, s.dim, s.plug.says, s.read[2]], ["Steruje Dockyard", true, false, false, "Obroty idą według krzywej niżej", "Według krzywej | 39% | Dockyard pomija drobne wahania"]); is("only this header", await P.sent("fans_socket"), [{ fan: "board/nct6687d/fan2", on: true }]);
  is("the keyboard goes back to the header's switch", await P.run(`return document.activeElement === document.querySelector(".plug input")`), true);
  await P.run(`window.slow = {}`); await P.drag(1, 0, -30); const rule = (await rules()).at(-1); s = await P.see();
  is("the header's curve goes to the header", [rule.fan, rule.sensors, rule.points[1][1] > 30, s.points], ["board/nct6687d/fan2", null, true, rule.points]);
  ok("right after a change the number comes from the new curve", s.read[2].endsWith("obrotów przy 55°C") && !s.read[2].includes("| 39%"), s.read);
  await P.click("Karta graficzna"); await P.shows("a header can follow the card", (s) => s.read[0], "Karta graficzna | 60°C | najwyższa z wybranych"); is("and says so to the program", (await rules()).at(-1), { fan: "board/nct6687d/fan2", points: rule.points, sensors: ["cpu/package", "nvidia/0/core"] });
  is("the card's curve is unchanged", await kept(), untouched);
  await P.shot("f-header-works");
  await P.click("Przywróć zwykłą"); await sleep(80); is("the header's usual curve", [(await rules()).at(-1), (await P.see()).points], [{ fan: "board/nct6687d/fan2", points: null, sensors: null }, lifted]);

  await P.run(`window.spinFor = 1500`); await P.click("Rozkręć na chwilę");
  s = await P.until("spins up briefly", (s) => s.spin[0] === "Rozkręcam…"); is("the trial is not the answer of the curve", [s.spin, s.plug.says, s.read[2], await P.sent("fans_spin")], [["Rozkręcam…", "true"], "Pełne obroty przez chwilę. Posłuchaj, który to", "Według krzywej | 46% | teraz rozkręcony na próbę", [{ fan: "board/nct6687d/fan2" }]]);
  await P.click("Rozkręcam…"); is("a second time in the meantime sends nothing", (await P.sent("fans_spin")).length, 1);
  await P.shows("the button comes back after a moment", (s) => s.spin, ["Rozkręć na chwilę", "false"]);
  await P.flip("plug"); await P.shows("turning off gives it back to the BIOS", (s) => [s.plug.name, s.plug.on, s.dim], ["Steruje BIOS", false, true]); is("the command", (await P.sent("fans_socket")).at(-1), { fan: "board/nct6687d/fan2", on: false }); is("the overview agrees", await board(), "Działa. Gniazdami steruje BIOS"); await P.open("Obudowa 1");
  await P.run(`window.refuse = "Nie udało się włączyć"`); await P.flip("plug"); await P.shows("a refusal turns the header's switch back", (s) => [s.plug.on, s.note], [false, "Nie udało się włączyć"]); await P.run(`window.refuse = null`);

  const silent = "Płyta nie dostaje stąd sygnału obrotów. Wentylator może tu być, np. na rozdzielaczu, a sterować nim i tak można.";
  s = await P.open("Obudowa 3"); is("without a speed signal", [s.hint, s.why, s.read[1], s.spin[1]], [`${silent} Jeśli jest tu pompka, zaznacz „To pompka”.`, "Najmniej 40%", "Obroty teraz | 40% | ustawione, bez sygnału obrotów", "false"]);
  s = await P.open("Pompka"); is("pump", [s.hint, s.why, s.points[0], s.pump], [`${silent} Pompka nigdy nie zejdzie poniżej 60%.`, "Najmniej 60%", [30, 60], "none"]); // named by the motherboard, so it does not need marking
  await P.drag(0, 0, 300); is("the pump does not go below 60%", [(await rules()).at(-1).fan, (await rules()).at(-1).points[0]], ["board/nct6687d/fan1", [30, 60]]);
  await P.type(0, 1, 20); await P.key("Enter"); await P.shows("nor when typed", (s) => s.numbers[0], [30, 60]); await P.shot("f-header-pump");

  /* a pump plugged into a case header */
  await P.open("Obudowa 3"); await P.click("To pompka");
  s = await P.shows("marked as a pump", (s) => [s.pump, s.hint, s.why, s.points[0][1] >= 60], ["true", `${silent} Pompka nigdy nie zejdzie poniżej 60%.`, "Najmniej 60%", true]); is("saved", await P.sent("fans_pump"), [{ fan: "board/nct6687d/fan4", on: true }]);
  await P.shot("f-header-marked-pump");
  await P.click("To pompka"); await P.shows("unmarked", (s) => s.pump, "false"); is("saved too", (await P.sent("fans_pump")).at(-1), { fan: "board/nct6687d/fan4", on: false });

  /* who is really in control */
  const socket = (more) => P.run(`Object.assign(rig.machine.fans.find(({ id }) => id === "board/nct6687d/fan3"), ${JSON.stringify(more)})`), who = (s) => [s.plug.name, s.plug.on, s.plug.says], tile = async (name) => { await P.back(); const { tiles } = await P.see(); await P.open("Obudowa 2"); return tiles.find((one) => one.startsWith(name)); };
  await P.open("Obudowa 2");
  await socket({ manual: true }); await sleep(1600); is("manual from startup is not yet another program", [(await P.see()).plug.name, await tile("Obudowa 2")], ["Steruje BIOS", "Obudowa 2 | bez sygnału | 40% · BIOS"]);
  await P.run(`rig.machine.rival = "FanControl"`); await P.shows("another program holds it", (s) => [s.plug.name, s.plug.on, s.read[2].endsWith("teraz steruje FanControl")], ["Steruje FanControl", false, true]); is("the tile agrees", await tile("Obudowa 2"), "Obudowa 2 | bez sygnału | 40% · FanControl"); await P.run(`rig.machine.rival = null`);
  await socket({ manual: null, on: true, driven: "other" }); await P.shows("another program took ours over", who, ["Steruje inny program", true, "Coś innego zmienia te obroty, więc Dockyard ustępuje"]); is("the overview says so", await board(), "Działa. Częścią gniazd steruje inny program"); await P.open("Obudowa 2");
  await P.run(`rig.machine.rival = "FanControl"`); await P.shows("a known program has a name", (s) => [s.plug.name, s.plug.says, s.read[2].endsWith("teraz steruje FanControl")], ["Steruje FanControl", "Zamknij FanControl, a Dockyard przejmie gniazdo", true]); is("on the tile too", await tile("Obudowa 2"), "Obudowa 2 | bez sygnału | 40% · FanControl"); await P.run(`rig.machine.rival = null`);
  await P.click("Rozkręć na chwilę"); await P.shows("does not spin up someone else's, and does not pretend to", (s) => s.plug.says, "Coś innego zmienia te obroty, więc Dockyard ustępuje"); await sleep(1600);
  await socket({ driven: null, spinning: false }); await P.shows("not taken over yet", (s) => [s.plug.name, s.plug.says], ["Steruje Dockyard", "Przejmuję gniazdo…"]);
  await socket({ driven: "full" }); await P.shows("full speed of a header", (s) => [s.plug.says, s.read[2].endsWith("teraz pełne obroty, dla bezpieczeństwa")], ["Teraz pełne obroty, dla bezpieczeństwa", true]);
  await socket({ manual: false, on: false, driven: null }); await P.shows("back to the BIOS", (s) => s.plug.name, "Steruje BIOS");
  await P.open("Obudowa 1"); await P.flip("plug"); await P.shows("one header", (s) => s.plug.name, "Steruje Dockyard"); is("is named", await board(), "Działa. Dockyard steruje: Obudowa 1");
  for (const name of ["Pompka", "Obudowa 6"]) { await P.open(name); await P.flip("plug"); await P.shows(`${name} too`, (s) => [s.plug.name, s.plug.locked], ["Steruje Dockyard", false]); }
  await P.shows("nothing sticks out at the header", (s) => s.wide, []); // it slides in from the side first
  is("many headers: just the number", await board(), "Działa. Dockyard steruje 3 gniazdami");
  is("the card is unchanged the whole time", await kept(), untouched);

  /* a game while dragging: a change to a header must not reach the card */
  await P.open("Obudowa 6"); await sleep(260); const before = (await rules()).length;
  await P.drag(2, 0, -20, async () => { await P.run(`Object.assign(rig.machine, { game: "Battlefield 6", fans: [], sensors: [] })`); await P.until("a game takes the header away", (s) => !s.chart); });
  s = await P.see(); is("its page says why and keeps the way back", [s.title, s.none, s.chart, s.read, (await rules()).length, await kept()], ["Obudowa 6", "Tego wentylatora teraz nie widać. Odłączone na czas gry: Battlefield 6. Gniazdami steruje BIOS", false, [], before, untouched]);
  await P.shot("f-header-game"); await P.back(); s = await P.see(); is("on the overview only the card stays", [s.tiles.length, s.board.says], [2, "Odłączone na czas gry: Battlefield 6. Gniazdami steruje BIOS"]);
  await P.set({ machine: machine() }); s = await P.open("Wentylator 1"); is("without the motherboard: only the card", [s.plug.name, s.spin[1], s.picks, s.foot.includes("karta wraca"), s.steps], ["Steruje Dockyard", "false", ["*Wszystkie", "Wentylator 1", "Wentylator 2"], true, []]);
  await P.back(); s = await P.set({ machine: machine({ on: true, status: "works", ...seen }), fans: [], sensors: [], support: "Sterowanie działa na razie tylko z kartami NVIDIA" });
  is("without the card only the motherboard stays", [s.buttons, s.none, s.card.says], [8, "", "Sterowanie działa na razie tylko z kartami NVIDIA"]); await P.shot("f-header-no-card");
  s = await P.open("Wentylator procesora"); is("and its header opens", [s.chart, s.ears.length], [true, 7]);
}
{ // a motherboard header in the light theme
  const P = await heat(fans({ machine: machine({ on: true, status: "works", ...seen }) }), { scheme: "light" });
  await P.open("Pompka"); await P.shows("light theme: nothing sticks out", (s) => s.wide, []); await sleep(260); await P.shot("f-l-header"); await P.back(); await sleep(260); await P.shot("f-l-both");
}
console.log(logs.flat().filter((l) => !l.includes("favicon"))); end();
