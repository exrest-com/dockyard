// The Fans section: turning control on, states, curves of several fans, sensors and late answers. Screenshots are f-*.png.
process.env.PREVIEW_LIMIT ??= 110; // most of it is waiting for the page to settle; it has to be set before the next lines
const { sleep, end } = await import("./preview.mjs");
const { centre, fan, fans, machine, seen, usual } = await import("./computer.mjs");
const ok = (name, good, extra = "") => console.log(good ? "ok  " : "BAD ", name, good ? "" : JSON.stringify(extra));
const is = (name, got, want) => ok(name, JSON.stringify(got) === JSON.stringify(want), got);
const logs = [];

/** Opens the section and adds shortcuts: what is visible, setting the state at once, clicking by label and the commands sent. */
async function heat(rig, options) {
  const P = await centre(rig, options);
  logs.push(P.log);
  await P.run(`document.querySelectorAll(".section")[3].click(); await new Promise((r) => setTimeout(r, 300))`);
  const see = () => P.run(`await new Promise((r) => requestIdleCallback(r, { timeout: 2000 })); const $ = (s) => document.querySelector(s), shown = (n) => n && n.offsetHeight > 0, card = $(".controls .card"), input = card.querySelector("input");
    return { on: input.checked, locked: input.disabled, says: card.querySelector("small").textContent, buttons: [...card.querySelectorAll("button")].filter(shown).map((n) => n.textContent), note: $("#note").textContent,
      picks: [...document.querySelectorAll(".picks button")].filter(shown).map((n) => (n.ariaPressed === "true" ? "*" : "") + n.textContent), ears: shown($(".heard")) ? [...document.querySelectorAll(".heard button")].map((n) => (n.ariaPressed === "true" ? "*" : "") + n.textContent) : [],
      chart: shown($(".curve")), none: shown($(".none")) ? $(".none").textContent : "", why: $(".why").textContent, read: [...document.querySelectorAll(".reading")].filter(shown).map((n) => [...n.children].map((c) => c.textContent).join(" | ")),
      points: [...document.querySelectorAll(".points text")].map((n) => n.textContent.match(/\\d+/g).map(Number)), wide: [...document.querySelectorAll("#page, #page :is(.card, .reading, .title, .picks, .pick, .chips, .heard, .none) , #page :is(.card, .reading) :is(b, small, span)")].filter((n) => n.scrollWidth > n.clientWidth + 1 && n.clientWidth).map((n) => n.className + n.textContent) }`);
  const set = async (more) => { await P.run(`Object.assign(rig, ${JSON.stringify(more)}); fire("close"); fire("open", "center")`); await sleep(120); return see(); };
  const click = (text) => P.run(`[...document.querySelectorAll("#page button")].find((n) => n.offsetHeight && n.textContent === ${JSON.stringify(text)}).click()`);
  const flip = () => P.run(`document.querySelector(".controls input").click()`);
  const sent = (name) => P.run(`return calls.filter(([n]) => n === "${name}").map(([, a]) => a)`);
  const mouse = (type, x, y) => P.send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1 });
  const at = (i) => P.run(`const r = document.querySelectorAll(".points g")[${i}].querySelector("circle").getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]`);
  const drag = async (i, dx, dy, hold) => { const [x, y] = await at(i); await mouse("mousePressed", x, y); await mouse("mouseMoved", x + dx, y + dy); await hold?.(); await mouse("mouseReleased", x + dx, y + dy); await sleep(80); };
  return { ...P, see, set, click, flip, sent, drag };
}
const works = (...more) => ({ on: true, status: "works", installed: true, trouble: null, outdated: false, support: null, fans: [0, 1].map((n) => fan(n, { driven: "curve", wish: 45, ...(more[n] ?? more[0]) })) });
const ASK = "Karta steruje sobą sama. Przy włączeniu Windows zapyta o zgodę administratora";

{ // turning on, refusal and removal
  const P = await heat();
  let s = await P.see();
  is("off at first and mentions permission", [s.on, s.locked, s.says, s.buttons], [false, false, ASK, []]);
  is("same curves: all selected", s.picks, ["*Wszystkie", "Wentylator 1", "Wentylator 2"]);
  await P.run(`window.slow = { fans_switch: 2600 }; `); await P.flip(); await sleep(150); s = await P.see();
  is("waits for permission", [s.on, s.locked, s.says], [true, true, "Czekam na zgodę administratora w oknie Windows…"]); await P.shot("f-waiting");
  await P.drag(3, 0, -30); is("the curve can be changed while waiting too", (await P.sent("fans_rule")).length, 1);
  await sleep(1900); s = await P.see(); is("refreshing does not turn the switch back", [s.on, s.locked, (await P.sent("fans_state")).length > 1], [true, true, true]);
  await sleep(700); s = await P.see(); is("works", [s.on, s.locked, s.says, s.buttons], [true, false, "Działa według krzywej", []]);
  ok("the new curve stays after turning on", s.points[3][1] > 70, s.points);
  await P.shot("f-works");
  await P.run(`slow.fans_switch = 1200; document.querySelector(".controls input").focus()`); await P.flip(); await sleep(80); s = await P.see(); is("turning off", [s.on, s.locked, s.says], [false, true, "Oddaję wentylatory karcie…"]);
  await sleep(1600); s = await P.see(); is("off, the helper stays", [s.on, s.says, s.buttons], [false, "Karta steruje sobą sama", ["Usuń pomocnika"]]); await P.shot("f-off");
  is("the keyboard goes back to the switch", await P.run(`return document.activeElement === document.querySelector(".controls input")`), true);
  await P.run(`window.refuse = "Bez zgody administratora nie da się tego zrobić"; slow.fans_switch = 300`); await P.flip(); await sleep(700); s = await P.see();
  is("a refusal turns the switch back and says why", [s.on, s.locked, s.note], [false, false, "Bez zgody administratora nie da się tego zrobić"]); await P.shot("f-refused");
  await P.run(`window.refuse = null; slow.fans_remove = 1200`); await P.run(`const button = [...document.querySelectorAll("#page button")].find((n) => n.offsetHeight && n.textContent === "Usuń pomocnika"); button.click(); button.click()`);
  s = await P.see(); is("asks before removing", [s.buttons, s.says], [["Na pewno?"], "Kliknij jeszcze raz, żeby usunąć pomocnika"]); is("a double-click does not remove", (await P.sent("fans_remove")).length, 0);
  await sleep(750); await P.click("Na pewno?"); await sleep(80); s = await P.see(); is("removes after the second click", [(await P.sent("fans_remove")).length, s.locked, s.says], [1, true, "Usuwam pomocnika. Windows zapyta o zgodę administratora…"]);
  await sleep(1600); s = await P.see(); is("removed", [s.on, s.says, s.buttons], [false, ASK, []]);

  s = await P.set({ installed: true }); await P.click("Usuń pomocnika"); await P.run(`document.querySelector(".controls .quiet:not([hidden])").dispatchEvent(new PointerEvent("pointerleave"))`); is("moving the mouse away takes the question back", (await P.see()).buttons, ["Usuń pomocnika"]);

  /* states */
  s = await P.set({ ...works(), status: "starting" }); is("starting", [s.says, s.locked], ["Uruchamiam sterowanie…", false]);
  s = await P.set(works()); is("the curve value comes from Rust", s.read[2], "Według krzywej | 45% | obrotów przy 60°C");
  s = await P.set(works({ driven: "auto", wish: 20, speed: 0, rpm: 0 })); is("the card decides", [s.says, s.read[1], s.read[2]], ["Działa. Jest chłodno, więc karta decyduje sama", "Wentylatory karty | Stoją | 0 obrotów na minutę", "Według krzywej | 20% | karta decyduje sama"]);
  s = await P.set(works({}, { driven: "full" })); is("full speed", [s.says, s.read[2]], ["Pełne obroty: jest za gorąco albo zniknął odczyt", "Według krzywej | 45% | teraz pełne obroty, dla bezpieczeństwa"]);
  s = await P.set(works({ driven: "other", wish: null })); is("another program", [s.on, s.says, s.read[2]], [true, "Steruje inny program, więc Dockyard się nie wtrąca", "Według krzywej | 46% | teraz steruje inny program"]);
  s = await P.set({ ...works({ driven: null }), status: "trouble", trouble: "Sterownik karty nie odpowiada. Dockyard spróbuje jeszcze raz za chwilę" }); is("trouble", [s.on, s.locked, s.says, s.wide], [true, false, "Sterownik karty nie odpowiada. Dockyard spróbuje jeszcze raz za chwilę", []]); await P.shot("f-trouble");
  s = await P.set({ ...works(), outdated: true, status: "trouble" }); is("older version", [s.says, s.buttons], ["Pomocnik jest ze starszej wersji Dockyarda", ["Odśwież"]]); await P.shot("f-outdated");
  await P.run(`slow.fans_switch = 1200`); await P.click("Odśwież"); await sleep(80); s = await P.see(); is("refreshing asks for permission", [s.on, s.locked, s.says, (await P.sent("fans_switch")).at(-1)], [true, true, "Czekam na zgodę administratora w oknie Windows…", { on: true }]); await sleep(1600); is("refreshed", (await P.see()).says, "Działa według krzywej");
  s = await P.set({ ...works({ rpm: null, speed: null }), sensors: [{ id: "nvidia/0/core", name: "Karta graficzna", heat: null }] }); is("no readings", s.read, ["Karta graficzna | – | nie podaje temperatury", "Wentylatory karty | – | nie podaje obrotów", "Według krzywej | 45% | "]);
  s = await P.set({ ...fans(), sensors: [{ id: "nvidia/0/core", name: "Karta graficzna", heat: null }] }); is("off: Windows knows the temperature", s.read[0], "Karta graficzna | 60°C | NVIDIA GeForce RTX 5070");
  s = await P.set({ ...fans(), support: "Ta karta nie pozwala programom zmieniać obrotów" }); is("a card without control", [s.locked, s.says, s.chart], [true, "Ta karta nie pozwala programom zmieniać obrotów", true]);
  s = await P.set({ fans: [], sensors: [], support: "Sterowanie działa na razie tylko z kartami NVIDIA" }); is("no fans, with a reason", [s.locked, s.says, s.chart, s.picks, s.none, s.read], [true, "Tą kartą nie da się sterować", false, [], "Sterowanie działa na razie tylko z kartami NVIDIA", ["Karta graficzna | 60°C | NVIDIA GeForce RTX 5070", "Wentylator karty | Stoi | 0 obrotów na minutę"]]); await P.shot("f-none");
  s = await P.set({ support: null }); is("no fans and no reason", s.none, "Nie znaleziono wentylatora, którym można sterować");
}
{ // two fans with different curves, and sensors
  const flat = [[30, 40], [60, 50], [88, 100]], core = "nvidia/0/core", spot = "nvidia/0/hot", cpu = "cpu/0";
  const P = await heat({ ...fans(works()), sensors: [{ id: core, name: "Karta graficzna", heat: 47 }, { id: spot, name: "Najgorętsze miejsce", heat: 62 }, { id: cpu, name: "Procesor", heat: 55 }], fans: [fan(0, { driven: "curve", wish: 28 }), fan(1, { driven: "curve", wish: 45, curve: flat, rest: false })] });
  let s = await P.see(); is("different curves: the first one selected", [s.picks, s.points, s.ears, s.why], [["Wszystkie", "*Wentylator 1", "Wentylator 2"], usual, ["*Karta graficzna", "Najgorętsze miejsce", "Procesor"], "Karta decyduje sama"]); await P.shot("f-different");
  await P.click("Wentylator 2"); s = await P.see(); is("the second has its own curve and limit", [s.points, s.why, s.read[1]], [flat, "Najmniej 30%", "Wentylator 2 karty | 1260 | obrotów na minutę · 41%"]);
  await P.drag(0, 0, 300); is("the curve stops at the lowest speed", (await P.sent("fans_rule")).at(-1), { fan: "nvidia/0/fan1", points: [[30, 30], [60, 50], [88, 100]], sensors: null });
  await P.click("Wszystkie"); s = await P.see(); is("all show the curve of the first one, no lower than each may go, and save nothing", [s.points, (await P.sent("fans_rule")).length], [[[30, 30], ...usual.slice(1)], 1]);
  await P.click("Procesor"); await sleep(80); is("a sensor does not level different curves", (await P.sent("fans_rule")).slice(1), [{ fan: "nvidia/0/fan0", points: usual, sensors: [core, cpu] }, { fan: "nvidia/0/fan1", points: [[30, 30], [60, 50], [88, 100]], sensors: [core, cpu] }]);
  s = await P.see(); is("the highest one counts", [s.ears, s.read[0]], [["*Karta graficzna", "Najgorętsze miejsce", "*Procesor"], "Procesor | 55°C | najwyższa z wybranych"]);
  await P.click("Karta graficzna"); await sleep(80); await P.click("Procesor"); await sleep(80); s = await P.see(); is("the last sensor cannot be deselected", [s.ears, (await P.sent("fans_rule")).length, s.read[0]], [["Karta graficzna", "Najgorętsze miejsce", "*Procesor"], 5, "Procesor | 55°C | według niej działa krzywa"]);
  await P.drag(4, 0, 10); const rule = (await P.sent("fans_rule")).at(-1); is("moving a point saves all at once", [rule.fan, rule.sensors, rule.points.length], [null, null, 6]);
  await P.click("Wentylator 2"); is("the second now has the same curve", (await P.see()).points, rule.points);
  await P.click("Przywróć zwykłą"); await sleep(80); is("the usual curve only for the selected one", [(await P.sent("fans_rule")).at(-1), await P.run(`return JSON.stringify(rig.fans[0].curve) !== JSON.stringify(rig.fans[1].curve)`)], [{ fan: "nvidia/0/fan1", points: null, sensors: null }, true]);

  /* late answers */
  await P.click("Wentylator 1"); const before = (await P.see()).points;
  await P.run(`window.slow = { fans_rule: 700 }`); await P.drag(1, 0, -20); const mine = (await P.see()).points; await P.click("Najgorętsze miejsce"); await sleep(100); s = await P.see();
  ok("the change is visible before the answer", JSON.stringify(mine) !== JSON.stringify(before) && JSON.stringify(s.points) === JSON.stringify(mine) && s.ears[1][0] === "*", s);
  await P.run(`slow.fans_rule = 0`); await P.drag(1, 0, -20); const last = (await P.see()).points; await sleep(900); s = await P.see(); is("a slow save does not undo a later one", [s.points, s.ears[1]], [last, "*Najgorętsze miejsce"]);
  await P.run(`window.slow = { fans_state: 500 }; fire("close"); fire("open", "center")`); await sleep(60); await P.drag(1, 0, 15); const newest = (await P.see()).points; await sleep(600); is("an old refresh does not undo the curve", (await P.see()).points, newest);
  await P.run(`window.slow = {}`); let held; await P.drag(1, 0, 25, async () => { held = (await P.see()).points; await sleep(2300); is("refreshing while dragging does not move the curve", (await P.see()).points, held); }); is("and there is one save", (await P.sent("fans_rule")).at(-1).points, held);
  await P.run(`document.querySelectorAll(".points g")[0].focus()`); await P.send("Input.dispatchKeyEvent", { type: "keyDown", key: "ArrowUp", code: "ArrowUp" }); await P.click("Wentylator 2"); await sleep(80); is("changing the fan saves the previous one", [(await P.sent("fans_rule")).at(-1).fan, (await P.sent("fans_rule")).at(-1).points[0]], ["nvidia/0/fan0", [30, held[0][1] + 1]]); // one above where the mouse left it, which can differ by 1%
  await P.run(`window.failing = true`); const kept = (await P.see()).points; await P.drag(1, 0, -30); s = await P.see(); is("a failed save goes back and says so", [s.points, s.note], [kept, "Nie udało się zapisać ustawień"]);
}
{ // motherboard and processor
  const P = await heat();
  const look = () => P.run(`const $ = (s) => document.querySelector(s), shown = (n) => n && n.offsetHeight > 0, card = document.querySelectorAll(".controls .card")[1], input = card.querySelector("input"), about = [...document.querySelectorAll("#page .about")].filter(shown).map((n) => n.textContent);
    return { on: input.checked, locked: input.disabled, says: card.querySelector("small").textContent, buttons: [...card.querySelectorAll("button")].filter(shown).map((n) => n.textContent), warns: about.some((t) => t.includes("Battlefield 6")), idle: about.find((t) => t.includes("puste gniazda")) ?? "",
      spots: shown($(".spots")) ? [...document.querySelectorAll(".spot")].map((n) => [...n.children].map((c) => c.textContent).filter(Boolean).join(" ")) : [], wide: [...document.querySelectorAll("#page :is(.spot span, .card small)")].filter((n) => n.scrollWidth > n.clientWidth + 1).map((n) => n.textContent) }`);
  const turn = async (more, rest = {}) => { await P.set({ ...rest, machine: machine(more) }); return look(); };
  const flip = () => P.run(`document.querySelectorAll(".controls input")[1].click()`);
  let s = await look(); is("off but can be turned on, with a warning about games", [s.on, s.locked, s.says, s.buttons, s.warns, s.spots], [false, false, "Temperatury, obroty i sterowanie gniazdami płyty. Przy włączeniu Windows zapyta o zgodę administratora", [], true, []]); await P.shot("f-board-off");
  await P.run(`window.slow = { fans_machine: 1200 }`); await flip(); await sleep(80); s = await look(); is("waits for permission, and the card waits with it", [s.on, s.locked, s.says, (await P.see()).locked, (await P.see()).on], [true, true, "Czekam na zgodę administratora w oknie Windows…", true, false]);
  await sleep(1600); s = await look(); is("works and shows readings", [s.on, s.locked, s.says, s.warns, s.spots.length, s.spots[0], s.spots[7], s.idle], [true, false, "Działa. Gniazdami steruje BIOS", false, 15, "Procesor 55°C", "Wentylator procesora 842 obr./min · 35%", ""]); is("without a speed signal the header stays on the list", [s.spots[8], s.spots[10]], ["Pompka bez sygnału · 40%", "Obudowa 2 bez sygnału · 40%"]);
  is("nothing sticks out", s.wide, []); await P.shot("f-board-works");
  is("the card stays off, and the helper cannot be removed now", [(await P.see()).on, (await P.see()).buttons, (await P.sent("fans_machine")), (await P.sent("fans_switch")).length], [false, [], [{ on: true }], 0]);
  await flip(); await sleep(80); is("turning off", (await look()).says, "Zamykam odczyt…"); await sleep(1600); s = await look(); is("off, the helper stays", [s.on, s.says, s.spots, (await P.see()).buttons], [false, "Temperatury, obroty i sterowanie gniazdami płyty", [], ["Usuń pomocnika"]]);
  await P.run(`window.refuse = "Bez zgody administratora Dockyard nie może tego zrobić."; slow.fans_machine = 300`); await flip(); await sleep(900); is("a refusal turns the switch back", [(await look()).on, (await P.see()).note], [false, "Bez zgody administratora Dockyard nie może tego zrobić."]); await P.run(`window.refuse = null`);
  s = await turn({ missing: "Nie ma sterownika PawnIO." }); is("without the driver it cannot be turned on, and it is clear where to get it", [s.locked, s.says, s.buttons], [true, "Nie ma sterownika PawnIO.", ["Pobierz PawnIO"]]); await P.shot("f-board-no-driver");
  await P.click("Pobierz PawnIO"); is("the button opens the driver's page", await P.sent("github_open"), [{ url: "https://pawnio.eu/" }]);
  s = await turn({ on: true, status: "off", game: "Battlefield 6" }); is("a game", [s.on, s.locked, s.says, s.spots], [true, false, "Odłączone na czas gry: Battlefield 6. Gniazdami steruje BIOS", []]); await P.shot("f-board-game");
  const stuck = "Gniazda płyty nie chcą wrócić do BIOS-u. Dockyard próbuje dalej.";
  s = await turn({ on: true, status: "off", game: "Battlefield 6", trouble: stuck }); is("a game, and the headers did not go back", s.says, stuck);
  s = await turn({ on: false, status: "off", trouble: stuck }); is("off, and the headers did not go back", s.says, stuck);
  s = await turn({ on: true, status: "works", trouble: "Inny program właśnie czyta z płyty głównej." }); is("trouble", [s.locked, s.says], [false, "Inny program właśnie czyta z płyty głównej."]);
  s = await turn({ on: true, status: "trouble", missing: "Nie ma sterownika PawnIO.", trouble: "Nie ma sterownika PawnIO." }); is("the driver is gone: turning off always works", [s.locked, s.buttons], [false, ["Pobierz PawnIO"]]);
  s = await turn({ on: true, status: "trouble" }, { outdated: true, installed: true }); is("older version with the motherboard alone", [s.says, s.buttons, (await P.see()).buttons], ["Pomocnik jest ze starszej wersji Dockyarda", ["Odśwież"], []]);
  await turn({ on: true, status: "works", ...seen }, { ...works(), on: false, status: "off", trouble: "Karta nie chce wrócić do własnego sterowania." }); is("trouble with the card shows after turning it off too", (await P.see()).says, "Karta nie chce wrócić do własnego sterowania."); await P.set({ trouble: null });
  s = await turn({ on: true, status: "trouble" }, { ...works(), outdated: true, support: "Ta karta nie pozwala programom sterować wentylatorem." }); is("an outdated helper and a card that cannot be controlled", [s.buttons, (await P.see()).buttons], [["Odśwież"], []]); await P.set({ support: null });
  s = await turn({ on: true, status: "works", ...seen, fans: seen.fans.map((fan) => ({ ...fan, rpm: null, speed: null })) }); is("a momentary missing reading is not a missing signal", [s.spots.length, s.spots[7], s.idle], [15, "Wentylator procesora –", ""]);
  s = await turn({ on: true, status: "works", ...seen, fans: seen.fans.map((fan) => ({ ...fan, can: false })) }); is("headers that cannot be controlled are skipped when they have no speed", [s.spots.length, (await P.see()).picks], [10, ["*Wszystkie", "Wentylator 1", "Wentylator 2"]]);
  s = await turn({ on: true, status: "works", ...seen, sensors: [{ id: "cpu/package", name: "Procesor", heat: null }], fans: [] }, { ...works(), outdated: false }); is("the processor alone without a reading, the card works beside it", [s.spots, s.idle, (await P.see()).says], [["Procesor –"], "", "Działa według krzywej"]);
}
{ // one fan and a pump, light theme
  const P = await heat({ ...fans(works()), fans: [fan(0, { driven: "curve", wish: 60, pump: true, min: 60 })] }, { scheme: "light" });
  let s = await P.see(); is("one fan: no choice, the pump does not go lower", [s.picks, s.why, s.points[0]], [[], "Najmniej 60%", [30, 60]]);
  await P.drag(0, 0, 200); is("saved with the fan's name", [(await P.sent("fans_rule")).at(-1).fan, (await P.sent("fans_rule")).at(-1).points[0]], ["nvidia/0/fan0", [30, 60]]);
  await P.set({ sensors: [{ id: "nvidia/0/core", name: "Karta graficzna", heat: 47 }, { id: "nvidia/0/hot", name: "Najgorętsze miejsce", heat: 62 }], ...works() }); await P.run(`document.querySelector("#page").scrollTop = 999`); await P.shot("f-l-sensors");
  s = await P.set({ installed: true, on: false, status: "off" }); is("nothing sticks out at the sides", s.wide, []); await P.shot("f-l-off");
  await P.set({ fans: [], support: "Sterowanie działa na razie tylko z kartami NVIDIA" }); await P.shot("f-l-none");
}
{ // motherboard headers
  const on = () => fans({ ...works(), machine: machine({ on: true, status: "works", ...seen }) });
  const P = await heat(on(), { height: 1180 });
  const plug = () => P.run(`const $ = (s) => document.querySelector(s), shown = (n) => n && n.offsetHeight > 0, box = $(".plug"), [pump, spin] = box.querySelectorAll("button");
    return { shown: shown(box), name: box.querySelector("b").textContent, on: box.querySelector("input").checked, says: box.querySelector("small").textContent, spin: [spin.textContent, spin.ariaDisabled], pump: shown(pump) ? pump.ariaPressed : "none", hint: shown($(".plug + .about")) ? $(".plug + .about").textContent : "", dim: $(".curve").classList.contains("idle"), board: document.querySelectorAll(".controls .card small")[1].textContent, foot: [...document.querySelectorAll("#page .about")].filter(shown).at(-1).textContent,
      groups: [...document.querySelectorAll(".pick")].filter(shown).map((n) => [n.querySelector("small").textContent, n.querySelectorAll("button").length]) }`);
  const toggle = () => P.run(`document.querySelector(".plug input").click()`);
  const card = () => P.run(`return JSON.stringify(rig.fans.map((fan) => [fan.curve, fan.sensors]))`);
  let s = await P.see(), p = await plug();
  is("two groups to choose from, the card selected", [p.groups, s.picks.length, s.picks[0], p.shown, p.dim], [[["Karta graficzna", 3], ["Płyta główna", 8]], 11, "*Wszystkie", false, false]);
  is("nothing sticks out with the choice", s.wide, []);
  const untouched = await card(), lifted = usual.map(([heat, speed]) => [heat, Math.max(30, speed)]);

  await P.click("Obudowa 1"); s = await P.see(); p = await plug();
  is("header selected: the BIOS is in control, the curve is dimmed", [p.shown, p.name, p.on, p.says, p.dim, p.hint, s.picks.filter((n) => n[0] === "*")], [true, "Steruje BIOS", false, "Krzywa niżej zadziała po włączeniu", true, "Jeśli jest tu pompka, zaznacz „To pompka”.", ["*Obudowa 1"]]);
  is("readings and sensors of the header", [s.read, s.ears.length, s.ears[0], s.ears.at(-1), s.points, p.foot.includes("BIOS")], [["Procesor | 55°C | według niej działa krzywa", "Obudowa 1 | 732 | obrotów na minutę · 35%", "Według krzywej | 38% | teraz steruje BIOS"], 8, "*Procesor", "Karta graficzna", lifted, true]);
  await P.shot("f-header-bios");
  await P.run(`window.slow = { fans_socket: 250 }; document.querySelector(".plug input").focus()`); await toggle(); await sleep(60); p = await plug(); is("turning on waits", [p.on, p.says, await P.run(`return document.querySelector(".plug input").disabled`)], [true, "Przełączam…", true]);
  await sleep(300); p = await plug(); s = await P.see(); is("on", [p.name, p.on, p.dim, p.says, p.board, s.read[2], await P.sent("fans_socket")], ["Steruje Dockyard", true, false, "Obroty idą według krzywej niżej", "Działa. Dockyard steruje: Obudowa 1", "Według krzywej | 39% | obrotów przy 55°C", [{ fan: "board/nct6687d/fan2", on: true }]]);
  is("the keyboard goes back to the header's switch", await P.run(`return document.activeElement === document.querySelector(".plug input")`), true);
  await P.run(`window.slow = {}`); await P.drag(1, 0, -30); const rule = (await P.sent("fans_rule")).at(-1); s = await P.see();
  is("the header's curve goes to the header", [rule.fan, rule.sensors, rule.points[1][1] > 30, s.points], ["board/nct6687d/fan2", null, true, rule.points]);
  await P.click("Karta graficzna"); await sleep(80); s = await P.see(); is("a header can follow the card", [(await P.sent("fans_rule")).at(-1), s.read[0]], [{ fan: "board/nct6687d/fan2", points: rule.points, sensors: ["cpu/package", "nvidia/0/core"] }, "Karta graficzna | 60°C | najwyższa z wybranych"]);
  is("the card's curve is unchanged", await card(), untouched);
  await P.shot("f-header-works");
  await P.click("Przywróć zwykłą"); await sleep(80); is("the header's usual curve", [(await P.sent("fans_rule")).at(-1), (await P.see()).points], [{ fan: "board/nct6687d/fan2", points: null, sensors: null }, lifted]);

  await P.run(`window.spinFor = 900`); await P.click("Rozkręć na chwilę"); await sleep(80); p = await plug(); s = await P.see();
  is("spins up briefly", [p.spin, p.says, s.read[2], await P.sent("fans_spin")], [["Rozkręcam…", "true"], "Pełne obroty przez chwilę. Posłuchaj, który to", "Według krzywej | 39% | teraz rozkręcony na próbę", [{ fan: "board/nct6687d/fan2" }]]);
  await P.click("Rozkręcam…"); is("a second time in the meantime sends nothing", (await P.sent("fans_spin")).length, 1);
  await sleep(3800); is("the button comes back after a moment", (await plug()).spin, ["Rozkręć na chwilę", "false"]);
  await toggle(); await sleep(80); p = await plug(); is("turning off gives it back to the BIOS", [p.name, p.on, p.dim, p.board, (await P.sent("fans_socket")).at(-1)], ["Steruje BIOS", false, true, "Działa. Gniazdami steruje BIOS", { fan: "board/nct6687d/fan2", on: false }]);
  await P.run(`window.refuse = "Nie udało się włączyć"`); await toggle(); await sleep(80); is("a refusal turns the header's switch back", [(await plug()).on, (await P.see()).note], [false, "Nie udało się włączyć"]); await P.run(`window.refuse = null`);

  const silent = "Płyta nie dostaje stąd sygnału obrotów. Wentylator może tu być, np. na rozdzielaczu, a sterować nim i tak można.";
  await P.click("Obudowa 3"); s = await P.see(); p = await plug(); is("without a speed signal", [p.hint, s.why, s.read[1], p.spin[1]], [`${silent} Jeśli jest tu pompka, zaznacz „To pompka”.`, "Najmniej 40%", "Obudowa 3 | 40% | bez sygnału obrotów", "false"]);
  await P.click("Pompka"); s = await P.see(); p = await plug(); is("pump", [p.hint, s.why, s.points[0]], [`${silent} Pompka nigdy nie zejdzie poniżej 60%.`, "Najmniej 60%", [30, 60]]);
  await P.drag(0, 0, 300); is("the pump does not go below 60%", [(await P.sent("fans_rule")).at(-1).fan, (await P.sent("fans_rule")).at(-1).points[0]], ["board/nct6687d/fan1", [30, 60]]);
  await P.shot("f-header-pump");
  is("a pump named by the motherboard does not need marking", p.pump, "none");

  /* a pump plugged into a case header */
  await P.click("Obudowa 3"); await P.click("To pompka"); await sleep(80); s = await P.see(); p = await plug();
  is("marked as a pump", [p.pump, p.hint, s.why, s.points[0][1] >= 60, await P.sent("fans_pump")], ["true", `${silent} Pompka nigdy nie zejdzie poniżej 60%.`, "Najmniej 60%", true, [{ fan: "board/nct6687d/fan4", on: true }]]);
  await P.shot("f-header-marked-pump");
  await P.click("To pompka"); await sleep(80); is("unmarked", [(await plug()).pump, (await P.sent("fans_pump")).at(-1)], ["false", { fan: "board/nct6687d/fan4", on: false }]);

  /* who is really in control */
  const socket = (more) => P.run(`Object.assign(rig.machine.fans.find(({ id }) => id === "board/nct6687d/fan3"), ${JSON.stringify(more)})`);
  await P.click("Obudowa 2");
  await socket({ manual: true }); await sleep(2700); p = await plug(); s = await P.see(); is("another program holds it", [p.name, p.on, s.read[2].endsWith("teraz steruje inny program")], ["Steruje inny program", false, true]);
  await socket({ manual: null, on: true, driven: "other" }); await sleep(2700); p = await plug(); is("another program took ours over", [p.name, p.on, p.says, p.board], ["Steruje inny program", true, "Coś innego zmienia te obroty, więc Dockyard ustępuje", "Działa. Częścią gniazd steruje inny program"]);
  await P.run(`rig.machine.rival = "FanControl"`); await sleep(2700); p = await plug(); s = await P.see(); is("a known program has a name", [p.name, p.says, s.read[2].endsWith("teraz steruje FanControl")], ["Steruje FanControl", "Zamknij FanControl, a Dockyard przejmie gniazdo", true]); await P.run(`rig.machine.rival = null`);
  await P.click("Rozkręć na chwilę"); await sleep(80); is("does not spin up someone else's, and does not pretend to", (await plug()).says, "Coś innego zmienia te obroty, więc Dockyard ustępuje");
  await socket({ driven: null }); await sleep(2700); p = await plug(); is("not taken over yet", [p.name, p.says], ["Steruje Dockyard", "Przejmuję gniazdo…"]);
  await socket({ manual: false, on: false }); await sleep(2700);
  for (const name of ["Obudowa 1", "Pompka", "Obudowa 6"]) { await P.click(name); await toggle(); await sleep(60); }
  is("many headers: just the number", (await plug()).board, "Działa. Dockyard steruje 3 gniazdami");
  is("nothing sticks out at the header", (await P.see()).wide, []);
  is("the card is unchanged the whole time", await card(), untouched);

  /* a game while dragging: a change to a header must not reach the card */
  const before = (await P.sent("fans_rule")).length;
  await P.drag(2, 0, -20, async () => { await P.run(`Object.assign(rig.machine, { game: "Battlefield 6", fans: [], sensors: [] })`); await sleep(2700); });
  s = await P.see(); p = await plug();
  is("a game: only the card stays", [p.shown, p.groups, p.board, (await P.sent("fans_rule")).length, await card()], [false, [["Karta graficzna", 3]], "Odłączone na czas gry: Battlefield 6. Gniazdami steruje BIOS", before, untouched]);
  await P.shot("f-header-game");
  s = await P.set({ machine: machine() }); p = await plug(); is("without the motherboard: only the card", [p.groups, p.shown, s.picks, p.foot.includes("karta wraca")], [[["Karta graficzna", 3]], false, ["*Wszystkie", "Wentylator 1", "Wentylator 2"], true]);
  s = await P.set({ machine: machine({ on: true, status: "works", ...seen }), fans: [], sensors: [], support: "Sterowanie działa na razie tylko z kartami NVIDIA" }); p = await plug();
  is("without the card only the motherboard stays", [p.groups, p.shown, s.picks[0], s.chart, s.none, s.says, s.ears.length], [[["Płyta główna", 8]], true, "*Wentylator procesora", true, "", "Sterowanie działa na razie tylko z kartami NVIDIA", 7]);
  await P.shot("f-header-no-card");
}
{ // a motherboard header in the light theme and at the normal window height
  const P = await heat(fans({ machine: machine({ on: true, status: "works", ...seen }) }), { scheme: "light" });
  await P.click("Pompka"); await P.run(`document.querySelector(".title").scrollIntoView()`);
  is("light theme: nothing sticks out", (await P.see()).wide, []); await sleep(300); await P.shot("f-l-header");
}
console.log(logs.flat().filter((l) => !l.includes("favicon"))); end();
