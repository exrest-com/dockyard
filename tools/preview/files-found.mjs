// The Files window: the browser's own shortcuts, files from other programs, searching, and files newer than what the window remembers.
import { end, sleep } from "./preview.mjs"; import { at, check, CTRL, files, finish, SHIFT } from "./files-disk.mjs";
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const picked = (T) => T.run(`return picked()`);
const names = (T, path) => T.run(`return disk.names(${JSON.stringify(path)})`);
const naming = (T) => T.run(`return $1(".it input")?.ariaLabel ?? ""`);
const toast = (T) => T.run(`return $1("#toast").hidden ? "" : $1("#toast span").textContent`);
/** One window with its checks. An error in it does not silence the rest. */
const part = (run) => run().catch((e) => check("the checks ran to the end", false, e.message.slice(0, 300)));
const show = (T, path, select) => T.run(`fire("files-go", ${JSON.stringify({ path, select })})`);

await part(async () => { // ---- 4: a program that only wants to move ----
  const T = await files({ start: { place: at("Wideo") } }); const spot = await T.run(`return box($1(".roll"))`);
  await T.run(`window.effect = ""; addEventListener("dragover", (e) => (effect = e.dataTransfer.dropEffect))`); const seen = async (mask) => { await T.drag("dragEnter", spot, 0, mask); await T.drag("dragOver", spot, 0, mask); await sleep(40); const got = await T.run(`return [effect, $1("#hint").hidden].join()`); await T.drag("dragCancel", spot, 0, mask); return got; };
  check("only moving allowed: refused", (await seen(16)) === "none,true", await seen(16)); check("links and copies are fine", (await seen(2)) === "link,false" && (await seen(18)) === "link,false" && (await seen(17)) === "copy,false", [await seen(2), await seen(18), await seen(17)]);
  await T.drag("dragEnter", spot, 0, 16); await T.drag("dragOver", spot, 0, 16); await T.drag("drop", spot, 0, 16); await sleep(150); check("and a drop does nothing", (await T.run(`return sent("post").length + acts().length`)) === 0);

  // ---- 5: the browser's own shortcuts ----
  await T.go(at("Dokumenty")); await T.run(`window.keysSeen = []; addEventListener("keydown", (e) => setTimeout(() => keysSeen.push([e.key, e.defaultPrevented])), true)`);
  const F = [["F5"], ["F5", CTRL], ["r", CTRL], ["r", CTRL | SHIFT], ["p", CTRL], ["g", CTRL], ["F7"], ["s", CTRL], ["u", CTRL], ["F3"], ["f", CTRL]];
  const through = async () => { await T.run(`keysSeen.length = 0`); for (const [key, how] of F) await T.key(key, how); return T.run(`return keysSeen.filter(([, stopped]) => !stopped).map(([key]) => key)`); };
  const focus = () => T.run(`return document.activeElement.id`), reads = () => T.run(`return sent("files_list").length`);
  let was = await reads(); check("on the list none of them reaches the browser", same(await through(), []) && (await reads()) >= was + 4 && (await focus()) === "search");
  was = await reads(); check("nor in the search field", same(await through(), []) && (await reads()) >= was + 4 && (await focus()) === "search", (await reads()) - was);
  await T.type("plan"); await T.run(`keysSeen.length = 0`); await T.key("a", CTRL); await T.key("c", CTRL); check("but editing keys still work in it", (await T.run(`return keysSeen.every(([, stopped]) => !stopped) && getSelection().toString()`)) === "plan"); await T.key("Escape"); await sleep(100);
  await T.key("l", CTRL); was = await reads(); await T.key("F5"); check("F5 in the address field refreshes and the text stays", (await reads()) === was + 1 && (await focus()) === "address"); check("none gets through there either", same(await through(), []));
  await T.on("plan.txt"); await T.key("F2"); await T.run(`keysSeen.length = 0`); was = await reads(); await T.key("F5"); await T.key("p", CTRL); check("nor while naming", (await T.run(`return keysSeen.every(([, stopped]) => stopped)`)) && (await reads()) > was && (await naming(T)) === "Nowa nazwa: plan.txt", await naming(T)); await T.key("Escape");
  await T.key(" "); await sleep(150); was = await reads(); await T.key("F5"); check("F5 works under the preview", (await reads()) === was + 1 && !(await T.run(`return $1("#peek").hidden`))); check("Ctrl+F leaves the preview for the search", same(await through(), []) && (await T.run(`return $1("#peek").hidden`)) && (await focus()) === "search", await focus()); await T.key("Escape");

});

await part(async () => { // ---- 6: searching the whole computer ----
  const T = await files({ start: { place: at("Dokumenty") } });
  await T.go("computer:"); await T.key("f", CTRL); await T.type("zapis"); await sleep(400); const hits = await T.run(`return $$(".it").map((n) => n.entry.name)`);
  check("This computer looks inside the drives", hits.includes("Zapisy") && hits.includes("zapis 1.zip") && (await T.run(`return sent("files_find").at(-1).path`)) === "computer:", hits); await T.shot("fl-computer");
  await T.on("zapis 1.zip"); await T.key("F2"); check("and the results are ordinary files", (await naming(T)) === "Nowa nazwa: zapis 1.zip"); await T.key("Escape"); await T.key("Delete"); await sleep(150); check("which can go to the bin", !(await names(T, "D:\\Zapisy")).includes("zapis 1.zip")); await T.key("z", CTRL); await sleep(100);

});

await part(async () => { // ---- 9: a quick Enter in the search ----
  const T = await files({ start: { place: at("Dokumenty") } }); const focus = () => T.run(`return document.activeElement.id`);
  await T.go(at("Dokumenty")); await T.key("f", CTRL); await T.type("n"); await sleep(400); await T.run(`window.findWait = 200`); await T.key("a", CTRL); await T.type("skrypt"); await T.key("Enter"); check("Enter does not choose from the old list", !(await picked(T)).length, await picked(T)); await sleep(350);
  check("and takes the first of its own results", same(await picked(T), ["skrypt.js"]) && (await T.run(`return document.activeElement.className`)) === "roll", await picked(T));
  await T.key("f", CTRL); await T.type("plan"); await T.key("Enter"); await T.type(".txt"); await sleep(600); check("typing on calls it off", !(await picked(T)).length && (await focus()) === "search", await picked(T));
  await T.key("a", CTRL); await T.type("nic takiego"); await T.key("Enter"); await sleep(400); check("with no results the keyboard stays in the field", (await focus()) === "search"); await T.key("Escape"); await T.run(`window.findWait = 0`);
  await T.go("recent:"); await T.on("zachód słońca.jpg"); await T.key("f", CTRL); await T.type("o"); await T.key("Enter"); await sleep(100); const top = await T.run(`return $$(".it").sort((a, b) => a.ariaPosInSet - b.ariaPosInSet)[0].entry.name`);
  check("the same in Recent, where the page searches by itself", top !== "zachód słońca.jpg" && same(await picked(T), [top]), [top, await picked(T)]);

});

await part(async () => { // ---- 11: half-done operations among the results ----
  const T = await files({ start: { place: at("Pobrane") } });
  await T.go(at("Pobrane")); await T.key("f", CTRL); await T.type("raport"); await sleep(350); const all = async () => (await T.run(`return $$(".it").map((n) => n.entry.name)`)).sort();
  await T.tap(`$1(".roll")`, { button: "left" }); await T.key("a", CTRL); await T.run(`window.partly = 1`); await T.key("Delete"); await sleep(400); check("what was left in place stays among the results", (await all()).length === 2 && (await toast(T)).includes("Część została na swoim miejscu"), [await all(), await toast(T)]);
  await T.key("z", CTRL); await sleep(300); await T.key("f", CTRL); await T.key("a", CTRL); await T.type("faktur"); await sleep(400); const many = (await all()).length; await T.on("Faktury"); await T.key("Delete"); await sleep(200); check("with a folder goes everything in it", many > 5 && (await all()).length === 0, [many, await all()]);
  await T.key("Escape"); await T.run(`window.partly = 1`); await T.key("z", CTRL); await sleep(200); check("a partly undone change says so", (await toast(T)) === "Cofnięto tylko część zmian.", await toast(T));
  await T.run(`disk.add(disk.file("dane.", 5), disk.HOME + "\\\\Pobrane"); disk.change(disk.HOME + "\\\\Pobrane")`); await sleep(100); await T.on("dane."); await T.key("Delete"); await sleep(120); check("a name with a dot at the end: the whole sentence", (await toast(T)).endsWith("więc nic nie zostało zmienione.") && (await T.run(`const n = $1("#toast span"); return n.scrollWidth <= n.clientWidth + 1 && box($1("#toast")).bottom <= innerHeight`))); await T.shot("fl-dot");
});

await part(async () => { // ---- 12, 13: a file newer than what the window remembers ----
  const T = await files({ start: { place: at("Archiwum"), options: { tiles: "list" } } });
  const visible = (name) => T.run(`const n = item(${JSON.stringify(name)}); if (!n) return false; const a = box(n), b = box($1(".roll")); return a.top >= b.top - 1 && a.bottom <= b.bottom + 1`);
  await T.run(`disk.add(disk.file("skan 9999.jpg", 5), disk.HOME + "\\\\Archiwum")`); await show(T, at("Archiwum"), at("Archiwum", "skan 9999.jpg")); await sleep(300); check("Show in folder finds a fresh file in the open folder", same(await picked(T), ["skan 9999.jpg"]) && (await visible("skan 9999.jpg")), await picked(T));
  await T.key("Home"); await T.go(at("Wideo")); await T.run(`disk.add(disk.file("skan 9998.jpg", 5), disk.HOME + "\\\\Archiwum")`); await show(T, at("Archiwum"), at("Archiwum", "skan 9998.jpg")); await sleep(300); check("and in one it remembers", same(await picked(T), ["skan 9998.jpg"]) && (await visible("skan 9998.jpg")), await picked(T));
  await T.key("Home"); await show(T, at("Archiwum"), at("Archiwum", "skan 9997.jpg")); await sleep(200); await T.run(`disk.add(disk.file("skan 9997.jpg", 5), disk.HOME + "\\\\Archiwum"); disk.change(disk.HOME + "\\\\Archiwum")`); await sleep(200); check("a file that comes a moment later is shown too", same(await picked(T), ["skan 9997.jpg"]) && (await visible("skan 9997.jpg")), await picked(T));
  await show(T, at("Archiwum"), at("Archiwum", "skan 9996.jpg")); await sleep(200); await T.key("Home"); await T.run(`disk.add(disk.file("skan 9996.jpg", 5), disk.HOME + "\\\\Archiwum"); disk.change(disk.HOME + "\\\\Archiwum")`); await sleep(200); check("unless something else was chosen", same(await picked(T), ["skan 1.jpg"]), await picked(T));
  await T.calm(); await T.key("Home"); await T.run(`disk.add(disk.file("skan 9999b.jpg", 5), disk.HOME + "\\\\Archiwum")`); await show(T, at("Archiwum"), at("Archiwum", "skan 9999b.jpg")); await sleep(300); check("with animations turned off too", same(await picked(T), ["skan 9999b.jpg"]) && (await visible("skan 9999b.jpg")), await picked(T));

  await T.run(`disk.find("D:").kind = "removable"; dispatchEvent(new Event("focus"))`); await sleep(150); await T.go("D:\\"); await T.run(`disk.add(disk.file("z kamery.jpg", 5), "D:")`); await T.go("D:\\"); check("a removable drive is read again", await T.run(`return Boolean(item("z kamery.jpg"))`));
  await T.go(at("Wideo")); const reads = () => T.run(`return sent("files_list").length`), was = await reads(); await T.go(at("Wideo")); check("a watched folder is not", (await reads()) === was);

  await T.go(at("Pobrane", "ZDJCIA~1")); check("a short name becomes the long one", (await T.run(`const { state } = await import("/files-state.js"); return state.path`)) === at("Pobrane", "Zdjęcia z gór") && (await T.run(`return where()`)) === "Zdjęcia z gór");
  await T.run(`slowly[disk.HOME + "\\\\Pobrane\\\\ZDJCIA~1"] = 400`); await T.go(at("Wideo")); await T.go(at("Pobrane", "ZDJCIA~1")); await sleep(400); await T.on("góry 1.jpg"); await T.key("c", CTRL); await T.key("v", CTRL); await sleep(150); check("also when the folder answers late", same(await picked(T), ["góry 1 (2).jpg"]) && (await T.run(`return sent("files_watch").at(-1).paths.join()`)) === at("Pobrane", "Zdjęcia z gór"), [await picked(T), await T.run(`return sent("files_watch").at(-1).paths`)]);
});
finish(); end();
