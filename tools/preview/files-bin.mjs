// The Recycle Bin in the Files window: the bar over the list, deleting for good with a question first, and emptying.
import { end } from "./preview.mjs"; import { at, check, CTRL, files, finish } from "./files-disk.mjs";
const NAMES = ["poranek.jpg", "umowa najmu.pdf", "nocny szlak.jpg", "stary bilet.pdf", "raport 9.pdf"];

for (const look of ["tiles", "columns"]) {
  const T = await files({ look, start: { place: at("Pobrane") } });
  const left = () => T.run(`return disk.bin.length`), asked = () => T.run(`return $1("#sure").open`), toast = () => T.run(`return $1("#toast").hidden ? "" : $1("#toast").textContent`);
  const bar = () => T.run(`return $1("#binned").hidden ? null : [$1("#binned .words").textContent, ...$$("#binned button").filter((n) => n.offsetWidth).map((n) => n.textContent)].join("|")`);
  const erased = () => T.run(`return sent("files_erase").length`);
  /** In the bar over the list, in the question or in the menu. */
  const press = async (where, text) => { await T.tap(`$$("${where} button").find((n) => (n.querySelector(".words") ?? n).textContent === ${JSON.stringify(text)})`); await T.nap(150); };
  /** Yes works only after a moment, so that nobody presses it by accident. */
  const agree = async () => { await T.nap(650); await press("#sure", "Usuń na zawsze"); };
  const fill = async (names) => { await T.run(`return __TAURI__.core.invoke("files_act", { act: { what: "delete", paths: ${JSON.stringify(names.map((name) => at("Pobrane", name)))} } })`); await T.go("bin:"); };
  const say = (text) => `${look}: ${text}`;

  check(say("no bar in an ordinary folder"), (await bar()) === null);
  await T.go("bin:"); check(say("no bar over an empty bin"), (await bar()) === null, await bar());
  await T.go(at("Pobrane")); await fill(NAMES);
  check(say("the bar counts and offers to empty"), (await bar()) === "5 pozycji|Opróżnij Kosz", await bar());
  await T.on("stary bilet.pdf"); check(say("with something chosen it offers more"), (await bar()) === "Zaznaczono 1 z 5|Przywróć|Usuń na zawsze|Opróżnij Kosz", await bar()); await T.shot(`fb-${look}`);

  // ---- the question ----
  await T.key("Delete"); await T.nap(250);
  check(say("Delete asks first, and the keyboard is on Cancel"), (await asked()) && (await erased()) === 0 && (await T.run(`return document.activeElement.textContent`)) === "Anuluj" && (await T.run(`return $1("#sure h3").textContent`)) === "Usunąć na zawsze: „stary bilet.pdf”?", await T.run(`return $1("#sure").textContent`)); await T.shot(`fb-ask-${look}`);
  await T.key("Escape"); await T.nap(80); check(say("Escape means no and keeps the choice"), !(await asked()) && (await erased()) === 0 && (await T.run(`return picked().join()`)) === "stary bilet.pdf");
  await T.hold("Delete"); await T.key("Enter"); await T.nap(80); check(say("Enter alone means no"), !(await asked()) && (await erased()) === 0);
  await T.key("Delete"); await T.key("a", CTRL); await T.key("Delete"); await T.nap(700); await T.click(12, 400); await T.nap(80);
  check(say("a click beside means no, and the list below does not listen"), !(await asked()) && (await erased()) === 0 && (await T.run(`return picked().length`)) === 1, await T.run(`return [$1("#sure").open, picked()]`));
  await T.on("stary bilet.pdf", { button: "right" }); await press(".menu", "Usuń na zawsze…"); const open = await asked(); await T.go(at("Pobrane"));
  check(say("going elsewhere takes the question away"), open && !(await asked()) && (await erased()) === 0); await T.go("bin:");

  await T.on("stary bilet.pdf"); await T.key("Delete"); await T.nap(50); const { x: yes, y: line } = await T.box(`$1("#sure .main")`); await T.click(yes, line, { count: 2 }); await T.nap(100);
  check(say("a click that comes too early is not a yes"), (await asked()) && (await erased()) === 0); await T.key("Escape"); await T.nap(80);
  await T.run(`setTimeout(() => document.querySelector("#binned .some button:last-child").click(), 0)`); await T.nap(800); await T.mouse("mousePressed", yes, line, { clickCount: 2 }); await T.mouse("mouseReleased", yes, line, { clickCount: 2 }); await T.nap(100);
  check(say("neither is the second half of a double click"), (await asked()) && (await erased()) === 0); await T.key("Escape"); await T.nap(80);

  // ---- deleting ----
  await T.on("stary bilet.pdf"); await press("#binned", "Usuń na zawsze"); await agree();
  check(say("only the chosen thing is gone"), (await left()) === 4 && !(await T.run(`return disk.bin.some(({ node }) => node.name === "stary bilet.pdf")`)) && (await toast()) === "Usunięto na zawsze: 1" && (await bar()) === "4 pozycje|Opróżnij Kosz", [await toast(), await bar()]);
  await T.key("f", CTRL); await T.type("raport"); await T.nap(350); await T.on("raport 9.pdf"); await press("#binned", "Usuń na zawsze"); await agree();
  check(say("it works among the results of a search"), (await left()) === 3 && !(await T.run(`return Boolean(item("raport 9.pdf"))`))); await T.go(at("Pobrane")); await T.go("bin:");
  await T.on("poranek.jpg"); await T.key("a", CTRL); await T.run(`window.keeps = 1`); await press("#binned", "Usuń na zawsze");
  check(say("everything chosen: the question says how many"), (await T.run(`return $1("#sure h3").textContent`)) === "Usunąć na zawsze: 3 pozycje?", await T.run(`return $1("#sure").textContent`)); await agree();
  check(say("what could not be deleted is mentioned"), (await left()) === 1 && (await toast()) === "Usunięto na zawsze: 2. Reszta została w Koszu.", await toast());

  await T.go(at("Pobrane")); await fill(["raport 10.pdf"]); await T.key("f", CTRL); await T.type("raport"); await T.nap(350); await T.on("raport 10.pdf"); await T.run(`slowly["bin:"] = 100`); const before = (await T.run(`return acts().length`));
  const { x: rx, y: ry } = await T.box(`$1("#binned .some button")`); await T.click(rx, ry, { count: 2 }); await T.nap(350);
  check(say("restoring among results takes it off the list, and a double click does it once"), !(await T.run(`return Boolean(item("raport 10.pdf"))`)) && (await T.run(`return acts().length`)) === before + 1 && (await toast()).endsWith("Cofnij"), await toast());
  await T.run(`slowly["bin:"] = 0`); await T.go(at("Pobrane")); await T.go("bin:");

  // ---- emptying ----
  await T.run(`window.refused = true`); await press("#binned", "Opróżnij Kosz"); check(say("no in the question of Windows changes nothing"), (await left()) === 1 && (await bar()) !== null, await bar());
  await T.run(`window.refused = false`); await press("#binned", "Opróżnij Kosz"); check(say("emptying leaves nothing, and the bar goes away"), (await left()) === 0 && (await bar()) === null && (await T.run(`return $1(".note").textContent`)) === "Kosz jest pusty.", await bar());
  await T.go(at("Pobrane")); await fill(["dolina.mp4"]); const { x, y } = await T.run(`const r = box($1(".roll")); return { x: r.right - 8, y: r.bottom - 8 }`); await T.click(x, y, { button: "right" }); await press(".menu", "Opróżnij Kosz…");
  check(say("the menu of an empty place empties it too"), (await left()) === 0);
}

{ const T = await files({ w: 640, h: 480, start: { place: at("Pobrane") } });
  await T.on("poranek.jpg"); await T.key("Delete"); await T.nap(100); await T.go("bin:"); await T.on("poranek.jpg"); await T.shot("fb-narrow");
  check("the bar fits in a narrow window", await T.run(`const r = box($1("#binned")); return $$("#binned button").every((n) => box(n).right <= r.right + 1) && $1("#binned").scrollWidth <= $1("#binned").clientWidth`));
}
end();
finish();
