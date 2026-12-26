// The Files window: choosing, copying, moving, the bin, undo, names, the menu, dragging and the preview. Every check looks at the fake disk.
import { end, sleep } from "./preview.mjs"; import { ALT, at, check, CTRL, files, finish, SHIFT } from "./files-disk.mjs";
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const picked = (T) => T.run(`return picked()`);
const names = (T, path) => T.run(`return disk.names(${JSON.stringify(path)})`);
const undoBar = (T) => T.tap(`$1("#toast button")`).then(() => sleep(120));
/** Presses a menu item with the given text. */
const choose = async (T, text) => { await T.tap(`$$(".menu button").find((n) => n.querySelector(".words").textContent === ${JSON.stringify(text)})`); await sleep(120); };
const menu = (T) => T.run(`return $$(".menu .words").map((n) => n.textContent)`);

{ const T = await files({ start: { place: at("Pobrane"), options: { tiles: "grid" } } });
  // ---- choosing ----
  await T.on("poranek.jpg"); await T.on("budżet 2027.xlsx", { modifiers: SHIFT }); check("Shift takes a range", (await picked(T)).length === 4, await picked(T));
  await T.on("umowa najmu.pdf", { modifiers: CTRL }); check("Ctrl takes one away", !(await picked(T)).includes("umowa najmu.pdf") && (await picked(T)).length === 3, await picked(T));
  await T.key("a", CTRL); check("Ctrl+A takes everything", (await T.run(`return $1(".pile").textContent`)) === "15", await T.run(`return $1(".pile")?.textContent`)); await T.shot("fc-many");
  await T.key("Escape"); check("Escape clears", !(await picked(T)).length);
  await T.on("poranek.jpg"); await T.key("ArrowRight"); check("the right arrow", same(await picked(T), ["umowa najmu.pdf"])); await T.key("ArrowDown"); check("the down arrow keeps the column", same(await picked(T), ["dolina.mp4"]), await picked(T));
  await T.key("Home"); check("Home", same(await picked(T), ["Faktury"]), await picked(T)); await T.key("End"); check("End scrolls to the last", same(await picked(T), ["raport 2.pdf"]) && (await T.run(`const n = box(item("raport 2.pdf")), r = box($1(".roll")); return n.bottom <= r.bottom + 1`)));
  await T.key("d"); await T.key("o"); check("typing letters finds a file", same(await picked(T), ["dolina.mp4"]), await picked(T)); await sleep(850);
  await T.key("r"); const [one] = await picked(T); await sleep(850); await T.key("r"); check("the same letter goes on to the next", (await picked(T))[0] !== one && (await picked(T))[0].startsWith("raport"), [one, await picked(T)]);
  await T.key("Home"); { const a = await T.spot("poranek.jpg"), b = await T.spot("zachód słońca.jpg"); await T.hover(a.left - 3, a.top - 6); await T.mouse("mousePressed", a.left - 3, a.top - 6); for (let i = 1; i <= 5; i++) await T.mouse("mouseMoved", a.left + ((b.x - a.left) * i) / 5, a.top + (60 * i) / 5); await sleep(50); await T.shot("fc-lasso"); const got = await picked(T); await T.mouse("mouseReleased", b.x, a.top + 60); check("a rectangle takes what it touches", same(got, ["poranek.jpg", "umowa najmu.pdf", "zachód słońca.jpg"]) && !(await T.run(`return $1(".lasso")`)), got); }

  // ---- the bin and undo ----
  await T.on("umowa najmu.pdf"); await T.key("Delete"); await sleep(120);
  check("Delete puts it in the bin without asking", !(await names(T, at("Pobrane"))).includes("umowa najmu.pdf") && (await T.run(`return disk.bin.length === 1 && $1("#toast").textContent`)) === "Przeniesiono do Kosza: 1Cofnij");
  check("the keyboard stays in place", same(await picked(T), ["zachód słońca.jpg"]), await picked(T)); await T.shot("fc-toast");
  await undoBar(T); check("Undo brings it back and selects it", (await names(T, at("Pobrane"))).includes("umowa najmu.pdf") && same(await picked(T), ["umowa najmu.pdf"]), await picked(T));
  await T.key("Delete", SHIFT); await sleep(100); check("Shift+Delete also only goes to the bin", (await T.run(`return disk.bin.length`)) === 1 && (await T.run(`return acts().at(-1).what`)) === "delete");
  await T.go("bin:"); await T.on("umowa najmu.pdf", { button: "right" }); check("the menu in the bin", same(await menu(T), ["Przywróć", "Usuń na zawsze…", "Właściwości"]), await menu(T)); await T.shot("fc-bin");
  await choose(T, "Przywróć"); check("restoring empties the bin", (await T.run(`return disk.bin.length`)) === 0 && (await names(T, at("Pobrane"))).includes("umowa najmu.pdf"));

  // ---- copying and names ----
  await T.go(at("Pobrane")); await T.on("poranek.jpg"); await T.key("c", CTRL); await T.go(at("Obrazy", "Ekran")); await T.key("v", CTRL); await sleep(120);
  check("copy and paste", same(await names(T, at("Obrazy", "Ekran")), ["poranek.jpg"]) && same(await picked(T), ["poranek.jpg"]) && (await names(T, at("Pobrane"))).includes("poranek.jpg"));
  await T.key("v", CTRL); await sleep(120); check("a second paste makes another one and selects it", same(await picked(T), ["poranek (2).jpg"]), await picked(T));
  await T.key("x", CTRL); check("a cut file is dimmed", await T.run(`return item("poranek (2).jpg").classList.contains("cut")`)); await T.go(at("Wideo")); await T.key("v", CTRL); await sleep(120);
  check("cut and paste moves", same(await names(T, at("Wideo")), ["poranek (2).jpg"]) && same(await names(T, at("Obrazy", "Ekran")), ["poranek.jpg"]));
  await T.key("z", CTRL); await sleep(120); check("Ctrl+Z undoes it", !(await names(T, at("Wideo"))).length);
  await T.go(at("Obrazy", "Ekran")); await T.on("poranek.jpg"); await T.key("F2");
  check("F2 selects the name without the ending", (await T.run(`const f = document.activeElement; return f.value.slice(f.selectionStart, f.selectionEnd)`)) === "poranek"); await T.shot("fc-name");
  await T.type("świt"); await T.run(`disk.add(disk.file("obcy.jpg", 5), disk.HOME + "\\\\Obrazy\\\\Ekran"); disk.change(disk.HOME + "\\\\Obrazy\\\\Ekran")`); await sleep(120);
  check("a change on the disk does not disturb typing the name", (await T.run(`return [document.activeElement.value, Boolean(item("obcy.jpg"))].join()`)) === "świt.jpg,true", await T.run(`return document.activeElement.value`));
  await T.use("columns"); check("neither does a change of look", (await T.run(`return document.activeElement.value`)) === "świt.jpg", await T.run(`return document.activeElement.outerHTML.slice(0, 200)`)); await T.shot("fc-name-columns"); await T.use("tiles");
  await T.key("Enter"); await sleep(120); check("Enter gives the name", (await names(T, at("Obrazy", "Ekran"))).includes("świt.jpg") && same(await picked(T), ["świt.jpg"]), await picked(T));
  await T.key("F2"); await T.type("obcy"); await T.key("Enter"); await sleep(150); check("a taken name: a sentence, and the text is still there to correct", (await T.run(`return [$1("#toast").textContent, document.activeElement.value].join()`)) === "Plik o tej nazwie już tu jest.,obcy.jpg", await T.run(`return [$1("#toast").textContent, document.activeElement.value]`));
  await T.key("Escape"); check("Escape keeps the old name", (await names(T, at("Obrazy", "Ekran"))).includes("świt.jpg") && !(await T.run(`return $1(".it input")`)));
  { const { x, y } = await T.run(`return box(item("świt.jpg").querySelector(".name"))`); await sleep(500); await T.click(x, y); await sleep(700); check("a second click on the name starts naming", (await T.run(`return document.activeElement.value`)) === "świt.jpg"); await T.key("Escape"); await sleep(600); await T.click(x, y, { count: 2 }); await sleep(700); check("a double click opens instead", !(await T.run(`return $1(".it input")`)) && (await T.run(`return sent("files_run").length`)) === 1); }
  await T.key("n", CTRL | SHIFT); await sleep(150); check("a new folder is ready to be named", (await T.run(`return document.activeElement.value`)) === "Nowy folder"); await T.type("Szkice"); await T.key("Enter"); await sleep(120); check("and gets the name", (await names(T, at("Obrazy", "Ekran"))).includes("Szkice") && same(await picked(T), ["Szkice"]), await picked(T));

  // ---- the menu ----
  await T.on("Szkice", { button: "right" }); const first = await menu(T);
  check("the menu of a folder", ["Otwórz", "Wytnij", "Kopiuj", "Wklej", "Kopiuj ścieżkę", "Zmień nazwę", "Dodaj do półki", "Do kosza", "Pokaż w Eksploratorze Windows", "Właściwości"].every((text) => first.includes(text)) && !first.includes("Udostępnij…"), first);
  await choose(T, "Dodaj do półki"); await T.on("Szkice", { button: "right" }); check("a pinned folder can be taken off the shelf", (await menu(T)).includes("Zdejmij z półki")); await T.key("Escape");
  await T.on("świt.jpg", { button: "right" }); await T.shot("fc-menu"); check("the menu of a file", (await menu(T)).includes("Otwórz za pomocą…") && (await menu(T)).includes("Udostępnij…"));
  await T.key("ArrowDown"); await T.key("ArrowDown"); await T.key("Enter"); await sleep(60); check("arrows and Enter work in the menu", (await T.run(`return sent("files_with").length`)) === 1 && !(await T.run(`return $1(".menu")`)));
  const corner = await T.run(`const r = box($1(".roll")); return { x: r.right - 8, y: r.bottom - 8 }`); await T.click(corner.x, corner.y, { button: "right" }); await sleep(60);
  const bare = await menu(T); check("the menu of an empty place", ["Nowy folder", "Wklej", "Widok i sortowanie", "Odśwież"].every((text) => bare.includes(text)), bare);
  await T.key("Home"); while (!(await T.run(`return document.activeElement.textContent.startsWith("Widok")`))) await T.key("ArrowDown"); await T.key("ArrowRight"); await sleep(60); await T.shot("fc-submenu");
  check("menus stay inside the window", await T.run(`return $$(".menu").length === 2 && $$(".menu").every((n) => { const r = box(n); return r.left >= 0 && r.top >= 0 && r.right <= innerWidth && r.bottom <= innerHeight; })`));
  await choose(T, "Lista"); check("the view changes from the menu", (await T.run(`return Boolean($1(".heads")) && sent("files_options").at(-1).options.tiles`)) === "list");
  await T.go(at("Dokumenty")); await T.tap(`$1(".heads .size")`); const rows = () => T.run(`return $$(".it").sort((a, b) => a.ariaPosInSet - b.ariaPosInSet).map((n) => n.entry.name)`), bySize = await rows(); await T.tap(`$1(".heads .size")`); const back = await rows();
  check("headers sort, a second click turns it round, folders stay first", same(bySize, ["Umowy", "plan.txt", "skrypt.js"]) && same(back, ["Umowy", "skrypt.js", "plan.txt"]), [bySize, back]); await T.shot("fc-list");

  // ---- changes among the results of a search ----
  const list = () => T.run(`return $$(".it").map((n) => n.entry.name).sort()`); await T.key("f", CTRL); await T.type("t"); await sleep(350); const hits = await list();
  await T.on("plan.txt"); await T.key("Delete"); await sleep(150); check("a deleted result disappears", hits.includes("plan.txt") && !(await list()).includes("plan.txt"), await list()); await undoBar(T); await sleep(150); check("and comes back after undo", same(await list(), hits), await list());
  await T.on("plan.txt"); await T.key("F2"); await T.type("trasa"); await T.key("Enter"); await sleep(150); check("a result can be renamed", (await list()).includes("trasa.txt") && same(await picked(T), ["trasa.txt"])); await T.key("z", CTRL); await sleep(150); await T.key("Escape"); await sleep(100);

  // ---- the preview ----
  await T.on("skrypt.js"); await T.key(" "); await sleep(200); check("Space shows code in colours", (await T.run(`return [$1("#peek .numbers")?.textContent.split("\\n").length, Boolean($1("#peek .word-key"))].join()`)) === "5,true"); await T.shot("fc-code");
  await T.key("ArrowDown"); await sleep(120); check("arrows go on in the preview", (await T.run(`return $1("#peek b").textContent`)) === "plan.txt"); await T.key("Escape"); check("Escape closes it and gives the keyboard back", (await T.run(`return $1("#peek").hidden && document.activeElement.className`)) === "roll");
  await T.go(at("Obrazy", "Wakacje 2026")); await T.on("zatoka.jpg"); await T.key(" "); await sleep(200); check("Space shows a large picture", (await T.run(`return sent("files_image").some((a) => a.size === 1600) && $1("#peek img").naturalWidth > 300`))); await T.shot("fc-picture"); await T.key(" "); check("Space closes it", await T.run(`return $1("#peek").hidden`));
  await T.on("bilety.pdf"); await T.key(" "); await sleep(250); check("other files: an icon and details", (await T.run(`return Boolean($1("#peek .plain dl"))`))); await T.shot("fc-plain"); await T.key("Escape");
  await T.run(`disk.add(disk.file("nowe.jpg", 5), disk.HOME + "\\\\Obrazy\\\\Wakacje 2026"); window.dispatchEvent(new Event("focus"))`); await sleep(150); check("coming back to the window refreshes it and keeps the selection", (await T.run(`return Boolean(item("nowe.jpg"))`)) && same(await picked(T), ["bilety.pdf"]));
}
finish(); end();
