// Launchpad: the grid on three window sizes, searching, pages, folders, changing the order, saving, Escape and programs that come and go. Screenshots are launchpad-*.png.
// The mouse, the wheel and the keys go through the browser protocol, so the page gets the same events as from a person.
// `node tools/preview/launchpad.mjs icon` draws icons/launchpad.png instead.
import fs from "node:fs";
process.env.PREVIEW_LIMIT ??= 110; // the longest of the previews; it has to be set before the next line
const { look, end, sleep, style } = await import("./preview.mjs");
let bad = 0; const logs = [];
const ok = (what, right, seen) => { if (!right) bad++; console.log(right ? "ok  " : "BAD ", what, right || seen === undefined ? "" : JSON.stringify(seen)); };
const fail = () => setTimeout(() => process.exit(1), 100); // before the zero in `end`
process.on("uncaughtException", (error) => { console.log("BAD ", error.message); fail(); end(); }); // do not leave the browser running
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

if (process.argv[2] === "icon") {
  // One big square and five small ones: a grid with one program picked out.
  const box = (x, y, size, from, to, id) => `<linearGradient id="${id}" x2="0" y2="1"><stop stop-color="${from}"/><stop offset="1" stop-color="${to}"/></linearGradient><rect x="${x}" y="${y}" width="${size}" height="${size}" rx="${size * 0.29}" fill="url(#${id})"/>`;
  const small = [[164, 48, "#ffc35e", "#f0962f"], [164, 106, "#5fd0b0", "#2a9c86"], [48, 164, "#ff8f86", "#e4566a"], [106, 164, "#b08cff", "#7a55e6"], [164, 164, "#7ddc84", "#3aa960"]];
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 256 256"><linearGradient id="t" x2="0" y2="1"><stop stop-color="#fff"/><stop offset="1" stop-color="#d9dee8"/></linearGradient><rect x="16" y="16" width="224" height="224" rx="60" fill="url(#t)"/>${box(48, 48, 102, "#5db4ff", "#2f74ea", "b")}${small.map(([x, y, a, b], n) => box(x, y, 44, a, b, `s${n}`)).join("")}</svg>`;
  const P = await look("theme.css", {}, "x", 256, 256);
  await P.run(`document.documentElement.innerHTML = '<head><style>:root{color-scheme:normal;background:none}body{margin:0}svg{display:block}</style></head><body>' + ${JSON.stringify(svg)} + '</body>'`);
  await P.send("Emulation.setDefaultBackgroundColorOverride", { color: { r: 0, g: 0, b: 0, a: 0 } });
  const { result } = await P.send("Page.captureScreenshot", { format: "png" });
  fs.writeFileSync("icons/launchpad.png", Buffer.from(result.data, "base64"));
  end(); await sleep(1000);
}

/* ---- a fake computer ---- */

const glyphs = ["M10 3a7 7 0 1 1 0 14 7 7 0 0 1 0-14zM3 10h14M10 3c2.600 2 2.600 12 0 14M10 3c-2.600 2-2.600 12 0 14", "M3 5h14v10H3zM3.500 5.500 10 11l6.500-5.500", "M4 4.500h12v8.500H9.500L6 16v-3H4z", "m7 6-4 4 4 4M13 6l4 4-4 4", "M6.500 4.500v11l9-5.500z", "M3.500 5h13v11.500h-13zM3.500 8.500h13M7 3v3.500M13 3v3.500", "m4 16 1-3.800L13.500 3.700l2.800 2.800L7.800 15zM11.700 5.500l2.800 2.800", "m10 3 6 3.500v7L10 17l-6-3.500v-7zM4 6.500l6 3.500 6-3.500M10 10v7", "M5 9h10v7.500H5zM7 9V6.500a3 3 0 0 1 6 0V9"];
const tints = [["#ff9a5a", "#e8603c"], ["#6fc3ff", "#2b7de9"], ["#8b9bff", "#5563e8"], ["#3d4657", "#20262f"], ["#ff8fb4", "#d9447f"], ["#8fdca6", "#38a873"], ["#ffe08a", "#e6b23c"], ["#7fd6e8", "#2d93b8"], ["#b7bec9", "#7b8492"], ["#7a6cf0", "#4a3cc4"], ["#6ad0b0", "#2a8f86"]];
const icon = (n) => "data:image/svg+xml," + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><linearGradient id="g" x2="0" y2="1"><stop stop-color="${tints[n % 11][0]}"/><stop offset="1" stop-color="${tints[n % 11][1]}"/></linearGradient><rect width="128" height="128" rx="31" fill="url(#g)"/><g transform="translate(28 28) scale(3.6)" fill="none" stroke="#fff" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"><path d="${glyphs[n % 9]}"/></g></svg>`);
const words = ["Aparat", "Czat", "Czytnik", "Dokumenty", "Dyski", "Edytor kodu", "Hasła", "Kalendarz", "Kalkulator", "Kontenery", "Kontroler", "Łączność", "Mapy", "Muzyka", "Narzędzie do wycinania i szkicowania", "Notatki", "Odtwarzacz", "Pobieranie", "Poczta", "Przeglądarka", "Rysunki", "Terminal", "Ustawienia", "Wideo", "Zdjęcia", "Zdrowie"];
const names = [...words, ...Array.from({ length: 54 }, (_, n) => `Program ${String(n + 1).padStart(2, "0")}`)].sort((a, b) => a.localeCompare(b, "pl")); // 80 of them
const id = (name) => `shell:AppsFolder\\${name}`;
const slot = (name) => ({ target: id(name) });
const pack = (name, ...items) => ({ name, items: items.map(id) });
const wall = "data:image/svg+xml," + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="900" viewBox="0 0 1600 1000" preserveAspectRatio="xMidYMid slice"><linearGradient id="g" x2="0" y2="1"><stop stop-color="#26305c"/><stop offset=".45" stop-color="#8a5f8f"/><stop offset=".72" stop-color="#e79a7e"/><stop offset="1" stop-color="#f3c79a"/></linearGradient><rect width="1600" height="1000" fill="url(#g)"/><circle cx="1130" cy="560" r="70" fill="#ffe3bd"/><path d="M0 700 240 470l180 150 250-280 330 350 180-140 420 260v190H0z" fill="#5a4674"/><path d="M0 820c260-130 470-90 720-40s560 60 880-70v290H0z" fill="#2c2a4d"/></svg>');
const app = (name) => ({ name, target: id(name), used: 0 });

/** The page keeps its own layout, as the program does; `calls` has every command. */
function fake(rig) {
  window.rig = rig;
  const { core } = window.__TAURI__, rest = core.invoke;
  core.invoke = async (name, args) => {
    if (name === "launchpad_state") return structuredClone({ slots: rig.slots, grid: rig.grid, top: rig.top, bottom: rig.bottom, left: rig.left, right: rig.right });
    if (name === "launchpad_grid") {
      window.calls.push([name, structuredClone(args)]); const asked = structuredClone(args.grid);
      rig.flying = (rig.flying ?? 0) + 1; rig.most = Math.max(rig.most ?? 0, rig.flying);
      await new Promise((r) => setTimeout(r, rig.saving ?? 5)); rig.flying--;
      if (rig.refuse) throw rig.refuse;
      rig.grid = asked; window.fire("launchpad-grid", structuredClone(asked)); return asked;
    }
    if (name === "list_apps") return [...(await rest(name, args)), ...(rig.fresh ?? [])];
    if (name === "launchpad_save") rig.slots = structuredClone(args.slots);
    if (name === "big_icon") { window.calls.push([name, args]); await new Promise((r) => setTimeout(r, rig.slow ?? 0)); return rig.icons[args.target] ?? Promise.reject("brak"); }
    return rest(name, args);
  };
}

async function open(w, h, slots = [], { list = names, scheme = "dark", closed = false, grid = { icon: null, cols: null, rows: null }, more = {}, edges = {} } = {}) {
  const icons = Object.fromEntries(names.map((name, n) => [id(name), icon(n)]));
  const P = await look("theme.css", { current_popup: closed ? null : "launchpad", list_apps: list.map(app), agent_state: {}, center_state: {}, popup_corner: [0, 0], look: { style: style("macos"), docked: true }, backdrop: { image: wall, stretch: false }, ...more }, "launchpad", w, h, scheme);
  await P.send("Page.addScriptToEvaluateOnNewDocument", { source: `(${fake})(${JSON.stringify({ slots, grid, top: 32, bottom: 76, icons, ...edges })})` });
  await P.send("Emulation.setDeviceMetricsOverride", { width: w, height: h, screenWidth: w, screenHeight: h, deviceScaleFactor: 1, mobile: false }); // the wallpaper is as big as the screen
  P.log.length = 0; logs.push(P.log);
  await P.go((await P.run("return location.origin")) + "/launchpad.html", 700);
  await P.run(`window.all = () => [...document.querySelectorAll("#grid .slot")];
    window.named = (name) => [...document.querySelectorAll((document.querySelector("#folder").hidden || !document.body.classList.contains("behind") ? "#grid" : "#inside") + " .slot")].find((n) => n.querySelector(".name").textContent === name);
    window.spot = (node) => { const b = node.firstChild.getBoundingClientRect(); return { x: b.x + b.width / 2, y: b.y + b.height / 2, w: b.width }; };
    window.seen = () => all().filter((n) => { const { x } = spot(n); return x > 0 && x < innerWidth; }).map((n) => n.querySelector(".name").textContent);
    window.dot = () => [...document.querySelectorAll("#dots button")].findIndex((n) => n.ariaCurrent);
    window.picked = () => document.querySelector(".slot.current .name")?.textContent ?? null; window.mark = calls.length;`);
  P.mouse = (type, x, y, more = {}) => P.send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1, ...more });
  P.hover = (x, y) => P.send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y, button: "none", buttons: 0 });
  P.wheel = (deltaX, deltaY, x = w / 2, y = h / 2, time) => P.send("Input.dispatchMouseEvent", { type: "mouseWheel", x, y, deltaX, deltaY, ...(time && { timestamp: time / 1000 }) });
  /** One movement of the wheel. The page tells movements apart by the time between steps, and a busy computer sends them late, so every step says when it happened. */
  P.spin = async (steps, start = Date.now() - steps.length * 16) => { for (const [at, [x, y]] of steps.entries()) await P.wheel(x, y, w / 2, h / 2, start + at * 16); };
  /** Launchpad comes in with a movement, and it starts with the first picture, not at once. */
  P.settled = () => P.run("await Promise.all(document.body.getAnimations().map((one) => one.finished))");
  P.key = async (key, text) => { for (const type of ["keyDown", "keyUp"]) await P.send("Input.dispatchKeyEvent", { type, key, code: key, ...(text && type === "keyDown" && { text }) }); };
  P.type = async (text) => { for (const letter of text) await P.key(letter, letter); await sleep(60); };
  P.at = (name) => P.run(`return spot(named(${JSON.stringify(name)}))`);
  P.click = async (x, y) => { await P.hover(x, y); await P.mouse("mousePressed", x, y); await P.mouse("mouseReleased", x, y); };
  /** Press, move in steps and stay there. */
  P.grab = async (from, to) => { await P.hover(from.x, from.y); await P.mouse("mousePressed", from.x, from.y); await P.drag(from, to); };
  P.drag = async (from, to) => { for (let i = 1; i <= 5; i++) await P.mouse("mouseMoved", from.x + ((to.x - from.x) * i) / 5, from.y + ((to.y - from.y) * i) / 5); };
  P.drop = async ({ x, y }) => { await P.mouse("mouseReleased", x, y); await sleep(420); };
  /** Commands since the last question, without icons and reading. */
  P.sent = () => P.run(`const list = calls.slice(mark).filter(([n]) => ["launchpad_save", "open_from_popup", "close_popup", "entry_menu"].includes(n)); mark = calls.length; return list`);
  P.slots = () => P.run("return rig.slots");
  return P;
}
const saves = (sent) => sent.filter(([name]) => name === "launchpad_save").length;
const shown = (P) => P.run("return seen()");

/* ---- three sizes ---- */

for (const [w, h, cols, rows] of [[2560, 1440, 7, 5], [1920, 1080, 7, 5], [1100, 700, 6, 3]]) {
  const P = await open(w, h, [slot("Przeglądarka"), slot("Poczta"), slot("Czat"), slot("Edytor kodu"), slot("Muzyka"), slot("Kalendarz"), slot("Zdjęcia"), slot("Kalkulator"), slot("Mapy"), slot("Aparat"), pack("Gry", "Program 01", "Program 02", "Program 03", "Program 04", "Program 05", "Program 06", "Program 07")]);
  const map = await P.at("Mapy"); await P.hover(map.x, map.y); await sleep(350);
  const seen = await P.run(`const first = seen(), at = first.map((n) => spot(named(n))), names = all().slice(0, first.length).map((n) => n.lastChild.getBoundingClientRect());
    return { count: first.length, cols: new Set(at.map(({ x }) => Math.round(x))).size, rows: new Set(at.map(({ y }) => Math.round(y))).size - 1, pages: document.querySelectorAll("#dots button").length, icon: at[0].w,
      low: Math.max(...names.map((b) => b.bottom)), dots: document.querySelector("#dots").getBoundingClientRect().top, high: Math.min(...at.map(({ y, w }) => y - w / 2)), field: document.querySelector("#field").getBoundingClientRect().bottom, focus: document.activeElement.id, overlap: names.some((a, i) => names.some((b, j) => i !== j && a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom)) }`);
  ok(`${w}×${h}: ${cols}×${rows}, nothing touches`, seen.cols === cols && seen.rows <= rows && seen.count === cols * rows && seen.pages === Math.ceil(74 / seen.count) && seen.low < seen.dots && seen.high > seen.field && !seen.overlap && seen.focus === "search", seen);
  await P.shot(`launchpad-${w}`);
  // The program makes the closed window one pixel big, so that it weighs less. On the way back everything has to stand where it was.
  const size = (width, height) => P.send("Emulation.setDeviceMetricsOverride", { width, height, screenWidth: w, screenHeight: h, deviceScaleFactor: 1, mobile: false });
  const places = () => P.run("return all().map((n) => { const { x, y, w } = spot(n); return [n.querySelector('.name').textContent, Math.round(x), Math.round(y), Math.round(w)]; })");
  const before = await places(); await size(1, 1); await sleep(250);
  const away = await P.run("return getComputedStyle(document.querySelector('#grid')).display");
  await P.run("window.grown = new Promise((done) => addEventListener('resize', () => { const at = performance.now(); requestAnimationFrame(() => setTimeout(() => done(Math.round(performance.now() - at)))); }, { once: true, capture: true }))");
  await size(w, h); const took = await P.run("return await window.grown"); await sleep(350);
  ok(`${w}×${h}: put away and back in ${took} ms, every icon in its place`, away === "none" && same(await places(), before), { away, now: (await places()).slice(0, 4), before: before.slice(0, 4) });
  if (w === 1920) await walk(P);
}

/* ---- pages, searching and opening ---- */

async function walk(P) {
  const icons = await P.run(`return { asked: new Set(calls.filter(([n]) => n === "big_icon").map(([, a]) => a.target)).size, letters: document.querySelectorAll("#grid .letter").length }`);
  ok("only the icons of this page and the next one are read", icons.asked === 34 + 7 + 35 && icons.letters === 74 - 70, icons);
  ok("saved order first, then new programs alphabetically", same((await shown(P)).slice(9, 14), ["Aparat", "Gry", "Czytnik", "Dokumenty", "Dyski"]), await shown(P));
  ok("nothing is sent on opening", !(await P.sent()).length);
  const start = Date.now(); await P.spin([[0, 100]], start); await sleep(80); const one = await P.run("return dot()"); await P.spin([[0, 100], [0, 100]], start + 80); await sleep(600);
  ok("one spin of the wheel is one page", one === 1 && (await P.run("return dot()")) === 1, [one, await P.run("return dot()")]);
  await P.spin([-4, -22, -60, -48, -30, -17, -9, -4, -2, -1].map((x) => [x, 0]));
  await sleep(600); ok("a touchpad gesture with its slow end is one page", (await P.run("return dot()")) === 0, await P.run("return dot()"));
  await P.key("PageDown"); await P.key("PageDown"); await P.key("PageDown"); const last = await P.run("return dot()"); await P.key("PageUp"); await sleep(550);
  ok("Page Down stops at the last page, Page Up goes back", last === 2 && (await P.run("return dot()")) === 1);
  const dots = await P.run(`return [...document.querySelectorAll("#dots button")].map((n) => { const b = n.getBoundingClientRect(); return { x: b.x + b.width / 2, y: b.y + b.height / 2 } })`);
  await P.click(dots[0].x, dots[0].y); await sleep(550); ok("a dot opens its page", (await P.run("return dot()")) === 0 && !(await P.sent()).length);
  await P.grab({ x: 1890, y: 700 }, { x: 1500, y: 700 }); const pulled = await P.run("return spot(all()[0]).x"); await P.drop({ x: 1500, y: 700 }); await sleep(200);
  ok("dragging the background goes to the next page", pulled < 0 && (await P.run("return dot()")) === 1 && !(await P.sent()).length, pulled);
  await P.grab({ x: 30, y: 700 }, { x: 420, y: 700 }); await P.drop({ x: 420, y: 700 }); await sleep(200);

  await P.key("ArrowRight"); const first = await P.run("return picked()"); await P.key("ArrowDown"); await P.key("ArrowDown"); const down = await P.run("return picked()"); await P.shot("launchpad-picked");
  for (let i = 0; i < 7; i++) await P.key("ArrowRight"); await sleep(550);
  const over = await P.run("return { page: dot(), at: seen().indexOf(picked()), told: document.querySelector('#search').getAttribute('aria-activedescendant') === document.querySelector('.current').id }");
  await P.key("ArrowLeft"); await sleep(550);
  ok("arrows walk the grid and cross to the next page and back", first === "Przeglądarka" && down === (await shown(P))[14] && same(over, { page: 1, at: 14, told: true }) && (await P.run("return dot() === 0 && seen().indexOf(picked())")) === 20, { first, down, over });

  await P.type("PROG"); const hits = await P.run("return { seen: seen().length, first: seen()[0], picked: picked(), pages: document.querySelectorAll('#dots button').length }");
  ok("typing searches at once, also inside folders", hits.seen === 35 && hits.first === hits.picked && hits.pages === 2, hits);
  await P.key("Escape"); ok("Escape clears the field first", (await P.run("return document.querySelector('#search').value === '' && picked() === null && seen().length === 35")) && !(await P.sent()).length);
  await P.run("document.activeElement.blur()"); await P.type("lacz"); await P.shot("launchpad-search"); const found = await shown(P); await P.key("Enter");
  ok("without Polish letters and without focus in the field; Enter opens", same(found, ["Łączność"]) && same(await P.sent(), [["open_from_popup", slot("Łączność")]]), found);
  await sleep(450); await P.type("qq"); ok("nothing found says so", (await P.run("return document.querySelector('#note').textContent")) === "Nic nie znaleziono" && !(await shown(P)).length);
  await P.run(`fire("close"); await new Promise((r) => setTimeout(r, 150)); fire("open", "launchpad")`); await P.settled();
  const clean = await P.run("return [document.querySelector('#search').value, dot(), picked(), document.activeElement.id, seen().length, getComputedStyle(document.body).opacity]");
  ok("opening again starts clean", same(clean, ["", 0, null, "search", 35, "1"]), clean);

  const mail = await P.at("Poczta"); await P.click(mail.x, mail.y); await P.click(mail.x, mail.y);
  ok("a click opens, and a double click opens once", same(await P.sent(), [["open_from_popup", slot("Poczta")]])); await sleep(420);
  await P.mouse("mousePressed", mail.x, mail.y, { button: "right", buttons: 2 }); await P.mouse("mouseReleased", mail.x, mail.y, { button: "right" });
  ok("the right button opens the menu", same(await P.sent(), [["entry_menu", { item: { name: "Poczta", target: id("Poczta") } }]]));
  const chat = await P.at("Czat"); await P.click((mail.x + chat.x) / 2, mail.y); ok("a click between the icons closes", same((await P.sent()).map(([n]) => n), ["close_popup"]));
  await P.key("Escape"); ok("Escape closes at the end", same((await P.sent()).map(([n]) => n), ["close_popup"]));
}

/* ---- order and folders ---- */

const start = ["Mapy", "Czat", "Notatki", "Poczta", "Muzyka", "Wideo", "Zdjęcia", "Hasła"];
{
  const P = await open(1280, 800, start.map(slot)); await P.sent();
  const rest = names.filter((name) => !start.includes(name)), order = async () => (await P.slots()).map((s) => s.name ?? s.target.split("\\")[1]);
  const [map, chat, video, notes, music] = [await P.at("Mapy"), await P.at("Czat"), await P.at("Wideo"), await P.at("Notatki"), await P.at("Muzyka")];
  const right = { x: video.x + video.w * 0.62, y: video.y };
  await P.grab(map, right); await sleep(550);
  const apart = await P.run("return { chat: spot(named('Czat')).x, ghost: spot(document.querySelector('#ghost')).x }");
  ok("neighbours move aside while dragging, nothing is saved yet", Math.abs(apart.chat - map.x) < 2 && Math.abs(apart.ghost - right.x) < 3 && !(await P.sent()).length, apart);
  await P.shot("launchpad-drag"); await P.drop(right);
  const moved = ["Czat", "Notatki", "Poczta", "Muzyka", "Wideo", "Mapy", "Zdjęcia", "Hasła"];
  ok("the new order is saved once, with new programs at the end", saves(await P.sent()) === 1 && same(await order(), [...moved, ...rest]), (await order()).slice(0, 9));
  ok("nothing is left after the drop", await P.run("return !document.querySelector('#ghost, .lifted, .onto')"));

  await P.grab(map, right); await sleep(400); await P.key("Escape"); await P.mouse("mouseMoved", 500, 500); await P.drop({ x: 500, y: 500 });
  ok("Escape gives the icon back and does not close", !(await P.sent()).length && same((await shown(P)).slice(0, 8), moved), (await shown(P)).slice(0, 8));

  // The far edge turns the page; the icon stays on the second one.
  await P.grab(map, { x: 1262, y: 400 }); await sleep(750); const page = await P.run("return dot()"); await P.drag({ x: 1262, y: 400 }, { x: chat.x - chat.w * 0.62, y: chat.y }); await sleep(600); await P.drop({ x: chat.x - chat.w * 0.62, y: chat.y });
  ok("held at the edge it goes to the next page", page === 1 && (await order()).indexOf("Czat") === 28 && saves(await P.sent()) === 1, { page, at: (await order()).indexOf("Czat") });
  await P.key("PageUp"); await sleep(550);

  // Now: Notatki Poczta Muzyka Wideo Mapy Zdjęcia Hasła …
  await P.grab(await P.at("Mapy"), await P.at("Wideo")); await sleep(300); ok("the target shows that a folder will be made", await P.run("return named('Wideo').classList.contains('onto')")); await P.shot("launchpad-onto"); await P.drop(video);
  let sent = await P.sent(); let slots = await P.slots();
  ok("an icon dropped on an icon makes a folder", saves(sent) === 1 && same(slots[3], pack("Folder", "Wideo", "Mapy")) && same((await shown(P)).slice(2, 5), ["Muzyka", "Folder", "Zdjęcia"]), slots.slice(0, 6));
  for (const name of ["Zdjęcia", "Hasła"]) { await P.grab(await P.at(name), await P.at("Folder")); await P.drop(await P.at("Folder")); }
  sent = await P.sent(); slots = await P.slots();
  ok("and dropped on a folder joins it", saves(sent) === 2 && same(slots[3], pack("Folder", "Wideo", "Mapy", "Zdjęcia", "Hasła")), slots[3]);

  const box = await P.at("Folder"); await P.click(box.x, box.y); await P.click(box.x, box.y); await sleep(450);
  const inside = await P.run(`const b = document.querySelector("#panel").getBoundingClientRect(); return { names: [...document.querySelectorAll("#inside .name")].map((n) => n.textContent), title: document.querySelector("#title").value, middle: Math.round(b.x + b.width / 2), letters: document.querySelectorAll("#inside .letter").length }`);
  ok("a folder opens in the middle, a double click opens nothing in it", same(inside, { names: ["Wideo", "Mapy", "Zdjęcia", "Hasła"], title: "Folder", middle: 640, letters: 0 }) && !(await P.sent()).length, inside);
  await P.shot("launchpad-folder");
  const title = await P.run(`const b = document.querySelector("#title").getBoundingClientRect(); return { x: b.x + b.width / 2, y: b.y + b.height / 2 }`);
  await P.mouse("mousePressed", title.x, title.y, { clickCount: 1 }); await P.mouse("mouseReleased", title.x, title.y); await P.run("document.activeElement.select()"); await P.type("Media"); await P.key("Enter");
  ok("the name changes with a click", saves(await P.sent()) === 1 && (await P.slots())[3].name === "Media" && (await P.run("return document.activeElement.id")) === "search");
  { const [a, b] = [await P.at("Wideo"), await P.at("Zdjęcia")], to = { x: b.x + b.w * 0.62, y: b.y }; await P.grab(a, to); await sleep(500); await P.drop(to); }
  ok("the order inside changes too", saves(await P.sent()) === 1 && same((await P.slots())[3], pack("Media", "Mapy", "Zdjęcia", "Wideo", "Hasła")), (await P.slots())[3]);

  await P.key("ArrowRight"); await P.key("ArrowRight"); const inner = await P.run("return picked()"); await P.key("Escape"); await sleep(300);
  ok("arrows work inside, Escape closes the folder only", inner === "Zdjęcia" && (await P.run("return document.querySelector('#folder').hidden && picked() === 'Media'")) && !(await P.sent()).length, inner);
  await P.key("Enter"); await sleep(400); ok("Enter opens it again", (await P.run("return picked()")) === "Mapy");
  await P.click(60, 700); await sleep(300); ok("a click outside closes the folder only", (await P.run("return document.querySelector('#folder').hidden")) && !(await P.sent()).length);

  const away = async (name, to) => { const f = await P.at("Media"); await P.click(f.x, f.y); await sleep(450); await P.grab(await P.at(name), { x: 60, y: 690 }); await sleep(400); await P.drag({ x: 60, y: 690 }, to); await sleep(300); await P.drop(to); };
  const gap = { x: notes.x - notes.w * 0.62, y: notes.y };
  await away("Hasła", gap); slots = await P.slots();
  ok("an icon pulled out lands on the grid", saves(await P.sent()) === 1 && slots.some((s) => same(s, pack("Media", "Mapy", "Zdjęcia", "Wideo"))) && same((await order()).filter((n) => n === "Hasła"), ["Hasła"]) && (await order()).indexOf("Hasła") < 3, (await order()).slice(0, 6));
  await away("Wideo", gap); await away("Zdjęcia", gap); slots = await P.slots();
  ok("a folder with one icon falls apart", saves(await P.sent()) === 2 && !slots.some((s) => s.items) && new Set(await order()).size === 80 && (await order()).length === 80 && (await P.run("return document.querySelector('#folder').hidden && all().length === 80")), (await order()).slice(0, 8));

  // A quick drop outside the folder, without waiting for it to close.
  await P.grab(await P.at("Poczta"), await P.at("Muzyka")); await P.drop(await P.at("Muzyka")); await P.sent();
  const f = await P.at("Folder"); await P.click(f.x, f.y); await sleep(450); await P.grab(await P.at("Poczta"), { x: 60, y: 690 }); await P.drop({ x: 60, y: 690 });
  ok("the same when it is dropped at once", saves(await P.sent()) === 1 && !(await P.slots()).some((s) => s.items) && (await order()).length === 80);
}

/* ---- icon size and grid ---- */
{
  const P = await open(1920, 1080, [], { grid: { icon: 64, cols: 5, rows: 3 } });
  const press = async (key, code) => { for (const type of ["rawKeyDown", "keyUp"]) await P.send("Input.dispatchKeyEvent", { type, key, code: key, windowsVirtualKeyCode: code, ...(key === "Enter" && type === "rawKeyDown" && { type: "keyDown", text: "\r" }) }); await sleep(30); };
  const right = async (x, y) => { await P.hover(x, y); await P.mouse("mousePressed", x, y, { button: "right", buttons: 2 }); await P.mouse("mouseReleased", x, y, { button: "right" }); await sleep(60); };
  const middle = (what) => P.run(`const b = document.querySelector(${JSON.stringify(what)}).getBoundingClientRect(); return { x: b.x + b.width / 2, y: b.y + b.height / 2, w: b.width, left: b.x, top: b.y }`);
  const tap = async (what) => { const { x, y } = await middle(what); await P.click(x, y); await sleep(60); };
  const grids = () => P.run(`const list = calls.slice(window.from ?? 0).filter(([n]) => n === "launchpad_grid").map(([, a]) => a.grid); window.from = calls.length; return list`);
  /** What stands on the page now, and whether anything touches. */
  const mesh = () => P.run(`const on = all().filter((n) => { const { x } = spot(n); return x > 0 && x < innerWidth; }), at = on.map(spot), names = on.map((n) => n.lastChild.getBoundingClientRect()), arts = on.map((n) => n.firstChild.getBoundingClientRect());
    return { cols: new Set(at.map(({ x }) => Math.round(x))).size, rows: new Set(at.map(({ y }) => Math.round(y))).size, icon: Math.round(at[0].w), first: seen()[0], clash: names.some((a) => arts.some((b) => a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom)), low: Math.max(...names.map((b) => b.bottom)) < innerHeight - 76 - 40 }`);
  const panel = () => P.run("return { open: !document.querySelector('#tune').hidden, told: document.querySelector('#adjust').ariaExpanded, text: document.querySelector('#tune small').textContent, size: document.querySelector('#tune output').textContent, back: !document.querySelector('#tune button').hidden, picked: [...document.querySelectorAll('#tune :checked')].map((n) => n.parentNode.textContent) }");
  const count = (line, nth) => `#tune .line:nth-child(${line}) label:nth-child(${nth})`;
  const commands = async () => (await P.sent()).map(([name]) => name);

  let now = await mesh(); ok("the chosen grid and icon size are used", now.cols === 5 && now.rows === 3 && now.icon === 64 && !now.clash && !(await grids()).length, now);
  await tap("#adjust"); await sleep(260); let told = await panel();
  ok("the button opens the panel with what is set", told.open && told.told === "true" && told.size === "64 px" && same(told.picked, ["5", "3"]) && told.back && told.text === "Na stronie 5 × 3, ikony 64 px", told);

  // A long pull with a slow disk: the grid follows at once, one save flies at a time and the last value wins.
  await P.run("rig.saving = 90"); const bar = await middle("#tune [type=range]"), sizes = new Set(), from = Date.now();
  await P.hover(bar.left + 20, bar.y); await P.mouse("mousePressed", bar.left + 20, bar.y);
  for (let i = 1; i <= 40; i++) { await P.mouse("mouseMoved", bar.left + 20 + i * 4, bar.y); await sleep(12); if (i % 5 === 0) sizes.add(await P.run("return Math.round(spot(all()[0]).w)")); }
  await P.mouse("mouseReleased", bar.left + 180, bar.y); const pulled = Date.now() - from, end = await P.run("return document.querySelector('#tune [type=range]').valueAsNumber"); await sleep(520);
  let sent = await grids(); const most = await P.run("return rig.most"); now = await mesh();
  ok(`the slider works live: ${sizes.size} sizes on the way, ${sent.length} saves in ${pulled} ms`, sizes.size > 5 && sent.length > 0 && sent.length <= Math.ceil(pulled / 220) + 1 && most === 1 && end > 70 && end !== 64 && now.icon === end && same(sent.at(-1), { icon: end, cols: 5, rows: 3 }) && same(await P.run("return rig.grid"), sent.at(-1)), { sizes: [...sizes], sent, most, end, now });
  await P.run("rig.saving = 5"); await P.shot("launchpad-tune");

  await tap(count(2, 11)); await tap(count(3, 8)); await sleep(400); now = await mesh(); told = await panel();
  ok("too much for the screen shrinks the icons, and the panel says so", now.cols === 12 && now.icon < end && now.icon >= 40 && !now.clash && now.low && told.text.startsWith("Zmieści się 12 × 8") && told.size === `${end} px`, { now, told });
  await tap("#tune button"); await sleep(700); now = await mesh(); told = await panel(); sent = await grids();
  ok("“Przywróć automatyczne” brings back 7 × 5 and hides", now.cols === 7 && now.rows === 5 && now.icon <= 88 && !told.back && told.size === "Auto" && same(sent.at(-1), { icon: null, cols: null, rows: null }) && !(await commands()).length, { now, told, sent });

  await P.key("Escape"); await sleep(200); told = await panel(); ok("Escape closes the panel and not Launchpad", !told.open && told.told === "false" && !(await commands()).length && (await P.run("return document.activeElement.id")) === "search", told);
  const icon = await P.at("Czat"); await tap("#adjust"); await P.click(icon.x, icon.y); await sleep(200); ok("a click outside only closes the panel, also on an icon", !(await panel()).open && !(await commands()).length);
  await right(60, 700); told = await panel(); const at = await middle("#tune"); await P.shot("launchpad-tune-here");
  ok("the right button on an empty place opens it there", told.open && Math.abs(at.left - 60) < 30 && Math.abs(at.top - 700) < 20 && !(await commands()).length, { told, at });
  await P.click(1880, 500); await sleep(200); await right(icon.x, icon.y); ok("on an icon it still opens the menu of the program", !(await panel()).open && same(await commands(), ["entry_menu"]));
  await tap("#adjust"); await P.type("czat"); await sleep(150); ok("typing goes back to searching", !(await panel()).open && same((await shown(P))[0], "Czat"), await shown(P)); await P.key("Escape");

  // Keys alone.
  await press("Tab", 9); await press("Enter", 13); await sleep(60); const size = await P.run("return document.activeElement.valueAsNumber"); await press("ArrowRight", 39); await press("Tab", 9); await press("ArrowRight", 39); await press("Tab", 9); await press("ArrowRight", 39); await press("ArrowRight", 39); await sleep(600);
  sent = (await grids()).at(-1); now = await mesh(); ok("everything works with keys alone", same(sent, { icon: size + 2, cols: 3, rows: 3 }) && now.cols === 3 && now.rows === 3 && now.icon === size + 2, { size, sent, now });
  await P.key("Escape"); await sleep(150);

  // A new grid keeps the programs that were on the screen; the Center may be the one changing it.
  await P.key("PageDown"); await sleep(550); const kept = (await shown(P))[0]; for (const cols of [9, 4, 12, 3]) { await P.run(`fire("launchpad-grid", { icon: null, cols: ${cols}, rows: 3 })`); await sleep(40); } await sleep(600);
  ok("a change from Dockyard Center shows at once, on the same page, and is not saved again", (await shown(P))[0] === kept && (await panel()).picked[0] === "3" && !(await grids()).length, { kept, now: await shown(P) });
  await P.run("rig.refuse = 'Dysk jest pełny.'"); await tap("#adjust"); await tap(count(2, 6)); const tried = (await mesh()).cols; await sleep(700);
  ok("a failed save goes back and says why", tried > 3 && (await mesh()).cols === 3 && (await P.run("return document.querySelector('#note').textContent")).includes("Dysk jest pełny."), { tried });
  await P.run("rig.refuse = null"); await tap(count(3, 5)); await P.run(`fire("close")`); await sleep(40); ok("closing saves at once what was waiting", (await grids()).length === 2 && !(await commands()).length);
  const screen = (width, height) => P.send("Emulation.setDeviceMetricsOverride", { width, height, screenWidth: 1920, screenHeight: 1080, deviceScaleFactor: 1, mobile: false });
  await screen(1, 1); await sleep(150); await P.run(`rig.grid = { icon: 72, cols: 6, rows: 4 }; fire("launchpad-grid", { ...rig.grid })`); await screen(1920, 1080); await sleep(350); await P.run(`fire("open", "launchpad"); await new Promise((r) => setTimeout(r, 400))`); now = await mesh();
  ok("a grid set while Launchpad is put away is there on opening", now.cols === 6 && now.rows === 4 && now.icon === 72 && !(await panel()).open, now);
}
{
  for (const [w, h, grid, name] of [[2560, 1440, { icon: 48, cols: 12, rows: 8 }, "small"], [1366, 768, { icon: 128, cols: 3, rows: 2 }, "large"]]) {
    const P = await open(w, h, [pack("Gry", ...names.slice(20, 40))], { grid }); const box = await P.at("Gry"); await P.click(box.x, box.y); await sleep(450); await P.shot(`launchpad-folder-${name}`);
    const seen = await P.run(`const b = document.querySelector("#panel").getBoundingClientRect(), names = [...document.querySelectorAll("#inside .name")]; return { high: document.querySelector("#title").getBoundingClientRect().top > document.querySelector("#field").getBoundingClientRect().bottom, low: b.bottom < innerHeight - 76, icon: Math.round(document.querySelector("#inside .icon").getBoundingClientRect().width), cut: names.filter((n) => n.scrollWidth > n.clientWidth).length }`);
    ok(`a folder fits with ${name} icons`, seen.high && seen.low && !seen.cut && seen.icon === grid.icon, seen);
  }
}

/* ---- programs that are gone, new ones, no list, light theme, no wallpaper ---- */
{
  const saved = [slot("Mapy"), slot("Dawny program"), pack("Praca", "Poczta", "Dawny program", "Czat"), pack("Puste", "Znikły"), pack("Para", "Notatki", "Znikły"), slot("Mapy")];
  const P = await open(1280, 800, saved, { list: ["Mapy", "Poczta", "Czat", "Notatki", "Zdrowie", "Łączność"], scheme: "light" });
  ok("missing programs disappear, new ones stand at the end", same(await shown(P), ["Mapy", "Praca", "Notatki", "Łączność", "Zdrowie"]) && !(await P.sent()).length, await shown(P));
  const [a, b] = [await P.at("Mapy"), await P.at("Notatki")], to = { x: b.x + b.w * 0.62, y: b.y }; await P.grab(a, to); await sleep(300); await P.drop(to);
  ok("a single page has no dots, the change is saved", (await P.run("return document.querySelector('#dots').hidden")) && same(await P.slots(), [pack("Praca", "Poczta", "Czat"), slot("Notatki"), slot("Mapy"), slot("Dawny program"), pack("Puste", "Znikły"), slot("Łączność"), slot("Zdrowie")]), await P.slots());
  await P.run(`const real = Date.now; Date.now = () => real() + 61000; rig.fresh = ${JSON.stringify([app("Dawny program")])}; fire("open", "launchpad"); await new Promise((r) => setTimeout(r, 300))`);
  ok("a program that comes back stands where it was", same(await shown(P), ["Praca", "Notatki", "Mapy", "Dawny program", "Łączność", "Zdrowie"]), await shown(P));
  await P.shot("launchpad-light");

  // A long folder on a white wallpaper, and a program installed while it is open.
  const white = "data:image/svg+xml," + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="16" height="9"><rect width="16" height="9" fill="#fff"/></svg>');
  const L = await open(1280, 800, [pack("Wszystko", ...names.slice(0, 40)), slot("Zdrowie")], { list: [...names.slice(0, 40), "Zdrowie"], more: { backdrop: { image: white, stretch: true } } });
  const all = await L.at("Wszystko"); await L.click(all.x, all.y); await sleep(450); await L.shot("launchpad-long");
  await L.wheel(0, 5000, 640, 450); await sleep(400);
  const end40 = names[39], low = await L.run(`const p = document.querySelector("#panel"), b = p.getBoundingClientRect(), n = spot(named(${JSON.stringify(end40)})); return { fits: document.querySelector("#title").getBoundingClientRect().top > document.querySelector("#field").getBoundingClientRect().bottom && b.bottom < 724, seen: n.y < b.bottom && n.y > b.top, page: dot(), first: p.scrollTop > 0 }`);
  const [u, v] = [await L.at(names[39]), await L.at(names[36])], side = { x: v.x - v.w * 0.62, y: v.y }; await L.grab(u, side); await sleep(300); await L.drop(side);
  ok("a long folder scrolls, and dragging in it takes the scroll into account", low.fits && low.seen && low.first && same((await L.slots())[0].items.slice(35), [35, 39, 36, 37, 38].map((n) => id(names[n]))), { low, items: (await L.slots())[0].items.slice(35) });
  await L.run(`const real = Date.now; Date.now = () => real() + 61000; rig.fresh = ${JSON.stringify([app("Świeży")])}; fire("open", "launchpad"); await new Promise((r) => setTimeout(r, 300))`);
  ok("a program installed meanwhile stands at the end on the next opening", same(await shown(L), ["Wszystko", "Zdrowie", "Świeży"]), await shown(L));

  // A dock at the side: everything moves over, and the folder and the settings do not go under it.
  for (const [side, edges] of [["left", { bottom: 0, left: 86, right: 0 }], ["right", { bottom: 0, left: 0, right: 86 }]]) {
    const D = await open(1280, 800, [pack("Praca", "Poczta", "Czat", "Mapy")], { edges, grid: { icon: null, cols: 12, rows: 3 } });
    const middle = (1280 + edges.left - edges.right) / 2, { left, right } = edges;
    const seen = await D.run(`const box = (s) => { const b = document.querySelector(s).getBoundingClientRect(); return b.x + b.width / 2; }; const now = all().map((n) => n.getBoundingClientRect()).filter((b) => b.x > 0 && b.right < innerWidth + 1); return { field: box("#field"), dots: box("#dots"), from: Math.min(...now.map((b) => b.x)), to: Math.max(...now.map((b) => b.right)) }`);
    ok(`a dock at the ${side}: the grid stands in the middle of what is left`, Math.abs(seen.field - middle) < 1 && Math.abs(seen.dots - middle) < 1 && Math.abs((seen.from + seen.to) / 2 - middle) < 2 && seen.from >= left && seen.to <= 1280 - right, seen);
    await D.shot(`launchpad-side-${side}`);
    const it = await D.at("Praca"); await D.click(it.x, it.y); await sleep(450);
    const inside = await D.run(`const b = document.querySelector("#panel").getBoundingClientRect(), n = spot(named("Czat")); return { middle: b.x + b.width / 2, at: n.x }`), chat = await D.at("Czat");
    ok(`a dock at the ${side}: an open folder too`, Math.abs(inside.middle - middle) < 1 && Math.abs(inside.at - chat.x) < 1, inside);
    await D.shot(`launchpad-side-${side}-folder`); await D.close();
  }

  const E = await open(1280, 800, saved, { list: [] });
  ok("an empty list does not touch the layout", same(await E.slots(), saved) && !(await E.sent()).length && (await E.run("return document.querySelector('#note').textContent")) === "Wczytuję programy…");

  const C = await open(1280, 800, [], { closed: true, more: { backdrop: { image: null } } });
  const hidden = await C.run("return getComputedStyle(document.body).opacity"); await C.run(`fire("open", "launchpad"); await new Promise((r) => setTimeout(r, 300))`); await C.settled();
  ok("invisible until opened, also without a wallpaper", hidden === "0" && (await C.run("return getComputedStyle(document.body).opacity")) === "1"); await C.shot("launchpad-plain");
}
console.log(logs.flat().filter((l) => !l.includes("favicon")));
if (bad || logs.flat().some((l) => !l.includes("favicon"))) fail();
end();
