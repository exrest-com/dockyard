// The Files window: dragging in both directions, the macOS columns, the views of both looks, themes and the smallest window. Screenshots are fm-*.png.
import { end, sleep } from "./preview.mjs"; import { ALT, at, check, CTRL, files, finish, SHIFT } from "./files-disk.mjs";
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const picked = (T) => T.run(`return picked()`);
const names = (T, path) => T.run(`return disk.names(${JSON.stringify(path)})`);
const last = (T) => T.run(`const a = acts().at(-1); return a ? [a.what, a.paths?.map((p) => p.split("\\\\").at(-1)).join("+"), a.to?.split("\\\\").at(-1)].join() : ""`);
const place = (T, name) => T.box(`$$(".place").find((n) => n.querySelector(".words").textContent === ${JSON.stringify(name)})`);
const hint = (T) => T.run(`return $1("#hint").hidden ? "" : $1("#hint").textContent`);
const count = (T) => T.run(`return acts().length`);

{ // ---- dragging, Dockyard ----
  const T = await files({ start: { place: at("Pobrane") } });
  await T.on("poranek.jpg"); await T.on("umowa najmu.pdf", { modifiers: CTRL }); await T.pull("poranek.jpg");
  check("dragging a chosen file takes all the chosen ones, through Windows", same(await T.run(`return sent("files_drag").map((a) => a.paths.length)`), [2]) && (await T.run(`return disk.dragging()`)));
  await T.over(await T.spot("Faktury")); check("the folder under the pointer lights up and says what will happen", (await T.run(`return item("Faktury").classList.contains("over")`)) && (await hint(T)) === "Przenieś do „Faktury”", await hint(T)); await T.shot("fm-over");
  await T.over(await T.spot("Faktury"), CTRL); check("Ctrl means a copy", (await hint(T)) === "Kopiuj do „Faktury”", await hint(T));
  await T.drop(await T.spot("Faktury")); await T.let(); check("dropped on a folder they move", (await last(T)) === "move,poranek.jpg+umowa najmu.pdf,Faktury" && (await names(T, at("Pobrane", "Faktury"))).includes("poranek.jpg") && !(await names(T, at("Pobrane"))).includes("poranek.jpg"), await last(T));
  await T.key("z", CTRL); await sleep(120); check("and undo brings them back", (await names(T, at("Pobrane"))).includes("poranek.jpg") && same((await picked(T)).sort(), ["poranek.jpg", "umowa najmu.pdf"]), await picked(T));

  const before = await count(T);
  await T.pull("Faktury"); await T.over(await T.spot("Faktury")); const self = await hint(T); await T.drop(await T.spot("Faktury")); await T.let("none"); check("a folder cannot go into itself", self === "" && (await count(T)) === before, self);
  await T.pull("Faktury"); await T.drop(await T.spot("czcionki.zip")); await T.let("none"); check("a drop in the same folder does nothing", (await count(T)) === before);
  await T.pull("budżet 2027.xlsx"); await T.drop(await place(T, "Dokumenty")); await T.let(); check("onto a place in the side panel", (await last(T)) === "move,budżet 2027.xlsx,Dokumenty", await last(T));
  await T.pull("dolina.mp4"); await T.over(await place(T, "Gry")); check("another drive copies", (await hint(T)).startsWith("Kopiuj do"), await hint(T)); await T.drop(await place(T, "Gry")); await T.let("copy"); check("and the file is in both", (await names(T, "D:\\")).includes("dolina.mp4") && (await names(T, at("Pobrane"))).includes("dolina.mp4"));
  await T.pull("dolina.mp4"); await T.drop(await place(T, "Gry"), SHIFT); await T.let(); check("Shift moves even there", !(await names(T, at("Pobrane"))).includes("dolina.mp4"));
  await T.pull("czcionki.zip"); await T.over(await place(T, "Kosz")); const bin = await hint(T); await T.drop(await place(T, "Kosz")); await T.let(); check("onto the bin", bin === "Do kosza" && (await T.run(`return disk.bin.length`)) === 1, bin);
  await T.go(at("Pobrane", "Faktury")); await T.pull("faktura 1.pdf"); await T.drop(await T.box(`$$("#crumbs .crumb")[1]`)); await T.let(); check("onto a crumb", (await names(T, at("Pobrane"))).includes("faktura 1.pdf"));

  await T.go(at("Pobrane")); await T.pull("poranek.jpg"); await T.run(`window.held = new Promise((done) => addEventListener("dragenter", () => { const start = performance.now(), look = setInterval(() => { const ms = performance.now() - start; if (where() !== "Pobrane" || ms > 5000) { clearInterval(look); done(ms); } }, 10); }, { once: true }))`);
  await T.over(await T.spot("Projekt domu")); const held = await T.run(`return window.held`); check("holding over a folder opens it", held > 600 && held < 5000 && (await T.run(`return where()`)) === "Projekt domu", [held, await T.run(`return where()`)]);
  const free = await T.run(`const r = box($1(".roll")); return { x: r.right - 20, y: r.bottom - 60 }`); await T.drop(free); await T.let(); check("and the files can be put there", (await names(T, at("Pobrane", "Projekt domu"))).includes("poranek.jpg") && same(await picked(T), ["poranek.jpg"]), await picked(T));
  await T.go(at("Pobrane", "Zdjęcia z gór")); await T.pull("góry 1.jpg"); const low = await T.run(`const r = box($1(".roll")); return { x: r.x, y: r.bottom - 6 }`); await T.run(`const roll = $1(".roll"), by = roll.scrollBy; window.rolls = 0; roll.scrollBy = function (...step) { rolls++; by.apply(this, step); }`); await T.over(low);
  const rolled = await T.run(`for (let i = 0; i < 300 && rolls < 12; i++) await new Promise((r) => setTimeout(r, 10)); return $1(".roll").scrollTop`); await T.let("none");
  // Only our own steps are counted: the browser rolls the list too, and here it never learns that Windows took the files away.
  const steps = await T.run(`return rolls`); await sleep(150); check("the list rolls at its edge, and stops after the drag", rolled > 60 && steps >= 12 && steps === (await T.run(`return rolls`)), [rolled, steps, await T.run(`return rolls`)]);

  // from outside: the page learns the paths only after the drop
  await T.go(at("Wideo")); const spot = await T.run(`return box($1(".roll"))`); await T.over(spot); check("files from the desktop: the folder lights up", (await hint(T)) === "Upuść w „Wideo”" && (await T.run(`return $1(".roll").classList.contains("over")`)), await hint(T));
  await T.drop(spot); check("from another drive they are copied and selected", (await last(T)) === "copy,instalator.exe,Wideo" && same(await picked(T), ["instalator.exe"]) && (await names(T, "D:\\")).includes("instalator.exe"), await last(T));
  await T.run(`outside = [disk.HOME + "\\\\Pulpit\\\\notatki.txt"]`); await T.drop(spot); check("from the same drive they are moved", (await last(T)) === "move,notatki.txt,Wideo" && !(await names(T, at("Pulpit"))).includes("notatki.txt"), await last(T));
  await T.go("recent:"); await T.over(spot); check("nothing can be put into Recent", (await hint(T)) === ""); await T.drag("dragCancel", spot);
}

{ // ---- macOS: columns ----
  const C = await files({ look: "columns", start: { place: at("Obrazy") } });
  const columns = () => C.run(`return $$(".view .roll").map((n) => n.ariaLabel).join(">")`);
  await C.on("Wakacje 2026"); await sleep(120); check("a chosen folder opens in the next column", (await columns()) === "Obrazy>Wakacje 2026", await columns());
  await C.on("zatoka.jpg"); await sleep(300); check("a chosen file shows on the right", (await C.run(`return [where(), $1(".see h3").textContent, $1(".past")?.entry.name, ...picked()].join()`)) === "Wakacje 2026,zatoka.jpg,Wakacje 2026,zatoka.jpg"); await C.shot("fm-columns");
  check("the bottom shows the whole path", (await C.run(`return $$("footer .crumb").map((n) => n.textContent).join(">")`)) === "Windows>Users>Someone>Obrazy>Wakacje 2026");
  await C.key("ArrowLeft"); await sleep(80); check("left goes to the column before", same(await picked(C), ["Wakacje 2026"]) && (await columns()) === "Obrazy>Wakacje 2026", [await picked(C), await columns()]);
  await C.key("ArrowRight"); await sleep(80); check("right goes in", same(await picked(C), ["Film z drona"]) && (await C.run(`return where()`)) === "Wakacje 2026"); await sleep(80); check("and shows what is inside", (await columns()) === "Obrazy>Wakacje 2026>Film z drona", await columns());
  await C.key("ArrowUp", ALT); await sleep(100); check("up in columns", (await C.run(`return where()`)) === "Obrazy");
  await C.run(`disk.add(disk.file("nowy.jpg", 5), disk.HOME + "\\\\Obrazy\\\\Wakacje 2026"); disk.change(disk.HOME + "\\\\Obrazy\\\\Wakacje 2026")`); await sleep(150); check("a column next door follows the disk too", await C.run(`return Boolean(item("nowy.jpg"))`)); check("all visible folders are watched", (await C.run(`return sent("files_watch").at(-1).paths.length`)) === 2);
  await C.on("tapeta.png"); await C.pull("tapeta.png"); await C.drop(await C.spot("Zapisane")); await C.let(); check("dragging between columns", (await names(C, at("Obrazy", "Zapisane"))).includes("tapeta.png"));
  await C.go("C:\\Users\\Someone\\Obrazy\\Wakacje 2026\\Film z drona"); await sleep(150); check("a deep address brings its own columns", (await columns()).endsWith("Wakacje 2026>Film z drona"), await columns());
  await C.key("f", CTRL); await C.type("lot"); await sleep(350); check("search in columns gives a list", (await C.run(`return [Boolean($1(".heads")), $$(".it").length].join()`)) === "true,1"); await C.shot("fm-search"); await C.key("Escape"); await sleep(120); check("and goes back to columns", (await columns()).endsWith("Film z drona"));
  await C.go(at("Obrazy", "Wakacje 2026")); await C.on("zatoka.jpg");
  for (const [n, name] of [[0, "icons"], [1, "list"], [3, "gallery"]]) { await C.tap(`$$("#views button")[${n}]`); await sleep(350); check(`the ${name} view keeps the selection`, same(await picked(C), ["zatoka.jpg"]) && (await C.run(`return sent("files_options").at(-1).options.columns`)) === name); await C.shot(`fm-${name}`); }
  await C.key("ArrowLeft"); await sleep(200); check("arrows walk along the gallery", (await C.run(`return $1(".stage h3").textContent`)) === "przełęcz.jpg", await C.run(`return $1(".stage h3").textContent`));
  check("window buttons are on the left, red, yellow and green, and grey in a window nobody uses", await C.run(`document.documentElement.classList.remove("idle"); const light = () => $$("#frame button").map((n) => getComputedStyle(n, "::before").backgroundColor).join(" "); await new Promise((r) => setTimeout(r, 200)); const used = light(); dispatchEvent(new Event("blur")); document.documentElement.classList.add("idle"); await new Promise((r) => setTimeout(r, 200)); const grey = light(); document.documentElement.classList.remove("idle");
    return $$("#frame button").map((n) => n.dataset.button).join() === "close,minimize,maximize" && box($1("#frame")).right < 100 && used === "rgb(255, 95, 87) rgb(254, 188, 46) rgb(40, 200, 64)" && grey.startsWith("rgba(255, 255, 255")`));
  for (const name of ["close", "minimize", "maximize"]) await C.tap(`$1('[data-button="${name}"]')`); check("and work", (await C.run(`return sent("files_button").map((a) => a.button).join()`)) === "close,minimize,maximize");
}

// ---- themes and the smallest window ----
const fits = `return [...document.querySelectorAll("header, header *, #places, main, footer, aside")].filter((n) => n.offsetWidth && !n.closest("svg, #crumbs, main > *")).every((n) => { const r = box(n); return r.right <= innerWidth + 1 && r.left >= -1; })`;
for (const [explorer, folder, file] of [["tiles", at("Pobrane"), "poranek.jpg"], ["columns", at("Obrazy", "Wakacje 2026"), "zatoka.jpg"]]) {
  const L = await files({ look: explorer, scheme: "light", start: { place: folder, select: `${folder}\\${file}` } }); await L.shot(`fm-${explorer}-light`);
  for (const scheme of ["dark", "light"]) { const S = await files({ look: explorer, scheme, w: 760, h: 480, start: { place: folder, select: `${folder}\\${file}` } }); await S.shot(`fm-${explorer}-small-${scheme}`); if (scheme === "dark") check(`nothing sticks out of the smallest window (${explorer})`, await S.run(fits)); }
}
finish(); end();
