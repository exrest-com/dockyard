// The Files window when things take time: operations that end after the person has moved on, held keys, the late naming.
import { end, sleep } from "./preview.mjs"; import { at, check, CTRL, files, finish, SHIFT } from "./files-disk.mjs";
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const picked = (T) => T.run(`return picked()`);
const names = (T, path) => T.run(`return disk.names(${JSON.stringify(path)})`);
const naming = (T) => T.run(`return $1(".it input")?.ariaLabel ?? ""`);
const acts = (T, what) => T.run(`return acts().filter((a) => a.what === ${JSON.stringify(what)}).length`);
const toast = (T) => T.run(`return $1("#toast").hidden ? "" : $1("#toast span").textContent`);
const slow = (T, ms) => T.run(`window.acting = ${ms}`);
/** One window with its checks. An error in it does not silence the rest. */
const part = (run) => run().catch((e) => check("the checks ran to the end", false, e.message.slice(0, 300)));
const item = (T, text) => T.tap(`$$(".menu button").find((n) => n.querySelector(".words").textContent === ${JSON.stringify(text)})`);
const show = (T, path, select) => T.run(`fire("files-go", ${JSON.stringify({ path, select })})`);

await part(async () => { // ---- 1, 8: the end of an operation does not take away a newer choice ----
  const T = await files({ start: { place: at("Pobrane") } }); await slow(T, 400);
  await T.on("czcionki.zip"); await T.key("c", CTRL); await T.key("v", CTRL); await sleep(600); check("nothing touched meanwhile: the copy is selected", same(await picked(T), ["czcionki (2).zip"]), await picked(T));
  await T.key("v", CTRL); await T.on("poranek.jpg"); await sleep(600); check("a file chosen during a copy stays chosen", same(await picked(T), ["poranek.jpg"]) && (await names(T, at("Pobrane"))).includes("czcionki (3).zip"), await picked(T));
  await T.key("v", CTRL); await T.key("Escape"); await sleep(600); check("so does an empty choice", !(await picked(T)).length, await picked(T));
  await T.key("v", CTRL); await T.go(at("Wideo")); await T.go(at("Pobrane")); await T.on("umowa najmu.pdf"); await sleep(500); check("and one made after leaving and coming back", same(await picked(T), ["umowa najmu.pdf"]), await picked(T));
  await T.on("umowa najmu.pdf"); await T.key("Delete"); await T.on("budżet 2027.xlsx"); await sleep(600); check("Delete does not move the choice of another file", same(await picked(T), ["budżet 2027.xlsx"]), await picked(T));
  await T.on("zachód słońca.jpg"); await T.key("Delete"); await T.key("Escape"); await sleep(600); check("nor chooses the next one after Escape", !(await picked(T)).length, await picked(T));

  await T.on("lista zakupów.docx"); await T.key("F2"); await T.type("zakupy"); await T.on("budżet 2027.xlsx"); await sleep(600); check("a name ended with a click elsewhere: that file stays chosen", (await names(T, at("Pobrane"))).includes("zakupy.docx") && same(await picked(T), ["budżet 2027.xlsx"]), await picked(T));
  await T.on("zakupy.docx"); await T.key("F2"); await T.type("spis"); await T.tap(`$1("#search")`); await sleep(600); check("ended by going to another field: nothing gets chosen", (await names(T, at("Pobrane"))).includes("spis.docx") && !(await picked(T)).length && (await T.run(`return document.activeElement.id`)) === "search", await picked(T));
  await T.on("spis.docx"); await T.key("F2"); await T.type("poranek.jpg"); await T.key("a", CTRL); await T.type("poranek.jpg"); await T.on("dolina.mp4"); await sleep(600); check("a taken name ended with a click: a sentence, and the choice stays", same(await picked(T), ["dolina.mp4"]) && !(await naming(T)) && (await toast(T)).startsWith("Plik o tej nazwie"), [await picked(T), await naming(T), await toast(T)]);
  await T.key("Escape"); await T.on("spis.docx"); await T.key("F2"); await T.type("lista"); await T.key("Enter"); await T.on("dolina.mp4"); await sleep(600); check("Enter and then a click: the click wins", same(await picked(T), ["dolina.mp4"]), await picked(T));

  await T.on("dolina.mp4", { button: "right" }); await T.run(`const { choose } = await import("/files-state.js"); choose([item("poranek.jpg").entry.path])`); await item(T, "Zmień nazwę"); check("renaming from the menu is for the file of the menu", (await naming(T)) === "Nowa nazwa: dolina.mp4" && same(await picked(T), ["dolina.mp4"]), [await naming(T), await picked(T)]); await T.key("Escape");
  await T.key("n", CTRL | SHIFT); await T.on("poranek.jpg"); await sleep(600); check("a new folder does not start renaming another file", !(await naming(T)) && same(await picked(T), ["poranek.jpg"]), [await naming(T), await picked(T)]); await T.key("Escape");
  await T.key("n", CTRL | SHIFT); await sleep(600); check("an undisturbed one is named at once", (await naming(T)) === "Nowa nazwa: Nowy folder (2)", await naming(T)); await T.key("Escape");

  // ---- 2: held keys ----
  await slow(T, 0); const bin = () => T.run(`return disk.bin.length`), full = await bin();
  await T.on("poranek.jpg"); await T.hold("Delete"); await sleep(150); check("held Delete removes one file", (await bin()) === full + 1, (await bin()) - full);
  await T.key("Delete"); await sleep(120); check("another press removes the next", (await bin()) === full + 2, (await bin()) - full);
  const binned = await bin(); await T.hold("z", CTRL); await sleep(150); check("held Ctrl+Z takes back one change", (await bin()) === binned - 1, binned - (await bin()));
  await T.go(at("Obrazy", "Ekran")); await T.hold("v", CTRL); await sleep(150); check("held Ctrl+V pastes once", (await names(T, at("Obrazy", "Ekran"))).length === 1, await names(T, at("Obrazy", "Ekran")));
  await T.go(at("Obrazy", "Wakacje 2026")); await T.on("bilety.pdf"); await T.hold("Enter"); check("held Enter opens once", (await T.run(`return sent("files_run").length`)) === 1, await T.run(`return sent("files_run").length`));
  await T.key("F2"); await T.hold("Enter"); check("Enter held after a name does not open the file", (await T.run(`return sent("files_run").length`)) === 1 && !(await naming(T)));
  await T.key("Home"); await T.hold("ArrowRight", 0, 2); check("held arrows go on", same(await picked(T), ["las.jpg"]), await picked(T)); await T.hold(" "); check("held Space opens the preview and leaves it", !(await T.run(`return $1("#peek").hidden`))); await T.key("Escape");
  await slow(T, 400); const before = await acts(T, "delete"); await T.on("kolacja.jpg"); await T.key("Delete"); await T.on("las.jpg"); await T.key("Delete"); check("a second Delete waits for the first", (await acts(T, "delete")) === before + 1, (await acts(T, "delete")) - before); await sleep(500); await T.key("Delete"); check("and works after it", (await acts(T, "delete")) === before + 2 && same(await T.run(`return acts().at(-1).paths.map((p) => p.split("\\\\").at(-1))`), ["las.jpg"])); await sleep(500);

});

await part(async () => { // ---- 3: the late naming after a second click ----
  const T = await files({ start: { place: at("Obrazy", "Wakacje 2026") } }); const name = async (what) => T.run(`return box(item(${JSON.stringify(what)}).querySelector(".name"))`), twice = async (what) => { await T.on(what); await sleep(550); const { x, y } = await name(what); await T.click(x, y); };
  await twice("miasteczko.jpg"); await T.key("ArrowRight"); await sleep(650); check("a key calls it off", !(await naming(T)), await naming(T)); await T.key("Escape");
  await twice("miasteczko.jpg"); await T.run(`const { choose } = await import("/files-state.js"); choose([item("zatoka.jpg").entry.path])`); await sleep(650); check("so does another choice", !(await naming(T)), await naming(T)); await T.key("Escape");
  await twice("miasteczko.jpg"); await show(T, at("Dokumenty"), at("Dokumenty", "plan.txt")); await sleep(650); check("and another folder", !(await naming(T)) && same(await picked(T), ["plan.txt"]), await naming(T)); await T.key("Escape");
});
finish(); end();
