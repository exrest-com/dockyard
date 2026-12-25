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
      picks: shown($(".title .chips")) ? [...document.querySelectorAll(".title .chips button")].map((n) => (n.ariaPressed === "true" ? "*" : "") + n.textContent) : [], ears: shown($(".heard")) ? [...document.querySelectorAll(".heard button")].map((n) => (n.ariaPressed === "true" ? "*" : "") + n.textContent) : [],
      chart: shown($(".curve")), none: shown($(".none")) ? $(".none").textContent : "", why: $(".why").textContent, read: [...document.querySelectorAll(".reading")].filter(shown).map((n) => [...n.children].map((c) => c.textContent).join(" | ")),
      points: [...document.querySelectorAll(".points text")].map((n) => n.textContent.match(/\\d+/g).map(Number)), wide: [...document.querySelectorAll("#page, #page :is(.card, .reading, .title, .heard, .none) , #page :is(.card, .reading) :is(b, small, span)")].filter((n) => n.scrollWidth > n.clientWidth + 1 && n.clientWidth).map((n) => n.className + n.textContent) }`);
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
  s = await P.set(works({ driven: "auto", wish: 20, speed: 0, rpm: 0 })); is("karta decyduje sama", [s.says, s.read[1], s.read[2]], ["Działa. Jest chłodno, więc karta decyduje sama", "Wentylatory | Stoją | 0 obrotów na minutę", "Według krzywej | 20% | karta decyduje sama"]);
  s = await P.set(works({}, { driven: "full" })); is("pełne obroty", [s.says, s.read[2]], ["Pełne obroty: jest za gorąco albo zniknął odczyt", "Według krzywej | 45% | teraz pełne obroty, dla bezpieczeństwa"]);
  s = await P.set(works({ driven: "other", wish: null })); is("inny program", [s.on, s.says, s.read[2]], [true, "Steruje inny program, więc Dockyard się nie wtrąca", "Według krzywej | 46% | teraz steruje inny program"]);
  s = await P.set({ ...works({ driven: null }), status: "trouble", trouble: "Sterownik karty nie odpowiada. Dockyard spróbuje jeszcze raz za chwilę" }); is("kłopot", [s.on, s.locked, s.says, s.wide], [true, false, "Sterownik karty nie odpowiada. Dockyard spróbuje jeszcze raz za chwilę", []]); await P.shot("t-klopot");
  s = await P.set({ ...works(), outdated: true, status: "trouble" }); is("starsza wersja", [s.says, s.buttons], ["Pomocnik jest ze starszej wersji Dockyarda", ["Odśwież"]]); await P.shot("t-starsza");
  await P.click("Odśwież"); await sleep(80); s = await P.see(); is("odświeżanie prosi o zgodę", [s.on, s.locked, s.says, (await P.sent("fans_switch")).at(-1)], [true, true, "Czekam na zgodę administratora w oknie Windows…", { on: true }]); await sleep(350); is("odświeżony", (await P.see()).says, "Działa według krzywej");
  s = await P.set({ ...works({ rpm: null, speed: null }), sensors: [{ id: "nvidia/0/core", name: "Karta graficzna", heat: null }] }); is("brak odczytów", s.read, ["Karta graficzna | – | nie podaje temperatury", "Wentylatory | – | nie podaje obrotów", "Według krzywej | 45% | "]);
  s = await P.set({ ...fans(), sensors: [{ id: "nvidia/0/core", name: "Karta graficzna", heat: null }] }); is("wyłączone: temperaturę zna Windows", s.read[0], "Karta graficzna | 60°C | NVIDIA GeForce RTX 5070");
  s = await P.set({ ...fans(), support: "Ta karta nie pozwala programom zmieniać obrotów" }); is("karta bez sterowania", [s.locked, s.says, s.chart], [true, "Ta karta nie pozwala programom zmieniać obrotów", true]);
  s = await P.set({ fans: [], sensors: [], support: "Sterowanie działa na razie tylko z kartami NVIDIA" }); is("bez wentylatorów, z powodem", [s.locked, s.says, s.chart, s.picks, s.none, s.read], [true, "Tą kartą nie da się sterować", false, [], "Sterowanie działa na razie tylko z kartami NVIDIA", ["Karta graficzna | 60°C | NVIDIA GeForce RTX 5070", "Wentylator karty | Stoi | 0 obrotów na minutę"]]); await P.shot("t-brak");
  s = await P.set({ support: null }); is("bez wentylatorów i bez powodu", s.none, "Nie znaleziono wentylatora, którym można sterować");
}
{ // dwa wentylatory z różnymi krzywymi i czujniki
  const flat = [[30, 40], [60, 50], [88, 100]], core = "nvidia/0/core", spot = "nvidia/0/hot", cpu = "cpu/0";
  const P = await heat({ ...fans(works()), sensors: [{ id: core, name: "Karta graficzna", heat: 47 }, { id: spot, name: "Najgorętsze miejsce", heat: 62 }, { id: cpu, name: "Procesor", heat: 55 }], fans: [fan(0, { driven: "curve", wish: 28 }), fan(1, { driven: "curve", wish: 45, curve: flat, rest: false })] });
  let s = await P.see(); is("różne krzywe: wybrany pierwszy", [s.picks, s.points, s.ears, s.why], [["Wszystkie", "*Wentylator 1", "Wentylator 2"], usual, ["*Karta graficzna", "Najgorętsze miejsce", "Procesor"], "Karta decyduje sama"]); await P.shot("t-rozne");
  await P.click("Wentylator 2"); s = await P.see(); is("drugi ma swoją krzywą i granicę", [s.points, s.why, s.read[1]], [flat, "Najmniej 30%", "Wentylator 2 | 1260 | obrotów na minutę · 41%"]);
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
    return { on: input.checked, locked: input.disabled, says: card.querySelector("small").textContent, buttons: [...card.querySelectorAll("button")].filter(shown).map((n) => n.textContent), warns: about.some((t) => t.includes("Battlefield 6")), idle: about.find((t) => t.startsWith("Bez obrotów")) ?? "",
      spots: shown($(".spots")) ? [...document.querySelectorAll(".spot")].map((n) => [...n.children].map((c) => c.textContent).filter(Boolean).join(" ")) : [], wide: [...document.querySelectorAll("#page :is(.spot span, .card small)")].filter((n) => n.scrollWidth > n.clientWidth + 1).map((n) => n.textContent) }`);
  const turn = async (more, rest = {}) => { await P.set({ ...rest, machine: machine(more) }); return look(); };
  const flip = () => P.run(`document.querySelectorAll(".controls input")[1].click()`);
  let s = await look(); is("wyłączone, ale do włączenia, z ostrzeżeniem o grach", [s.on, s.locked, s.says, s.buttons, s.warns, s.spots], [false, false, "Temperatury i obroty, sam odczyt. Przy włączeniu Windows zapyta o zgodę administratora", [], true, []]); await P.shot("t-plyta-wylaczona");
  await P.run(`window.slow = { fans_machine: 300 }`); await flip(); await sleep(80); s = await look(); is("czeka na zgodę, a karta czeka razem z nim", [s.on, s.locked, s.says, (await P.see()).locked, (await P.see()).on], [true, true, "Czekam na zgodę administratora w oknie Windows…", true, false]);
  await sleep(350); s = await look(); is("działa i pokazuje odczyty", [s.on, s.locked, s.says, s.warns, s.spots.length, s.spots[0], s.spots[7], s.idle], [true, false, "Działa. To sam odczyt, obrotów płyty nie zmienia", false, 10, "Procesor 55°C", "Wentylator procesora 842 obr./min · 35%", "Bez obrotów: Pompka, Obudowa 2. Zwykle to puste gniazda."]); is("nic nie wystaje", s.wide, []); await P.shot("t-plyta-dziala");
  is("karta zostaje wyłączona, a pomocnika nie da się teraz usunąć", [(await P.see()).on, (await P.see()).buttons, (await P.sent("fans_machine")), (await P.sent("fans_switch")).length], [false, [], [{ on: true }], 0]);
  await flip(); await sleep(80); is("wyłączanie", (await look()).says, "Zamykam odczyt…"); await sleep(350); s = await look(); is("wyłączone, pomocnik zostaje", [s.on, s.says, s.spots, (await P.see()).buttons], [false, "Temperatury i obroty, sam odczyt", [], ["Usuń pomocnika"]]);
  await P.run(`window.refuse = "Bez zgody administratora Dockyard nie może tego zrobić."`); await flip(); await sleep(400); is("odmowa cofa przełącznik", [(await look()).on, (await P.see()).note], [false, "Bez zgody administratora Dockyard nie może tego zrobić."]); await P.run(`window.refuse = null`);
  s = await turn({ missing: "Nie ma sterownika PawnIO." }); is("bez sterownika nie da się włączyć i wiadomo, skąd go wziąć", [s.locked, s.says, s.buttons], [true, "Nie ma sterownika PawnIO.", ["Pobierz PawnIO"]]); await P.shot("t-plyta-brak");
  await P.click("Pobierz PawnIO"); is("przycisk otwiera stronę sterownika", await P.sent("github_open"), [{ url: "https://pawnio.eu/" }]);
  s = await turn({ on: true, status: "off", game: "Battlefield 6" }); is("gra", [s.on, s.locked, s.says, s.spots], [true, false, "Odłączone na czas gry: Battlefield 6", []]); await P.shot("t-plyta-gra");
  s = await turn({ on: true, status: "works", trouble: "Inny program właśnie czyta z płyty głównej." }); is("kłopot", [s.locked, s.says], [false, "Inny program właśnie czyta z płyty głównej."]);
  s = await turn({ on: true, status: "trouble", missing: "Nie ma sterownika PawnIO.", trouble: "Nie ma sterownika PawnIO." }); is("sterownik zniknął: wyłączyć da się zawsze", [s.locked, s.buttons], [false, ["Pobierz PawnIO"]]);
  s = await turn({ on: true, status: "trouble" }, { outdated: true, installed: true }); is("starsza wersja przy samej płycie", [s.says, s.buttons, (await P.see()).buttons], ["Pomocnik jest ze starszej wersji Dockyarda", ["Odśwież"], []]);
  await turn({ on: true, status: "works", ...seen }, { ...works(), on: false, status: "off", trouble: "Karta nie chce wrócić do własnego sterowania." }); is("kłopot z kartą widać także po jej wyłączeniu", (await P.see()).says, "Karta nie chce wrócić do własnego sterowania."); await P.set({ trouble: null });
  s = await turn({ on: true, status: "trouble" }, { ...works(), outdated: true, support: "Ta karta nie pozwala programom sterować wentylatorem." }); is("nieaktualny pomocnik i karta, której nie da się sterować", [s.buttons, (await P.see()).buttons], [["Odśwież"], []]); await P.set({ support: null });
  s = await turn({ on: true, status: "works", ...seen, fans: seen.fans.map((fan) => ({ ...fan, rpm: null, speed: null })) }); is("chwilowy brak odczytu to nie puste gniazda", [s.spots.length, s.spots[7], s.idle], [12, "Wentylator procesora –", ""]);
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
console.log(logs.flat().filter((l) => !l.includes("favicon"))); end();
