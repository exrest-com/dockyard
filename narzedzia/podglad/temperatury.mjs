// Dział „Temperatury”: włączanie sterowania, stany, krzywe kilku wentylatorów, czujniki i spóźnione odpowiedzi. Zrzuty t-*.png.
import { sleep, end } from "./podglad.mjs"; import { centre, fan, fans, machine, seen, usual } from "./komputer.mjs";
const ok = (name, good, extra = "") => console.log(good ? "ok  " : "ŹLE ", name, good ? "" : JSON.stringify(extra));
const is = (name, got, want) => ok(name, JSON.stringify(got) === JSON.stringify(want), got);
const logs = [];

/** Otwiera dział i dodaje skróty: co widać, ustawienie stanu od razu, klikanie po napisie i wysłane polecenia. */
async function heat(rig, options) {
  const P = await centre(rig, options);
  logs.push(P.log);
  await P.run(`document.querySelectorAll(".section")[1].click(); await new Promise((r) => setTimeout(r, 300))`);
  const see = () => P.run(`const $ = (s) => document.querySelector(s), shown = (n) => n && n.offsetHeight > 0, card = $(".controls .card"), input = card.querySelector("input");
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

{ // włączanie, odmowa i usuwanie
  const P = await heat();
  let s = await P.see();
  is("na początku wyłączone i mówi o zgodzie", [s.on, s.locked, s.says, s.buttons], [false, false, ASK, []]);
  is("jednakowe krzywe: wybrane wszystkie", s.picks, ["*Wszystkie", "Wentylator 1", "Wentylator 2"]);
  await P.run(`window.slow = { fans_switch: 2600 }; `); await P.flip(); await sleep(150); s = await P.see();
  is("czeka na zgodę", [s.on, s.locked, s.says], [true, true, "Czekam na zgodę administratora w oknie Windows…"]); await P.shot("t-czeka");
  await P.drag(3, 0, -30); is("krzywą da się zmienić także w trakcie czekania", (await P.sent("fans_rule")).length, 1);
  await sleep(1900); s = await P.see(); is("odświeżanie nie cofa przełącznika", [s.on, s.locked, (await P.sent("fans_state")).length > 1], [true, true, true]);
  await sleep(700); s = await P.see(); is("działa", [s.on, s.locked, s.says, s.buttons], [true, false, "Działa według krzywej", []]);
  ok("po włączeniu zostaje nowa krzywa", s.points[3][1] > 70, s.points);
  await P.shot("t-dziala");
  await P.run(`slow.fans_switch = 300; document.querySelector(".controls input").focus()`); await P.flip(); await sleep(80); s = await P.see(); is("wyłączanie", [s.on, s.locked, s.says], [false, true, "Oddaję wentylatory karcie…"]);
  await sleep(350); s = await P.see(); is("wyłączone, pomocnik zostaje", [s.on, s.says, s.buttons], [false, "Karta steruje sobą sama", ["Usuń pomocnika"]]); await P.shot("t-wylaczone");
  is("klawiatura wraca na przełącznik", await P.run(`return document.activeElement === document.querySelector(".controls input")`), true);
  await P.run(`window.refuse = "Bez zgody administratora nie da się tego zrobić"`); await P.flip(); await sleep(450); s = await P.see();
  is("odmowa cofa przełącznik i mówi dlaczego", [s.on, s.locked, s.note], [false, false, "Bez zgody administratora nie da się tego zrobić"]); await P.shot("t-odmowa");
  await P.run(`window.refuse = null; slow.fans_remove = 300`); await P.click("Usuń pomocnika"); await sleep(50); s = await P.see(); is("pyta przed usunięciem", [s.buttons, s.says], [["Na pewno?"], "Kliknij jeszcze raz, żeby usunąć pomocnika"]);
  await P.click("Na pewno?"); is("dwuklik nie usuwa", (await P.sent("fans_remove")).length, 0);
  await sleep(750); await P.click("Na pewno?"); await sleep(80); s = await P.see(); is("usuwa po drugim kliknięciu", [(await P.sent("fans_remove")).length, s.locked, s.says], [1, true, "Usuwam pomocnika. Windows zapyta o zgodę administratora…"]);
  await sleep(350); s = await P.see(); is("usunięty", [s.on, s.says, s.buttons], [false, ASK, []]);

  s = await P.set({ installed: true }); await P.click("Usuń pomocnika"); await P.run(`document.querySelector(".controls .quiet:not([hidden])").dispatchEvent(new PointerEvent("pointerleave"))`); is("odejście myszy cofa pytanie", (await P.see()).buttons, ["Usuń pomocnika"]);

  /* stany */
  s = await P.set({ ...works(), status: "starting" }); is("uruchamia się", [s.says, s.locked], ["Uruchamiam sterowanie…", false]);
  s = await P.set(works()); is("wartość krzywej podaje Rust", s.read[2], "Według krzywej | 45% | obrotów przy 60°C");
  s = await P.set(works({ driven: "auto", wish: 20, speed: 0, rpm: 0 })); is("karta decyduje sama", [s.says, s.read[1], s.read[2]], ["Działa. Jest chłodno, więc karta decyduje sama", "Wentylatory karty | Stoją | 0 obrotów na minutę", "Według krzywej | 20% | karta decyduje sama"]);
  s = await P.set(works({}, { driven: "full" })); is("pełne obroty", [s.says, s.read[2]], ["Pełne obroty: jest za gorąco albo zniknął odczyt", "Według krzywej | 45% | teraz pełne obroty, dla bezpieczeństwa"]);
  s = await P.set(works({ driven: "other", wish: null })); is("inny program", [s.on, s.says, s.read[2]], [true, "Steruje inny program, więc Dockyard się nie wtrąca", "Według krzywej | 46% | teraz steruje inny program"]);
  s = await P.set({ ...works({ driven: null }), status: "trouble", trouble: "Sterownik karty nie odpowiada. Dockyard spróbuje jeszcze raz za chwilę" }); is("kłopot", [s.on, s.locked, s.says, s.wide], [true, false, "Sterownik karty nie odpowiada. Dockyard spróbuje jeszcze raz za chwilę", []]); await P.shot("t-klopot");
  s = await P.set({ ...works(), outdated: true, status: "trouble" }); is("starsza wersja", [s.says, s.buttons], ["Pomocnik jest ze starszej wersji Dockyarda", ["Odśwież"]]); await P.shot("t-starsza");
  await P.click("Odśwież"); await sleep(80); s = await P.see(); is("odświeżanie prosi o zgodę", [s.on, s.locked, s.says, (await P.sent("fans_switch")).at(-1)], [true, true, "Czekam na zgodę administratora w oknie Windows…", { on: true }]); await sleep(350); is("odświeżony", (await P.see()).says, "Działa według krzywej");
  s = await P.set({ ...works({ rpm: null, speed: null }), sensors: [{ id: "nvidia/0/core", name: "Karta graficzna", heat: null }] }); is("brak odczytów", s.read, ["Karta graficzna | – | nie podaje temperatury", "Wentylatory karty | – | nie podaje obrotów", "Według krzywej | 45% | "]);
  s = await P.set({ ...fans(), sensors: [{ id: "nvidia/0/core", name: "Karta graficzna", heat: null }] }); is("wyłączone: temperaturę zna Windows", s.read[0], "Karta graficzna | 60°C | NVIDIA GeForce RTX 5070");
  s = await P.set({ ...fans(), support: "Ta karta nie pozwala programom zmieniać obrotów" }); is("karta bez sterowania", [s.locked, s.says, s.chart], [true, "Ta karta nie pozwala programom zmieniać obrotów", true]);
  s = await P.set({ fans: [], sensors: [], support: "Sterowanie działa na razie tylko z kartami NVIDIA" }); is("bez wentylatorów, z powodem", [s.locked, s.says, s.chart, s.picks, s.none, s.read], [true, "Tą kartą nie da się sterować", false, [], "Sterowanie działa na razie tylko z kartami NVIDIA", ["Karta graficzna | 60°C | NVIDIA GeForce RTX 5070", "Wentylator karty | Stoi | 0 obrotów na minutę"]]); await P.shot("t-brak");
  s = await P.set({ support: null }); is("bez wentylatorów i bez powodu", s.none, "Nie znaleziono wentylatora, którym można sterować");
}
{ // dwa wentylatory z różnymi krzywymi i czujniki
  const flat = [[30, 40], [60, 50], [88, 100]], core = "nvidia/0/core", spot = "nvidia/0/hot", cpu = "cpu/0";
  const P = await heat({ ...fans(works()), sensors: [{ id: core, name: "Karta graficzna", heat: 47 }, { id: spot, name: "Najgorętsze miejsce", heat: 62 }, { id: cpu, name: "Procesor", heat: 55 }], fans: [fan(0, { driven: "curve", wish: 28 }), fan(1, { driven: "curve", wish: 45, curve: flat, rest: false })] });
  let s = await P.see(); is("różne krzywe: wybrany pierwszy", [s.picks, s.points, s.ears, s.why], [["Wszystkie", "*Wentylator 1", "Wentylator 2"], usual, ["*Karta graficzna", "Najgorętsze miejsce", "Procesor"], "Karta decyduje sama"]); await P.shot("t-rozne");
  await P.click("Wentylator 2"); s = await P.see(); is("drugi ma swoją krzywą i granicę", [s.points, s.why, s.read[1]], [flat, "Najmniej 30%", "Wentylator 2 karty | 1260 | obrotów na minutę · 41%"]);
  await P.drag(0, 0, 300); is("krzywa zatrzymuje się na najmniejszych obrotach", (await P.sent("fans_rule")).at(-1), { fan: "nvidia/0/fan1", points: [[30, 30], [60, 50], [88, 100]], sensors: null });
  await P.click("Wszystkie"); s = await P.see(); is("wszystkie pokazują krzywą pierwszego, nie niżej, niż wolno każdemu, i nic nie zapisują", [s.points, (await P.sent("fans_rule")).length], [[[30, 30], ...usual.slice(1)], 1]);
  await P.click("Procesor"); await sleep(80); is("czujnik nie wyrównuje różnych krzywych", (await P.sent("fans_rule")).slice(1), [{ fan: "nvidia/0/fan0", points: usual, sensors: [core, cpu] }, { fan: "nvidia/0/fan1", points: [[30, 30], [60, 50], [88, 100]], sensors: [core, cpu] }]);
  s = await P.see(); is("liczy się najwyższa", [s.ears, s.read[0]], [["*Karta graficzna", "Najgorętsze miejsce", "*Procesor"], "Procesor | 55°C | najwyższa z wybranych"]);
  await P.click("Karta graficzna"); await sleep(80); await P.click("Procesor"); await sleep(80); s = await P.see(); is("ostatniego czujnika nie da się odznaczyć", [s.ears, (await P.sent("fans_rule")).length, s.read[0]], [["Karta graficzna", "Najgorętsze miejsce", "*Procesor"], 5, "Procesor | 55°C | według niej działa krzywa"]);
  await P.drag(4, 0, 10); const rule = (await P.sent("fans_rule")).at(-1); is("ruch punktu zapisuje wszystkie naraz", [rule.fan, rule.sensors, rule.points.length], [null, null, 6]);
  await P.click("Wentylator 2"); is("drugi ma już tę samą krzywą", (await P.see()).points, rule.points);
  await P.click("Przywróć zwykłą"); await sleep(80); is("zwykła krzywa tylko dla wybranego", [(await P.sent("fans_rule")).at(-1), await P.run(`return JSON.stringify(rig.fans[0].curve) !== JSON.stringify(rig.fans[1].curve)`)], [{ fan: "nvidia/0/fan1", points: null, sensors: null }, true]);

  /* spóźnione odpowiedzi */
  await P.click("Wentylator 1"); const before = (await P.see()).points;
  await P.run(`window.slow = { fans_rule: 700 }`); await P.drag(1, 0, -20); const mine = (await P.see()).points; await P.click("Najgorętsze miejsce"); await sleep(100); s = await P.see();
  ok("zmiana jest widoczna przed odpowiedzią", JSON.stringify(mine) !== JSON.stringify(before) && JSON.stringify(s.points) === JSON.stringify(mine) && s.ears[1][0] === "*", s);
  await P.run(`slow.fans_rule = 0`); await P.drag(1, 0, -20); const last = (await P.see()).points; await sleep(900); s = await P.see(); is("wolny zapis nie cofa późniejszego", [s.points, s.ears[1]], [last, "*Najgorętsze miejsce"]);
  await P.run(`window.slow = { fans_state: 500 }; fire("close"); fire("open", "center")`); await sleep(60); await P.drag(1, 0, 15); const newest = (await P.see()).points; await sleep(600); is("stare odświeżenie nie cofa krzywej", (await P.see()).points, newest);
  await P.run(`window.slow = {}`); let held; await P.drag(1, 0, 25, async () => { held = (await P.see()).points; await sleep(2300); is("odświeżanie w trakcie przeciągania nie rusza krzywej", (await P.see()).points, held); }); is("i jest jeden zapis", (await P.sent("fans_rule")).at(-1).points, held);
  await P.run(`document.querySelectorAll(".points g")[0].focus()`); await P.send("Input.dispatchKeyEvent", { type: "keyDown", key: "ArrowUp", code: "ArrowUp" }); await P.click("Wentylator 2"); await sleep(80); is("zmiana wentylatora dopisuje poprzedni", [(await P.sent("fans_rule")).at(-1).fan, (await P.sent("fans_rule")).at(-1).points[0]], ["nvidia/0/fan0", [30, 31]]);
  await P.run(`window.failing = true`); const kept = (await P.see()).points; await P.drag(1, 0, -30); s = await P.see(); is("nieudany zapis wraca i mówi o tym", [s.points, s.note], [kept, "Nie udało się zapisać ustawień"]);
}
{ // płyta główna i procesor
  const P = await heat();
  const look = () => P.run(`const $ = (s) => document.querySelector(s), shown = (n) => n && n.offsetHeight > 0, card = document.querySelectorAll(".controls .card")[1], input = card.querySelector("input"), about = [...document.querySelectorAll("#page .about")].filter(shown).map((n) => n.textContent);
    return { on: input.checked, locked: input.disabled, says: card.querySelector("small").textContent, buttons: [...card.querySelectorAll("button")].filter(shown).map((n) => n.textContent), warns: about.some((t) => t.includes("Battlefield 6")), idle: about.find((t) => t.includes("puste gniazda")) ?? "",
      spots: shown($(".spots")) ? [...document.querySelectorAll(".spot")].map((n) => [...n.children].map((c) => c.textContent).filter(Boolean).join(" ")) : [], wide: [...document.querySelectorAll("#page :is(.spot span, .card small)")].filter((n) => n.scrollWidth > n.clientWidth + 1).map((n) => n.textContent) }`);
  const turn = async (more, rest = {}) => { await P.set({ ...rest, machine: machine(more) }); return look(); };
  const flip = () => P.run(`document.querySelectorAll(".controls input")[1].click()`);
  let s = await look(); is("wyłączone, ale do włączenia, z ostrzeżeniem o grach", [s.on, s.locked, s.says, s.buttons, s.warns, s.spots], [false, false, "Temperatury, obroty i sterowanie gniazdami płyty. Przy włączeniu Windows zapyta o zgodę administratora", [], true, []]); await P.shot("t-plyta-wylaczona");
  await P.run(`window.slow = { fans_machine: 300 }`); await flip(); await sleep(80); s = await look(); is("czeka na zgodę, a karta czeka razem z nim", [s.on, s.locked, s.says, (await P.see()).locked, (await P.see()).on], [true, true, "Czekam na zgodę administratora w oknie Windows…", true, false]);
  await sleep(350); s = await look(); is("działa i pokazuje odczyty", [s.on, s.locked, s.says, s.warns, s.spots.length, s.spots[0], s.spots[7], s.idle], [true, false, "Działa. Gniazdami steruje BIOS", false, 15, "Procesor 55°C", "Wentylator procesora 842 obr./min · 35%", ""]); is("bez sygnału obrotów gniazdo zostaje na liście", [s.spots[8], s.spots[10]], ["Pompka bez sygnału · 40%", "Obudowa 2 bez sygnału · 40%"]);
  is("nic nie wystaje", s.wide, []); await P.shot("t-plyta-dziala");
  is("karta zostaje wyłączona, a pomocnika nie da się teraz usunąć", [(await P.see()).on, (await P.see()).buttons, (await P.sent("fans_machine")), (await P.sent("fans_switch")).length], [false, [], [{ on: true }], 0]);
  await flip(); await sleep(80); is("wyłączanie", (await look()).says, "Zamykam odczyt…"); await sleep(350); s = await look(); is("wyłączone, pomocnik zostaje", [s.on, s.says, s.spots, (await P.see()).buttons], [false, "Temperatury, obroty i sterowanie gniazdami płyty", [], ["Usuń pomocnika"]]);
  await P.run(`window.refuse = "Bez zgody administratora Dockyard nie może tego zrobić."`); await flip(); await sleep(400); is("odmowa cofa przełącznik", [(await look()).on, (await P.see()).note], [false, "Bez zgody administratora Dockyard nie może tego zrobić."]); await P.run(`window.refuse = null`);
  s = await turn({ missing: "Nie ma sterownika PawnIO." }); is("bez sterownika nie da się włączyć i wiadomo, skąd go wziąć", [s.locked, s.says, s.buttons], [true, "Nie ma sterownika PawnIO.", ["Pobierz PawnIO"]]); await P.shot("t-plyta-brak");
  await P.click("Pobierz PawnIO"); is("przycisk otwiera stronę sterownika", await P.sent("github_open"), [{ url: "https://pawnio.eu/" }]);
  s = await turn({ on: true, status: "off", game: "Battlefield 6" }); is("gra", [s.on, s.locked, s.says, s.spots], [true, false, "Odłączone na czas gry: Battlefield 6. Gniazdami steruje BIOS", []]); await P.shot("t-plyta-gra");
  const stuck = "Gniazda płyty nie chcą wrócić do BIOS-u. Dockyard próbuje dalej.";
  s = await turn({ on: true, status: "off", game: "Battlefield 6", trouble: stuck }); is("gra, a gniazda nie wróciły", s.says, stuck);
  s = await turn({ on: false, status: "off", trouble: stuck }); is("wyłączone, a gniazda nie wróciły", s.says, stuck);
  s = await turn({ on: true, status: "works", trouble: "Inny program właśnie czyta z płyty głównej." }); is("kłopot", [s.locked, s.says], [false, "Inny program właśnie czyta z płyty głównej."]);
  s = await turn({ on: true, status: "trouble", missing: "Nie ma sterownika PawnIO.", trouble: "Nie ma sterownika PawnIO." }); is("sterownik zniknął: wyłączyć da się zawsze", [s.locked, s.buttons], [false, ["Pobierz PawnIO"]]);
  s = await turn({ on: true, status: "trouble" }, { outdated: true, installed: true }); is("starsza wersja przy samej płycie", [s.says, s.buttons, (await P.see()).buttons], ["Pomocnik jest ze starszej wersji Dockyarda", ["Odśwież"], []]);
  await turn({ on: true, status: "works", ...seen }, { ...works(), on: false, status: "off", trouble: "Karta nie chce wrócić do własnego sterowania." }); is("kłopot z kartą widać także po jej wyłączeniu", (await P.see()).says, "Karta nie chce wrócić do własnego sterowania."); await P.set({ trouble: null });
  s = await turn({ on: true, status: "trouble" }, { ...works(), outdated: true, support: "Ta karta nie pozwala programom sterować wentylatorem." }); is("nieaktualny pomocnik i karta, której nie da się sterować", [s.buttons, (await P.see()).buttons], [["Odśwież"], []]); await P.set({ support: null });
  s = await turn({ on: true, status: "works", ...seen, fans: seen.fans.map((fan) => ({ ...fan, rpm: null, speed: null })) }); is("chwilowy brak odczytu to nie brak sygnału", [s.spots.length, s.spots[7], s.idle], [15, "Wentylator procesora –", ""]);
  s = await turn({ on: true, status: "works", ...seen, fans: seen.fans.map((fan) => ({ ...fan, can: false })) }); is("gniazda, którymi nie da się sterować, bez obrotów pomijamy", [s.spots.length, (await P.see()).picks], [10, ["*Wszystkie", "Wentylator 1", "Wentylator 2"]]);
  s = await turn({ on: true, status: "works", ...seen, sensors: [{ id: "cpu/package", name: "Procesor", heat: null }], fans: [] }, { ...works(), outdated: false }); is("sam procesor bez odczytu, obok działa karta", [s.spots, s.idle, (await P.see()).says], [["Procesor –"], "", "Działa według krzywej"]);
}
{ // jeden wentylator i pompka, jasny motyw
  const P = await heat({ ...fans(works()), fans: [fan(0, { driven: "curve", wish: 60, pump: true, min: 60 })] }, { scheme: "light" });
  let s = await P.see(); is("jeden wentylator: bez wyboru, pompka nie schodzi niżej", [s.picks, s.why, s.points[0]], [[], "Najmniej 60%", [30, 60]]);
  await P.drag(0, 0, 200); is("zapis z nazwą wentylatora", [(await P.sent("fans_rule")).at(-1).fan, (await P.sent("fans_rule")).at(-1).points[0]], ["nvidia/0/fan0", [30, 60]]);
  await P.set({ sensors: [{ id: "nvidia/0/core", name: "Karta graficzna", heat: 47 }, { id: "nvidia/0/hot", name: "Najgorętsze miejsce", heat: 62 }], ...works() }); await P.run(`document.querySelector("#page").scrollTop = 999`); await P.shot("t-j-czujniki");
  s = await P.set({ installed: true, on: false, status: "off" }); is("nic nie wystaje na boki", s.wide, []); await P.shot("t-j-wylaczone");
  await P.set({ fans: [], support: "Sterowanie działa na razie tylko z kartami NVIDIA" }); await P.shot("t-j-brak");
}
{ // gniazda płyty
  const on = () => fans({ ...works(), machine: machine({ on: true, status: "works", ...seen }) });
  const P = await heat(on(), { height: 1180 });
  const plug = () => P.run(`const $ = (s) => document.querySelector(s), shown = (n) => n && n.offsetHeight > 0, box = $(".plug"), [pump, spin] = box.querySelectorAll("button");
    return { shown: shown(box), name: box.querySelector("b").textContent, on: box.querySelector("input").checked, says: box.querySelector("small").textContent, spin: [spin.textContent, spin.ariaDisabled], pump: shown(pump) ? pump.ariaPressed : "nie ma", hint: shown($(".plug + .about")) ? $(".plug + .about").textContent : "", dim: $(".curve").classList.contains("idle"), board: document.querySelectorAll(".controls .card small")[1].textContent, foot: [...document.querySelectorAll("#page .about")].filter(shown).at(-1).textContent,
      groups: [...document.querySelectorAll(".pick")].filter(shown).map((n) => [n.querySelector("small").textContent, n.querySelectorAll("button").length]) }`);
  const toggle = () => P.run(`document.querySelector(".plug input").click()`);
  const card = () => P.run(`return JSON.stringify(rig.fans.map((fan) => [fan.curve, fan.sensors]))`);
  let s = await P.see(), p = await plug();
  is("dwie grupy wyboru, wybrana karta", [p.groups, s.picks.length, s.picks[0], p.shown, p.dim], [[["Karta graficzna", 3], ["Płyta główna", 8]], 11, "*Wszystkie", false, false]);
  is("nic nie wystaje z wyborem", s.wide, []);
  const untouched = await card(), lifted = usual.map(([heat, speed]) => [heat, Math.max(30, speed)]);

  await P.click("Obudowa 1"); s = await P.see(); p = await plug();
  is("wybrane gniazdo: steruje BIOS, krzywa przygaszona", [p.shown, p.name, p.on, p.says, p.dim, p.hint, s.picks.filter((n) => n[0] === "*")], [true, "Steruje BIOS", false, "Krzywa niżej zadziała po włączeniu", true, "Jeśli jest tu pompka, zaznacz „To pompka”.", ["*Obudowa 1"]]);
  is("odczyty i czujniki gniazda", [s.read, s.ears.length, s.ears[0], s.ears.at(-1), s.points, p.foot.includes("BIOS")], [["Procesor | 55°C | według niej działa krzywa", "Obudowa 1 | 732 | obrotów na minutę · 35%", "Według krzywej | 38% | teraz steruje BIOS"], 8, "*Procesor", "Karta graficzna", lifted, true]);
  await P.shot("t-gniazdo-bios");
  await P.run(`window.slow = { fans_socket: 250 }; document.querySelector(".plug input").focus()`); await toggle(); await sleep(60); p = await plug(); is("włączanie czeka", [p.on, p.says, await P.run(`return document.querySelector(".plug input").disabled`)], [true, "Przełączam…", true]);
  await sleep(300); p = await plug(); s = await P.see(); is("włączone", [p.name, p.on, p.dim, p.says, p.board, s.read[2], await P.sent("fans_socket")], ["Steruje Dockyard", true, false, "Obroty idą według krzywej niżej", "Działa. Dockyard steruje: Obudowa 1", "Według krzywej | 39% | obrotów przy 55°C", [{ fan: "board/nct6687d/fan2", on: true }]]);
  is("klawiatura wraca na przełącznik gniazda", await P.run(`return document.activeElement === document.querySelector(".plug input")`), true);
  await P.run(`window.slow = {}`); await P.drag(1, 0, -30); const rule = (await P.sent("fans_rule")).at(-1); s = await P.see();
  is("krzywa gniazda idzie do gniazda", [rule.fan, rule.sensors, rule.points[1][1] > 30, s.points], ["board/nct6687d/fan2", null, true, rule.points]);
  await P.click("Karta graficzna"); await sleep(80); s = await P.see(); is("gniazdo może słuchać karty", [(await P.sent("fans_rule")).at(-1), s.read[0]], [{ fan: "board/nct6687d/fan2", points: rule.points, sensors: ["cpu/package", "nvidia/0/core"] }, "Karta graficzna | 60°C | najwyższa z wybranych"]);
  is("krzywa karty bez zmian", await card(), untouched);
  await P.shot("t-gniazdo-dziala");
  await P.click("Przywróć zwykłą"); await sleep(80); is("zwykła krzywa gniazda", [(await P.sent("fans_rule")).at(-1), (await P.see()).points], [{ fan: "board/nct6687d/fan2", points: null, sensors: null }, lifted]);

  await P.run(`window.spinFor = 900`); await P.click("Rozkręć na chwilę"); await sleep(80); p = await plug(); s = await P.see();
  is("rozkręca na chwilę", [p.spin, p.says, s.read[2], await P.sent("fans_spin")], [["Rozkręcam…", "true"], "Pełne obroty przez chwilę. Posłuchaj, który to", "Według krzywej | 39% | teraz rozkręcony na próbę", [{ fan: "board/nct6687d/fan2" }]]);
  await P.click("Rozkręcam…"); is("drugi raz w trakcie nic nie wysyła", (await P.sent("fans_spin")).length, 1);
  await sleep(3000); is("po chwili przycisk wraca", (await plug()).spin, ["Rozkręć na chwilę", "false"]);
  await toggle(); await sleep(80); p = await plug(); is("wyłączenie oddaje BIOS-owi", [p.name, p.on, p.dim, p.board, (await P.sent("fans_socket")).at(-1)], ["Steruje BIOS", false, true, "Działa. Gniazdami steruje BIOS", { fan: "board/nct6687d/fan2", on: false }]);
  await P.run(`window.refuse = "Nie udało się włączyć"`); await toggle(); await sleep(80); is("odmowa cofa przełącznik gniazda", [(await plug()).on, (await P.see()).note], [false, "Nie udało się włączyć"]); await P.run(`window.refuse = null`);

  const silent = "Płyta nie dostaje stąd sygnału obrotów. Wentylator może tu być, np. na rozdzielaczu, a sterować nim i tak można.";
  await P.click("Obudowa 3"); s = await P.see(); p = await plug(); is("bez sygnału obrotów", [p.hint, s.why, s.read[1], p.spin[1]], [`${silent} Jeśli jest tu pompka, zaznacz „To pompka”.`, "Najmniej 40%", "Obudowa 3 | 40% | bez sygnału obrotów", "false"]);
  await P.click("Pompka"); s = await P.see(); p = await plug(); is("pompka", [p.hint, s.why, s.points[0]], [`${silent} Pompka nigdy nie zejdzie poniżej 60%.`, "Najmniej 60%", [30, 60]]);
  await P.drag(0, 0, 300); is("pompka nie schodzi poniżej 60%", [(await P.sent("fans_rule")).at(-1).fan, (await P.sent("fans_rule")).at(-1).points[0]], ["board/nct6687d/fan1", [30, 60]]);
  await P.shot("t-gniazdo-pompka");
  is("pompki z opisu płyty nie trzeba zaznaczać", p.pump, "nie ma");

  /* pompka wpięta w gniazdo obudowy */
  await P.click("Obudowa 3"); await P.click("To pompka"); await sleep(80); s = await P.see(); p = await plug();
  is("zaznaczona pompka", [p.pump, p.hint, s.why, s.points[0][1] >= 60, await P.sent("fans_pump")], ["true", `${silent} Pompka nigdy nie zejdzie poniżej 60%.`, "Najmniej 60%", true, [{ fan: "board/nct6687d/fan4", on: true }]]);
  await P.shot("t-gniazdo-to-pompka");
  await P.click("To pompka"); await sleep(80); is("odznaczona", [(await plug()).pump, (await P.sent("fans_pump")).at(-1)], ["false", { fan: "board/nct6687d/fan4", on: false }]);

  /* kto naprawdę steruje */
  const socket = (more) => P.run(`Object.assign(rig.machine.fans.find(({ id }) => id === "board/nct6687d/fan3"), ${JSON.stringify(more)})`);
  await P.click("Obudowa 2");
  await socket({ manual: true }); await sleep(2200); p = await plug(); s = await P.see(); is("trzyma je inny program", [p.name, p.on, s.read[2].endsWith("teraz steruje inny program")], ["Steruje inny program", false, true]);
  await socket({ manual: null, on: true, driven: "other" }); await sleep(2200); p = await plug(); is("inny program przejął nasze", [p.name, p.on, p.says, p.board], ["Steruje inny program", true, "Coś innego zmienia te obroty, więc Dockyard ustępuje", "Działa. Częścią gniazd steruje inny program"]);
  await P.run(`rig.machine.rival = "FanControl"`); await sleep(2200); p = await plug(); s = await P.see(); is("znany program ma nazwę", [p.name, p.says, s.read[2].endsWith("teraz steruje FanControl")], ["Steruje FanControl", "Zamknij FanControl, a Dockyard przejmie gniazdo", true]); await P.run(`rig.machine.rival = null`);
  await P.click("Rozkręć na chwilę"); await sleep(80); is("cudzego nie rozkręca i nie udaje, że rozkręca", (await plug()).says, "Coś innego zmienia te obroty, więc Dockyard ustępuje");
  await socket({ driven: null }); await sleep(2200); p = await plug(); is("jeszcze nie przejęte", [p.name, p.says], ["Steruje Dockyard", "Przejmuję gniazdo…"]);
  await socket({ manual: false, on: false }); await sleep(2200);
  for (const name of ["Obudowa 1", "Pompka", "Obudowa 6"]) { await P.click(name); await toggle(); await sleep(60); }
  is("dużo gniazd: sama liczba", (await plug()).board, "Działa. Dockyard steruje 3 gniazdami");
  is("nic nie wystaje przy gnieździe", (await P.see()).wide, []);
  is("karta przez cały czas bez zmian", await card(), untouched);

  /* gra w trakcie przeciągania: zmiana gniazda nie może trafić do karty */
  const before = (await P.sent("fans_rule")).length;
  await P.drag(2, 0, -20, async () => { await P.run(`Object.assign(rig.machine, { game: "Battlefield 6", fans: [], sensors: [] })`); await sleep(2200); });
  s = await P.see(); p = await plug();
  is("gra: zostaje sama karta", [p.shown, p.groups, p.board, (await P.sent("fans_rule")).length, await card()], [false, [["Karta graficzna", 3]], "Odłączone na czas gry: Battlefield 6. Gniazdami steruje BIOS", before, untouched]);
  await P.shot("t-gniazdo-gra");
  s = await P.set({ machine: machine() }); p = await plug(); is("bez płyty: tylko karta", [p.groups, p.shown, s.picks, p.foot.includes("karta wraca")], [[["Karta graficzna", 3]], false, ["*Wszystkie", "Wentylator 1", "Wentylator 2"], true]);
  s = await P.set({ machine: machine({ on: true, status: "works", ...seen }), fans: [], sensors: [], support: "Sterowanie działa na razie tylko z kartami NVIDIA" }); p = await plug();
  is("bez karty zostaje sama płyta", [p.groups, p.shown, s.picks[0], s.chart, s.none, s.says, s.ears.length], [[["Płyta główna", 8]], true, "*Wentylator procesora", true, "", "Sterowanie działa na razie tylko z kartami NVIDIA", 7]);
  await P.shot("t-gniazdo-bez-karty");
}
{ // gniazdo płyty w jasnym motywie i w zwykłej wysokości okna
  const P = await heat(fans({ machine: machine({ on: true, status: "works", ...seen }) }), { scheme: "light" });
  await P.click("Pompka"); await P.run(`document.querySelector(".title").scrollIntoView()`);
  is("jasny motyw: nic nie wystaje", (await P.see()).wide, []); await sleep(300); await P.shot("t-j-gniazdo");
}
console.log(logs.flat().filter((l) => !l.includes("favicon"))); end();
